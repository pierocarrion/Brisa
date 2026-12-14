//! Página de luces: un mismo color para todo el equipo, fijo o según la temperatura del CPU.

use super::system::note;
use super::*;
use crate::lights::{LightsCfg, Mode, Zone};
use egui::ecolor::Hsva;
use egui::{Mesh, Shape, Stroke};

const SWATCHES: [([u8; 3], &str); 11] = [
    ([255, 0, 0], "Rojo"),
    ([255, 70, 0], "Naranja"),
    ([255, 170, 0], "Amarillo"),
    ([120, 255, 0], "Lima"),
    ([0, 255, 40], "Verde"),
    ([0, 255, 160], "Turquesa"),
    ([0, 208, 255], "Cian"),
    ([0, 60, 255], "Azul"),
    ([130, 0, 255], "Violeta"),
    ([255, 0, 130], "Magenta"),
    ([255, 255, 255], "Blanco"),
];

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl App {
    pub(super) fn lights_page(&mut self, ui: &mut Ui) {
        let st = self.sh.lights().clone();
        let mut c = self.cfg.lights.clone();
        let n = st.devices.iter().filter(|d| !c.skip.contains(&d.key)).count();
        let sub = match (c.mode, st.ready, n) {
            (Mode::Off, ..) => String::new(),
            (_, false, _) => "Buscando dispositivos…".into(),
            (_, _, 1) => "1 dispositivo sincronizado".into(),
            _ => format!("{n} dispositivos sincronizados"),
        };
        heading(ui, "Luces", &sub);
        let modes = [
            (Mode::Temp, "Según la temperatura"),
            (Mode::Fixed, "Un color"),
            (Mode::Black, "Apagadas"),
            (Mode::Off, "No tocar"),
        ];
        if let Some(m) = segmented(ui, "modo-luces", &modes, Some(c.mode), 0.0, true) {
            c.mode = m;
        }
        ui.add_space(10.0);
        note(
            ui,
            match c.mode {
                Mode::Temp => "Todo el equipo cambia de color con la temperatura del procesador.",
                Mode::Fixed => "Todo el equipo con el mismo color.",
                Mode::Black => "Todas las luces apagadas.",
                Mode::Off => "Cada dispositivo usa lo que tengas en Armoury Crate, G HUB e iCUE.",
            },
        );
        ui.add_space(16.0);

        match c.mode {
            Mode::Temp => {
                if self.s.cpu_temp.is_none() {
                    note(ui, "No llega la temperatura del procesador. Abre Brisa con permiso de administrador.");
                }
                self.zones(ui, &mut c, st.zone);
            }
            Mode::Fixed => picker(ui, &mut c.color),
            _ => {}
        }
        if matches!(c.mode, Mode::Temp | Mode::Fixed) {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                label(ui, "Brillo", 70.0);
                slider(ui, "Brillo", &mut c.brightness, 10.0..=100.0, 380.0, None, true);
                label(ui, &format!("  {} %", dec(c.brightness, 0)), 80.0);
            });
        }

        if c.mode != Mode::Off {
            section(ui, "Dispositivos");
            if st.ready && st.devices.is_empty() {
                note(ui, "No se encontró ninguno. Hace falta Armoury Crate, G HUB o iCUE, según la marca.");
            }
            for d in &st.devices {
                let mut on = !c.skip.contains(&d.key);
                let detail = match d.leds {
                    0 => d.brand.clone(),
                    1 => format!("{}, 1 luz", d.brand),
                    n => format!("{}, {n} luces", d.brand),
                };
                if toggle_row(ui, &mut on, &d.name, &detail) {
                    if on {
                        c.skip.remove(&d.key);
                    } else {
                        c.skip.insert(d.key.clone());
                    }
                }
            }
            if st.icue_blocked {
                ui.add_space(8.0);
                note(ui, "iCUE no permite que otros programas manejen sus luces. Actívalo en iCUE, Ajustes, «Habilitar SDK», y busca de nuevo.");
            }
            ui.add_space(12.0);
            if button(ui, "Buscar de nuevo", false).clicked() {
                self.sh.rescan.store(true, Ordering::Release);
                self.sh.set_config(&self.cfg);
            }
        }

        if c != self.cfg.lights {
            self.cfg.lights = c;
            self.sh.set_config(&self.cfg);
        }
    }

    /// Termómetro con las tres zonas; los dos límites se arrastran.
    fn zones(&mut self, ui: &mut Ui, c: &mut LightsCfg, zone: Option<Zone>) {
        let (lo, hi) = (LightsCfg::T_MIN, LightsCfg::T_MAX);
        let w = ui.available_width().min(640.0);
        let (full, _) = ui.allocate_exact_size(vec2(w, 92.0), Sense::hover());
        let band = Rect::from_min_max(pos2(full.left() + 12.0, full.top() + 38.0), pos2(full.right() - 12.0, full.top() + 56.0));
        let x = |t: f32| band.left() + (t.clamp(lo, hi) - lo) / (hi - lo) * band.width();
        let at = |px: f32| (lo + (px - band.left()) / band.width() * (hi - lo)).round();

        let handle = |ui: &mut Ui, id: &str, t: f32, range: (f32, f32)| {
            let area = Rect::from_center_size(pos2(x(t), band.center().y), vec2(30.0, 40.0));
            let r = ui.interact(area, ui.scope_id().with(id), Sense::click_and_drag());
            let mut v = t;
            if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                v = at(p.x).clamp(range.0, range.1);
            }
            if r.has_focus() {
                own_arrows(ui, &r);
                let d = ui.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
                v = (v + d as f32).clamp(range.0, range.1);
            }
            r.widget_info(|| egui::WidgetInfo::slider(true, v as f64, id));
            (v, r.on_hover_cursor(CursorIcon::ResizeHorizontal))
        };
        let (warm, rw) = handle(ui, "Límite de amarillo", c.warm, (lo, c.hot - 5.0));
        let (hot, rh) = handle(ui, "Límite de rojo", c.hot, (warm + 5.0, hi));
        (c.warm, c.hot) = (warm, hot);

        let p = ui.painter();
        for (z, a, b) in [(Zone::Cool, lo, warm), (Zone::Warm, warm, hot), (Zone::Hot, hot, hi)] {
            let r = Rect::from_min_max(pos2(x(a) + 1.0, band.top()), pos2(x(b) - 1.0, band.bottom()));
            let on = zone == Some(z);
            p.rect_filled(r, 5.0, fade(rgb(z.rgb()), if on { 1.0 } else { 0.38 }));
            p.text(pos2(r.center().x, r.bottom() + 12.0), Align2::CENTER_TOP, z.name(), text(13.5), if on { INK } else { INK3 });
        }
        for (t, r) in [(warm, &rw), (hot, &rh)] {
            let hover = r.hovered() || r.dragged();
            let c = pos2(x(t), band.center().y);
            p.circle(c, if hover { 11.5 } else { 10.0 }, INK, Stroke::new(3.0, BG));
            number(p, pos2(c.x, band.bottom() + 11.0), Align2::CENTER_TOP, &dec(t, 0), 15.0, INK2);
            focus_ring(ui, r, Rect::from_center_size(c, vec2(22.0, 22.0)), 11.0);
        }
        if let Some(t) = self.s.cpu_temp {
            let t = self.ease("luz-temp", t);
            let p = ui.painter();
            let q = pos2(x(t), band.top() - 4.0);
            p.add(Shape::convex_polygon(vec![q, q + vec2(-6.0, -8.0), q + vec2(6.0, -8.0)], INK, Stroke::NONE));
            number(p, q - vec2(0.0, 10.0), Align2::CENTER_BOTTOM, &format!("{} °C", dec(t, 0)), 17.0, INK);
        }
    }
}

