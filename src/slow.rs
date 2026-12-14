//! Lecturas que pueden tardar (discos, módulos de RAM) en su propio hilo: un disco que no
//! responde nunca debe frenar el control de los ventiladores. Duerme si no hay ventana.

use crate::hw::dimm::Dimms;
use crate::hw::disk::{self, Drive, Drives, Volume};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::Thread;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Data {
    pub drives: Vec<Drive>,
    pub volumes: Vec<Volume>,
    pub dimms: Vec<f32>,
}

#[derive(Default)]
struct Inner {
    data: Mutex<Data>,
    active: AtomicBool,
    interval: AtomicU64,
}

pub struct Slow {
    inner: Arc<Inner>,
    thread: Thread,
}

impl Slow {
    pub fn start() -> Self {
        let inner = Arc::new(Inner { interval: AtomicU64::new(1000), ..Default::default() });
        let i = inner.clone();
        let t = std::thread::Builder::new().name("discos".into()).spawn(move || run(&i)).expect("hilo de discos");
        Self { inner, thread: t.thread().clone() }
    }

    pub fn set(&self, active: bool, interval_ms: u64) {
        self.inner.interval.store(interval_ms, Ordering::Relaxed);
        if self.inner.active.swap(active, Ordering::Relaxed) != active {
            self.thread.unpark();
        }
    }

    pub fn data(&self) -> Data {
        self.inner.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn run(s: &Inner) {
    loop {
        while !s.active.load(Ordering::Relaxed) {
            std::thread::park();
        }
        // Todo lo que se abre aquí se cierra al ocultar la ventana.
        let mut drives = Drives::new();
        let dimms = Dimms::new();
        let mut volumes = vec![];
        let mut temps = vec![];
        let mut last: Option<Instant> = None;
        while s.active.load(Ordering::Relaxed) {
            drives.update_activity();
            if last.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                drives.update_health();
                volumes = disk::volumes();
                temps = dimms.as_ref().map_or(vec![], |d| d.read());
                last = Some(Instant::now());
            }
            let d = Data { drives: drives.list(), volumes: volumes.clone(), dimms: temps.clone() };
            *s.data.lock().unwrap_or_else(|e| e.into_inner()) = d;
            std::thread::park_timeout(Duration::from_millis(s.interval.load(Ordering::Relaxed)));
        }
    }
}
