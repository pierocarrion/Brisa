//! Páginas de procesador, memoria, gráfica, discos y ajustes.

use super::*;
use crate::engine::{Access, Cmd};
use crate::hw::power;
use crate::hw::proc::Group;

const GAP: f32 = 28.0;

impl App {
    pub(super) fn cpu_page(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        heading(ui, &s.cpu_name, &format!("{} núcleos, {} hilos", s.cpu_threads / 2, s.cpu_threads));
        let opt = |v: Option<f32>, d: usize| v.map_or("–".into(), |v| dec(v, d));
        facts(
            ui,
            &[
                (dec(s.cpu_load, 0), "%", "Uso"),
                (opt(s.cpu_temp, 0), "°C", "Temperatura"),
                (opt(s.cpu_mhz.map(|m| m / 1000.0), 2), "GHz", "Frecuencia"),
                (opt(s.cpu_watts, 0), "W", "Consumo"),
            ],
        );
        ui.add_space(20.0);
        let w = (ui.available_width() - GAP) * 0.5;
        let secs = self.secs();
        ui.horizontal(|ui| {
            history(ui, "h-cpu", "Uso", vec2(w, 160.0), &self.h.cpu, 100.0, AIR_LINE, secs, &|v| format!("{} %", dec(v, 0)));
            ui.add_space(GAP);
            history(ui, "h-cput", "Temperatura", vec2(w, 160.0), &self.h.cpu_temp, 100.0, HEAT, secs, &|v| {
                format!("{} °C", dec(v, 0))
            });
        });

        section(ui, "Hilos");
        let n = s.cores.len().max(1);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
        let step = r.width() / n as f32;
        for (i, v) in s.cores.iter().enumerate() {
            let v = self.ease(("hilo", i), *v);
            let col = Rect::from_min_size(pos2(r.left() + step * i as f32, r.top()), vec2((step - 6.0).min(34.0), 64.0));
            let p = ui.painter();
            p.rect_filled(col, 4.0, fade(TRACK, 0.55));
            let h = (col.height() * v / 100.0).max(2.0);
            p.rect_filled(Rect::from_min_max(pos2(col.left(), col.bottom() - h), col.max), 4.0, AIR_LINE);
            let hover = resp.hover_pos().is_some_and(|q| q.x >= col.left() && q.x < col.left() + step);
            let label = if hover { format!("{} %", dec(v, 0)) } else { (i + 1).to_string() };
            p.text(pos2(col.center().x, r.bottom()), Align2::CENTER_BOTTOM, label, text(12.5), if hover { INK } else { INK3 });
        }

        section(ui, "Velocidad del procesador");
        ui.horizontal(|ui| {
            let modes = [
                (power::Mode::Saver, "Ahorro"),
                (power::Mode::Balanced, "Equilibrado"),
                (power::Mode::Performance, "Rendimiento"),
            ];
            if let Some(m) = segmented(ui, "energia", &modes, s.power_mode, 0.0, true) {
                self.s.power_mode = Some(m);
                self.sh.send(Cmd::PowerMode(m));
            }
            ui.add_space(GAP);
            if let Some(cap) = s.cpu_cap {
                // En pasos de 100 MHz; el extremo derecho quita el tope.
                let (lo, hi) = (s.cpu_cap_range.0 as f32 / 100.0, s.cpu_cap_range.1 as f32 / 100.0);
                let now = if cap == 0 { hi } else { (cap as f32 / 100.0).clamp(lo, hi) };
                let mut v = self.pending_cap.unwrap_or(now);
                let (r, _) = ui.allocate_exact_size(vec2(58.0, 36.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "Límite", bold(14.0), INK2);
                let resp = slider(ui, "Límite del procesador", &mut v, lo..=hi, 250.0, None, true);
                if resp.changed() {
                    self.pending_cap = Some(v);
                }
                // Se aplica al soltar: cada cambio reescribe el plan de energía de Windows.
                if self.pending_cap.is_some() && !resp.dragged() && !resp.is_pointer_button_down_on() {
                    let mhz = if v >= hi { 0 } else { v as u32 * 100 };
                    self.sh.send(Cmd::CpuCap(mhz));
                    self.s.cpu_cap = Some(mhz);
                    self.pending_cap = None;
                }
                let (r, _) = ui.allocate_exact_size(vec2(110.0, 36.0), Sense::hover());
                let t = if v >= hi { "Sin límite".into() } else { format!("{} GHz", dec(v / 10.0, 1)) };
                ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, t, bold(14.0), INK);
            }
        });
        ui.add_space(6.0);
        note(
            ui,
            if s.power_failed {
                "Windows no aceptó el cambio. Puede que otro programa o una directiva del equipo controle el plan de energía."
            } else {
                "Es el plan de energía de Windows: el cambio se mantiene aunque cierres Brisa. Menos velocidad, menos calor y menos ruido."
            },
        );

        section(ui, "Qué está usando el procesador");
        let mut g = s.procs;
        g.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        let top = g.first().map_or(1.0, |g| g.cpu.max(5.0));
        processes(ui, &g, 8, |g| (format!("{} %", dec(g.cpu, 1)), g.cpu / top));
    }

