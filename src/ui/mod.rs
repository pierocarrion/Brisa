//! Ventana principal. Solo existe mientras está abierta; el motor sigue sin ella.

mod fans;
mod host;
mod lights;
mod raster;
mod system;
mod theme;
mod widgets;

use crate::config::{Config, FanCfg, Role, Source};
use crate::engine::{Shared, Snapshot};
use crate::lights::Mode;
use crate::win;
use egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Id, Key, Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use theme::*;
use widgets::*;

const TITLE: &str = "Brisa";
const SIDEBAR: f32 = 244.0;
/// Fluido mientras se usa la ventana; a la mitad cuando solo se mira.
const FRAME: Duration = Duration::from_millis(16);
const FRAME_IDLE: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Fans,
    Cpu,
    Mem,
    Gpu,
    Disks,
    Lights,
    Settings,
}

const PAGES: [(Page, &str); 7] = [
    (Page::Fans, "ventiladores"),
    (Page::Cpu, "procesador"),
    (Page::Mem, "memoria"),
    (Page::Gpu, "grafica"),
    (Page::Disks, "discos"),
    (Page::Lights, "luces"),
    (Page::Settings, "ajustes"),
];

/// Copia local del historial: se refresca una vez por lectura, no en cada fotograma.
#[derive(Default)]
struct Hist {
    cpu: Vec<f32>,
    cpu_temp: Vec<f32>,
    mem: Vec<f32>,
    gpu: Vec<f32>,
    gpu_temp: Vec<f32>,
    read: Vec<f32>,
    write: Vec<f32>,
}

struct App {
    sh: Arc<Shared>,
    s: Snapshot,
    h: Hist,
    cfg: Config,
    page: Page,
    selected: String,
    renaming: Option<String>,
    drag: Option<Drag>,
    angles: HashMap<String, f32>,
    eased: HashMap<Id, f32>,
    /// Valores que el usuario está moviendo y aún no confirma el sistema.
    pending_gpu_w: Option<f32>,
    pending_cap: Option<f32>,
    moving: bool,
    /// Este fotograma puede pedir otros para moverse con suavidad.
    animate: bool,
    dt: f32,
}

#[derive(Clone, PartialEq)]
enum Drag {
    Ring(String),
    Point(usize),
}

/// Abre la ventana y espera a que se cierre. `false` si no se pudo crear.
pub fn run(sh: Arc<Shared>) -> bool {
    let page = std::env::args()
        .skip_while(|a| a != "--page")
        .nth(1)
        .and_then(|n| PAGES.iter().find(|p| p.1 == n).map(|p| p.0))
        .unwrap_or(Page::Fans);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    sh.set_ctx(Some(ctx.clone()));
    let app = App {
        s: sh.snapshot(),
        h: Hist::default(),
        cfg: sh.config(),
        sh: sh.clone(),
        page,
        selected: String::new(),
        renaming: None,
        drag: None,
        angles: HashMap::new(),
        eased: HashMap::new(),
        pending_gpu_w: None,
        pending_cap: None,
        moving: false,
        animate: false,
        dt: 0.016,
    };
    let ok = host::run(app, sh.clone(), ctx);
    sh.set_ctx(None);
    sh.want_procs.store(false, Ordering::Relaxed);
    ok
}

