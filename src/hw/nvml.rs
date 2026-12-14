//! GPU NVIDIA mediante NVML, la biblioteca oficial incluida con el driver.

use libloading::{Library, Symbol};
use std::ffi::{CStr, c_char, c_void};

type Dev = *mut c_void;
type Ret = u32;

pub struct Nvml {
    lib: Library,
    dev: Dev,
    pub name: String,
    pub fans: u32,
    pub fan_min: u32,
    pub fan_max: u32,
    /// Vatios: mínimo, máximo, por defecto.
    pub power_range: Option<(u32, u32, u32)>,
}
unsafe impl Send for Nvml {}

#[derive(Clone, Copy, Default, Debug)]
pub struct Gpu {
    pub temp: f32,
    pub load: f32,
    pub vram_used: u64,
    pub vram_total: u64,
    pub clock: u32,
    pub mem_clock: u32,
    pub watts: f32,
    pub limit: u32,
    pub fan_pct: [u32; 4],
    pub fan_rpm: [Option<u32>; 4],
}

#[repr(C)]
struct FanSpeedInfo {
    version: u32,
    fan: u32,
    speed: u32,
}

macro_rules! call {
    ($self:expr, $name:literal, ($($t:ty),*), $($a:expr),*) => {{
        let f: Result<Symbol<unsafe extern "C" fn($($t),*) -> Ret>, _> = unsafe { $self.lib.get($name) };
        match f { Ok(f) => unsafe { f($($a),*) }, Err(_) => 999 }
    }};
}

impl Nvml {
    pub fn new() -> Option<Self> {
        // Ruta absoluta: nunca se carga un nvml.dll que esté junto al ejecutable.
        let lib = unsafe { Library::new(super::system32("nvml.dll")) }.ok()?;
        let mut s = Self {
            lib,
            dev: std::ptr::null_mut(),
            name: String::new(),
            fans: 0,
            fan_min: 30,
            fan_max: 100,
            power_range: None,
        };
        if call!(s, b"nvmlInit_v2", (),) != 0 {
            return None;
        }
        let mut dev: Dev = std::ptr::null_mut();
        if call!(s, b"nvmlDeviceGetHandleByIndex_v2", (u32, *mut Dev), 0, &mut dev) != 0 {
            return None;
        }
        s.dev = dev;
        let mut n = [0 as c_char; 96];
        if call!(s, b"nvmlDeviceGetName", (Dev, *mut c_char, u32), dev, n.as_mut_ptr(), 96) == 0 {
            s.name = unsafe { CStr::from_ptr(n.as_ptr()) }.to_string_lossy().replace("NVIDIA ", "").replace("GeForce ", "");
        }
        let mut f = 0u32;
        if call!(s, b"nvmlDeviceGetNumFans", (Dev, *mut u32), dev, &mut f) == 0 {
            s.fans = f.min(4);
        }
        let (mut lo, mut hi) = (0u32, 0u32);
        if call!(s, b"nvmlDeviceGetMinMaxFanSpeed", (Dev, *mut u32, *mut u32), dev, &mut lo, &mut hi) == 0 && hi > 0 {
            (s.fan_min, s.fan_max) = (lo, hi);
        }
        let mut def = 0u32;
        if call!(s, b"nvmlDeviceGetPowerManagementLimitConstraints", (Dev, *mut u32, *mut u32), dev, &mut lo, &mut hi) == 0
            && call!(s, b"nvmlDeviceGetPowerManagementDefaultLimit", (Dev, *mut u32), dev, &mut def) == 0
        {
            s.power_range = Some((lo / 1000, hi / 1000, def / 1000));
        }
        Some(s)
    }

    fn u32_of(&self, name: &[u8]) -> Option<u32> {
        let f: Symbol<unsafe extern "C" fn(Dev, *mut u32) -> Ret> = unsafe { self.lib.get(name) }.ok()?;
        let mut v = 0;
        (unsafe { f(self.dev, &mut v) } == 0).then_some(v)
    }

    /// `prev` aporta lo que no se vuelve a leer. Con `full` se consultan también las RPM y el
    /// límite de potencia, cien veces más lentos que el resto.
    pub fn read(&self, full: bool, prev: Option<Gpu>) -> Gpu {
        let d = self.dev;
        let mut g = prev.unwrap_or_default();
        g.temp = 0.0; // si el sensor falla no debe quedar la lectura vieja
        let mut v = 0u32;
        if call!(self, b"nvmlDeviceGetTemperature", (Dev, u32, *mut u32), d, 0, &mut v) == 0 {
            g.temp = v as f32;
        }
        let mut util = [0u32; 2];
        if call!(self, b"nvmlDeviceGetUtilizationRates", (Dev, *mut [u32; 2]), d, &mut util) == 0 {
            g.load = util[0] as f32;
        }
        let mut mem = [0u64; 3];
        if call!(self, b"nvmlDeviceGetMemoryInfo", (Dev, *mut [u64; 3]), d, &mut mem) == 0 {
            (g.vram_total, g.vram_used) = (mem[0], mem[2]);
        }
        if call!(self, b"nvmlDeviceGetClockInfo", (Dev, u32, *mut u32), d, 0, &mut v) == 0 {
            g.clock = v;
        }
        if call!(self, b"nvmlDeviceGetClockInfo", (Dev, u32, *mut u32), d, 2, &mut v) == 0 {
            g.mem_clock = v;
        }
        g.watts = self.u32_of(b"nvmlDeviceGetPowerUsage").unwrap_or(0) as f32 / 1000.0;
        if !full {
            return g;
        }
        g.limit = self.u32_of(b"nvmlDeviceGetPowerManagementLimit").unwrap_or(0) / 1000;
        for i in 0..self.fans {
            if call!(self, b"nvmlDeviceGetFanSpeed_v2", (Dev, u32, *mut u32), d, i, &mut v) == 0 {
                g.fan_pct[i as usize] = v;
            }
            let mut info = FanSpeedInfo { version: size_of::<FanSpeedInfo>() as u32 | 1 << 24, fan: i, speed: 0 };
            if call!(self, b"nvmlDeviceGetFanSpeedRPM", (Dev, *mut FanSpeedInfo), d, &mut info) == 0 {
                g.fan_rpm[i as usize] = Some(info.speed);
            }
        }
        g
    }

    /// Devuelve el código NVML: 0 = correcto, 4 = sin permisos de administrador.
    pub fn set_fan(&self, pct: u32) -> Ret {
        let pct = pct.clamp(self.fan_min, self.fan_max);
        (0..self.fans)
            .map(|i| call!(self, b"nvmlDeviceSetFanSpeed_v2", (Dev, u32, u32), self.dev, i, pct))
            .max()
            .unwrap_or(999)
    }

    /// Devuelve el control del ventilador a la tarjeta (incluye su modo 0 RPM).
    pub fn auto_fan(&self) -> Ret {
        (0..self.fans)
            .map(|i| call!(self, b"nvmlDeviceSetDefaultFanSpeed_v2", (Dev, u32), self.dev, i))
            .max()
            .unwrap_or(999)
    }

    pub fn set_power_limit(&self, watts: u32) -> Ret {
        let Some((lo, hi, _)) = self.power_range else { return 999 };
        call!(self, b"nvmlDeviceSetPowerManagementLimit", (Dev, u32), self.dev, watts.clamp(lo, hi) * 1000)
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        call!(self, b"nvmlShutdown", (),);
    }
}
