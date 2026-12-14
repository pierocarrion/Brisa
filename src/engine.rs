//! Hilo de medición y control. Es el único que toca el hardware; la interfaz solo lee
//! `Snapshot` y edita `Config`.

use crate::config::{Config, FanCfg, Mode, Role, Source, eval};
use crate::guard::{self, Guard};
use crate::hw::cpu::{AmdSensors, CpuFreq, CpuInfo, CpuUsage};
use crate::hw::disk::{Drive, Volume};
use crate::hw::mem::{self, Dimm, Mem};
use crate::hw::nvapi::NvApi;
use crate::hw::nvml::{Gpu, Nvml};
use crate::hw::pawnio::OpenError;
use crate::hw::power;
use crate::hw::proc::{Group, Procs};
use crate::hw::superio::{BoardSample, CHANNELS, DetectError, SuperIo};
use crate::slow::Slow;
use std::collections::{HashMap, VecDeque};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub const HISTORY: usize = 180;

#[derive(Clone, PartialEq, Debug)]
pub enum Access {
    Starting,
    Full(&'static str),
    NoAdmin,
    NoDriver,
    NoChip,
    Busy,
}

#[derive(Clone, Debug)]
pub struct FanView {
    pub id: String,
    pub role: Role,
    pub default_name: String,
    pub rpm: u32,
    pub duty: f32,
    pub target: Option<f32>,
    pub min: f32,
    pub connected: bool,
    pub controllable: bool,
    /// Temperatura suavizada que está usando la curva.
    pub temp: Option<f32>,
}

/// Un sensor de temperatura, con los extremos vistos desde que se abrió Brisa.
#[derive(Clone, Debug)]
pub struct Temp {
    pub name: String,
    pub now: f32,
    pub min: f32,
    pub max: f32,
    /// A partir de aquí conviene preocuparse.
    pub limit: f32,
}

#[derive(Clone)]
pub struct Snapshot {
    pub seq: u64,
    pub access: Access,
    pub fans: Vec<FanView>,
    pub temps: Vec<Temp>,
    pub cpu_name: String,
    pub cpu_threads: usize,
    pub cpu_load: f32,
    pub cores: Vec<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: Option<f32>,
    pub board_temp: Option<f32>,
    pub gpu_name: String,
    pub gpu: Option<Gpu>,
    pub gpu_power_range: Option<(u32, u32, u32)>,
    pub mem: Mem,
    pub dimms: Vec<Dimm>,
    pub drives: Vec<Drive>,
    pub volumes: Vec<Volume>,
    pub procs: Vec<Group>,
    pub power_mode: Option<power::Mode>,
    /// Tope de frecuencia en MHz; 0 = sin tope.
    pub cpu_cap: Option<u32>,
    pub cpu_cap_range: (u32, u32),
    /// Windows rechazó el último cambio de energía.
    pub power_failed: bool,
    pub emergency: bool,
    pub conflict: bool,
    /// Sin temperatura del CPU: los ventiladores de la placa quedan a cargo de la BIOS.
    pub blind: bool,
}

#[derive(Default)]
pub struct Ring(VecDeque<f32>);

impl Ring {
    fn push(&mut self, v: f32) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }
    pub fn to_vec(&self) -> Vec<f32> {
        self.0.iter().copied().collect()
    }
}

#[derive(Default)]
pub struct History {
    pub cpu: Ring,
    pub cpu_temp: Ring,
    pub mem: Ring,
    pub gpu: Ring,
    pub gpu_temp: Ring,
    pub read: Ring,
    pub write: Ring,
}

pub enum Cmd {
    Wake,
    Identify(String),
    GpuPower(u32),
    CpuCap(u32),
    PowerMode(power::Mode),
    Retry,
    Quit(Sender<()>),
}

pub struct Shared {
    snap: Mutex<Snapshot>,
    hist: Mutex<History>,
    cfg: Mutex<Config>,
    tx: Sender<Cmd>,
    ctx: Mutex<Option<egui::Context>>,
    pub visible: AtomicBool,
    pub want_procs: AtomicBool,
    lights: Mutex<crate::lights::State>,
    lights_thread: OnceLock<std::thread::Thread>,
    /// Pide buscar de nuevo los dispositivos con luces.
    pub rescan: AtomicBool,
}

