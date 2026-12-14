//! Controles y gráficos propios, pintados directamente con el `Painter` de egui.

use super::theme::*;
use egui::{
    self, Align2, Color32, CursorIcon, Id, Key, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

/// Miles con espacio fino y coma decimal, como se escribe en español.
pub fn dec(v: f32, digits: usize) -> String {
    let s = format!("{:.*}", digits, v.abs());
    let (int, frac) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    if v < 0.0 && s.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        out.push('-');
    }
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) && int.len() > 4 {
            out.push(' ');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push(',');
        out.push_str(f);
    }
    out
}

pub fn bytes(b: u64) -> String {
    let gb = b as f32 / 1073741824.0;
    if gb >= 1000.0 {
        format!("{} TB", dec(gb / 1024.0, 2))
    } else if gb >= 100.0 {
        format!("{} GB", dec(gb, 0))
    } else if gb >= 1.0 {
        format!("{} GB", dec(gb, 1))
    } else {
        format!("{} MB", dec(b as f32 / 1048576.0, 0))
    }
}

pub fn rate(b: f32) -> String {
    if b >= 1e9 {
        format!("{} GB/s", dec(b / 1e9, 2))
    } else if b >= 1e6 {
        format!("{} MB/s", dec(b / 1e6, if b < 1e7 { 1 } else { 0 }))
    } else {
        format!("{} KB/s", dec(b / 1e3, 0))
    }
}

/// Número con cifras de ancho fijo: no «baila» al actualizarse cada segundo.
pub fn number(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, color: Color32) -> Rect {
    let font = num(size);
    let widths: Vec<f32> = p.fonts_mut(|f| {
        let digit = f.glyph_width(&font, '4');
        s.chars().map(|c| if c.is_ascii_digit() { digit } else { f.glyph_width(&font, c) }).collect()
    });
    let w: f32 = widths.iter().sum();
    let h = p.fonts_mut(|f| f.row_height(&font));
    let r = align.anchor_size(pos, vec2(w, h));
    let mut x = r.left();
    for (c, cw) in s.chars().zip(widths) {
        p.text(pos2(x + cw * 0.5, r.top()), Align2::CENTER_TOP, c, font.clone(), color);
        x += cw;
    }
    r
}

/// Valor con su unidad más pequeña al lado, alineados por la base.
pub fn value(p: &Painter, left_bottom: Pos2, v: &str, unit: &str, size: f32) -> Rect {
    let r = number(p, left_bottom, Align2::LEFT_BOTTOM, v, size, INK);
    if unit.is_empty() {
        return r;
    }
    let u = p.text(
        pos2(r.right() + size * 0.14, r.bottom() - size * 0.1),
        Align2::LEFT_BOTTOM,
        unit,
        text((size * 0.5).max(13.0)),
        INK2,
    );
    r.union(u)
}

/// Mientras el control tiene el foco, las flechas cambian su valor en vez de saltar a otro.
pub fn own_arrows(ui: &Ui, r: &Response) {
    let f = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(r.id, f));
}

pub fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(1.5, AIR), StrokeKind::Outside);
    }
}

