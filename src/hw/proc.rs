//! Procesos agrupados por nombre. Una sola llamada al sistema, sin abrir ningún proceso.

use std::collections::HashMap;
use std::time::Instant;
use windows_sys::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};

#[derive(Clone, Debug)]
pub struct Group {
    pub name: String,
    pub count: u32,
    pub mem: u64,
    pub cpu: f32,
}

#[derive(Default)]
pub struct Procs {
    buf: Vec<u64>,
    prev: HashMap<u32, i64>,
    last: Option<Instant>,
}

#[repr(C)]
struct Spi {
    next: u32,
    threads: u32,
    private_ws: i64,
    _faults: u32,
    _hwm: u32,
    _cycles: u64,
    _create: i64,
    user: i64,
    kernel: i64,
    name_len: u16,
    _name_max: u16,
    name: *const u16,
    _prio: i32,
    pid: usize,
}

impl Procs {
    pub fn read(&mut self) -> Vec<Group> {
        if self.buf.is_empty() {
            self.buf.resize(64 * 1024, 0); // 512 KB
        }
        loop {
            let mut need = 0u32;
            let len = size_of_val(&self.buf[..]) as u32;
            let st = unsafe {
                NtQuerySystemInformation(SystemProcessInformation, self.buf.as_mut_ptr().cast(), len, &mut need)
            };
            if st as u32 == 0xC000_0004 {
                self.buf.resize(need as usize / 8 + 8192, 0);
                continue;
            }
            if st < 0 {
                return vec![];
            }
            break;
        }
        let now = Instant::now();
        let dt = self.last.map(|l| now.duration_since(l).as_secs_f64() * 1e7);
        self.last = Some(now);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;

        let mut times = HashMap::with_capacity(self.prev.len() + 16);
        let mut groups: HashMap<String, Group> = HashMap::new();
        let mut p = self.buf.as_ptr().cast::<u8>();
        loop {
            let s = unsafe { &*p.cast::<Spi>() };
            if s.pid != 0 {
                let t = s.user + s.kernel;
                let cpu = match (dt, self.prev.get(&(s.pid as u32))) {
                    (Some(dt), Some(&old)) if t >= old => ((t - old) as f64 / dt / threads * 100.0) as f32,
                    _ => 0.0,
                };
                times.insert(s.pid as u32, t);
                let name = if s.name.is_null() {
                    "Sistema".to_owned()
                } else {
                    let w = unsafe { std::slice::from_raw_parts(s.name, s.name_len as usize / 2) };
                    let n = String::from_utf16_lossy(w);
                    n.strip_suffix(".exe").map(str::to_owned).unwrap_or(n)
                };
                let g = groups.entry(name).or_insert_with_key(|k| Group { name: k.clone(), count: 0, mem: 0, cpu: 0.0 });
                g.count += 1;
                g.mem += s.private_ws.max(0) as u64;
                g.cpu += cpu;
            }
            if s.next == 0 {
                break;
            }
            p = unsafe { p.add(s.next as usize) };
        }
        self.prev = times;
        groups.into_values().collect()
    }

    /// Libera la memoria de trabajo cuando nadie está mirando la lista.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
