//! Teclados y ratones Logitech, mediante la biblioteca de iluminación que instala G HUB.

use crate::hw::reg_string;
use libloading::Library;
use std::mem::ManuallyDrop;

type Init = unsafe extern "C" fn(*const std::ffi::c_char) -> bool;
type Target = unsafe extern "C" fn(i32) -> bool;
type Set = unsafe extern "C" fn(i32, i32, i32) -> bool;
type Plain = unsafe extern "C" fn() -> bool;
type Shutdown = unsafe extern "C" fn();

pub struct Logi {
    /// Nunca se descarga: deja hilos vivos que la siguen usando.
    lib: ManuallyDrop<Library>,
    set: Set,
}

impl Logi {
    pub fn new() -> Option<Self> {
        // G HUB registra su ruta en HKLM, donde solo un administrador puede cambiarla.
        let path = reg_string(r"SOFTWARE\Classes\CLSID\{a6519e67-7632-4375-afdf-caa889744403}\ServerBinary", "")?;
        unsafe {
            let lib = ManuallyDrop::new(Library::new(path).ok()?);
            let init: Init = *lib.get(b"LogiLedInitWithName").ok()?;
            let target: Target = *lib.get(b"LogiLedSetTargetDevice").ok()?;
            let set: Set = *lib.get(b"LogiLedSetLighting").ok()?;
            if !init(c"Brisa".as_ptr()) {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(600)); // conecta con G HUB en segundo plano
            target(7); // monocromo, RGB y RGB por tecla
            Some(Self { lib, set })
        }
    }

    pub fn set(&self, rgb: [u8; 3]) -> bool {
        let pct = |v: u8| (v as i32 * 100 + 127) / 255;
        unsafe { (self.set)(pct(rgb[0]), pct(rgb[1]), pct(rgb[2])) }
    }
}

impl Drop for Logi {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self.lib.get::<Plain>(b"LogiLedRestoreLighting") {
                f();
            }
            if let Ok(f) = self.lib.get::<Shutdown>(b"LogiLedShutdown") {
                f();
            }
        }
    }
}
