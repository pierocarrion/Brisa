//! Luces RGB de todo el equipo con un mismo color. Este módulo decide el color y cuida del
//! proceso que habla con cada marca (`child`).

mod aura;
pub mod child;
mod corsair;
mod logi;

use crate::engine::Shared;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Marca las líneas del protocolo: las bibliotecas ajenas también escriben en la salida.
const PREFIX: &str = "BRISA\t";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Temp,
    Fixed,
    Black,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Cool,
    Warm,
    Hot,
}

impl Zone {
    /// Tonos para LED: el amarillo lleva menos verde que en pantalla, o se ve verdoso.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Zone::Cool => [0, 255, 40],
            Zone::Warm => [255, 170, 0],
            Zone::Hot => [255, 0, 0],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Zone::Cool => "Verde",
            Zone::Warm => "Amarillo",
            Zone::Hot => "Rojo",
        }
    }

    /// Zona que toca, con 1 °C de margen al bajar para no parpadear en el límite.
    pub fn of(t: f32, warm: f32, hot: f32, prev: Option<Zone>) -> Zone {
        let keep = |z: Zone| if prev == Some(z) { 1.0 } else { 0.0 };
        if t >= hot - keep(Zone::Hot) {
            Zone::Hot
        } else if t >= warm - if prev == Some(Zone::Hot) { 1.0 } else { keep(Zone::Warm) } {
            Zone::Warm
        } else {
            Zone::Cool
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LightsCfg {
    pub mode: Mode,
    pub color: [u8; 3],
    /// 10 a 100 %.
    pub brightness: f32,
    pub warm: f32,
    pub hot: f32,
    /// Dispositivos que el usuario dejó fuera.
    pub skip: BTreeSet<String>,
}

impl Default for LightsCfg {
    fn default() -> Self {
        Self {
            mode: Mode::Temp,
            color: [0, 208, 255],
            brightness: 100.0,
            warm: 65.0,
            hot: 80.0,
            skip: BTreeSet::new(),
        }
    }
}

impl LightsCfg {
    pub const T_MIN: f32 = 30.0;
    pub const T_MAX: f32 = 95.0;

    pub fn sanitize(&mut self) {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.brightness = fix(self.brightness, 10.0, 100.0, 100.0);
        self.warm = fix(self.warm, Self::T_MIN, Self::T_MAX - 5.0, 65.0);
        self.hot = fix(self.hot, self.warm + 5.0, Self::T_MAX, (self.warm + 15.0).min(Self::T_MAX));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub key: String,
    pub name: String,
    pub brand: String,
    pub leds: usize,
}

#[derive(Clone, Default)]
pub struct State {
    pub devices: Vec<Device>,
    pub ready: bool,
    /// iCUE está abierto pero no deja que otros programas manejen las luces.
    pub icue_blocked: bool,
    pub zone: Option<Zone>,
    pub color: Option<[u8; 3]>,
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let v = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

struct Link {
    child: Child,
    lost: Arc<AtomicBool>,
}

impl Link {
    fn open(sh: &Arc<Shared>) -> Option<Self> {
        use std::os::windows::process::CommandExt;
        let mut child = Command::new(std::env::current_exe().ok()?)
            .arg("--lights")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // sin ventana de consola
            .spawn()
            .ok()?;
        let out = BufReader::new(child.stdout.take()?);
        let lost = Arc::new(AtomicBool::new(false));
        let (sh, flag) = (sh.clone(), lost.clone());
        *sh.lights() = State::default();
        std::thread::spawn(move || {
            for l in out.split(b'\n').map_while(Result::ok) {
                let l = String::from_utf8_lossy(&l);
                let Some(m) = l.trim_end().strip_prefix(PREFIX) else { continue };
                let w: Vec<&str> = m.split('\t').collect();
                match w[..] {
                    ["device", key, name, brand, leds] => sh.lights().devices.push(Device {
                        key: key.into(),
                        name: name.into(),
                        brand: brand.into(),
                        leds: leds.parse().unwrap_or(0),
                    }),
                    ["note", "icue"] => sh.lights().icue_blocked = true,
                    ["ready"] => sh.lights().ready = true,
                    ["lost"] => flag.store(true, Ordering::Release),
                    _ => continue,
                }
                sh.repaint();
            }
            flag.store(true, Ordering::Release);
        });
        Some(Self { child, lost })
    }

    fn send(&mut self, line: &str) -> bool {
        self.child.stdin.as_mut().is_some_and(|i| writeln!(i, "{line}").and_then(|_| i.flush()).is_ok())
    }

    /// Cierra su entrada: el proceso devuelve las luces a cada marca y termina.
    fn close(mut self) {
        drop(self.child.stdin.take());
        for _ in 0..40 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn start(sh: Arc<Shared>) {
    let s = sh.clone();
    let t = std::thread::Builder::new().name("luces".into()).spawn(move || run(&s)).expect("hilo de luces");
    sh.set_lights_thread(t.thread().clone());
}

fn run(sh: &Arc<Shared>) {
    let mut link: Option<Link> = None;
    let mut sent: Option<([u8; 3], BTreeSet<String>)> = None;
    let mut retry = Instant::now();
    let mut recent: [Option<f32>; 2] = [None; 2];
    let mut seen = 0;
    loop {
        let cfg = sh.config().lights;
        let seq = sh.seq();
        if seq != seen {
            seen = seq;
            recent = [recent[1], sh.temps().0];
        }
        let temp = settled(recent);
        if cfg.mode == Mode::Off || sh.rescan.swap(false, Ordering::AcqRel) {
            if let Some(l) = link.take() {
                l.close();
            }
            *sh.lights() = State::default();
            (sent, retry) = (None, Instant::now());
        }
        if cfg.mode != Mode::Off {
            if link.as_ref().is_some_and(|l| l.lost.load(Ordering::Acquire)) {
                link.take().unwrap().close();
                sent = None;
                retry = Instant::now() + Duration::from_secs(10);
            }
            if link.is_none() && Instant::now() >= retry {
                link = Link::open(sh);
                sent = None;
                retry = Instant::now() + Duration::from_secs(30);
            }
            let zone = temp.map(|t| Zone::of(t, cfg.warm, cfg.hot, sh.lights().zone));
            let base = match cfg.mode {
                Mode::Temp => zone.map(Zone::rgb),
                Mode::Fixed => Some(cfg.color),
                _ => Some([0; 3]),
            };
            let color = base.map(|c| c.map(|v| (v as f32 * cfg.brightness / 100.0).round() as u8));
            {
                let mut s = sh.lights();
                if (s.zone, s.color) != (zone, color) {
                    (s.zone, s.color) = (zone, color);
                    drop(s);
                    sh.repaint();
                }
            }
            if let (Some(c), Some(l)) = (color, &mut link) {
                let now = (c, cfg.skip.clone());
                if sent.as_ref() != Some(&now) {
                    let off = cfg.skip.iter().fold(String::from("off"), |s, k| s + "\t" + k);
                    if l.send(&off) && l.send(&format!("color\t{:02X}{:02X}{:02X}", c[0], c[1], c[2])) {
                        sent = Some(now);
                    }
                }
            }
        }
        // El motor despierta este hilo con cada lectura; el plazo es solo para vigilar al proceso.
        std::thread::park_timeout(Duration::from_secs(3));
    }
}

/// Media de las dos últimas lecturas. Los Ryzen dan saltos de un solo segundo; con dos basta para
/// no seguirlos y el color cambia como mucho una lectura después que la temperatura.
fn settled(r: [Option<f32>; 2]) -> Option<f32> {
    match r {
        [Some(a), Some(b)] => Some((a + b) * 0.5),
        [_, b] => b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_follow_thresholds_with_margin() {
        let z = |t, p| Zone::of(t, 65.0, 80.0, p);
        assert_eq!(z(50.0, None), Zone::Cool);
        assert_eq!(z(65.0, Some(Zone::Cool)), Zone::Warm);
        assert_eq!(z(64.0, Some(Zone::Warm)), Zone::Warm);
        assert_eq!(z(63.9, Some(Zone::Warm)), Zone::Cool);
        assert_eq!(z(80.0, Some(Zone::Warm)), Zone::Hot);
        assert_eq!(z(79.0, Some(Zone::Hot)), Zone::Hot);
        assert_eq!(z(78.9, Some(Zone::Hot)), Zone::Warm);
        assert_eq!(z(40.0, Some(Zone::Hot)), Zone::Cool);
    }

    /// Segundos que tarda el color tras caer la temperatura, con una lectura por segundo.
    #[test]
    fn colour_reacts_within_two_readings() {
        let drop = [83.0, 83.0, 60.0, 59.0, 59.0, 59.0, 59.0, 59.0, 59.0, 59.0];
        let (mut r, mut z, mut when) = ([None; 2], None, None);
        for (i, t) in drop.into_iter().enumerate() {
            r = [r[1], Some(t)];
            z = settled(r).map(|t| Zone::of(t, 64.0, 80.0, z));
            if z == Some(Zone::Cool) && when.is_none() {
                when = Some(i - 2);
            }
        }
        assert_eq!(when, Some(1));
        // Un pico de una sola lectura no enciende el rojo.
        let mut z = Some(Zone::Warm);
        for p in [[Some(70.0), Some(85.0)], [Some(85.0), Some(70.0)]] {
            z = settled(p).map(|t| Zone::of(t, 64.0, 80.0, z));
            assert_eq!(z, Some(Zone::Warm));
        }
    }

    #[test]
    fn bad_values_are_sanitized() {
        let mut c = LightsCfg { warm: 200.0, hot: f32::NAN, brightness: -4.0, ..Default::default() };
        c.sanitize();
        assert!(c.warm + 5.0 <= c.hot && c.hot <= LightsCfg::T_MAX && c.brightness == 10.0);
        assert_eq!(parse_hex("0A0BFF"), Some([10, 11, 255]));
        assert_eq!(parse_hex("xyz"), None);
    }
}