impl Shared {
    /// Hay temperatura o ajustes nuevos: las luces responden ya, sin esperar a su turno.
    pub fn wake_lights(&self) {
        if let Some(t) = self.lights_thread.get() {
            t.unpark();
        }
    }
    pub fn lights(&self) -> MutexGuard<'_, crate::lights::State> {
        lock(&self.lights)
    }
    pub fn set_lights_thread(&self, t: std::thread::Thread) {
        let _ = self.lights_thread.set(t);
    }
    pub fn snapshot(&self) -> Snapshot {
        lock(&self.snap).clone()
    }
    pub fn history(&self) -> MutexGuard<'_, History> {
        lock(&self.hist)
    }
    pub fn seq(&self) -> u64 {
        lock(&self.snap).seq
    }
    /// Temperaturas de CPU y GPU para el texto de la bandeja.
    pub fn temps(&self) -> (Option<f32>, Option<f32>) {
        let s = lock(&self.snap);
        (s.cpu_temp, s.gpu.map(|g| g.temp))
    }
    pub fn config(&self) -> Config {
        lock(&self.cfg).clone()
    }
    pub fn set_config(&self, c: &Config) {
        let old = std::mem::replace(&mut *lock(&self.cfg), c.clone());
        // Cambiar solo las luces no es asunto del motor de los ventiladores.
        if (Config { lights: c.lights.clone(), ..old }) != *c {
            self.send(Cmd::Wake);
        }
        self.wake_lights();
    }
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn set_ctx(&self, c: Option<egui::Context>) {
        *lock(&self.ctx) = c;
    }
    pub fn repaint(&self) {
        if let Some(c) = &*lock(&self.ctx) {
            c.request_repaint();
        }
    }
    /// Publica una lectura hecha fuera del motor (solo la demostración).
    #[cfg(debug_assertions)]
    pub fn publish(&self, s: Snapshot) {
        let mut h = lock(&self.hist);
        h.cpu.push(s.cpu_load);
        h.cpu_temp.push(s.cpu_temp.unwrap_or(0.0));
        h.mem.push(s.mem.pct());
        h.gpu.push(s.gpu.map_or(0.0, |g| g.load));
        h.gpu_temp.push(s.gpu.map_or(0.0, |g| g.temp));
        h.read.push(s.drives.iter().map(|d| d.read).sum());
        h.write.push(s.drives.iter().map(|d| d.write).sum());
        drop(h);
        *lock(&self.snap) = s;
    }
    /// Devuelve los ventiladores a la BIOS y detiene el motor. Espera la confirmación.
    pub fn quit(&self) {
        let (tx, rx) = channel();
        self.send(Cmd::Quit(tx));
        let _ = rx.recv_timeout(Duration::from_secs(4));
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start(cfg: Config, demo: bool) -> Arc<Shared> {
    let (tx, rx) = channel();
    let info = crate::hw::cpu::info();
    let snap = Snapshot {
        seq: 0,
        access: Access::Starting,
        fans: vec![],
        temps: vec![],
        cpu_name: info.name.clone(),
        cpu_threads: info.threads,
        cpu_load: 0.0,
        cores: vec![],
        cpu_temp: None,
        cpu_watts: None,
        cpu_mhz: None,
        board_temp: None,
        gpu_name: String::new(),
        gpu: None,
        gpu_power_range: None,
        mem: mem::read(),
        dimms: mem::dimms(),
        drives: vec![],
        volumes: vec![],
        procs: vec![],
        power_mode: None,
        cpu_cap: None,
        cpu_cap_range: power::cap_range(info.base_mhz),
        power_failed: false,
        emergency: false,
        conflict: false,
        blind: false,
    };
    let sh = Arc::new(Shared {
        snap: Mutex::new(snap),
        hist: Mutex::default(),
        cfg: Mutex::new(cfg),
        tx,
        ctx: Mutex::new(None),
        visible: AtomicBool::new(false),
        want_procs: AtomicBool::new(false),
        lights: Mutex::default(),
        lights_thread: OnceLock::new(),
        rescan: AtomicBool::new(false),
    });
    let s = sh.clone();
    #[cfg(debug_assertions)]
    if demo {
        std::thread::spawn(move || crate::demo::run(&s));
        return sh;
    }
    let _ = demo;
    std::thread::Builder::new()
        .name("motor".into())
        .spawn(move || Engine::new(s, info).run(rx))
        .expect("no se pudo crear el hilo del motor");
    sh
}

/// Estado de control de un ventilador.
#[derive(Default, Clone)]
struct Ctl {
    temp: Option<f32>,
    duty: Option<f32>,
    written: Option<u8>,
    identify_until: Option<Instant>,
    rejected: u32,
    seen_rpm: bool,
    /// Se escribió (o se intentó) en este canal: hay que devolverlo a la BIOS.
    touched: bool,
}

struct Engine {
    sh: Arc<Shared>,
    info: CpuInfo,
    sio: Option<SuperIo>,
    access: Access,
    nvml: Option<Nvml>,
    amd: Option<AmdSensors>,
    usage: CpuUsage,
    freq: Option<CpuFreq>,
    nvapi: Option<NvApi>,
    slow: Slow,
    /// Por sensor: última lectura, mínimo, máximo y lecturas perdidas seguidas.
    seen: HashMap<String, (f32, f32, f32, u8)>,
    procs: Procs,
    guard: Guard,
    armed: bool,
    watchdog: Option<Child>,
    misses: u32,
    board_fans: Vec<FanView>,
    gpu_hot: bool,
    last_gpu: Option<Gpu>,
    ctl: [Ctl; CHANNELS],
    gpu_ctl: Ctl,
    gpu_released: bool,
    gpu_applied_power: Option<u32>,
    emergency: bool,
    hot_since: Option<Instant>,
    sensor_lost: Option<Instant>,
    conflict: bool,
    last: Instant,
    saved: Config,
    tick: u64,
}

const DEFAULT_NAMES: [&str; CHANNELS] =
    ["Chasis 1", "CPU", "Chasis 2", "Chasis 3", "Chasis 4", "CPU opcional", "Bomba"];

fn role_of(ch: usize) -> Role {
    match ch {
        1 | 5 => Role::Cpu,
        6 => Role::Pump,
        _ => Role::Chassis,
    }
}

impl Engine {
    fn new(sh: Arc<Shared>, info: CpuInfo) -> Self {
        let saved = sh.config();
        Self {
            sh,
            info,
            sio: None,
            access: Access::Starting,
            nvml: None,
            amd: None,
            usage: CpuUsage::new(),
            freq: None,
            nvapi: None,
            slow: Slow::start(),
            seen: HashMap::new(),
            procs: Procs::default(),
            guard: Guard::new(),
            armed: false,
            watchdog: None,
            misses: 0,
            board_fans: vec![],
            gpu_hot: false,
            last_gpu: None,
            ctl: Default::default(),
            gpu_ctl: Ctl::default(),
            gpu_released: true,
            gpu_applied_power: None,
            emergency: false,
            hot_since: None,
            sensor_lost: None,
            conflict: false,
            last: Instant::now(),
            saved,
            tick: 0,
        }
    }

    fn connect(&mut self) {
        self.nvml = self.nvml.take().or_else(Nvml::new);
        self.nvapi = self.nvapi.take().or_else(|| self.nvml.as_ref().and_then(|n| NvApi::new(&n.name)));
        self.amd = self.amd.take().or_else(AmdSensors::new);
        if self.sio.is_some() {
            return;
        }
        match SuperIo::detect() {
            Ok(s) => {
                // Sin conocer el estado original no se controla nada: no habría cómo devolverlo.
                if self.guard.board.is_none() {
                    let prev = Guard::load().filter(|g| g.owner() != std::process::id());
                    let Some(base) = Guard::recover(&s, prev.as_ref()) else {
                        self.access = Access::Busy;
                        return;
                    };
                    self.guard.board = Some(base);
                    if let Some(g) = prev {
                        let free = !g.gpu || self.nvml.as_ref().is_some_and(|n| n.auto_fan() == 0);
                        if free {
                            Guard::clear(g.owner());
                        } else {
                            self.guard.gpu = true;
                        }
                    }
                    // Si ya se controlaba la gráfica, el archivo debe incluir ahora la placa.
                    self.armed = self.guard.gpu && self.guard.save();
                }
                self.access = Access::Full(s.chip);
                self.misses = 0;
                self.sio = Some(s);
            }
            Err(e) => {
                // Conserva el registro de una sesión caída hasta poder usarlo.
                if self.guard.board.is_none() {
                    self.guard.board = Guard::load().filter(|g| g.same_boot()).and_then(|g| g.board);
                }
                self.access = match e {
                    DetectError::Driver(OpenError::AccessDenied) => Access::NoAdmin,
                    DetectError::Driver(_) => Access::NoDriver,
                    DetectError::Unsupported(_) => Access::NoChip,
                    DetectError::Busy => Access::Busy,
                };
            }
        }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        self.connect();
        let mut changed: Option<(Config, Instant)> = None;
        loop {
            self.step();
            let cfg = self.sh.config();
            // Se guarda cuando el usuario deja de mover el control, no en cada paso intermedio.
            if cfg == self.saved {
                changed = None;
            } else if changed.as_ref().is_none_or(|(c, _)| *c != cfg) {
                changed = Some((cfg.clone(), Instant::now()));
            } else if changed.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_millis(700)) {
                cfg.save();
                self.saved = cfg.clone();
                changed = None;
            }
            let wait = if self.sh.visible.load(Ordering::Relaxed) {
                cfg.interval_ms
            } else {
                cfg.interval_ms.max(1000) // en la bandeja basta con atender las curvas
            };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(c) => {
                    // Agrupa ráfagas (arrastrar un punto envía muchas) en una sola aplicación.
                    let burst = matches!(c, Cmd::Wake);
                    if self.handle(c) {
                        return;
                    }
                    if burst {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    while let Ok(c) = rx.try_recv() {
                        if self.handle(c) {
                            return;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.release_all();
                    return;
                }
            }
        }
    }

    /// Devuelve `true` cuando hay que terminar el hilo.
    fn handle(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::Wake => {}
            Cmd::Identify(id) => {
                let until = Some(Instant::now() + Duration::from_secs(5));
                if id == "gpu" {
                    self.gpu_ctl.identify_until = until;
                } else if let Some(i) =
                    id.strip_prefix("mb").and_then(|s| s.parse::<usize>().ok()).filter(|i| *i < CHANNELS)
                {
                    self.ctl[i].identify_until = until;
                }
            }
            Cmd::GpuPower(w) => {
                if let Some(n) = &self.nvml {
                    n.set_power_limit(w);
                    self.gpu_applied_power = Some(w);
                }
            }
            Cmd::CpuCap(p) => {
                let ok = power::set_cpu_cap(p);
                lock(&self.sh.snap).power_failed = !ok;
            }
            Cmd::PowerMode(m) => {
                let ok = power::set_mode(m);
                lock(&self.sh.snap).power_failed = !ok;
            }
            Cmd::Retry => self.connect(),
            Cmd::Quit(ack) => {
                let cfg = self.sh.config();
                if cfg != self.saved {
                    cfg.save();
                }
                self.release_all();
                let _ = ack.send(());
                return true;
            }
        }
        false
    }

    /// Devuelve todo a la BIOS. Si algo no confirma, el archivo queda para que insista el vigilante.
    fn release_all(&mut self) {
        if !self.armed {
            return;
        }
        for i in 0..4 {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(250));
            }
            if self.guard.restore(self.sio.as_ref(), self.nvml.as_ref()) {
                Guard::clear(self.guard.owner());
                self.armed = false;
                return;
            }
        }
    }

    /// Antes de la primera escritura deja constancia del estado original y lanza el vigilante.
    /// `false` significa que no hay red de seguridad, y entonces no se debe escribir.
    fn arm(&mut self, gpu: bool) -> bool {
        if !gpu && self.guard.board.is_none() {
            return false;
        }
        if !self.armed || (gpu && !self.guard.gpu) {
            self.guard.gpu |= gpu;
            self.armed = self.guard.save();
        }
        if self.armed && self.watchdog.is_none() {
            self.watchdog = guard::spawn_watchdog();
        }
        self.armed && self.watchdog.is_some()
    }

    /// Repone el vigilante si alguien lo cerró.
    fn check_watchdog(&mut self) {
        if let Some(c) = &mut self.watchdog
            && !matches!(c.try_wait(), Ok(None))
        {
            self.watchdog = if self.armed { guard::spawn_watchdog() } else { None };
        }
    }

    fn step(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        // Un aviso justo después de una lectura solo reaplica control; no ensucia el historial.
        let sample = self.tick == 0 || dt > 0.3;
        let dt = dt.clamp(0.02, 5.0);
        if sample {
            self.last = now;
            self.tick += 1;
        }
        let visible = self.sh.visible.load(Ordering::Relaxed);
        let cfg = self.sh.config();

        if self.tick.is_multiple_of(5) {
            self.check_watchdog();
        }
        // Leer la gráfica cuesta ~20 ms: al arrastrar una curva basta con la última lectura.
        if sample {
            let full = visible || self.last_gpu.is_none();
            self.last_gpu = self.nvml.as_ref().map(|n| n.read(full, self.last_gpu));
        }
        let gpu = self.last_gpu;
        let gpu_temp = gpu.map(|g| g.temp).filter(|t| *t > 0.0);
        // Si el chip se perdió o estaba ocupado al arrancar, se vuelve a buscar sin molestar al usuario.
        let lost = matches!(self.access, Access::Busy | Access::NoChip | Access::Full(_));
        if sample && self.sio.is_none() && lost && self.tick.is_multiple_of(5) {
            self.connect();
        }
        let board = self.read_board();
        let board_temp = board.and_then(|b| b.board_temp);
        // Dos caminos independientes para la temperatura del CPU: el propio CPU y el chip de la placa.
        let cpu_temp = self.amd.as_ref().and_then(|a| a.temp()).or_else(|| board.and_then(|b| b.cpu_temp));

        self.update_emergency(cpu_temp, cfg.guard_temp, now);

        if let Some(p) = cfg.gpu_power.filter(|p| self.gpu_applied_power != Some(*p)) {
            if let Some(n) = &self.nvml {
                n.set_power_limit(p);
            }
            self.gpu_applied_power = Some(p);
        }

        // Sin temperatura del CPU no hay protección posible: pasados unos segundos decide la BIOS.
        if cpu_temp.is_none() {
            self.sensor_lost.get_or_insert(now);
        } else {
            self.sensor_lost = None;
        }
        let grace = self.sensor_lost.is_some_and(|t| now.duration_since(t) < Duration::from_secs(4));
        let read = |s: Source| match s {
            Source::Cpu => cpu_temp,
            Source::Gpu => gpu_temp,
            Source::Board => board_temp,
            Source::Hottest => match (cpu_temp, gpu_temp) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
        };
        let blind = cpu_temp.is_none() && !grace;
        let tick = Tick { now, dt, sample, emergency: self.emergency, grace };
        if board.is_none() && self.emergency {
            // El bus no respondió y el CPU está caliente: se insiste con más paciencia.
            for i in 0..CHANNELS {
                if self.ctl[i].touched && self.sio.as_ref().is_some_and(|s| s.set_pwm_wait(i, 255, 1500)) {
                    self.ctl[i].written = Some(255);
                }
            }
        }

        let mut fans = Vec::with_capacity(CHANNELS + 1);
        if let Some(b) = board {
            for i in 0..CHANNELS {
                let id = format!("mb{i}");
                let role = role_of(i);
                let fc = cfg.effective(&id, role);
                let mut st = std::mem::take(&mut self.ctl[i]);
                st.seen_rpm |= b.rpm[i] > 0;
                let full = fc.mode == Mode::Fixed && fc.fixed >= 100.0;
                let want = decide(&mut st, &fc, read(fc.source), &tick, role.floor()).filter(|_| !blind || full);
                if let Some(pct) = want {
                    let pwm = (pct * 2.55).round() as u8;
                    // El chip ya no tiene lo que se escribió: suspensión, u otro programa compitiendo.
                    let lost = st.written.is_some_and(|w| b.mode[i] & 0xF0 != 0 || b.cmd[i] != w);
                    if lost {
                        st.rejected += 1;
                        self.conflict |= st.rejected > 5;
                    }
                    if (st.written != Some(pwm) || lost) && self.arm(false) {
                        st.touched = true;
                        let ok = self.sio.as_ref().is_some_and(|s| s.set_pwm(i, pwm));
                        st.written = ok.then_some(pwm);
                    }
                } else {
                    if st.touched
                        && let (Some(s), Some(g)) = (&self.sio, &self.guard.board)
                        && s.restore(i, g[i])
                    {
                        st.touched = false;
                        st.written = None;
                        st.rejected = 0;
                    }
                    st.duty = None;
                }
                fans.push(FanView {
                    id,
                    role,
                    default_name: DEFAULT_NAMES[i].into(),
                    rpm: b.rpm[i],
                    duty: b.pwm[i] as f32 / 2.55,
                    target: want,
                    min: role.floor(),
                    connected: st.seen_rpm,
                    controllable: true,
                    temp: st.temp,
                });
                self.ctl[i] = st;
            }
            self.board_fans.clone_from(&fans);
        } else if self.sio.is_some() {
            fans.clone_from(&self.board_fans); // una lectura perdida no hace parpadear la pantalla
        }
        if let Some(g) = gpu {
            fans.extend(self.control_gpu(&cfg, g, read(cfg.effective("gpu", Role::Gpu).source), tick));
        }

        if !sample {
            let mut s = lock(&self.sh.snap);
            s.fans = fans;
            s.emergency = self.emergency;
            s.seq += 1;
            drop(s);
            self.sh.repaint();
            return;
        }

        self.usage.update();
        let watts = self.amd.as_mut().and_then(|a| a.watts());
        let m = mem::read();
        let (mut mhz, mut procs, mut mode, mut cap) = (None, vec![], None, None);
        self.slow.set(visible, cfg.interval_ms);
        let slow = if visible { self.slow.data() } else { Default::default() };
        let drives = slow.drives;
        let mut temps = vec![];
        if visible {
            if self.freq.is_none() {
                self.freq = CpuFreq::new(self.info.base_mhz);
            }
            mhz = self.freq.as_mut().and_then(|f| f.mhz());
            let extra = self.nvapi.as_ref().map(|n| n.read()).unwrap_or_default();
            let mut add = |name: &str, v: Option<f32>, limit: f32| {
                let old = self.seen.get(name).copied();
                // Una lectura perdida (bus ocupado) repite la anterior; a la quinta, el sensor se quita.
                let e = match (v, old) {
                    (Some(t), Some((_, lo, hi, _))) => (t, lo.min(t), hi.max(t), 0),
                    (Some(t), None) => (t, t, t, 0),
                    (None, Some((t, lo, hi, n))) if n < 4 => (t, lo, hi, n + 1),
                    _ => return,
                };
                self.seen.insert(name.to_owned(), e);
                temps.push(Temp { name: name.to_owned(), now: e.0, min: e.1, max: e.2, limit });
            };
            add("CPU", cpu_temp, 89.0);
            add("Núcleos CPU", self.amd.as_ref().and_then(|a| a.cores_temp()), 89.0);
            add("Placa base", board_temp, 70.0);
            add("Gráfica", gpu_temp, 84.0);
            add("Punto caliente", extra.hotspot, 100.0);
            add("VRAM", extra.memory, 100.0);
            let many = drives.len() > 1;
            for (i, d) in drives.iter().enumerate() {
                let name = if many { format!("Disco {}", i + 1) } else { "SSD".into() };
                add(&name, d.temp, 75.0);
            }
            for (i, t) in slow.dimms.iter().enumerate() {
                add(&format!("RAM {}", i + 1), Some(*t), 80.0);
            }
            if self.sh.want_procs.load(Ordering::Relaxed) {
                procs = self.procs.read();
            } else {
                self.procs.reset();
            }
            mode = power::mode();
            cap = power::cpu_cap();
        } else if self.freq.is_some() {
            // Sin ventana se sueltan los recursos que solo alimentan la interfaz.
            self.freq = None;
            self.procs.reset();
        }

        {
            let mut h = lock(&self.sh.hist);
            h.cpu.push(self.usage.total);
            h.cpu_temp.push(cpu_temp.unwrap_or(0.0));
            h.mem.push(m.pct());
            h.gpu.push(gpu.map_or(0.0, |g| g.load));
            h.gpu_temp.push(gpu_temp.unwrap_or(0.0));
            h.read.push(drives.iter().map(|d: &Drive| d.read).sum());
            h.write.push(drives.iter().map(|d: &Drive| d.write).sum());
        }
        {
            let mut s = lock(&self.sh.snap);
            s.seq += 1;
            s.access = self.access.clone();
            s.fans = fans;
            s.cpu_load = self.usage.total;
            s.cores.clone_from(&self.usage.cores);
            s.cpu_temp = cpu_temp;
            s.cpu_watts = watts;
            s.cpu_mhz = mhz;
            s.board_temp = board_temp;
            s.gpu = gpu;
            if let Some(n) = &self.nvml {
                s.gpu_name.clone_from(&n.name);
                s.gpu_power_range = n.power_range;
            }
            s.mem = m;
            s.drives = drives;
            s.volumes = slow.volumes;
            s.temps = temps;
            s.procs = procs;
            s.power_mode = mode;
            s.cpu_cap = cap;
            s.emergency = self.emergency;
            s.conflict = self.conflict;
            s.blind = blind && self.sio.is_some();
        }
        self.sh.wake_lights();
        self.sh.repaint();
        // Arranque directo en la bandeja: se devuelve la memoria que solo hizo falta para empezar.
        if self.tick == 6 && !visible {
            crate::win::trim_memory();
        }
    }

    /// Lee el chip de la placa y lo vuelve a buscar si dejó de responder, por ejemplo tras suspender.
    fn read_board(&mut self) -> Option<BoardSample> {
        let s = self.sio.as_ref()?;
        match s.sample() {
            Some(b) if !b.dead() => {
                self.misses = 0;
                self.access = Access::Full(s.chip);
                Some(b)
            }
            Some(_) => {
                self.sio = None;
                for c in &mut self.ctl {
                    c.written = None;
                }
                self.connect();
                self.sio.as_ref()?.sample().filter(|b| !b.dead())
            }
            None => {
                self.misses += 1;
                if self.misses > 3 {
                    self.access = Access::Busy;
                }
                None
            }
        }
    }

    /// Protección térmica con histéresis de 7 °C.
    fn update_emergency(&mut self, cpu: Option<f32>, limit: f32, now: Instant) {
        match cpu {
            Some(t) if t >= limit => {
                let since = *self.hot_since.get_or_insert(now);
                self.emergency |= now.duration_since(since) >= Duration::from_secs(2);
            }
            Some(t) => {
                self.hot_since = None;
                self.emergency &= t >= limit - 7.0;
            }
            None => self.hot_since = None,
        }
    }

    fn control_gpu(&mut self, cfg: &Config, g: Gpu, temp: Option<f32>, tick: Tick) -> Option<FanView> {
        let (fans, min, name) = {
            let n = self.nvml.as_ref().filter(|n| n.fans > 0)?;
            (n.fans as usize, n.fan_min as f32, n.name.clone())
        };
        let fc = cfg.effective("gpu", Role::Gpu);
        let mut st = std::mem::take(&mut self.gpu_ctl);
        // La gráfica tiene su propia protección; sin lectura, la tarjeta recupera el control.
        self.gpu_hot = g.temp >= if self.gpu_hot { 77.0 } else { 84.0 };
        let raw = decide(&mut st, &fc, temp, &Tick { emergency: self.gpu_hot, grace: false, ..tick }, 0.0)
            .filter(|_| g.temp > 0.0);
        // Por debajo del mínimo de la tarjeta se cede el control: así entra en 0 RPM.
        let edge = if self.gpu_released { min } else { min - 4.0 };
        match raw.filter(|p| *p >= edge) {
            Some(p) => {
                let v = p.max(min).round() as u8;
                // Sin permiso se deja de insistir: la tarjeta sigue en automático.
                let due = st.written != Some(v) || (tick.sample && self.tick.is_multiple_of(30));
                if due && self.access != Access::NoAdmin && self.arm(true) {
                    self.gpu_released = false;
                    if self.nvml.as_ref().is_some_and(|n| n.set_fan(v as u32) == 0) {
                        st.written = Some(v);
                        st.rejected = 0;
                    } else {
                        st.written = None;
                        st.rejected += 1;
                    }
                }
            }
            None if !self.gpu_released => {
                self.gpu_released = self.nvml.as_ref().is_some_and(|n| n.auto_fan() == 0);
                st.written = None;
            }
            None => {}
        }
        let view = FanView {
            id: "gpu".into(),
            role: Role::Gpu,
            default_name: name,
            rpm: (0..fans).filter_map(|i| g.fan_rpm[i]).max().unwrap_or(0),
            duty: (0..fans).map(|i| g.fan_pct[i]).max().unwrap_or(0) as f32,
            target: raw,
            min: 0.0,
            connected: true,
            controllable: st.rejected < 2 && self.access != Access::NoAdmin,
            temp: st.temp,
        };
        self.gpu_ctl = st;
        Some(view)
    }
}