    pub(super) fn mem_page(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        let m = s.mem;
        let kit = match s.dimms.first() {
            Some(d) => format!("{} × {} GB a {} MT/s  {}", s.dimms.len(), d.gb, dec(d.mts as f32, 0), d.part),
            None => String::new(),
        };
        heading(ui, "Memoria RAM", &kit);
        let gb = |b: u64| dec(b as f32 / 1073741824.0, 1);
        facts(
            ui,
            &[
                (gb(m.used), "GB", "En uso"),
                (gb(m.total - m.used), "GB", "Disponible"),
                (gb(m.cached), "GB", "En caché"),
                (gb(m.commit), "GB", "Comprometida"),
            ],
        );
        ui.add_space(16.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
        let k = self.ease("mem", m.pct()) / 100.0;
        bar(ui.painter(), r, k, if m.pct() > 90.0 { WARN } else { AIR_LINE });
        ui.add_space(8.0);
        let full = m.pct() > 90.0;
        note(
            ui,
            &if full {
                format!("Queda poca memoria: {} de {}. Cierra alguno de los programas de abajo.", bytes(m.total - m.used), bytes(m.total))
            } else {
                format!("{} en total. Windows puede comprometer hasta {} contando el disco.", bytes(m.total), bytes(m.commit_limit))
            },
        );
        ui.add_space(20.0);
        let (w, secs) = (ui.available_width(), self.secs());
        history(ui, "h-mem", "Uso", vec2(w, 140.0), &self.h.mem, 100.0, AIR_LINE, secs, &|v| format!("{} %", dec(v, 0)));

        section(ui, "Qué está usando la memoria");
        let mut g = s.procs;
        g.sort_by_key(|g| std::cmp::Reverse(g.mem));
        let top = g.first().map_or(1, |g| g.mem.max(1)) as f32;
        processes(ui, &g, 12, |g| (bytes(g.mem), g.mem as f32 / top));
    }

    pub(super) fn gpu_page(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        let Some(g) = s.gpu else {
            heading(ui, "Gráfica", "");
            note(ui, "No se encontró una tarjeta NVIDIA con su driver instalado.");
            return;
        };
        heading(ui, &s.gpu_name, &format!("{} de memoria", bytes(g.vram_total)));
        facts(
            ui,
            &[
                (dec(g.load, 0), "%", "Uso"),
                (dec(g.temp, 0), "°C", "Temperatura"),
                (dec(g.clock as f32, 0), "MHz", "Núcleo"),
                (dec(g.mem_clock as f32, 0), "MHz", "Memoria"),
                (dec(g.watts, 0), "W", "Consumo"),
            ],
        );
        ui.add_space(20.0);
        let w = (ui.available_width() - GAP) * 0.5;
        let secs = self.secs();
        ui.horizontal(|ui| {
            history(ui, "h-gpu", "Uso", vec2(w, 160.0), &self.h.gpu, 100.0, AIR_LINE, secs, &|v| format!("{} %", dec(v, 0)));
            ui.add_space(GAP);
            history(ui, "h-gput", "Temperatura", vec2(w, 160.0), &self.h.gpu_temp, 100.0, HEAT, secs, &|v| {
                format!("{} °C", dec(v, 0))
            });
        });

        section(ui, "Memoria de video");
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
        let k = g.vram_used as f32 / g.vram_total.max(1) as f32;
        bar(ui.painter(), r, k, if k > 0.92 { WARN } else { AIR_LINE });
        ui.add_space(8.0);
        note(ui, &format!("{} en uso, {} libres.", bytes(g.vram_used), bytes(g.vram_total - g.vram_used)));

        if let Some((lo, hi, def)) = s.gpu_power_range {
            section(ui, "Límite de potencia");
            let enabled = s.access != Access::NoAdmin;
            ui.horizontal(|ui| {
                let mut v = self.pending_gpu_w.unwrap_or(g.limit as f32);
                let w = (ui.available_width() - 260.0).min(460.0);
                let r = slider(ui, "Límite de potencia", &mut v, lo as f32..=hi as f32, w, Some(def as f32), enabled);
                if r.changed() {
                    self.pending_gpu_w = Some(v);
                }
                let (t, _) = ui.allocate_exact_size(vec2(90.0, 34.0), Sense::hover());
                value(ui.painter(), pos2(t.left() + 12.0, t.bottom() - 3.0), &dec(v, 0), "W", 24.0);
                let mut apply = self.pending_gpu_w.is_some() && !r.dragged() && !r.is_pointer_button_down_on();
                if g.limit != def && enabled {
                    ui.add_space(14.0);
                    if button(ui, "Valor de fábrica", false).clicked() {
                        (v, apply) = (def as f32, true);
                    }
                }
                if apply {
                    self.cfg.gpu_power = (v as u32 != def).then_some(v as u32);
                    self.sh.set_config(&self.cfg);
                    self.sh.send(Cmd::GpuPower(v as u32));
                    if let Some(g) = &mut self.s.gpu {
                        g.limit = v as u32;
                    }
                    self.pending_gpu_w = None;
                }
            });
            ui.add_space(6.0);
            note(
                ui,
                &if enabled {
                    format!("Entre {lo} y {hi} W, de fábrica {def} W. Bajarlo un poco reduce mucho el calor y cuesta pocos fotogramas.")
                } else {
                    "Cambiarlo necesita permiso de administrador.".to_owned()
                },
            );
        }
    }

    pub(super) fn disks_page(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        for (i, d) in s.drives.iter().enumerate() {
            if i > 0 {
                ui.add_space(34.0);
            }
            heading(ui, &d.name, &format!("{} {}", d.bus, if d.size > 0 { bytes(d.size) } else { String::new() }));
            let mut f = vec![
                (rate(d.read).split(' ').next().unwrap_or("").to_owned(), unit_of(d.read), "Lectura"),
                (rate(d.write).split(' ').next().unwrap_or("").to_owned(), unit_of(d.write), "Escritura"),
                (dec(d.active, 0), "%", "Actividad"),
            ];
            if let Some(t) = d.temp {
                f.push((dec(t, 0), "°C", "Temperatura"));
            }
            if let Some(h) = &d.health {
                f.push((dec(100.0 - h.used_pct.min(100) as f32, 0), "%", "Vida restante"));
            }
            facts(ui, &f);
            if let Some(h) = &d.health {
                ui.add_space(10.0);
                let warn = if h.warning { " La unidad informa de un problema: haz una copia de seguridad." } else { "" };
                note(
                    ui,
                    &format!(
                        "{} TB escritos en {} horas de uso. Reserva de bloques al {} %.{warn}",
                        dec(h.written_tb, 0),
                        dec(h.hours as f32, 0),
                        h.spare_pct
                    ),
                );
            }
        }
        ui.add_space(22.0);
        let w = (ui.available_width() - GAP) * 0.5;
        let secs = self.secs();
        // Misma escala en ambos para poder compararlos de un vistazo.
        let peak = self.h.read.iter().chain(&self.h.write).copied().fold(10e6, f32::max) * 1.1;
        ui.horizontal(|ui| {
            history(ui, "h-rd", "Lectura", vec2(w, 130.0), &self.h.read, peak, AIR_LINE, secs, &rate);
            ui.add_space(GAP);
            history(ui, "h-wr", "Escritura", vec2(w, 130.0), &self.h.write, peak, AIR_LINE, secs, &rate);
        });

        section(ui, "Espacio");
        for v in &s.volumes {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(r.expand2(vec2(12.0, 0.0)), 10.0, fade(RAISED, 0.7));
            }
            let name = if v.label.is_empty() { format!("{}:", v.letter) } else { format!("{}:  {}", v.letter, v.label) };
            p.text(r.left_top() + vec2(0.0, 10.0), Align2::LEFT_TOP, name, bold(15.0), INK);
            p.text(
                r.right_top() + vec2(0.0, 10.0),
                Align2::RIGHT_TOP,
                format!("{} libres de {}", bytes(v.free), bytes(v.total)),
                text(14.0),
                INK2,
            );
            let k = fill(v);
            bar(p, Rect::from_min_size(r.left_top() + vec2(0.0, 38.0), vec2(r.width(), 10.0)), k, if k > 0.9 { WARN } else { AIR_LINE });
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                win::open(&format!("{}:\\", v.letter));
            }
        }
        ui.add_space(14.0);
        if button(ui, "Liberar espacio", false).clicked() {
            win::open("ms-settings:storagesense");
        }
    }

    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        ui.set_max_width(720.0);
        heading(ui, "Ajustes", "");
        let mut c = self.cfg.clone();
        let admin = win::is_admin();

        let mut auto = c.autostart.is_some();
        let detail = if admin { "Se abre en la bandeja y aplica tu perfil, sin pedir permiso." } else { "Necesita permiso de administrador." };
        if toggle_row(ui, &mut auto, "Iniciar con Windows", detail) && admin {
            c.autostart = if auto {
                win::enable_autostart()
            } else {
                win::disable_autostart();
                None
            };
        }
        toggle_row(
            ui,
            &mut c.close_to_tray,
            "Seguir en la bandeja al cerrar",
            "Las curvas siguen activas. Si lo apagas, al cerrar los ventiladores vuelven a la BIOS.",
        );
        toggle_row(ui, &mut c.animations, "Animar los ventiladores", "Giran según sus RPM reales, solo con la ventana en primer plano.");
        toggle_row(
            ui,
            &mut c.show_empty,
            "Mostrar conectores sin señal",
            "Útil si tienes un ventilador de 3 pines o un hub que no informa sus RPM.",
        );

        section(ui, "Lectura");
        let opts = [(500u64, "0,5 s"), (1000, "1 s"), (2000, "2 s")];
        if let Some(v) = segmented(ui, "intervalo", &opts, Some(c.interval_ms), 80.0, true) {
            c.interval_ms = v;
        }

        section(ui, "Protección");
        ui.horizontal(|ui| {
            slider(ui, "Temperatura de protección", &mut c.guard_temp, 70.0..=crate::config::GUARD_MAX, 320.0, Some(87.0), true);
            let (r, _) = ui.allocate_exact_size(vec2(90.0, 30.0), Sense::hover());
            value(ui.painter(), pos2(r.left() + 12.0, r.bottom()), &dec(c.guard_temp, 0), "°C", 22.0);
        });
        ui.add_space(6.0);
        note(ui, "Si el CPU pasa de esta temperatura, los ventiladores que controla Brisa suben al 100 %.");

        section(ui, "Equipo");
        let chip = match self.s.access {
            Access::Full(chip) => format!("Control activo con PawnIO, chip Nuvoton {chip}."),
            Access::Starting => "Iniciando…".into(),
            Access::NoAdmin => "Modo lectura, sin permiso de administrador.".into(),
            Access::NoDriver => "Falta el driver PawnIO.".into(),
            Access::NoChip => "Chip de ventiladores no compatible.".into(),
            Access::Busy => "El chip de ventiladores está ocupado por otro programa.".into(),
        };
        note(ui, &chip);
        if let Some(g) = self.s.procs.iter().find(|g| g.name.eq_ignore_ascii_case("brisa")) {
            note(
                ui,
                &format!(
                    "Brisa usa ahora {} de memoria y {} % del procesador, sumando sus {} procesos.",
                    bytes(g.mem),
                    dec(g.cpu, 2),
                    g.count
                ),
            );
        }
        if let Some(t) = self.s.board_temp {
            note(ui, &format!("Temperatura de la placa: {} °C.", dec(t, 0)));
        }
        note(ui, &format!("Brisa {}. Todo se procesa en tu equipo, sin conexión.", env!("CARGO_PKG_VERSION")));

        if c != self.cfg {
            self.cfg = c;
            self.sh.set_config(&self.cfg);
        }
    }
}

