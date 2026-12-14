//! ASUS Aura Sync: placa, gráfica, RAM y tiras ARGB, mediante el SDK que instala Armoury Crate.
//! Es un objeto COM de automatización; aquí va lo mínimo de IDispatch para usarlo.

use crate::hw::wide;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{SysFreeString, SysStringLen};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSIDFromProgID, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows_sys::core::GUID;

const IID_IDISPATCH: GUID = GUID::from_u128(0x00020400_0000_0000_c000_000000000046);
const METHOD: u16 = 1;
const GET: u16 = 2;
const PUT: u16 = 4;
const VT_UI4: u16 = 19;
const VT_DISPATCH: u16 = 9;
const VT_BSTR: u16 = 8;

#[repr(C)]
#[derive(Clone, Copy)]
struct Var {
    vt: u16,
    _r: [u16; 3],
    v: u64,
    _v2: u64,
}
impl Var {
    const EMPTY: Self = Self { vt: 0, _r: [0; 3], v: 0, _v2: 0 };
    fn u32(v: u32) -> Self {
        Self { vt: VT_UI4, v: v as u64, ..Self::EMPTY }
    }
}

#[repr(C)]
struct Params {
    args: *mut Var,
    named: *mut i32,
    n_args: u32,
    n_named: u32,
}

type Obj = *mut *const Vtbl;

#[repr(C)]
struct Vtbl {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(Obj) -> u32,
    type_info_count: usize,
    type_info: usize,
    ids_of_names: unsafe extern "system" fn(Obj, *const GUID, *const *const u16, u32, u32, *mut i32) -> i32,
    invoke: unsafe extern "system" fn(
        Obj,
        i32,
        *const GUID,
        u32,
        u16,
        *mut Params,
        *mut Var,
        *mut c_void,
        *mut u32,
    ) -> i32,
}

const IID_NULL: GUID = GUID::from_u128(0);

struct Disp(Obj);
impl Drop for Disp {
    fn drop(&mut self) {
        unsafe { ((**self.0).release)(self.0) };
    }
}

impl Disp {
    fn id(&self, name: &str) -> Option<i32> {
        let n = wide(name);
        let mut id = 0;
        let r = unsafe { ((**self.0).ids_of_names)(self.0, &IID_NULL, &n.as_ptr(), 1, 0, &mut id) };
        (r >= 0).then_some(id)
    }

    fn invoke(&self, id: i32, flags: u16, arg: Option<Var>) -> Option<Var> {
        let mut a = arg.unwrap_or(Var::EMPTY);
        let mut named = -3; // DISPID_PROPERTYPUT
        let put = flags == PUT;
        let mut p = Params {
            args: if arg.is_some() { &mut a } else { null_mut() },
            named: if put { &mut named } else { null_mut() },
            n_args: arg.is_some() as u32,
            n_named: put as u32,
        };
        let mut out = Var::EMPTY;
        let r = unsafe {
            ((**self.0).invoke)(self.0, id, &IID_NULL, 0, flags, &mut p, &mut out, null_mut(), null_mut())
        };
        (r >= 0).then_some(out)
    }

    fn call(&self, name: &str, flags: u16, arg: Option<Var>) -> Option<Var> {
        self.invoke(self.id(name)?, flags, arg)
    }

    fn object(v: Var) -> Option<Disp> {
        (v.vt == VT_DISPATCH && v.v != 0).then(|| Disp(v.v as Obj))
    }
}

pub struct Device {
    pub key: String,
    pub name: String,
    dev: Disp,
    apply: i32,
    lights: Vec<Disp>,
    color: i32,
}

pub struct Aura {
    sdk: Disp,
    pub devices: Vec<Device>,
}

fn friendly(raw: &str, ram: &mut u32) -> String {
    if raw.contains("RAM") || raw.starts_with("ENE_RGB") {
        *ram += 1;
        return format!("Memoria RAM {ram}");
    }
    if let Some(n) = raw.strip_prefix("AddressableStrip ") {
        return format!("Conector ARGB {n}");
    }
    if raw.starts_with("Vga") {
        return "Gráfica ASUS".into();
    }
    if raw.starts_with("Mainboard") {
        return "Placa base".into();
    }
    raw.replace('_', " ")
}