#[derive(Clone, Copy)]
struct Tick {
    now: Instant,
    dt: f32,
    sample: bool,
    emergency: bool,
    grace: bool,
}

/// Calcula la velocidad deseada. `None` = que decida la BIOS o la tarjeta.
fn decide(st: &mut Ctl, fc: &FanCfg, temp: Option<f32>, k: &Tick, floor: f32) -> Option<f32> {
    // Suaviza la temperatura: sube rápido, baja despacio, para que el sonido no oscile.
    if k.sample {
        st.temp = match (st.temp, temp) {
            (Some(p), Some(t)) => {
                let tau = if t > p { 2.5 } else { 8.0 };
                Some(p + (t - p) * (1.0 - (-k.dt / tau).exp()))
            }
            (Some(p), None) if k.grace => Some(p),
            (_, t) => t,
        };
    }
    if st.identify_until.is_some_and(|t| k.now < t) {
        st.duty = None;
        return Some(100.0);
    }
    st.identify_until = None;
    let want = match fc.mode {
        Mode::Bios => return None,
        Mode::Fixed => {
            st.duty = Some(if k.emergency { 100.0 } else { fc.fixed.max(floor) });
            return st.duty;
        }
        Mode::Curve => eval(&fc.curve, st.temp?).max(floor),
    };
    if k.emergency {
        st.duty = Some(100.0);
        return st.duty;
    }
    let cur = st.duty.unwrap_or(want);
    let step = if k.sample { k.dt } else { 0.0 };
    st.duty = Some(if want > cur {
        want.min(cur + 12.0 * step)
    } else if want < cur - 1.5 {
        want.max(cur - 4.0 * step)
    } else {
        cur
    });
    st.duty
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Profile;

    fn run(fc: &FanCfg, st: &mut Ctl, t: Option<f32>, secs: u32, emergency: bool) -> Option<f32> {
        let k = Tick { now: Instant::now(), dt: 1.0, sample: true, emergency, grace: false };
        (0..secs).map(|_| decide(st, fc, t, &k, 20.0)).last().flatten()
    }

    #[test]
    fn curve_settles_on_expected_value() {
        let fc = FanCfg::preset(Profile::Balanced, Role::Cpu);
        let mut st = Ctl::default();
        let r = run(&fc, &mut st, Some(64.0), 30, false).unwrap();
        assert!((r - 62.0).abs() < 1.0, "{r}");
        assert_eq!(run(&fc, &mut st, Some(95.0), 40, false), Some(100.0));
        let r = run(&fc, &mut st, Some(32.0), 90, false).unwrap();
        assert!((30.0..33.0).contains(&r), "{r}");
    }

    #[test]
    fn returns_to_bios_without_sensor() {
        let fc = FanCfg::preset(Profile::Quiet, Role::Cpu);
        let mut st = Ctl::default();
        assert!(run(&fc, &mut st, Some(50.0), 3, false).is_some());
        assert!(run(&fc, &mut st, None, 1, false).is_none());
    }

    #[test]
    fn floor_and_emergency_override_fixed_speed() {
        let mut fc = FanCfg::preset(Profile::Max, Role::Cpu);
        fc.fixed = 0.0;
        let mut st = Ctl::default();
        assert_eq!(run(&fc, &mut st, Some(40.0), 1, false), Some(20.0));
        assert_eq!(run(&fc, &mut st, Some(95.0), 1, true), Some(100.0));
    }
}
