//! `brisa --lights`: proceso aparte que habla con los programas de cada marca.
//!
//! Esas bibliotecas son ajenas; si una falla, cae este proceso y no el que cuida los
//! ventiladores. Recibe órdenes por la entrada estándar y termina cuando se cierra,
//! devolviendo las luces a cada fabricante.

use super::aura::Aura;
use super::corsair::{Corsair, Fail};
use super::logi::Logi;
use super::{Device, PREFIX, parse_hex};
use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const FADE: f32 = 0.3;
const LOGI_KEY: &str = "logitech";

fn say(parts: &[&str]) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{PREFIX}{}", parts.join("\t"));
    let _ = o.flush();
}

struct Rig {
    logi: Option<Logi>,
    aura: Option<Aura>,
    corsair: Option<Corsair>,
}

impl Rig {
    fn open() -> Self {
        let logi = Logi::new();
        let aura = Aura::new(logi.is_none());
        let corsair = Corsair::new();
        let device = |d: Device| say(&["device", &d.key, &d.name, &d.brand, &d.leds.to_string()]);
        if logi.is_some() {
            device(Device { key: LOGI_KEY.into(), name: "Teclado y ratón Logitech".into(), brand: "G HUB".into(), leds: 0 });
        }
        for d in aura.iter().flat_map(|a| &a.devices) {
            device(Device { key: d.key.clone(), name: d.name.clone(), brand: "Aura Sync".into(), leds: d.leds() });
        }
        match &corsair {
            Ok(c) => {
                for d in &c.devices {
                    device(Device { key: d.key.clone(), name: d.name.clone(), brand: "iCUE".into(), leds: d.leds() });
                }
            }
            Err(Fail::Refused) => say(&["note", "icue"]),
            Err(_) => {}
        }
        say(&["ready"]);
        Self { logi, aura, corsair: corsair.ok() }
    }

    fn paint(&mut self, rgb: [u8; 3], off: &HashSet<String>) {
        let skip = |k: &str| off.contains(k);
        if let Some(l) = self.logi.as_ref().filter(|_| !skip(LOGI_KEY)) {
            l.set(rgb);
        }
        if self.aura.as_ref().is_some_and(|a| !a.set(rgb, &skip)) {
            say(&["lost"]); // el coordinador reinicia este proceso
        }
        if let Some(c) = &self.corsair {
            c.set(rgb, &skip);
        }
    }
}

pub fn run() {
    let (tx, rx) = channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(l) = line else { break };
            if tx.send(l).is_err() {
                break;
            }
        }
    });

    let mut rig = Rig::open();
    let mut off = HashSet::new();
    let mut from = [0.0f32; 3];
    let mut now: Option<[f32; 3]> = None;
    let mut target: Option<[u8; 3]> = None;
    let mut started = Instant::now();
    let mut painted = Instant::now();
    let mut fading = false;
    // Las bibliotecas de las marcas cargan mucho para conectarse y luego casi no lo usan.
    let mut settle = Some(Instant::now() + Duration::from_secs(5));
    loop {
        if settle.is_some_and(|t| t <= Instant::now()) {
            settle = None;
            crate::win::trim_memory();
        }
        match rx.recv_timeout(Duration::from_millis(if fading { 33 } else { 500 })) {
            Ok(line) => {
                // Arrastrar el selector manda muchos colores: solo importa el último.
                for l in std::iter::once(line).chain(rx.try_iter()) {
                    let mut w = l.split('\t');
                    match w.next() {
                        Some("color") => target = w.next().and_then(parse_hex).or(target),
                        Some("off") => off = w.filter(|s| !s.is_empty()).map(str::to_owned).collect(),
                        _ => {}
                    }
                }
                from = now.unwrap_or(target.unwrap_or_default().map(|v| v as f32));
                started = Instant::now();
                fading = target.is_some();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return, // Brisa se cerró: los Drop restauran las luces
        }
        let Some(t) = target else { continue };
        // De vez en cuando se repite, por si un dispositivo inalámbrico despertó o se reconectó.
        if fading || painted.elapsed() > Duration::from_secs(30) {
            let k = (started.elapsed().as_secs_f32() / FADE).min(1.0);
            let c: [f32; 3] = std::array::from_fn(|i| from[i] + (t[i] as f32 - from[i]) * k);
            rig.paint(c.map(|v| v.round() as u8), &off);
            now = Some(c);
            painted = Instant::now();
            fading = fading && k < 1.0;
        }
    }
}