pub fn button(ui: &mut Ui, label: &str, primary: bool) -> Response {
    let g = ui.painter().layout_no_wrap(label.into(), bold(14.0), if primary { SIDE } else { INK });
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 34.0), Sense::click());
    let fill = match (primary, r.hovered()) {
        (true, false) => AIR,
        (true, true) => mix(AIR, Color32::WHITE, 0.25),
        (false, false) => RAISED,
        (false, true) => HOVER,
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().galley(rect.center() - g.size() * 0.5, g, INK);
    focus_ring(ui, &r, rect, 8.0);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Selector de opciones excluyentes. Devuelve la opción pulsada.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    options: &[(T, &str)],
    current: Option<T>,
    cell_min: f32,
    enabled: bool,
) -> Option<T> {
    let h = 36.0;
    let font = bold(14.0);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, s)| (ui.painter().layout_no_wrap((*s).into(), font.clone(), INK).size().x + 26.0).max(cell_min))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    ui.painter().rect_filled(rect, 10.0, SIDE);
    let mut x = rect.left() + 3.0;
    let mut out = None;
    let mut cells = Vec::new();
    for w in widths {
        cells.push(Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(w, h - 6.0)));
        x += w;
    }
    // La pastilla activa se desliza hasta su sitio: muestra de dónde a dónde cambió.
    let active = options.iter().position(|o| Some(o.0) == current);
    if let Some(a) = active {
        let key = Id::unique((id, "pastilla"));
        let l = ui.ctx().animate_value_with_time(key, cells[a].left() - rect.left(), 0.14);
        let w = ui.ctx().animate_value_with_time(key.with("w"), cells[a].width(), 0.14);
        let pill = Rect::from_min_size(pos2(rect.left() + l, cells[a].top()), vec2(w, cells[a].height()));
        ui.painter().rect_filled(pill, 8.0, if enabled { NICKEL } else { TRACK });
    }
    for (i, (v, label)) in options.iter().enumerate() {
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let r = ui.interact(cells[i], ui.scope_id().with((id, i)), sense);
        let on = active == Some(i);
        let col = match (on, enabled) {
            (true, true) => SIDE,
            (_, false) => INK3,
            _ if r.hovered() => INK,
            _ => INK2,
        };
        ui.painter().text(cells[i].center(), Align2::CENTER_CENTER, label, font.clone(), col);
        focus_ring(ui, &r, cells[i], 8.0);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, *label));
        if r.on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
            out = Some(*v);
        }
    }
    out
}

/// Deslizador. `mark` señala un valor de referencia (por ejemplo, el de fábrica).
pub fn slider(
    ui: &mut Ui,
    id: &str,
    v: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
    mark: Option<f32>,
    enabled: bool,
) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    let rect = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover()).0;
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let mut r = ui.interact(rect, ui.scope_id().with(id), sense);
    let (a, b) = (rect.left() + 10.0, rect.right() - 10.0);
    if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
        let n = (lo + ((p.x - a) / (b - a)).clamp(0.0, 1.0) * (hi - lo)).round();
        if n != *v {
            *v = n;
            r.mark_changed();
        }
    }
    if r.has_focus() {
        own_arrows(ui, &r);
        let d = ui.input(|i| {
            (i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32) as f32
                + 10.0 * (i.key_pressed(Key::PageUp) as i32 - i.key_pressed(Key::PageDown) as i32) as f32
        });
        if d != 0.0 {
            *v = (*v + d).clamp(lo, hi);
            r.mark_changed();
        }
    }
    let x = |val: f32| a + (val.clamp(lo, hi) - lo) / (hi - lo) * (b - a);
    let y = rect.center().y;
    let p = ui.painter();
    p.rect_filled(Rect::from_min_max(pos2(a, y - 2.5), pos2(b, y + 2.5)), 2.5, TRACK);
    let col = if enabled { AIR } else { INK3 };
    p.rect_filled(Rect::from_min_max(pos2(a, y - 2.5), pos2(x(*v), y + 2.5)), 2.5, col);
    if let Some(m) = mark {
        p.line_segment([pos2(x(m), y - 9.0), pos2(x(m), y - 5.0)], Stroke::new(1.5, INK3));
    }
    let hot = r.hovered() || r.dragged();
    p.circle(pos2(x(*v), y), if hot { 9.5 } else { 8.0 }, if enabled { INK } else { INK3 }, Stroke::new(3.0, BG));
    focus_ring(ui, &r, rect, 8.0);
    r.widget_info(|| egui::WidgetInfo::slider(enabled, *v as f64, id));
    if enabled { r.on_hover_cursor(CursorIcon::ResizeHorizontal) } else { r }
}