impl App {
    fn ui(&mut self, ui: &mut Ui) {
        self.sync();
        let ctx = ui.ctx().clone();
        // Solo los ventiladores se mueven solos, y solo con la ventana en uso. El resto de la
        // interfaz se dibuja una vez por lectura.
        self.animate = self.cfg.animations && self.page == Page::Fans && ctx.input(|i| i.focused);
        self.dt = ctx.input(|i| i.stable_dt).min(0.05);
        self.moving = false;
        for (i, (p, _)) in PAGES.iter().enumerate() {
            let k = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7][i];
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(k)) {
                self.page = *p;
            }
        }

        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, BG);
        let side = Rect::from_min_max(full.min, pos2(full.left() + SIDEBAR, full.bottom()));
        let main = Rect::from_min_max(pos2(side.right(), full.top()), full.max);
        self.sidebar(&mut ui.new_child(UiBuilder::new().id_salt("lado").max_rect(side)), side);

        let mut body = ui.new_child(UiBuilder::new().id_salt("cuerpo").max_rect(main));
        match self.page {
            Page::Fans => self.fans_page(&mut body, main),
            p => {
                let inner = main.shrink2(vec2(32.0, 0.0));
                let mut u = body.new_child(UiBuilder::new().max_rect(inner));
                egui::ScrollArea::vertical().id_salt(p as u8).auto_shrink(false).show(&mut u, |ui| {
                    ui.add_space(24.0);
                    match p {
                        Page::Cpu => self.cpu_page(ui),
                        Page::Mem => self.mem_page(ui),
                        Page::Gpu => self.gpu_page(ui),
                        Page::Disks => self.disks_page(ui),
                        Page::Lights => self.lights_page(ui),
                        _ => self.settings_page(ui),
                    }
                    ui.add_space(24.0);
                });
            }
        }
        if self.moving {
            let using = ctx.input(|i| i.pointer.any_down() || i.pointer.is_moving());
            ctx.request_repaint_after(if using { FRAME } else { FRAME_IDLE });
        }
    }
}

impl App {
    /// Trae la última lectura del motor (una copia por lectura nueva).
    fn sync(&mut self) {
        self.cfg = self.sh.config();
        self.sh.want_procs.store(matches!(self.page, Page::Cpu | Page::Mem | Page::Settings), Ordering::Relaxed);
        if self.sh.seq() == self.s.seq && !self.h.cpu.is_empty() {
            return;
        }
        self.s = self.sh.snapshot();
        let h = self.sh.history();
        self.h = Hist {
            cpu: h.cpu.to_vec(),
            cpu_temp: h.cpu_temp.to_vec(),
            mem: h.mem.to_vec(),
            gpu: h.gpu.to_vec(),
            gpu_temp: h.gpu_temp.to_vec(),
            read: h.read.to_vec(),
            write: h.write.to_vec(),
        };
        drop(h);
        if !self.s.fans.iter().any(|f| f.id == self.selected)
            && let Some(f) = self.s.fans.iter().find(|f| f.connected && f.role != Role::Pump)
        {
            self.selected = f.id.clone();
        }
    }

    fn secs(&self) -> f32 {
        self.cfg.interval_ms as f32 / 1000.0
    }

    /// Acerca un valor mostrado a su destino. Pide más fotogramas solo mientras se mueve.
    fn ease(&mut self, id: impl std::hash::Hash + std::fmt::Debug, target: f32) -> f32 {
        let v = self.eased.entry(Id::unique(id)).or_insert(target);
        let d = target - *v;
        if d.abs() < 0.15 || !self.animate {
            *v = target;
        } else {
            *v += d * (1.0 - (-self.dt * 9.0).exp());
            self.moving = true;
        }
        *v
    }

    fn fan_ids(&self) -> Vec<(String, Role)> {
        self.s.fans.iter().map(|f| (f.id.clone(), f.role)).collect()
    }

    fn edit(&mut self, id: &str, f: impl FnOnce(&mut FanCfg)) {
        let ids = self.fan_ids();
        self.cfg.edit(&ids, id, f);
        self.sh.set_config(&self.cfg);
    }

    fn name_of(&self, id: &str) -> String {
        self.cfg.names.get(id).cloned().unwrap_or_else(|| {
            self.s.fans.iter().find(|f| f.id == id).map_or(String::new(), |f| f.default_name.clone())
        })
    }

    // ------------------------------------------------------------ menú lateral

