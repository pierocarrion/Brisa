//! Dispositivos Corsair mediante el SDK oficial de iCUE (biblioteca firmada e incluida en Brisa).

use libloading::Library;
use std::mem::ManuallyDrop;
use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

#[cfg(icue)]
static DLL: &[u8] = include_bytes!("../../vendor/corsair/iCUESDK.x64_2019.dll");
/// Compilado sin el SDK de Corsair (ver `build.rs`).
#[cfg(not(icue))]
static DLL: &[u8] = &[];
const NAME: &str = "iCUESDK.x64_2019.dll";

static STATE: AtomicI32 = AtomicI32::new(0);
const REFUSED: i32 = 4;
const CONNECTED: i32 = 6;

#[repr(C)]
#[derive(Clone)]
struct Info {
    kind: u32,
    id: [c_char; 128],
    serial: [c_char; 128],
    model: [c_char; 128],
    leds: i32,
    channels: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Position {
    id: u32,
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    id: u32,
    rgba: [u8; 4],
}

pub struct Device {
    pub key: String,
    pub name: String,
    id: [c_char; 128],
    leds: Vec<u32>,
}

impl Device {
    pub fn leds(&self) -> usize {
        self.leds.len()
    }
}

pub struct Corsair {
    /// Nunca se descarga: deja hilos vivos que la siguen usando.
    lib: ManuallyDrop<Library>,
    set: unsafe extern "C" fn(*const c_char, i32, *const Color) -> i32,
    pub devices: Vec<Device>,
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    Missing,
    Refused,
    NoDevices,
}

extern "C" fn on_state(_: *mut c_void, data: *const i32) {
    if !data.is_null() {
        STATE.store(unsafe { *data }, Ordering::Release);
    }
}

/// Deja la biblioteca donde solo un administrador pueda cambiarla, si Brisa tiene ese permiso.
fn library_path() -> Option<std::path::PathBuf> {
    let dir = if crate::win::is_admin() { crate::win::install_dir()? } else { crate::config::dir() };
    let path = dir.join(NAME);
    if std::fs::read(&path).ok().as_deref() != Some(DLL) {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&path, DLL).ok()?;
    }
    Some(path)
}

impl Corsair {
    pub fn new() -> Result<Self, Fail> {
        if DLL.is_empty() {
            return Err(Fail::Missing);
        }
        // Sin iCUE instalado no hay con quién hablar.
        crate::hw::reg_string(r"SYSTEM\CurrentControlSet\Services\CorsairCpuIdService", "ImagePath").ok_or(Fail::Missing)?;
        let path = library_path().ok_or(Fail::Missing)?;
        unsafe {
            let lib = ManuallyDrop::new(Library::new(path).map_err(|_| Fail::Missing)?);
            macro_rules! f {
                ($n:literal, $t:ty) => {
                    *lib.get::<$t>($n).map_err(|_| Fail::Missing)?
                };
            }
            type Connect = unsafe extern "C" fn(extern "C" fn(*mut c_void, *const i32), *mut c_void) -> i32;
            let connect = f!(b"CorsairConnect", Connect);
            let list = f!(b"CorsairGetDevices", unsafe extern "C" fn(*const u32, i32, *mut Info, *mut i32) -> i32);
            let positions =
                f!(b"CorsairGetLedPositions", unsafe extern "C" fn(*const c_char, i32, *mut Position, *mut i32) -> i32);
            let set = f!(b"CorsairSetLedColors", unsafe extern "C" fn(*const c_char, i32, *const Color) -> i32);
            STATE.store(0, Ordering::Release);
            connect(on_state, std::ptr::null_mut());
            let start = Instant::now();
            loop {
                match STATE.load(Ordering::Acquire) {
                    CONNECTED => break,
                    REFUSED => return Err(Fail::Refused),
                    _ if start.elapsed() > Duration::from_secs(5) => return Err(Fail::Refused),
                    _ => std::thread::sleep(Duration::from_millis(50)),
                }
            }
            let empty = Info { kind: 0, id: [0; 128], serial: [0; 128], model: [0; 128], leds: 0, channels: 0 };
            let mut infos = vec![empty; 64];
            let mut n = 0;
            list(&u32::MAX, 64, infos.as_mut_ptr(), &mut n);
            let mut devices = vec![];
            for i in infos.iter().take(n.max(0) as usize).filter(|i| i.leds > 0) {
                let mut pos = vec![Position::default(); 512];
                let mut k = 0;
                if positions(i.id.as_ptr(), 512, pos.as_mut_ptr(), &mut k) != 0 || k < 1 {
                    continue;
                }
                let model = CStr::from_ptr(i.model.as_ptr()).to_string_lossy().into_owned();
                devices.push(Device {
                    key: format!("corsair:{model}"),
                    name: model,
                    id: i.id,
                    leds: pos[..k as usize].iter().map(|p| p.id).collect(),
                });
            }
            let s = Self { lib, set, devices };
            if s.devices.is_empty() { Err(Fail::NoDevices) } else { Ok(s) }
        }
    }

    pub fn set(&self, rgb: [u8; 3], skip: &dyn Fn(&str) -> bool) -> bool {
        self.devices.iter().filter(|d| !skip(&d.key)).all(|d| {
            let c: Vec<Color> = d.leds.iter().map(|&id| Color { id, rgba: [rgb[0], rgb[1], rgb[2], 255] }).collect();
            unsafe { (self.set)(d.id.as_ptr(), c.len() as i32, c.as_ptr()) == 0 }
        })
    }
}

impl Drop for Corsair {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self.lib.get::<unsafe extern "C" fn() -> i32>(b"CorsairDisconnect") {
                f();
            }
        }
    }
}