/// Fila de ajuste con interruptor. Devuelve `true` si cambió.
pub fn toggle_row(ui: &mut Ui, on: &mut bool, title: &str, detail: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.rect_filled(rect.expand2(vec2(10.0, 0.0)), 8.0, fade(RAISED, 0.6));
    }
    p.text(rect.left_top() + vec2(0.0, 10.0), Align2::LEFT_TOP, title, bold(15.0), INK);
    p.text(rect.left_top() + vec2(0.0, 31.0), Align2::LEFT_TOP, detail, text(13.5), INK3);
    let t = ui.ctx().animate_bool_with_time(r.id, *on, 0.12);
    let sw = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), vec2(42.0, 24.0));
    p.rect_filled(sw, 12.0, mix(TRACK, AIR, t));
    p.circle_filled(pos2(egui::lerp(sw.left() + 12.0..=sw.right() - 12.0, t), sw.center().y), 9.0, mix(INK2, SIDE, t));
    focus_ring(ui, &r, rect.expand2(vec2(8.0, 0.0)), 8.0);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, title));
    let clicked = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
    if clicked {
        *on = !*on;
    }
    clicked
}

/// Barra horizontal de proporción.
pub fn bar(p: &Painter, rect: Rect, k: f32, color: Color32) {
    let r = rect.height() * 0.5;
    p.rect_filled(rect, r, TRACK);
    let w = rect.width() * k.clamp(0.0, 1.0);
    if w > 0.5 {
        p.rect_filled(Rect::from_min_size(rect.min, vec2(w.max(rect.height()), rect.height())), r, color);
    }
}

fn area(p: &Painter, rect: Rect, pts: &[Pos2], color: Color32, alpha: f32) {
    let mut m = Mesh::default();
    for q in pts {
        let k = (rect.bottom() - q.y) / rect.height().max(1.0);
        m.colored_vertex(*q, fade(color, alpha * (0.25 + 0.75 * k)));
        m.colored_vertex(pos2(q.x, rect.bottom()), fade(color, 0.0));
    }
    for i in 0..pts.len().saturating_sub(1) as u32 {
        m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        m.add_triangle(i * 2 + 1, i * 2 + 2, i * 2 + 3);
    }
    p.add(Shape::mesh(m));
}

fn plot_points(rect: Rect, data: &[f32], max: f32) -> Vec<Pos2> {
    let n = crate::engine::HISTORY as f32 - 1.0;
    let off = n - (data.len() as f32 - 1.0);
    data.iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + (off + i as f32) / n * rect.width(),
                rect.bottom() - (v / max).clamp(0.0, 1.0) * rect.height(),
            )
        })
        .collect()
}

pub fn spark(p: &Painter, rect: Rect, data: &[f32], max: f32, color: Color32) {
    let k = data.len().saturating_sub(60);
    let n = 59.0;
    let d = &data[k..];
    let off = n - (d.len() as f32 - 1.0);
    let pts: Vec<Pos2> = d
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + (off + i as f32) / n * rect.width(),
                rect.bottom() - (v / max).clamp(0.0, 1.0) * rect.height(),
            )
        })
        .collect();
    if pts.len() > 1 {
        area(p, rect, &pts, color, 0.30);
        p.line(pts, Stroke::new(1.5, color));
    }
}