    fn sidebar(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 0.0, SIDE);
        let s = self.s.clone();
        let mut y = rect.top() + 14.0;
        let h = ((rect.height() - 14.0 - 64.0) / 6.0).clamp(84.0, 98.0);
        let temp = |t: Option<f32>| t.map_or(String::new(), |t| format!("{} °C", dec(t, 0)));
        let disk = s.volumes.iter().max_by(|a, b| fill(a).total_cmp(&fill(b)));
        let fan = s.fans.iter().find(|f| f.connected && f.role == Role::Cpu).or(s.fans.iter().find(|f| f.connected));

        let lit = self.sh.lights().clone();
        let mode = self.cfg.lights.mode;
        let items: [(Page, &str, String, &str, String); 6] = [
            (
                Page::Fans,
                "Ventiladores",
                fan.map_or("–".into(), |f| dec(f.rpm as f32, 0)),
                "rpm",
                win::PROFILES.iter().find(|p| p.0 == self.cfg.profile).map_or(String::new(), |p| format!("Perfil {}", p.1)),
            ),
            (Page::Cpu, "Procesador", dec(s.cpu_load, 0), "%", temp(s.cpu_temp)),
            (Page::Mem, "Memoria", dec(s.mem.pct(), 0), "%", format!("{} libres", bytes(s.mem.total - s.mem.used))),
            (
                Page::Gpu,
                "Gráfica",
                s.gpu.map_or("–".into(), |g| dec(g.load, 0)),
                if s.gpu.is_some() { "%" } else { "" },
                temp(s.gpu.map(|g| g.temp)),
            ),
            (
                Page::Disks,
                "Discos",
                disk.map_or("–".into(), |d| dec(fill(d) * 100.0, 0)),
                if disk.is_some() { "%" } else { "" },
                disk.map_or(String::new(), |d| format!("{}: {} libres", d.letter, bytes(d.free))),
            ),
            (
                Page::Lights,
                "Luces",
                match mode {
                    Mode::Temp => lit.zone.map_or("–", |z| z.name()).into(),
                    Mode::Fixed => "Un color".into(),
                    Mode::Black => "Apagadas".into(),
                    Mode::Off => "Libres".into(),
                },
                "",
                if mode == Mode::Temp { "Según el CPU".into() } else { String::new() },
            ),
        ];
        for (page, name, val, unit, sub) in items {
            let r = Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), h));
            let on = self.nav_item(ui, r, page, name);
            let p = ui.painter();
            let x = r.left() + 22.0;
            p.text(pos2(x, r.top() + 12.0), Align2::LEFT_TOP, name, bold(14.0), if on { INK } else { INK2 });
            value(p, pos2(x, r.top() + if page == Page::Lights { 61.0 } else { 64.0 }), &val, unit, if page == Page::Lights { 22.0 } else { 28.0 });
            // Punto de color junto a la temperatura: verde, amarillo o rojo.
            let dot = match page {
                Page::Cpu => s.cpu_temp.map(|t| heat(t, self.cfg.lights.warm, self.cfg.lights.hot)),
                Page::Gpu => s.gpu.map(|g| heat(g.temp, 66.0, 78.0)),
                _ => None,
            };
            let shift = if let Some(c) = dot {
                p.circle_filled(pos2(x + 4.0, r.top() + 70.5), 4.0, c);
                14.0
            } else {
                0.0
            };
            p.text(pos2(x + shift, r.top() + 62.0), Align2::LEFT_TOP, sub, text(13.0), INK3);
            let g = Rect::from_min_max(pos2(r.right() - 106.0, r.top() + 18.0), pos2(r.right() - 20.0, r.bottom() - 34.0));
            match page {
                Page::Fans => {
                    if let Some(f) = fan {
                        let a = self.angles.get(&f.id).copied().unwrap_or(0.4);
                        let c = pos2(r.right() - 46.0, r.top() + 44.0);
                        rotor(p, c, 25.0, a, false, if f.rpm > 0 { 1.0 } else { 0.45 }, if on { BG } else { SIDE });
                    }
                }
                Page::Cpu => spark(p, g, &self.h.cpu, 100.0, AIR_LINE),
                Page::Mem => spark(p, g, &self.h.mem, 100.0, AIR_LINE),
                Page::Gpu => spark(p, g, &self.h.gpu, 100.0, AIR_LINE),
                Page::Lights => {
                    let c = pos2(r.right() - 46.0, r.top() + 44.0);
                    match lit.color.filter(|c| mode != Mode::Off && c.iter().any(|v| *v > 0)) {
                        Some(k) => {
                            let k = Color32::from_rgb(k[0], k[1], k[2]);
                            p.circle_filled(c, 24.0, fade(k, 0.12));
                            p.circle_filled(c, 18.0, fade(k, 0.25));
                            p.circle_filled(c, 11.0, k);
                        }
                        None => {
                            p.circle_stroke(c, 11.0, egui::Stroke::new(2.0, TRACK));
                        }
                    }
                }
                _ => {
                    if let Some(d) = disk {
                        let b = Rect::from_min_size(pos2(g.left(), g.center().y + 4.0), vec2(g.width(), 7.0));
                        bar(p, b, fill(d), if fill(d) > 0.9 { WARN } else { AIR_LINE });
                    }
                }
            }
            y += h;
        }
        let r = Rect::from_min_size(pos2(rect.left(), rect.bottom() - 54.0), vec2(rect.width(), 44.0));
        let on = self.nav_item(ui, r, Page::Settings, "Ajustes");
        ui.painter().text(
            pos2(r.left() + 22.0, r.center().y),
            Align2::LEFT_CENTER,
            "Ajustes",
            bold(14.0),
            if on { INK } else { INK2 },
        );
    }

    /// Fondo y pulsación de una entrada del menú; la activa se une al contenido.
    fn nav_item(&mut self, ui: &mut Ui, r: Rect, page: Page, name: &str) -> bool {
        let resp = ui.interact(r, ui.scope_id().with(("nav", page as u8)), Sense::click());
        if resp.clicked() {
            self.page = page;
        }
        let on = self.page == page;
        let tab = Rect::from_min_max(pos2(r.left() + 8.0, r.top()), r.max);
        let cr = CornerRadius { nw: 12, sw: 12, ne: 0, se: 0 };
        if on {
            ui.painter().rect_filled(tab, cr, BG);
        } else if resp.hovered() {
            ui.painter().rect_filled(tab, cr, fade(BG, 0.55));
        }
        focus_ring(ui, &resp, tab.shrink(3.0), 10.0);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
        resp.on_hover_cursor(CursorIcon::PointingHand);
        on
    }
}