impl Aura {
    pub fn new(with_windows_devices: bool) -> Option<Self> {
        unsafe {
            // Multihilo obligatorio: en modo apartamento el SDK no falla, pero devuelve cero dispositivos.
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            let mut clsid = GUID::from_u128(0);
            if CLSIDFromProgID(wide("aura.sdk.1").as_ptr(), &mut clsid) < 0 {
                return None;
            }
            let mut p: *mut c_void = null_mut();
            if CoCreateInstance(&clsid, null_mut(), CLSCTX_INPROC_SERVER, &IID_IDISPATCH, &mut p) < 0 || p.is_null() {
                return None;
            }
            let sdk = Disp(p.cast());
            sdk.call("SwitchMode", METHOD, None)?;
            let list = Disp::object(sdk.call("Enumerate", METHOD, Some(Var::u32(0)))?)?;
            let n = list.call("Count", GET, None)?.v as u32;
            let mut devices = vec![];
            let mut ram = 0;
            for i in 0..n.min(64) {
                let Some(dev) = list.call("Item", GET | METHOD, Some(Var::u32(i))).and_then(Disp::object) else { continue };
                let raw = dev.call("Name", GET, None).map(take_bstr).unwrap_or_default();
                // El teclado ya lo lleva su fabricante: pintarlo desde dos sitios haría que parpadeara.
                if raw.starts_with("WindowsLighting") && !with_windows_devices {
                    continue;
                }
                let Some(set) = dev.call("Lights", GET, None).and_then(Disp::object) else { continue };
                let count = set.call("Count", GET, None).map_or(0, |v| v.v as u32).min(1024);
                let lights: Vec<Disp> = (0..count)
                    .filter_map(|k| set.call("Item", GET | METHOD, Some(Var::u32(k))).and_then(Disp::object))
                    .collect();
                let (Some(apply), Some(color)) = (dev.id("Apply"), lights.first().and_then(|l| l.id("Color"))) else {
                    continue;
                };
                devices.push(Device { key: format!("asus:{raw}"), name: friendly(&raw, &mut ram), dev, apply, lights, color });
            }
            Some(Self { sdk, devices })
        }
    }

    /// `false` si el servicio de ASUS dejó de responder.
    pub fn set(&self, rgb: [u8; 3], skip: &dyn Fn(&str) -> bool) -> bool {
        let bgr = rgb[0] as u32 | (rgb[1] as u32) << 8 | (rgb[2] as u32) << 16;
        self.devices.iter().filter(|d| !skip(&d.key)).all(|d| {
            for l in &d.lights {
                l.invoke(d.color, PUT, Some(Var::u32(bgr)));
            }
            d.dev.invoke(d.apply, METHOD, None).is_some()
        })
    }
}

impl Device {
    pub fn leds(&self) -> usize {
        self.lights.len()
    }
}

impl Drop for Aura {
    fn drop(&mut self) {
        self.sdk.call("ReleaseControl", METHOD, Some(Var::u32(0)));
    }
}

fn take_bstr(v: Var) -> String {
    if v.vt != VT_BSTR || v.v == 0 {
        return String::new();
    }
    let p = v.v as *const u16;
    unsafe {
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, SysStringLen(p) as usize));
        SysFreeString(p);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enumera los dispositivos Aura de este equipo: `cargo test aura -- --ignored --nocapture`.
    #[test]
    #[ignore = "necesita Aura Sync instalado"]
    fn lists_real_devices() {
        let a = Aura::new(true);
        println!("aura {}", a.is_some());
        for d in a.iter().flat_map(|a| &a.devices) {
            println!("{} | {} | {}", d.key, d.name, d.leds());
        }
        assert!(a.is_some_and(|a| !a.devices.is_empty()));
    }
}