/// Historial con rejilla discreta y lectura al pasar el cursor.
#[allow(clippy::too_many_arguments)]
pub fn history(
    ui: &mut Ui,
    id: &str,
    title: &str,
    size: Vec2,
    data: &[f32],
    max: f32,
    color: Color32,
    secs: f32,
    fmt: &dyn Fn(f32) -> String,
) {
    let (full, r) = ui.allocate_exact_size(size, Sense::hover());
    let r = r.union(ui.interact(full, ui.scope_id().with(id), Sense::hover()));
    let p = ui.painter();
    p.text(full.left_top(), Align2::LEFT_TOP, title, bold(14.0), INK2);
    p.text(full.right_top(), Align2::RIGHT_TOP, fmt(max), text(12.5), INK3);
    let rect = Rect::from_min_max(full.left_top() + vec2(0.0, 24.0), full.right_bottom());
    for k in 0..=2 {
        let y = rect.top() + rect.height() * k as f32 / 2.0;
        p.hline(rect.x_range(), y, Stroke::new(1.0, LINE));
    }
    // Un sensor ausente llega como ceros: se dice, en vez de dibujar una línea plana falsa.
    if color == HEAT && data.iter().all(|v| *v <= 0.0) {
        p.text(rect.center(), Align2::CENTER_CENTER, "Sin lectura del sensor", text(13.5), INK3);
        return;
    }
    let pts = plot_points(rect, data, max);
    if pts.len() > 1 {
        area(p, rect, &pts, color, 0.28);
        p.line(pts.clone(), Stroke::new(2.0, color));
    }
    if let (Some(h), false) = (r.hover_pos(), pts.is_empty()) {
        let i = pts
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1.x - h.x).abs().total_cmp(&(b.1.x - h.x).abs()))
            .map_or(0, |x| x.0);
        let q = pts[i];
        p.vline(q.x, rect.y_range(), Stroke::new(1.0, INK3));
        p.circle(q, 4.5, color, Stroke::new(2.0, BG));
        let ago = (data.len() - 1 - i) as f32 * secs;
        let when = if ago < 1.0 { "ahora".into() } else { format!("hace {ago:.0} s") };
        tip(p, rect, q, &fmt(data[i]), &when);
    }
}

/// Etiqueta de lectura junto a un punto, sin salirse de `bounds`.
pub fn tip(p: &Painter, bounds: Rect, at: Pos2, strong: &str, weak: &str) {
    let a = p.layout_no_wrap(strong.into(), num(16.0), INK);
    let b = p.layout_no_wrap(weak.into(), text(12.5), INK2);
    let size = vec2(a.size().x.max(b.size().x) + 20.0, a.size().y + b.size().y + 10.0);
    let mut pos = at + vec2(12.0, -size.y - 8.0);
    if pos.x + size.x > bounds.right() {
        pos.x = at.x - 12.0 - size.x;
    }
    pos.y = pos.y.clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top()));
    let rect = Rect::from_min_size(pos, size);
    p.rect(rect, 7.0, SIDE, Stroke::new(1.0, TRACK), StrokeKind::Inside);
    let h = a.size().y;
    p.galley(rect.min + vec2(10.0, 4.0), a, INK);
    p.galley(rect.min + vec2(10.0, 4.0 + h), b, INK2);
}

// ---------------------------------------------------------------- rotor

/// Arco de medidor: 270° con la abertura abajo.
pub const ARC_START: f32 = PI * 0.75;
pub const ARC_SPAN: f32 = PI * 1.5;

pub fn arc(p: &Painter, c: Pos2, r: f32, from: f32, to: f32, width: f32, color: Color32) {
    let (a0, a1) = (ARC_START + ARC_SPAN * from, ARC_START + ARC_SPAN * to);
    let n = (((a1 - a0).abs() * r / 4.0) as usize).clamp(2, 96);
    let pts: Vec<Pos2> =
        (0..=n).map(|i| c + Vec2::angled(a0 + (a1 - a0) * i as f32 / n as f32) * r).collect();
    let (s, e) = (pts[0], pts[n]);
    p.line(pts, Stroke::new(width, color));
    p.circle_filled(s, width * 0.5, color);
    p.circle_filled(e, width * 0.5, color);
}

/// Convierte la posición del puntero en 0..1 sobre el arco (fuera del arco, el extremo más cercano).
pub fn arc_value(c: Pos2, at: Pos2) -> f32 {
    let a = ((at - c).angle() - ARC_START).rem_euclid(TAU);
    if a <= ARC_SPAN {
        a / ARC_SPAN
    } else if a < ARC_SPAN + (TAU - ARC_SPAN) * 0.5 {
        1.0
    } else {
        0.0
    }
}

