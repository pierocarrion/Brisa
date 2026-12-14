pub mod cpu;
pub mod dimm;
pub mod disk;
pub mod mem;
pub mod nvapi;
pub mod nvml;
pub mod pawnio;
pub mod power;
pub mod proc;
pub mod superio;
pub mod sync;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn from_wide(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// Ruta absoluta dentro de System32, preguntada a Windows: las variables de entorno se pueden falsear.
pub fn system32(file: &str) -> String {
    let mut b = [0u16; 260];
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(b.as_mut_ptr(), 260) };
    format!(r"{}\{file}", from_wide(&b))
}

/// Lee un valor de HKLM como texto.
pub fn reg_string(path: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let mut buf = [0u16; 256];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    (r == 0).then(|| from_wide(&buf).trim().to_owned())
}

pub fn reg_u32(path: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut v).cast(),
            &mut len,
        )
    };
    (r == 0).then_some(v)
}