fn fill(v: &crate::hw::disk::Volume) -> f32 {
    1.0 - v.free as f32 / v.total.max(1) as f32
}

fn source_name(s: Source) -> &'static str {
    match s {
        Source::Cpu => "CPU",
        Source::Gpu => "gráfica",
        Source::Board => "placa",
        Source::Hottest => "el más caliente",
    }
}

/// Título de sección dentro de una página.
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(26.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(r.left_top(), Align2::LEFT_TOP, title, bold(16.0), INK);
    ui.add_space(10.0);
}

/// Fila de datos grandes con su etiqueta debajo.
fn facts(ui: &mut Ui, items: &[(String, &str, &str)]) {
    let w = ui.available_width() / items.len() as f32;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    for (i, (v, unit, label)) in items.iter().enumerate() {
        let x = r.left() + w * i as f32;
        let unit = if v == "–" { "" } else { unit };
        value(ui.painter(), pos2(x, r.top() + 38.0), v, unit, 32.0);
        ui.painter().text(pos2(x, r.top() + 42.0), Align2::LEFT_TOP, *label, text(13.5), INK3);
    }
}

fn heading(ui: &mut Ui, title: &str, sub: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let t = ui.painter().text(r.left_top(), Align2::LEFT_TOP, title, bold(22.0), INK);
    ui.painter().text(pos2(t.right() + 14.0, t.bottom() - 3.0), Align2::LEFT_BOTTOM, sub, text(14.0), INK3);
    ui.add_space(14.0);
}

