//! Memoria: uso, confirmada, caché y datos de los módulos (SMBIOS).

use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemFirmwareTable, GlobalMemoryStatusEx, MEMORYSTATUSEX, RSMB,
};

#[derive(Clone, Copy, Default, Debug)]
pub struct Mem {
    pub total: u64,
    pub used: u64,
    pub cached: u64,
    pub commit: u64,
    pub commit_limit: u64,
}

impl Mem {
    pub fn pct(&self) -> f32 {
        if self.total == 0 { 0.0 } else { self.used as f32 / self.total as f32 * 100.0 }
    }
}

pub fn read() -> Mem {
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        let mut p: PERFORMANCE_INFORMATION = std::mem::zeroed();
        p.cb = size_of::<PERFORMANCE_INFORMATION>() as u32;
        GetPerformanceInfo(&mut p, p.cb);
        let page = p.PageSize as u64;
        Mem {
            total: m.ullTotalPhys,
            used: m.ullTotalPhys - m.ullAvailPhys,
            cached: p.SystemCache as u64 * page,
            commit: p.CommitTotal as u64 * page,
            commit_limit: p.CommitLimit as u64 * page,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Dimm {
    pub gb: u32,
    pub mts: u32,
    pub part: String,
}

/// Módulos instalados según SMBIOS (tipo 17).
pub fn dimms() -> Vec<Dimm> {
    let mut buf = unsafe {
        let n = GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0);
        let mut b = vec![0u8; n as usize];
        let r = GetSystemFirmwareTable(RSMB, 0, b.as_mut_ptr(), n);
        b.truncate(r as usize);
        b
    };
    if buf.len() < 8 {
        return vec![];
    }
    let t = buf.split_off(8); // cabecera RawSMBIOSData
    let mut out = vec![];
    let mut i = 0;
    while i + 4 <= t.len() {
        let (ty, len) = (t[i], t[i + 1] as usize);
        if len < 4 || i + len > t.len() {
            break;
        }
        let s = &t[i..i + len];
        let strings_at = i + len;
        let mut end = strings_at;
        while end + 1 < t.len() && (t[end] != 0 || t[end + 1] != 0) {
            end += 1;
        }
        if ty == 17 && len >= 0x22 {
            let w = |o: usize| u16::from_le_bytes([s[o], s[o + 1]]) as u32;
            let size = w(0x0C);
            let mb = match size {
                0 | 0xFFFF => 0,
                0x7FFF => u32::from_le_bytes([s[0x1C], s[0x1D], s[0x1E], s[0x1F]]),
                v => v & 0x7FFF,
            };
            if mb > 0 {
                let part = match s[0x1A] {
                    0 => String::new(),
                    n => t[strings_at..end]
                        .split(|&c| c == 0)
                        .nth(n as usize - 1)
                        .map(|b| String::from_utf8_lossy(b).trim().to_owned())
                        .unwrap_or_default(),
                };
                let conf = w(0x20);
                out.push(Dimm { gb: mb / 1024, mts: if conf > 0 { conf } else { w(0x15) }, part });
            }
        }
        if ty == 127 {
            break;
        }
        i = end + 2;
    }
    out
}
