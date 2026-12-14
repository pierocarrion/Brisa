//! Temperaturas de la gráfica que NVML no publica: punto caliente y memoria.
//! La llamada no está documentada por NVIDIA; si falla, simplemente no se muestran.

use libloading::Library;
use std::ffi::c_void;

const INITIALIZE: u32 = 0x0150_E828;
const ENUM_GPUS: u32 = 0xE5AC_921F;
const THERMAL_SENSORS: u32 = 0x65FE_3AAD;

#[repr(C)]
struct Sensors {
    version: u32,
    mask: u32,
    reserved: [i32; 8],
    temps: [i32; 32],
}

type ReadFn = unsafe extern "C" fn(*mut c_void, *mut Sensors) -> i32;

pub struct NvApi {
    _lib: Library,
    gpu: *mut c_void,
    read: ReadFn,
    mask: u32,
    /// Posición de la memoria dentro de la tabla: cambia con la generación de la tarjeta.
    mem_index: usize,
}
unsafe impl Send for NvApi {}

#[derive(Default, Clone, Copy, Debug)]
pub struct Extra {
    pub hotspot: Option<f32>,
    pub memory: Option<f32>,
}

impl NvApi {
    pub fn new(gpu_name: &str) -> Option<Self> {
        unsafe {
            let lib = Library::new(super::system32("nvapi64.dll")).ok()?;
            let query: unsafe extern "C" fn(u32) -> *const c_void = *lib.get(b"nvapi_QueryInterface").ok()?;
            let get = |id: u32| {
                let p = query(id);
                (!p.is_null()).then_some(p)
            };
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(get(INITIALIZE)?);
            if init() != 0 {
                return None;
            }
            let list: unsafe extern "C" fn(*mut [*mut c_void; 64], *mut i32) -> i32 = std::mem::transmute(get(ENUM_GPUS)?);
            let mut gpus = [std::ptr::null_mut(); 64];
            let mut n = 0;
            if list(&mut gpus, &mut n) != 0 || n < 1 {
                return None;
            }
            let read: ReadFn = std::mem::transmute(get(THERMAL_SENSORS)?);
            let mem_index = if gpu_name.contains("RTX 50") {
                2
            } else if gpu_name.contains("RTX 40") {
                7
            } else {
                9
            };
            let mut s = Self { _lib: lib, gpu: gpus[0], read, mask: 0, mem_index };
            // La tarjeta rechaza sensores que no tiene: se busca cuántos admite.
            let bits = (0..32).take_while(|b| s.query(1 << b).is_some()).count() as u32;
            if bits == 0 {
                return None;
            }
            s.mask = ((1u64 << bits) - 1) as u32;
            Some(s)
        }
    }

    fn query(&self, mask: u32) -> Option<[i32; 32]> {
        let mut t = Sensors { version: size_of::<Sensors>() as u32 | 2 << 16, mask, reserved: [0; 8], temps: [0; 32] };
        (unsafe { (self.read)(self.gpu, &mut t) } == 0).then_some(t.temps)
    }

    pub fn read(&self) -> Extra {
        let Some(t) = self.query(self.mask) else { return Extra::default() };
        let get = |i: usize| Some(t[i] as f32 / 256.0).filter(|v| *v > 5.0 && *v < 125.0);
        // En la serie 50 la posición 1 ya no es el punto caliente.
        Extra { hotspot: if self.mem_index == 2 { None } else { get(1) }, memory: get(self.mem_index) }
    }
}