fn unit_of(v: f32) -> &'static str {
    match v {
        v if v >= 1e9 => "GB/s",
        v if v >= 1e6 => "MB/s",
        _ => "KB/s",
    }
}

pub(super) fn note(ui: &mut Ui, s: &str) {
    let g = ui.painter().layout(s.into(), text(14.0), INK3, ui.available_width().min(760.0));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 4.0), Sense::hover());
    ui.painter().galley(r.min, g, INK3);
}

/// Lista de programas con una barra de fondo proporcional al mayor.
fn processes(ui: &mut Ui, list: &[Group], n: usize, f: impl Fn(&Group) -> (String, f32)) {
    if list.is_empty() {
        return note(ui, "Leyendo procesos…");
    }
    let cols = 2;
    let w = (ui.available_width() - GAP) / cols as f32;
    let rows = n.min(list.len()).div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * 38.0), Sense::hover());
    let p = ui.painter();
    for (i, g) in list.iter().take(n).enumerate() {
        let (col, row) = (i / rows, i % rows);
        let r = Rect::from_min_size(area.min + vec2(col as f32 * (w + GAP), row as f32 * 38.0), vec2(w, 34.0));
        let (v, k) = f(g);
        let name = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 96.0, r.bottom())));
        let t = name.text(r.left_top() + vec2(0.0, 3.0), Align2::LEFT_TOP, &g.name, bold(14.0), INK);
        if g.count > 1 {
            let c = format!("{} procesos", g.count);
            name.text(pos2(t.right() + 8.0, t.bottom() - 1.0), Align2::LEFT_BOTTOM, c, text(12.5), INK3);
        }
        number(p, r.right_top() + vec2(0.0, 2.0), Align2::RIGHT_TOP, &v, 15.0, INK2);
        bar(p, Rect::from_min_size(pos2(r.left(), r.bottom() - 7.0), vec2(w, 4.0)), k, AIR_LINE);
    }
}
