//! Página de ventiladores: perfiles, rotores y editor del ventilador elegido.

use super::*;
use crate::config::{Mode, Profile, eval};
use crate::engine::{Access, Cmd, FanView};
use crate::win;
use egui::{PointerButton, Shape, Stroke};

const EDITOR: f32 = 286.0;
const T_MIN: f32 = 20.0;
const T_MAX: f32 = 100.0;

fn describe(p: Profile) -> &'static str {
    match p {
        Profile::Bios => "La placa y la tarjeta deciden. Brisa solo observa.",
        Profile::Quiet => "Lo más bajo posible sin pasar calor.",
        Profile::Balanced => "Sube con suavidad cuando hace falta.",
        Profile::Turbo => "Más aire desde temprano, para jugar o renderizar.",
        Profile::Max => "Todo al 100 %.",
        Profile::Custom => "Tus propios ajustes.",
    }
}

impl App {
    pub(super) fn fans_page(&mut self, ui: &mut Ui, rect: Rect) {
        let m = 32.0;
        let mut top = ui.new_child(
            UiBuilder::new()
                .id_salt("perfiles")
                .max_rect(Rect::from_min_size(rect.min + vec2(m, 22.0), vec2(rect.width() - 2.0 * m, 64.0))),
        );
        if let Some(p) = segmented(&mut top, "perfil", &win::PROFILES, Some(self.cfg.profile), 0.0, true) {
            self.cfg.profile = p;
            self.sh.set_config(&self.cfg);
        }
        ui.painter().text(
            rect.min + vec2(m + 2.0, 67.0),
            Align2::LEFT_TOP,
            describe(self.cfg.profile),
            text(14.0),
            INK3,
        );
        let temps = Rect::from_min_size(rect.min + vec2(m, 100.0), vec2(rect.width() - 2.0 * m, 58.0));
        self.temperatures(ui, temps);
        let mut y = temps.bottom() + 16.0;
        y += self.banner(ui, Rect::from_min_size(pos2(rect.left() + m, y), vec2(rect.width() - 2.0 * m, 52.0)));

        let fans: Vec<FanView> =
            self.s.fans.iter().filter(|f| f.connected || self.cfg.show_empty).cloned().collect();
        let deck = Rect::from_min_max(pos2(rect.left(), rect.bottom() - EDITOR), rect.max);
        let stage = Rect::from_min_max(pos2(rect.left() + m, y), pos2(rect.right() - m, deck.top() - 18.0));
        if fans.is_empty() {
            let msg = if self.s.access == Access::Starting { "Buscando ventiladores…" } else { "No hay ventiladores a la vista." };
            ui.painter().text(stage.center(), Align2::CENTER_CENTER, msg, text(15.0), INK3);
        }

        let w = (stage.width() / fans.len().max(1) as f32).min(250.0);
        let text_h = 78.0;
        let radius = ((stage.height() - text_h) * 0.5 - 8.0).min(w * 0.5 - 10.0).clamp(30.0, 104.0);
        let used = (radius * 2.0 + text_h).min(stage.height());
        let cy = stage.top() + (stage.height() - used) * 0.5 + radius;
        let mut notch = None;
        for (i, f) in fans.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(stage.left() + w * i as f32, cy - radius - 8.0), vec2(w, used + 12.0));
            self.fan_cell(ui, cell, f, pos2(cell.center().x, cy), radius);
            if f.id == self.selected {
                notch = Some(cell.center().x);
            }
        }

        ui.painter().rect_filled(deck, 0.0, SIDE);
        if let (Some(x), Some(f)) = (notch, fans.iter().find(|f| f.id == self.selected).cloned()) {
            // La muesca une el editor con el rotor al que pertenece.
            let x = ui.ctx().animate_value_with_time(Id::unique("muesca"), x, 0.16);
            ui.painter().add(Shape::convex_polygon(
                vec![pos2(x - 12.0, deck.top() + 1.0), pos2(x, deck.top() - 11.0), pos2(x + 12.0, deck.top() + 1.0)],
                SIDE,
                Stroke::NONE,
            ));
            self.editor(ui, deck.shrink2(vec2(m, 22.0)), &f);
        }

        let spinning = fans.iter().any(|f| f.rpm > 0);
        if spinning && self.animate {
            for f in &fans {
                // Velocidad aparente: crece con las RPM reales sin llegar a parpadear.
                let turns = 1.5 * (1.0 - (-(f.rpm as f32) / 1300.0).exp());
                let a = self.angles.entry(f.id.clone()).or_insert(0.4);
                *a = (*a + turns * std::f32::consts::TAU * self.dt) % std::f32::consts::TAU;
            }
            self.moving = true;
        }
    }

    /// Todas las temperaturas del equipo en una fila, cada una con su termómetro.
    fn temperatures(&mut self, ui: &mut Ui, r: Rect) {
        let temps = self.s.temps.clone();
        let w = r.width() / temps.len().max(1) as f32;
        let w = w.min(150.0);
        for (i, t) in temps.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w - 14.0, r.height()));
            let v = self.ease(("t", &t.name), t.now);
            // El CPU usa los mismos límites que las luces; el resto, los suyos.
            let cpu = t.name == "CPU" || t.name == "Núcleos CPU";
            let l = &self.cfg.lights;
            let color = if cpu { heat(t.now, l.warm, l.hot) } else { heat(t.now, t.limit * 0.78, t.limit * 0.93) };
            let resp = ui.interact(cell, ui.scope_id().with(("temp", i)), Sense::hover());
            let p = ui.painter();
            let label = if resp.hovered() {
                format!("{} a {} °C", dec(t.min, 0), dec(t.max, 0))
            } else {
                t.name.clone()
            };
            p.text(cell.left_top(), Align2::LEFT_TOP, label, text(13.0), if resp.hovered() { INK2 } else { INK3 });
            value(p, pos2(cell.left(), cell.top() + 46.0), &dec(v, 0), "°C", 24.0);
            let tube = Rect::from_min_size(pos2(cell.left(), cell.bottom() - 7.0), vec2(cell.width(), 4.0));
            bar(p, tube, (v - 20.0) / (t.limit - 20.0), color);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{} {} °C", t.name, dec(t.now, 0))));
        }
    }

    /// Aviso con su acción. Devuelve la altura que ocupa.
    fn banner(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let (msg, action): (String, Option<(&str, u8)>) = if self.s.emergency {
            (
                format!("Protección activa: el CPU pasó de {} °C y los ventiladores van al 100 %.", dec(self.cfg.guard_temp, 0)),
                None,
            )
        } else {
            match self.s.access {
                Access::NoAdmin => (
                    "Modo lectura: controlar los ventiladores necesita permiso de administrador.".into(),
                    Some(("Dar permiso", 0)),
                ),
                Access::NoDriver => (
                    "Falta el driver PawnIO para ver y controlar los ventiladores de la placa.".into(),
                    Some(("Descargar PawnIO", 1)),
                ),
                Access::NoChip => ("El chip de ventiladores de esta placa no es compatible. La gráfica sí se controla.".into(), None),
                Access::Busy => ("Otro programa tiene ocupado el chip de ventiladores.".into(), Some(("Reintentar", 2))),
                _ if self.s.blind => (
                    "No llega la temperatura del CPU, así que la BIOS lleva los ventiladores de la placa.".into(),
                    None,
                ),
                _ if self.s.conflict => (
                    "Otro programa, probablemente Armoury Crate, también está moviendo los ventiladores.".into(),
                    None,
                ),
                _ => return 0.0,
            }
        };
        let hot = self.s.emergency;
        ui.painter().rect_filled(r, 10.0, RAISED);
        let dot = pos2(r.left() + 20.0, r.center().y);
        ui.painter().circle_filled(dot, 5.0, if hot { ALERT } else { WARN });
        ui.painter().text(dot + vec2(16.0, 0.0), Align2::LEFT_CENTER, msg, text(14.5), INK);
        if let Some((label, kind)) = action {
            let mut u = ui.new_child(
                UiBuilder::new()
                    .id_salt("aviso")
                    .max_rect(r.shrink2(vec2(9.0, 9.0)))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            if button(&mut u, label, true).clicked() {
                match kind {
                    0 => {
                        win::RELAUNCH.store(true, Ordering::Release);
                        win::QUITTING.store(true, Ordering::Release);
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    1 => win::open("https://pawnio.eu/"),
                    _ => self.sh.send(Cmd::Retry),
                }
            }
            if kind == 1 {
                u.add_space(8.0);
                if button(&mut u, "Reintentar", false).clicked() {
                    self.sh.send(Cmd::Retry);
                }
            }
        }
        r.height() + 12.0
    }

    fn fan_cell(&mut self, ui: &mut Ui, cell: Rect, f: &FanView, c: Pos2, radius: f32) {
        let fc = self.cfg.effective(&f.id, f.role);
        let r = ui.interact(cell, ui.scope_id().with(("ventilador", &f.id)), Sense::click_and_drag());
        let selected = self.selected == f.id;
        if r.clicked() || r.drag_started() || r.gained_focus() {
            self.selected = f.id.clone();
            self.renaming = None;
        }
        let near = |p: Pos2| ((p - c).length() - radius).abs() < 18.0;
        if f.controllable && r.drag_started() && ui.input(|i| i.pointer.press_origin()).is_some_and(near) {
            self.drag = Some(Drag::Ring(f.id.clone()));
        }
        let dragging = self.drag == Some(Drag::Ring(f.id.clone()));
        if dragging {
            if let Some(p) = r.interact_pointer_pos() {
                let v = (arc_value(c, p) * 100.0).round().max(f.min);
                if fc.mode != Mode::Fixed || fc.fixed != v {
                    self.edit(&f.id, |x| {
                        x.mode = Mode::Fixed;
                        x.fixed = v;
                    });
                }
            }
            if r.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                self.drag = None;
            }
        }
        if r.has_focus() && f.controllable {
            own_arrows(ui, &r);
            let d = ui.input(|i| i.key_pressed(Key::ArrowUp) as i32 - i.key_pressed(Key::ArrowDown) as i32) as f32;
            if d != 0.0 {
                let v = (if fc.mode == Mode::Fixed { fc.fixed } else { f.duty } + d).round().clamp(f.min, 100.0);
                self.edit(&f.id, |x| {
                    x.mode = Mode::Fixed;
                    x.fixed = v;
                });
            }
        }

        let aim = if dragging || fc.mode == Mode::Fixed { fc.fixed.max(f.min) } else { f.duty };
        let duty = self.ease(("aro", &f.id), aim);
        let rpm = self.ease(("rpm", &f.id), f.rpm as f32);
        let angle = self.angles.get(&f.id).copied().unwrap_or(0.4);
        let over_ring = f.controllable && r.hover_pos().is_some_and(near);
        let p = ui.painter();

        let width = (radius * 0.085).clamp(4.0, 8.5);
        arc(p, c, radius, 0.0, 1.0, width, TRACK);
        if duty > 0.5 {
            arc(p, c, radius, 0.0, duty / 100.0, width, if f.rpm == 0 && !dragging { fade(AIR, 0.45) } else { AIR });
        }
        rotor(
            p,
            c,
            radius * 0.80,
            angle,
            f.role == Role::Pump,
            if f.rpm > 0 { 1.0 } else { 0.45 },
            if selected { AIR } else { TRACK },
        );
        if f.controllable {
            let h = c + egui::Vec2::angled(ARC_START + ARC_SPAN * duty / 100.0) * radius;
            let grow = if dragging { 1.5 } else if over_ring { 1.25 } else { 1.0 };
            p.circle(h, width * 1.05 * grow, INK, Stroke::new(3.0, BG));
        }
        number(p, pos2(c.x, c.y + radius * 0.93), Align2::CENTER_CENTER, &format!("{} %", dec(duty, 0)), 17.0, INK2);

        let y = c.y + radius + 14.0;
        let num = dec(rpm.round(), 0);
        let g = p.layout_no_wrap("rpm".into(), text(14.0), INK2);
        let n = number(p, pos2(c.x - g.size().x * 0.5 - 2.0, y), Align2::CENTER_TOP, &num, 30.0, INK);
        p.galley(pos2(n.right() + 5.0, n.bottom() - g.size().y - 4.0), g, INK2);
        p.text(
            pos2(c.x, y + 34.0),
            Align2::CENTER_TOP,
            self.name_of(&f.id),
            bold(15.0),
            if selected { INK } else { INK2 },
        );
        let state = match fc.mode {
            _ if !f.connected => "Sin señal".into(),
            Mode::Bios if f.role == Role::Gpu => "Automático".into(),
            Mode::Bios => "Según la BIOS".into(),
            Mode::Fixed => "Velocidad fija".into(),
            Mode::Curve if f.role == Role::Gpu && f.rpm == 0 => "En reposo, fría".into(),
            Mode::Curve => match f.temp {
                Some(t) => format!("Curva a {} °C", dec(t, 0)),
                None => "Curva".into(),
            },
        };
        p.text(pos2(c.x, y + 54.0), Align2::CENTER_TOP, state, text(13.0), INK3);
        focus_ring(ui, &r, cell.shrink(4.0), 14.0);
        let name = self.name_of(&f.id);
        r.widget_info(|| egui::WidgetInfo::slider(f.controllable, f.duty as f64, &name));
        if over_ring || dragging {
            r.on_hover_cursor(if dragging { CursorIcon::Grabbing } else { CursorIcon::Grab });
        } else {
            r.on_hover_cursor(CursorIcon::PointingHand);
        }
    }

    // ------------------------------------------------------------ editor

    fn editor(&mut self, ui: &mut Ui, rect: Rect, f: &FanView) {
        let left = Rect::from_min_size(rect.min, vec2(296.0, rect.height()));
        let right = Rect::from_min_max(pos2(left.right() + 28.0, rect.top()), rect.max);
        let fc = self.cfg.effective(&f.id, f.role);
        let mut u = ui.new_child(UiBuilder::new().id_salt("editor").max_rect(left));
        let u = &mut u;

        if let Some(mut t) = self.renaming.take() {
            let e = u.add(
                egui::TextEdit::singleline(&mut t).font(bold(20.0)).desired_width(250.0).char_limit(22).margin(vec2(8.0, 3.0)),
            );
            if e.lost_focus() {
                let t = t.trim();
                if !u.input(|i| i.key_pressed(Key::Escape)) {
                    if t.is_empty() {
                        self.cfg.names.remove(&f.id);
                    } else {
                        self.cfg.names.insert(f.id.clone(), t.into());
                    }
                    self.sh.set_config(&self.cfg);
                }
            } else {
                e.request_focus();
                self.renaming = Some(t);
            }
        } else {
            let name = self.name_of(&f.id);
            let g = u.painter().layout_no_wrap(name.clone(), bold(20.0), INK);
            let (r, resp) = u.allocate_exact_size(vec2(g.size().x + 84.0, 30.0), Sense::click());
            let end = r.left() + g.size().x;
            u.painter().galley(pos2(r.left(), r.top() + 2.0), g, INK);
            u.painter().text(
                pos2(end + 12.0, r.top() + 8.0),
                Align2::LEFT_TOP,
                "Renombrar",
                text(13.0),
                if resp.hovered() { AIR } else { INK3 },
            );
            if resp.on_hover_cursor(CursorIcon::Text).clicked() {
                self.renaming = Some(name);
            }
        }
        u.add_space(14.0);

        let auto = if f.role == Role::Gpu { "Automático" } else { "BIOS" };
        let modes = [(Mode::Bios, auto), (Mode::Fixed, "Fija"), (Mode::Curve, "Curva")];
        if let Some(m) = segmented(u, "modo", &modes, Some(fc.mode), 84.0, f.controllable) {
            let now = f.duty.max(f.min).round();
            self.edit(&f.id, |x| {
                // Al fijar la velocidad se parte de la actual, sin saltos de ruido.
                if m == Mode::Fixed {
                    x.fixed = now;
                }
                x.mode = m;
            });
        }
        if fc.mode == Mode::Curve {
            u.add_space(16.0);
            let (r, _) = u.allocate_exact_size(vec2(280.0, 20.0), Sense::hover());
            u.painter().text(r.left_top(), Align2::LEFT_TOP, "Reacciona a la temperatura de", text(13.5), INK3);
            let src = [(Source::Cpu, "CPU"), (Source::Gpu, "GPU"), (Source::Board, "Placa"), (Source::Hottest, "La mayor")];
            if let Some(s) = segmented(u, "sensor", &src, Some(fc.source), 0.0, f.controllable) {
                self.edit(&f.id, |x| x.source = s);
            }
        }
        if f.controllable {
            let r = Rect::from_min_size(pos2(left.left(), left.bottom() - 34.0), vec2(290.0, 34.0));
            let mut b = u.new_child(UiBuilder::new().id_salt("probar").max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Min)));
            if button(&mut b, "Probar al 100 %", false).clicked() {
                self.sh.send(Cmd::Identify(f.id.clone()));
            }
            b.add_space(12.0);
            let (r, _) = b.allocate_exact_size(vec2(100.0, 34.0), Sense::hover());
            b.painter().text(r.left_center(), Align2::LEFT_CENTER, "Durante 5 segundos", text(13.0), INK3);
        }

        match fc.mode {
            Mode::Curve => self.curve(ui, right, f, &fc),
            Mode::Fixed => self.fixed(ui, right, f, &fc),
            Mode::Bios => {
                let who = if f.role == Role::Gpu { "La tarjeta gráfica" } else { "La BIOS" };
                let p = ui.painter();
                let c = pos2(right.left(), right.center().y - 24.0);
                p.text(c, Align2::LEFT_CENTER, format!("{who} decide la velocidad."), bold(18.0), INK);
                let hint = if f.role == Role::Pump {
                    "Es lo recomendado para la bomba: así mantiene su caudal."
                } else {
                    "Arrastra el aro del ventilador, o elige Fija o Curva para controlarlo tú."
                };
                p.text(c + vec2(0.0, 28.0), Align2::LEFT_CENTER, hint, text(14.5), INK2);
            }
        }
    }

    fn fixed(&mut self, ui: &mut Ui, rect: Rect, f: &FanView, fc: &FanCfg) {
        let y = rect.center().y - 46.0;
        value(ui.painter(), pos2(rect.left() + 8.0, y + 48.0), &dec(fc.fixed.max(f.min), 0), "%", 56.0);
        let mut u = ui.new_child(
            UiBuilder::new().id_salt("fija").max_rect(Rect::from_min_size(pos2(rect.left(), y + 56.0), vec2(rect.width(), 30.0))),
        );
        let mut v = fc.fixed.max(f.min);
        if slider(&mut u, "velocidad", &mut v, f.min..=100.0, rect.width().min(560.0), None, f.controllable).changed() {
            self.edit(&f.id, |x| x.fixed = v);
        }
        let note = match f.role {
            Role::Pump => format!("Mínimo {} %: por debajo, la bomba no mueve suficiente líquido.", dec(f.min, 0)),
            Role::Cpu => format!("Mínimo {} % para que el procesador nunca se quede sin aire.", dec(f.min, 0)),
            Role::Gpu => "Por debajo de 30 % la tarjeta toma el control y puede detener los ventiladores.".into(),
            Role::Chassis => "Algunos ventiladores se detienen por debajo de 20–25 %.".into(),
        };
        ui.painter().text(pos2(rect.left() + 10.0, y + 94.0), Align2::LEFT_TOP, note, text(13.5), INK3);
    }

    fn curve(&mut self, ui: &mut Ui, rect: Rect, f: &FanView, fc: &FanCfg) {
        let plot = Rect::from_min_max(rect.min + vec2(44.0, 8.0), rect.max - vec2(8.0, 24.0));
        let to = |t: f32, v: f32| {
            pos2(
                plot.left() + (t - T_MIN) / (T_MAX - T_MIN) * plot.width(),
                plot.bottom() - v / 100.0 * plot.height(),
            )
        };
        let from = |p: Pos2| {
            [
                (T_MIN + (p.x - plot.left()) / plot.width() * (T_MAX - T_MIN)).clamp(T_MIN, T_MAX).round(),
                ((plot.bottom() - p.y) / plot.height() * 100.0).clamp(0.0, 100.0).round(),
            ]
        };
        let r = ui.interact(plot.expand(10.0), ui.scope_id().with("curva"), Sense::click_and_drag());
        let mut curve = fc.curve.clone();
        let hit = |c: &[[f32; 2]], p: Pos2| {
            c.iter()
                .enumerate()
                .map(|(i, q)| (i, (to(q[0], q[1]) - p).length()))
                .filter(|x| x.1 < 16.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0)
        };
        let mut changed = false;
        if f.controllable {
            if r.drag_started_by(PointerButton::Primary)
                && let Some(i) = ui.input(|i| i.pointer.press_origin()).and_then(|p| hit(&curve, p))
            {
                self.drag = Some(Drag::Point(i));
            }
            if let (Some(Drag::Point(i)), Some(p)) = (self.drag.clone(), r.interact_pointer_pos())
                && i < curve.len()
            {
                let mut q = from(p);
                // Cada punto queda entre sus vecinos: la curva nunca baja al calentarse.
                let (lo, vlo) = if i > 0 { (curve[i - 1][0] + 2.0, curve[i - 1][1]) } else { (T_MIN, 0.0) };
                let (hi, vhi) = curve.get(i + 1).map_or((T_MAX, 100.0), |n| (n[0] - 2.0, n[1]));
                q = [q[0].clamp(lo.min(hi), hi.max(lo)), q[1].clamp(vlo, vhi)];
                changed = curve[i] != q;
                curve[i] = q;
            }
            if r.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                self.drag = None;
            }
            if r.double_clicked()
                && curve.len() < 8
                && let Some(p) = r.interact_pointer_pos()
                && hit(&curve, p).is_none()
            {
                let t = from(p)[0];
                let k = curve.iter().position(|q| q[0] > t).unwrap_or(curve.len());
                let free = |j: Option<usize>| j.and_then(|j| curve.get(j)).is_none_or(|q| (q[0] - t).abs() >= 2.0);
                if free(k.checked_sub(1)) && free(Some(k)) {
                    let v = eval(&curve, t).round();
                    curve.insert(k, [t, v]);
                    changed = true;
                }
            }
            if r.secondary_clicked()
                && curve.len() > 2
                && let Some(i) = r.interact_pointer_pos().and_then(|p| hit(&curve, p))
            {
                curve.remove(i);
                changed = true;
            }
        }
        if changed {
            let c = curve.clone();
            self.edit(&f.id, |x| x.curve = c);
        }

        let p = ui.painter();
        for v in [0.0, 25.0, 50.0, 75.0, 100.0] {
            let y = to(0.0, v).y;
            p.hline(plot.x_range(), y, Stroke::new(1.0, LINE));
            if v != 25.0 && v != 75.0 {
                p.text(pos2(plot.left() - 10.0, y), Align2::RIGHT_CENTER, format!("{v:.0} %"), text(12.5), INK3);
            }
        }
        for t in [20, 40, 60, 80, 100] {
            let q = to(t as f32, 0.0);
            p.text(q + vec2(0.0, 7.0), Align2::CENTER_TOP, format!("{t} °C"), text(12.5), INK3);
        }
        let mut line = vec![to(T_MIN, curve[0][1])];
        line.extend(curve.iter().map(|q| to(q[0], q[1])));
        line.push(to(T_MAX, curve[curve.len() - 1][1]));
        for w in line.windows(2) {
            if w[1].x > w[0].x {
                p.add(Shape::convex_polygon(
                    vec![w[0], w[1], pos2(w[1].x, plot.bottom()), pos2(w[0].x, plot.bottom())],
                    fade(AIR_LINE, 0.13),
                    Stroke::NONE,
                ));
            }
        }
        p.line(line, Stroke::new(2.5, AIR_LINE));
        if f.min > 0.0 {
            let y = to(0.0, f.min).y;
            p.add(Shape::dashed_line(&[pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, INK3), 4.0, 5.0));
            p.text(pos2(plot.right(), y - 3.0), Align2::RIGHT_BOTTOM, "mínimo seguro", text(12.5), INK3);
        }
        let active = match self.drag {
            Some(Drag::Point(i)) => Some(i),
            _ => r.hover_pos().and_then(|h| hit(&curve, h)),
        };
        let mut reading = None;
        if let Some(t) = f.temp {
            let t = self.ease(("temp", &f.id), t);
            let p = ui.painter();
            let q = to(t.clamp(T_MIN, T_MAX), eval(&curve, t).max(f.min));
            p.vline(q.x, q.y..=plot.bottom(), Stroke::new(2.0, HEAT));
            p.circle(q, 5.0, HEAT, Stroke::new(2.0, SIDE));
            if active.is_none() {
                let target = f.target.unwrap_or(f.duty);
                let name = source_name(fc.source);
                reading = Some((q, format!("{} %", dec(target, 0)), format!("{} °C, {name}", dec(t, 0))));
            }
        }
        let p = ui.painter();
        for (i, q) in curve.iter().enumerate() {
            let hot = active == Some(i);
            p.circle(to(q[0], q[1]), if hot { 8.5 } else { 6.5 }, INK, Stroke::new(3.0, AIR_LINE));
        }
        // Encima de los puntos, para que ninguno tape la lectura.
        if let Some((q, strong, weak)) = reading {
            tip(p, plot, q, &strong, &weak);
        }
        if let Some(i) = active.filter(|i| *i < curve.len()) {
            let q = curve[i];
            tip(p, plot, to(q[0], q[1]), &format!("{:.0} %", q[1]), &format!("a {:.0} °C", q[0]));
            ui.ctx().set_cursor_icon(if self.drag.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        } else if f.controllable && r.hovered() {
            p.text(
                plot.left_top() + vec2(10.0, 4.0),
                Align2::LEFT_TOP,
                "Doble clic agrega un punto, clic derecho lo quita",
                text(12.5),
                INK3,
            );
        }
    }
}
