//! Unidades físicas (actividad, temperatura, salud NVMe) y volúmenes (espacio).

use super::{from_wide, wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    GetVolumeInformationW, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;
const IOCTL_DISK_GET_DRIVE_GEOMETRY_EX: u32 = 0x0007_00A0;
const PROP_DEVICE: u32 = 0;
const PROP_PROTOCOL_SPECIFIC: u32 = 50;
const PROP_TEMPERATURE: u32 = 52;

struct Dev(HANDLE);
unsafe impl Send for Dev {}
impl Drop for Dev {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Dev {
    fn open(path: &str) -> Option<Self> {
        // Acceso 0: basta para consultar propiedades y no despierta al disco.
        let h = unsafe {
            CreateFileW(wide(path).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut())
        };
        (h != INVALID_HANDLE_VALUE).then_some(Self(h))
    }
    fn ioctl(&self, code: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                if input.is_empty() { null() } else { input.as_ptr().cast() },
                input.len() as u32,
                out.as_mut_ptr().cast(),
                out.len() as u32,
                &mut ret,
                null_mut(),
            )
        };
        (ok != 0).then_some(ret as usize)
    }
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i64_at(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

#[derive(Clone, Debug, Default)]
pub struct Health {
    pub used_pct: u8,
    pub spare_pct: u8,
    pub written_tb: f32,
    pub hours: u64,
    pub warning: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Drive {
    pub name: String,
    pub bus: &'static str,
    pub size: u64,
    pub temp: Option<f32>,
    pub health: Option<Health>,
    /// bytes/s
    pub read: f32,
    pub write: f32,
    pub active: f32,
}

struct DriveState {
    dev: Dev,
    info: Drive,
    prev: Option<[i64; 5]>,
}

pub struct Drives(Vec<DriveState>);

impl Drives {
    pub fn new() -> Self {
        let mut v = Vec::new();
        for i in 0..16u32 {
            let Some(dev) = Dev::open(&format!(r"\\.\PhysicalDrive{i}")) else { continue };
            let mut info = Drive::default();
            let mut q = [0u8; 12];
            q[..4].copy_from_slice(&PROP_DEVICE.to_le_bytes());
            let mut out = [0u8; 1024];
            if let Some(n) = dev.ioctl(IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out).filter(|&n| n >= 36) {
                let s = |off: usize| {
                    if off == 0 || off >= n {
                        return String::new();
                    }
                    let end = out[off..n].iter().position(|&c| c == 0).map_or(n, |e| off + e);
                    String::from_utf8_lossy(&out[off..end]).trim().to_owned()
                };
                let (vendor, product) = (s(u32_at(&out, 12) as usize), s(u32_at(&out, 16) as usize));
                info.name = if vendor.is_empty() || product.starts_with(&vendor) || vendor == "NVMe" {
                    product
                } else {
                    format!("{vendor} {product}")
                };
                info.bus = match u32_at(&out, 28) {
                    3 | 11 => "SATA",
                    7 => "USB",
                    8 => "RAID",
                    17 => "NVMe",
                    14 | 15 => "Virtual",
                    _ => "",
                };
            }
            let mut geo = [0u8; 256];
            if dev.ioctl(IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], &mut geo).is_some() {
                info.size = i64_at(&geo, 24) as u64;
            }
            v.push(DriveState { dev, info, prev: None });
        }
        Self(v)
    }

    /// Actividad de lectura/escritura desde la última llamada.
    pub fn update_activity(&mut self) {
        for d in &mut self.0 {
            let mut b = [0u8; 96];
            if d.dev.ioctl(IOCTL_DISK_PERFORMANCE, &[], &mut b).is_none() {
                continue;
            }
            // BytesRead, BytesWritten, ReadTime, WriteTime, IdleTime, …, QueryTime
            let cur = [i64_at(&b, 0), i64_at(&b, 8), i64_at(&b, 32), i64_at(&b, 56), 0];
            if let Some(p) = d.prev {
                let dt = (cur[3] - p[3]) as f64 / 1e7;
                if dt > 0.0 {
                    d.info.read = ((cur[0] - p[0]).max(0) as f64 / dt) as f32;
                    d.info.write = ((cur[1] - p[1]).max(0) as f64 / dt) as f32;
                    d.info.active = (100.0 - (cur[2] - p[2]) as f64 / 1e7 / dt * 100.0).clamp(0.0, 100.0) as f32;
                }
            }
            d.prev = Some(cur);
        }
    }

    /// Temperatura y salud: cambian despacio, se consultan con menos frecuencia.
    pub fn update_health(&mut self) {
        for d in &mut self.0 {
            let h = nvme_health(&d.dev);
            d.info.temp = h.as_ref().map(|h| h.1).or_else(|| temperature(&d.dev));
            d.info.health = h.map(|h| h.0);
        }
    }

    pub fn list(&self) -> Vec<Drive> {
        self.0.iter().map(|d| d.info.clone()).collect()
    }
}

fn temperature(dev: &Dev) -> Option<f32> {
    let mut q = [0u8; 12];
    q[..4].copy_from_slice(&PROP_TEMPERATURE.to_le_bytes());
    let mut out = [0u8; 512];
    let n = dev.ioctl(IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out)?;
    // cabecera de 24 bytes; cada STORAGE_TEMPERATURE_INFO: Index u16, Temperature i16, …
    let count = u16::from_le_bytes([out[12], out[13]]);
    if n < 28 || count == 0 {
        return None;
    }
    let t = i16::from_le_bytes([out[26], out[27]]);
    (t > 0 && t < 120).then_some(t as f32)
}

/// Página SMART/Health (0x02) de NVMe.
fn nvme_health(dev: &Dev) -> Option<(Health, f32)> {
    const DATA: usize = 8 + 40;
    let mut b = [0u8; DATA + 512];
    let put = |b: &mut [u8], o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut b, 0, PROP_PROTOCOL_SPECIFIC);
    put(&mut b, 8, 3); // ProtocolTypeNvme
    put(&mut b, 12, 2); // NVMeDataTypeLogPage
    put(&mut b, 16, 0x02);
    put(&mut b, 24, 40); // ProtocolDataOffset
    put(&mut b, 28, 512);
    let input = b;
    dev.ioctl(IOCTL_STORAGE_QUERY_PROPERTY, &input, &mut b)?;
    let l = &b[DATA..];
    let kelvin = u16::from_le_bytes([l[1], l[2]]);
    if kelvin < 200 {
        return None;
    }
    let units = u64::from_le_bytes(l[48..56].try_into().unwrap()); // 1000 × 512 B
    let hours = u64::from_le_bytes(l[128..136].try_into().unwrap());
    Some((
        Health {
            used_pct: l[5],
            spare_pct: l[3],
            written_tb: (units as f64 * 512_000.0 / 1e12) as f32,
            hours,
            warning: l[0] != 0,
        },
        kelvin as f32 - 273.0,
    ))
}

#[derive(Clone, Debug)]
pub struct Volume {
    pub letter: char,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

pub fn volumes() -> Vec<Volume> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = vec![];
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = wide(&format!("{letter}:\\"));
        unsafe {
            // 2 = extraíble, 3 = fijo. Las unidades de red pueden bloquear segundos.
            if !matches!(GetDriveTypeW(root.as_ptr()), 2 | 3) {
                continue;
            }
            let (mut total, mut free) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut total, &mut free) == 0 || total == 0 {
                continue;
            }
            let mut label = [0u16; 64];
            GetVolumeInformationW(
                root.as_ptr(), label.as_mut_ptr(), 64, null_mut(), null_mut(), null_mut(), null_mut(), 0,
            );
            out.push(Volume { letter, label: from_wide(&label), total, free });
        }
    }
    out
}
