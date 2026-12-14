//! Plan de energía de Windows: modo de rendimiento y tope de velocidad del procesador.
//!
//! Los modos de Windows 11 (Ahorro, Equilibrado, Rendimiento) solo actúan sobre el plan
//! «Equilibrado». Con «Alto rendimiento» o «Economizador» activos, Windows los guarda pero los
//! ignora; por eso aquí se cambia primero de plan.

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::System::Power::{
    PowerGetActiveScheme, PowerReadACValueIndex, PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex,
};
use windows_sys::core::GUID;

const SUB_PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
/// Frecuencia máxima en MHz (0 = sin tope). El segundo es el de los núcleos P en CPUs híbridos.
const FREQ_MAX: [GUID; 2] = [
    GUID::from_u128(0x75b0ae3f_bce0_45a7_8c89_c9611c25e100),
    GUID::from_u128(0x75b0ae3f_bce0_45a7_8c89_c9611c25e101),
];

const PLAN_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const PLAN_HIGH: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
const PLAN_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

const OVERLAYS: [(Mode, GUID); 3] = [
    (Mode::Saver, GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a)),
    (Mode::Balanced, GUID::from_u128(0)),
    (Mode::Performance, GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238)),
];

fn eq(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(n: *const u8) -> *mut core::ffi::c_void;
    fn GetProcAddress(m: *mut core::ffi::c_void, n: *const u8) -> *const core::ffi::c_void;
}

/// El modo de energía de Windows 11 (Configuración > Energía) usa estas dos funciones de powrprof.
fn overlay_fn(name: &'static [u8]) -> Option<*const core::ffi::c_void> {
    let p = unsafe { GetProcAddress(LoadLibraryA(c"powrprof.dll".as_ptr().cast()), name.as_ptr()) };
    (!p.is_null()).then_some(p)
}

fn active_plan() -> Option<GUID> {
    let mut g: *mut GUID = std::ptr::null_mut();
    unsafe {
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut g) != 0 || g.is_null() {
            return None;
        }
        let v = *g;
        LocalFree(g.cast());
        Some(v)
    }
}

/// Modo que Windows está aplicando de verdad. `None` con un plan personalizado.
pub fn mode() -> Option<Mode> {
    let plan = active_plan()?;
    if eq(&plan, &PLAN_HIGH) {
        return Some(Mode::Performance);
    }
    if eq(&plan, &PLAN_SAVER) {
        return Some(Mode::Saver);
    }
    if !eq(&plan, &PLAN_BALANCED) {
        return None;
    }
    let f: unsafe extern "system" fn(*mut GUID) -> u32 =
        unsafe { std::mem::transmute(overlay_fn(b"PowerGetEffectiveOverlayScheme\0")?) };
    let mut g = GUID::from_u128(0);
    if unsafe { f(&mut g) } != 0 {
        return None;
    }
    OVERLAYS.iter().find(|(_, o)| eq(o, &g)).map(|(m, _)| *m)
}

/// Cambia de modo y comprueba que Windows lo aplicó. El tope de velocidad acompaña al cambio.
pub fn set_mode(m: Mode) -> bool {
    let Some(p) = overlay_fn(b"PowerSetActiveOverlayScheme\0") else { return false };
    let f: unsafe extern "system" fn(GUID) -> u32 = unsafe { std::mem::transmute(p) };
    let Some(old) = active_plan() else { return false };
    if !eq(&old, &PLAN_BALANCED) {
        let cap = read_cap(&old).unwrap_or(0);
        if !write_cap(&PLAN_BALANCED, cap) || unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &PLAN_BALANCED) } != 0 {
            return false;
        }
        if cap != 0 {
            write_cap(&old, 0); // el tope se muda: el plan anterior queda como estaba de origen
        }
    }
    let g = OVERLAYS.iter().find(|(x, _)| *x == m).unwrap().1;
    // Recién cambiado el plan, Windows tarda un instante en aceptar el modo: se confirma y se repite.
    (0..12).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        mode() == Some(m) || (unsafe { f(g) } == 0 && mode() == Some(m))
    })
}

fn read_cap(plan: &GUID) -> Option<u32> {
    let mut v = 0;
    let r = unsafe { PowerReadACValueIndex(std::ptr::null_mut(), plan, &SUB_PROCESSOR, &FREQ_MAX[0], &mut v) };
    (r == 0).then_some(v)
}

fn write_cap(plan: &GUID, mhz: u32) -> bool {
    let write = |k: &GUID| unsafe {
        PowerWriteACValueIndex(std::ptr::null_mut(), plan, &SUB_PROCESSOR, k, mhz) == 0
            && PowerWriteDCValueIndex(std::ptr::null_mut(), plan, &SUB_PROCESSOR, k, mhz) == 0
    };
    let ok = write(&FREQ_MAX[0]);
    write(&FREQ_MAX[1]); // solo existe en algunos equipos
    ok
}

/// Frecuencia máxima permitida, en MHz (0 = sin tope).
pub fn cpu_cap() -> Option<u32> {
    read_cap(&active_plan()?)
}

pub fn set_cpu_cap(mhz: u32) -> bool {
    let Some(plan) = active_plan() else { return false };
    write_cap(&plan, mhz)
        && unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &plan) } == 0
        && read_cap(&plan) == Some(mhz)
}

/// Recorrido útil del tope, en MHz. Por debajo, los Ryzen ya no bajan más con carga.
pub fn cap_range(base_mhz: u32) -> (u32, u32) {
    let round = |v: u32| (v + 50) / 100 * 100;
    (round(base_mhz * 72 / 100), round(base_mhz * 6 / 5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_range_for_7800x3d() {
        assert_eq!(cap_range(4200), (3000, 5000));
    }

    /// Cambia el plan de energía real y lo deja como estaba: `cargo test -- --ignored power`.
    #[test]
    #[ignore = "modifica unos instantes el plan de energía"]
    fn modes_and_cap_are_really_applied() {
        let plan = active_plan().unwrap();
        let (mode0, cap0) = (mode(), cpu_cap().unwrap());
        let mut log = vec![format!("inicio {mode0:?} tope {cap0}")];
        let mut ok = set_cpu_cap(3500) && cpu_cap() == Some(3500);
        log.push(format!("tope 3500: {ok}"));
        for m in [Mode::Saver, Mode::Performance, Mode::Balanced] {
            let r = set_mode(m);
            std::thread::sleep(std::time::Duration::from_millis(1500)); // que no sea pasajero
            let r = r && mode() == Some(m);
            log.push(format!("{m:?}: {r}, leído {:?}, tope {:?}", mode(), cpu_cap()));
            ok &= r && cpu_cap() == Some(3500);
        }
        ok &= set_cpu_cap(0);
        // Restaurar exactamente lo que había.
        write_cap(&plan, cap0);
        if let (true, Some(m)) = (eq(&plan, &PLAN_BALANCED), mode0) {
            set_mode(m);
        }
        unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &plan) };
        log.push(format!("final {:?} tope {:?}", mode(), cpu_cap()));
        println!("{}", log.join("\n"));
        assert!(ok && mode() == mode0 && cpu_cap() == Some(cap0));
    }
}