fn label(ui: &mut Ui, s: &str, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, s, bold(14.0), INK2);
}

/// Muestras listas para usar y, debajo, tono y saturación libres.
fn picker(ui: &mut Ui, color: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        for (c, name) in SWATCHES {
            let (r, resp) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::click());
            let on = *color == c;
            let p = ui.painter();
            if on {
                p.circle_stroke(r.center(), 20.0, Stroke::new(2.0, INK));
            }
            p.circle_filled(r.center(), if on || !resp.hovered() { 15.0 } else { 17.0 }, rgb(c));
            focus_ring(ui, &resp, r.shrink(3.0), 20.0);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *color = c;
            }
        }
    });
    ui.add_space(12.0);
    let h = Hsva::from_srgb(*color);
    // El blanco no tiene tono: se recuerda el último para que el control no salte a rojo.
    let key = ui.scope_id().with("tono");
    let hue = if h.s > 0.02 { h.h } else { ui.data(|d| d.get_temp(key)).unwrap_or(0.55) };
    let mut set = |h: f32, s: f32| *color = Hsva::new(h, s, 1.0, 1.0).to_srgb();
    ui.horizontal(|ui| {
        label(ui, "Tono", 70.0);
        if let Some(v) = gradient(ui, "Tono", hue, |t| Hsva::new(t, 1.0, 1.0, 1.0).into()) {
            ui.data_mut(|d| d.insert_temp(key, v));
            set(v, if h.s > 0.02 { h.s } else { 1.0 });
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        label(ui, "Intensidad", 70.0);
        if let Some(v) = gradient(ui, "Intensidad", h.s, |t| Hsva::new(hue, t, 1.0, 1.0).into()) {
            ui.data_mut(|d| d.insert_temp(key, hue));
            set(hue, v);
        }
    });
}

/// Deslizador de 0 a 1 sobre un degradado. Devuelve el valor nuevo si se movió.
fn gradient(ui: &mut Ui, id: &str, v: f32, color: impl Fn(f32) -> Color32) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(vec2(380.0, 28.0), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::click_and_drag());
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width() - 20.0, 12.0));
    let mut out = None;
    if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
        out = Some(((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
    }
    if r.has_focus() {
        own_arrows(ui, &r);
        let d = ui.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
        if d != 0 {
            out = Some((v + d as f32 * 0.02).clamp(0.0, 1.0));
        }
    }
    let p = ui.painter();
    const N: u32 = 48;
    let mut m = Mesh::default();
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let (x, c) = (bar.left() + bar.width() * t, color(t));
        m.colored_vertex(pos2(x, bar.top()), c);
        m.colored_vertex(pos2(x, bar.bottom()), c);
        if i > 0 {
            let k = i * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.circle_filled(bar.left_center(), 6.0, color(0.0));
    p.circle_filled(bar.right_center(), 6.0, color(1.0));
    p.add(Shape::mesh(m));
    let now = out.unwrap_or(v).min(0.999);
    let hot = r.hovered() || r.dragged();
    let c = pos2(bar.left() + bar.width() * now, bar.center().y);
    p.circle(c, if hot { 11.0 } else { 9.5 }, color(now), Stroke::new(3.0, INK));
    focus_ring(ui, &r, rect, 8.0);
    r.widget_info(|| egui::WidgetInfo::slider(true, now as f64, id));
    r.on_hover_cursor(CursorIcon::ResizeHorizontal);
    out.map(|v| v.min(0.999))
}
