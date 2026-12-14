//! Acceso mínimo al driver PawnIO (firmado). Cada `Module` es un blob oficial cargado
//! en el driver; el driver solo permite las operaciones que ese módulo define.

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

use super::wide;

const DEVICE_TYPE: u32 = 41394 << 16;
const IOCTL_LOAD: u32 = DEVICE_TYPE | (0x821 << 2);
const IOCTL_EXEC: u32 = DEVICE_TYPE | (0x841 << 2);
const FN_NAME: usize = 32;
const MAX_ARGS: usize = 9;

pub struct Module(HANDLE);
// El handle se usa solo desde el hilo del motor; moverlo entre hilos es seguro.
unsafe impl Send for Module {}

/// Resultado de intentar abrir el driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    NotInstalled,
    AccessDenied,
    Other(u32),
}

impl Module {
    pub fn load(blob: &[u8]) -> Result<Self, OpenError> {
        let path = wide(r"\\?\GLOBALROOT\Device\PawnIO");
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                0xC000_0000, // GENERIC_READ | GENERIC_WRITE
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                return Err(match GetLastError() {
                    2 | 3 => OpenError::NotInstalled,
                    5 => OpenError::AccessDenied,
                    e => OpenError::Other(e),
                });
            }
            let mut ret = 0u32;
            if DeviceIoControl(
                h,
                IOCTL_LOAD,
                blob.as_ptr().cast(),
                blob.len() as u32,
                null_mut(),
                0,
                &mut ret,
                null_mut(),
            ) == 0
            {
                let e = GetLastError();
                CloseHandle(h);
                return Err(OpenError::Other(e));
            }
            Ok(Self(h))
        }
    }

    /// Ejecuta una función del módulo. Devuelve cuántos valores escribió en `out`.
    pub fn exec(&self, name: &str, input: &[u64], out: &mut [u64]) -> Result<usize, u32> {
        debug_assert!(input.len() <= MAX_ARGS && name.len() < FN_NAME);
        let mut buf = [0u8; FN_NAME + MAX_ARGS * 8];
        buf[..name.len()].copy_from_slice(name.as_bytes());
        for (i, v) in input.iter().enumerate() {
            buf[FN_NAME + i * 8..FN_NAME + i * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut ret = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_EXEC,
                buf.as_ptr().cast(),
                (FN_NAME + input.len() * 8) as u32,
                out.as_mut_ptr().cast(),
                size_of_val(out) as u32,
                &mut ret,
                null_mut(),
            )
        };
        if ok == 0 { Err(unsafe { GetLastError() }) } else { Ok(ret as usize / 8) }
    }

    pub fn call1(&self, name: &str, arg: u64) -> Option<u64> {
        let mut out = [0u64; 1];
        (self.exec(name, &[arg], &mut out) == Ok(1)).then_some(out[0])
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
