//! Mutex con nombre compartidos con otras herramientas de monitoreo (HWiNFO, LHM, FanControl…).

use super::wide;
use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, ReleaseMutex, WaitForSingleObject};

pub struct NamedMutex(HANDLE);
unsafe impl Send for NamedMutex {}

pub struct Guard<'a>(&'a NamedMutex);

impl NamedMutex {
    pub fn open(name: &str) -> Self {
        let n = wide(name);
        unsafe {
            let mut h = CreateMutexW(null(), 0, n.as_ptr());
            if h.is_null() {
                h = OpenMutexW(0x0010_0000, 0, n.as_ptr()); // SYNCHRONIZE
            }
            Self(h)
        }
    }

    pub fn lock(&self, ms: u32) -> Option<Guard<'_>> {
        if self.0.is_null() {
            return Some(Guard(self)); // sin mutex disponible seguimos, como hacen las demás
        }
        match unsafe { WaitForSingleObject(self.0, ms) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Guard(self)),
            _ => None,
        }
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe { ReleaseMutex(self.0.0) };
        }
    }
}

impl Drop for NamedMutex {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}
