//! `brisa --diag <archivo>`: informe de solo lectura para revisar qué detecta en el equipo.

use crate::hw::*;
use std::fmt::Write;
use std::time::{Duration, Instant};

pub fn run(path: &str) {
    let mut o = String::new();
    let c = cpu::info();
    let _ = writeln!(o, "CPU {} base {} MHz, {} hilos", c.name, c.base_mhz, c.threads);
    let mut u = cpu::CpuUsage::new();
    let mut fr = cpu::CpuFreq::new(c.base_mhz);
    let mut amd = cpu::AmdSensors::new();
    if let Some(a) = &mut amd {
        a.watts();
    }
    let _ = writeln!(o, "núcleos cpu {:?}", amd.as_ref().and_then(|a| a.cores_temp()));
    let _ = writeln!(o, "ram {:?} °C", dimm::Dimms::new().map(|d| d.read()));
    let mut dr = disk::Drives::new();
    dr.update_activity();
    let mut pr = proc::Procs::default();
    pr.read();
    std::thread::sleep(Duration::from_secs(1));
    u.update();
    dr.update_activity();
    dr.update_health();
    let _ = writeln!(o, "uso {:.1}% núcleos {:?}", u.total, u.cores.iter().map(|x| x.round()).collect::<Vec<_>>());
    let _ = writeln!(o, "frecuencia {:?} MHz", fr.as_mut().and_then(|f| f.mhz()));
    let _ = writeln!(o, "amd temp {:?} vatios {:?}", amd.as_ref().and_then(|a| a.temp()), amd.as_mut().and_then(|a| a.watts()));
    let _ = writeln!(o, "mem {:?}\ndimm {:?}", mem::read(), mem::dimms());
    let _ = writeln!(o, "discos {:#?}\nvolúmenes {:?}", dr.list(), disk::volumes());
    let mut g = pr.read();
    g.sort_by_key(|g| std::cmp::Reverse(g.mem));
    for p in g.iter().take(6) {
        let _ = writeln!(o, "  {} x{} {} MB {:.1}%", p.name, p.count, p.mem >> 20, p.cpu);
    }
    let _ = writeln!(o, "energía {:?} tope {:?}", power::mode(), power::cpu_cap());
    match nvml::Nvml::new() {
        Some(n) => {
            let t = Instant::now();
            let _ = writeln!(o, "gpu extra {:?}", nvapi::NvApi::new(&n.name).map(|a| a.read()));
            let r = n.read(true, None);
            let _ = writeln!(o, "gpu {} fans {} min/max {}/{} potencia {:?} lectura {:?}\n{r:?}", n.name, n.fans, n.fan_min, n.fan_max, n.power_range, t.elapsed());
        }
        None => o.push_str("gpu: NVML no disponible\n"),
    }
    match superio::SuperIo::detect() {
        Ok(s) => {
            let t = Instant::now();
            let b = s.sample();
            let _ = writeln!(o, "superio {:?} en {:?}\ncanales {:?}", b, t.elapsed(), s.read_channels());
            o.push_str(&s.dump());
        }
        Err(e) => {
            let _ = writeln!(o, "superio: {e:?}");
        }
    }
    let _ = std::fs::write(path, o);
}
