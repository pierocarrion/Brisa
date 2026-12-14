//! Uso por núcleo, frecuencia, temperatura y consumo del procesador.

use super::pawnio::Module;
use super::sync::NamedMutex;
use super::{reg_string, reg_u32, wide};
use std::time::Instant;
use windows_sys::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation};
use windows_sys::Win32::System::Performance::*;

static AMD17: &[u8] = include_bytes!("../../vendor/pawnio/AMDFamily17.bin");

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CorePerf {
    idle: i64,
    kernel: i64, // incluye idle
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}

pub struct CpuUsage {
    prev: Vec<CorePerf>,
    cur: Vec<CorePerf>,
    pub cores: Vec<f32>,
    pub total: f32,
}

impl CpuUsage {
    pub fn new() -> Self {
        let n = std::thread::available_parallelism().map_or(1, |n| n.get()).max(1);
        let mut s = Self {
            prev: vec![CorePerf::default(); n],
            cur: vec![CorePerf::default(); n],
            cores: vec![0.0; n],
            total: 0.0,
        };
        s.update();
        s
    }

    pub fn update(&mut self) {
        let mut ret = 0u32;
        let st = unsafe {
            NtQuerySystemInformation(
                SystemProcessorPerformanceInformation,
                self.cur.as_mut_ptr().cast(),
                size_of_val(&self.cur[..]) as u32,
                &mut ret,
            )
        };
        if st < 0 {
            return;
        }
        let (mut busy_all, mut total_all) = (0i64, 0i64);
        for i in 0..self.cur.len() {
            let (c, p) = (self.cur[i], self.prev[i]);
            let total = (c.kernel - p.kernel) + (c.user - p.user);
            let busy = total - (c.idle - p.idle);
            if total > 0 {
                self.cores[i] = (busy as f32 / total as f32 * 100.0).clamp(0.0, 100.0);
                busy_all += busy;
                total_all += total;
            }
        }
        if total_all > 0 {
            self.total = (busy_all as f32 / total_all as f32 * 100.0).clamp(0.0, 100.0);
        }
        std::mem::swap(&mut self.prev, &mut self.cur);
    }
}

pub struct CpuInfo {
    pub name: String,
    pub base_mhz: u32,
    pub threads: usize,
}

pub fn info() -> CpuInfo {
    let k = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let full = reg_string(k, "ProcessorNameString").unwrap_or_else(|| "Procesador".into());
    // "AMD Ryzen 7 7800X3D 8-Core Processor" -> "Ryzen 7 7800X3D"
    let name = full
        .replace("(R)", "")
        .replace("(TM)", "")
        .split_whitespace()
        .filter(|w| !matches!(*w, "AMD" | "Intel" | "Processor" | "CPU") && !w.ends_with("-Core"))
        .take_while(|w| *w != "@" && *w != "with")
        .collect::<Vec<_>>()
        .join(" ");
    CpuInfo {
        name,
        base_mhz: reg_u32(k, "~MHz").unwrap_or(0),
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

/// Frecuencia efectiva a través del contador de rendimiento de Windows.
pub struct CpuFreq {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    base: f32,
}
unsafe impl Send for CpuFreq {}

impl CpuFreq {
    pub fn new(base_mhz: u32) -> Option<Self> {
        unsafe {
            let mut query = std::mem::zeroed();
            let mut counter = std::mem::zeroed();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let path = wide(r"\Processor Information(_Total)\% Processor Performance");
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Self { query, counter, base: base_mhz as f32 })
        }
    }

    pub fn mhz(&mut self) -> Option<f32> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            let r = PdhGetFormattedCounterValue(
                self.counter,
                PDH_FMT_DOUBLE | 0x8000 /* sin tope en 100 % */,
                std::ptr::null_mut(),
                &mut v,
            );
            (r == 0).then(|| v.Anonymous.doubleValue as f32 / 100.0 * self.base)
        }
    }
}

impl Drop for CpuFreq {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Temperatura (Tctl) y potencia de CPUs AMD Zen mediante el módulo firmado de PawnIO.
pub struct AmdSensors {
    m: Module,
    pci: NamedMutex,
    joules_per_unit: f64,
    last: Option<(u32, Instant)>,
    /// Registro de la temperatura interna de los chiplets en este modelo.
    ccd_base: Option<u64>,
}

impl AmdSensors {
    pub fn new() -> Option<Self> {
        let m = Module::load(AMD17).ok()?;
        let unit = m.call1("ioctl_read_msr", 0xC001_0299)?;
        Some(Self {
            m,
            pci: NamedMutex::open("Global\\Access_PCI"),
            joules_per_unit: 0.5f64.powi(((unit >> 8) & 0x1F) as i32),
            last: None,
            ccd_base: ccd_register(),
        })
    }

    pub fn temp(&self) -> Option<f32> {
        let raw = {
            let _g = self.pci.lock(50)?;
            self.m.call1("ioctl_read_smn", 0x0005_9800)? as u32
        };
        if raw == 0 || raw == u32::MAX {
            return None;
        }
        let mut t = (raw >> 21) as f32 * 0.125;
        if raw & 0x8_0000 != 0 || raw & 0x3_0000 == 0x3_0000 {
            t -= 49.0;
        }
        (t > 0.0 && t < 130.0).then_some(t)
    }

    /// Temperatura del chiplet de núcleos más caliente.
    pub fn cores_temp(&self) -> Option<f32> {
        let base = self.ccd_base?;
        let _g = self.pci.lock(50)?;
        (0..2u64)
            .filter_map(|i| self.m.call1("ioctl_read_smn", base + i * 4))
            .map(|raw| raw as u32 & 0xFFF)
            .filter(|raw| *raw > 0)
            .map(|raw| raw as f32 * 0.125 - 305.0)
            .filter(|t| *t > 0.0 && *t < 125.0)
            .reduce(f32::max)
    }

    pub fn watts(&mut self) -> Option<f32> {
        let e = self.m.call1("ioctl_read_msr", 0xC001_029B)? as u32;
        let now = Instant::now();
        let prev = self.last.replace((e, now));
        let (pe, pt) = prev?;
        let dt = now.duration_since(pt).as_secs_f64();
        let w = e.wrapping_sub(pe) as f64 * self.joules_per_unit / dt;
        (dt > 0.05 && w < 1000.0).then_some(w as f32)
    }
}

fn ccd_register() -> Option<u64> {
    let eax = std::arch::x86_64::__cpuid(1).eax;
    let family = (eax >> 8 & 0xF) + (eax >> 20 & 0xFF);
    let model = (eax >> 4 & 0xF) | (eax >> 12 & 0xF0);
    match (family, model) {
        (0x19, 0x61) | (0x1A, 0x44) => Some(0x0005_9B08), // Ryzen 7000 y 9000
        (0x17, 0x71) | (0x19, 0x21) => Some(0x0005_9954), // Ryzen 3000 y 5000
        _ => None,
    }
}