/// Ventilador de 7 palas curvas, o rodete de 5 álabes si es una bomba.
pub fn rotor(p: &Painter, c: Pos2, r: f32, angle: f32, pump: bool, dim: f32, hub: Color32) {
    let (n, sweep, fill, r0) = if pump { (5, -1.5, 0.30, 0.26) } else { (7, 1.05, 0.66, 0.24) };
    let feather = 0.9 / p.pixels_per_point().max(1.0) + 0.25;
    const K: usize = 9;
    let mut m = Mesh::default();
    for b in 0..n {
        let base = angle + b as f32 / n as f32 * TAU;
        let start = m.vertices.len() as u32;
        for k in 0..=K + 1 {
            let t = k.min(K) as f32 / K as f32;
            let edge = k == K + 1;
            let rr = r * (r0 + (1.0 - r0) * t) + if edge { feather } else { 0.0 };
            let lead = base + sweep * t;
            let width = TAU / n as f32 * fill * if pump { 1.0 - 0.45 * t } else { 0.72 + 0.28 * t };
            let fa = feather / rr;
            // La luz viene de arriba a la izquierda: cada pala se aclara al pasar por ahí.
            let light = 0.5 + 0.5 * (lead - PI * 1.25).cos();
            let front = fade(NICKEL, dim * (0.52 + 0.34 * light));
            let back = fade(NICKEL, dim * (0.16 + 0.16 * light));
            let z = if edge { 0.0 } else { 1.0 };
            for (a, col) in [
                (lead + fa, fade(front, 0.0)),
                (lead, fade(front, z)),
                (lead - width, fade(back, z)),
                (lead - width - fa, fade(back, 0.0)),
            ] {
                m.colored_vertex(c + Vec2::angled(a) * rr, col);
            }
        }
        for k in 0..=K as u32 {
            for j in 0..3 {
                let i = start + k * 4 + j;
                m.add_triangle(i, i + 1, i + 4);
                m.add_triangle(i + 1, i + 4, i + 5);
            }
        }
    }
    p.add(Shape::mesh(m));
    p.circle_filled(c, r * (r0 + 0.05), BG);
    p.circle_filled(c, r * (r0 - 0.03), hub);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, PointerButton, RawInput};

    /// Simula el ratón sobre un deslizador dentro de la misma estructura que usan las páginas.
    fn play(events: Vec<Vec<Event>>) -> (f32, u32) {
        let ctx = Context::default();
        super::super::theme::install(&ctx);
        let (mut v, mut changes) = (100.0f32, 0);
        for (i, ev) in events.into_iter().enumerate() {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                time: Some(i as f64 * 0.05),
                events: ev,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if slider(ui, "prueba", &mut v, 40.0..=100.0, 250.0, None, true).changed() {
                            changes += 1;
                        }
                    });
                });
            });
            out.textures_delta.clear();
        }
        (v, changes)
    }

    fn button(x: f32, pressed: bool) -> Event {
        Event::PointerButton { pos: pos2(x, 14.0), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn slider_follows_the_mouse() {
        let moved = |x: f32| Event::PointerMoved(pos2(x, 14.0));
        let (v, n) = play(vec![
            vec![moved(235.0)],
            vec![button(235.0, true)],
            vec![moved(180.0)],
            vec![moved(125.0)],
            vec![button(125.0, false)],
            vec![],
        ]);
        assert!(n > 0 && (v - 70.0).abs() < 3.0, "arrastre: {v} tras {n} cambios");
        let (v, n) = play(vec![vec![moved(125.0)], vec![button(125.0, true)], vec![button(125.0, false)], vec![]]);
        assert!(n > 0 && (v - 70.0).abs() < 3.0, "clic: {v} tras {n} cambios");
    }
}
