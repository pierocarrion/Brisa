//! `--prueba --demo`: datos inventados para hacer las capturas de la documentación. No lee ni
//! toca el hardware, y solo existe al compilar sin la versión final.

use crate::config::{Config, Mode, Role, eval};
use crate::engine::{Access, FanView, Shared, Snapshot, Temp};
use crate::hw::disk::{Drive, Health, Volume};
use crate::hw::mem::{Dimm, Mem};
use crate::hw::nvml::Gpu;
use crate::hw::power;
use crate::hw::proc::Group;
use crate::lights::{Device, State, Zone};
use std::sync::Arc;
use std::time::Duration;

const GB: u64 = 1 << 30;

pub fn run(sh: &Arc<Shared>) {
    let mut cfg: Config = sh.config();
    cfg.names.insert("mb0".into(), "Frontal".into());
    sh.set_config(&cfg);
    // Arranca con el historial lleno para que las gráficas no salgan vacías.
    for i in 0..crate::engine::HISTORY as u64 {
        sh.publish(frame(sh, i));
    }
    let mut i = crate::engine::HISTORY as u64;
    loop {
        sh.publish(frame(sh, i));
        sh.repaint();
        std::thread::sleep(Duration::from_secs(1));
        i += 1;
    }
}

fn wave(i: u64, period: f32, lo: f32, hi: f32) -> f32 {
    let t = i as f32 / period;
    lo + (hi - lo) * (0.5 + 0.32 * (t * std::f32::consts::TAU).sin() + 0.18 * (t * 17.3).sin()).clamp(0.0, 1.0)
}

fn frame(sh: &Arc<Shared>, i: u64) -> Snapshot {
    let cfg = sh.config();
    let cpu = wave(i, 70.0, 48.0, 70.0);
    let gpu = wave(i, 110.0, 50.0, 66.0);
    let fan = |id: &str, role: Role, name: &str, top: f32, t: f32| {
        let c = cfg.effective(id, role);
        let duty = match c.mode {
            Mode::Bios => if role == Role::Pump { 100.0 } else { 45.0 },
            Mode::Fixed => c.fixed,
            Mode::Curve => eval(&c.curve, t),
        };
        FanView {
            id: id.into(),
            role,
            default_name: name.into(),
            rpm: (top * duty / 100.0) as u32,
            duty,
            target: Some(duty),
            min: role.floor(),
            connected: true,
            controllable: true,
            temp: Some(t),
        }
    };
    let temp = |n: &str, now: f32, limit: f32| Temp { name: n.into(), now, min: now - 9.0, max: now + 12.0, limit };
    let group = |n: &str, count, mem: u64, cpu| Group { name: n.into(), count, mem: mem << 20, cpu };
    {
        let l = &cfg.lights;
        let zone = Zone::of(cpu, l.warm, l.hot, None);
        let dev = |key: &str, name: &str, brand: &str, leds| Device { key: key.into(), name: name.into(), brand: brand.into(), leds };
        *sh.lights() = State {
            devices: vec![
                dev("a", "Teclado y ratón Logitech", "G HUB", 0),
                dev("b", "Memoria RAM 1", "Aura Sync", 8),
                dev("c", "Memoria RAM 2", "Aura Sync", 8),
                dev("d", "Gráfica ASUS", "Aura Sync", 4),
                dev("e", "Placa base", "Aura Sync", 2),
                dev("f", "Conector ARGB 1", "Aura Sync", 120),
            ],
            ready: true,
            icue_blocked: false,
            zone: Some(zone),
            color: Some(if l.mode == crate::lights::Mode::Fixed { l.color } else { zone.rgb() }),
        };
    }
    Snapshot {
        seq: i + 1,
        access: Access::Full("NCT6799D"),
        fans: vec![
            fan("mb0", Role::Chassis, "Chasis 1", 1500.0, cpu.max(gpu)),
            fan("mb1", Role::Cpu, "CPU", 1900.0, cpu),
            fan("mb6", Role::Pump, "Bomba", 2900.0, cpu),
            fan("gpu", Role::Gpu, "Gráfica", 3000.0, gpu),
        ],
        temps: vec![
            temp("CPU", cpu, 89.0),
            temp("Núcleos CPU", cpu - 5.0, 89.0),
            temp("Placa base", 38.0, 70.0),
            temp("Gráfica", gpu, 84.0),
            temp("Punto caliente", gpu + 11.0, 100.0),
            temp("VRAM", gpu + 8.0, 100.0),
            temp("SSD", 44.0, 75.0),
            temp("RAM 1", 42.0, 80.0),
            temp("RAM 2", 43.0, 80.0),
        ],
        cpu_name: "Procesador de ejemplo".into(),
        cpu_threads: 16,
        cpu_load: wave(i, 40.0, 12.0, 62.0),
        cores: (0..16).map(|k| wave(i + k * 13, 23.0, 4.0, 88.0)).collect(),
        cpu_temp: Some(cpu),
        cpu_watts: Some(wave(i, 40.0, 38.0, 82.0)),
        cpu_mhz: Some(4700.0),
        board_temp: Some(38.0),
        gpu_name: "Gráfica de ejemplo".into(),
        gpu: Some(Gpu {
            temp: gpu,
            load: wave(i, 55.0, 20.0, 92.0),
            vram_used: 6 * GB,
            vram_total: 12 * GB,
            clock: 2610,
            mem_clock: 10500,
            watts: 190.0,
            limit: 240,
            ..Default::default()
        }),
        gpu_power_range: Some((100, 310, 280)),
        mem: Mem { total: 32 * GB, used: 14 * GB, cached: 9 * GB, commit: 21 * GB, commit_limit: 40 * GB },
        dimms: vec![Dimm { gb: 16, mts: 6000, part: String::new() }; 2],
        drives: vec![Drive {
            name: "SSD de ejemplo".into(),
            bus: "NVMe",
            size: 2000 * GB,
            temp: Some(44.0),
            health: Some(Health { used_pct: 3, spare_pct: 100, written_tb: 24.0, hours: 1800, warning: false }),
            read: wave(i, 31.0, 0.0, 420e6),
            write: wave(i, 47.0, 0.0, 180e6),
            active: 12.0,
        }],
        volumes: vec![Volume { letter: 'C', label: "Sistema".into(), total: 1900 * GB, free: 1100 * GB }],
        procs: vec![group("Juego", 1, 5200, 21.0), group("Navegador", 14, 2100, 4.2), group("Editor", 6, 900, 1.8), group("Música", 3, 340, 0.6)],
        power_mode: Some(power::Mode::Balanced),
        cpu_cap: Some(0),
        cpu_cap_range: (3000, 5000),
        power_failed: false,
        emergency: false,
        conflict: false,
        blind: false,
    }
}
