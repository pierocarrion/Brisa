//! Dibuja la interfaz con el procesador, sin OpenGL.
//!
//! Cargar el driver gráfico cuesta unos 80 MB y despierta a la tarjeta para pintar una ventana
//! casi siempre quieta. Aquí la ventana se divide en casillas, se calcula una huella de lo que
//! cae en cada una y solo se repintan las que cambiaron desde el fotograma anterior.

use egui::epaint::{ImageData, Primitive, Vertex};
use egui::{ClippedPrimitive, TexturesDelta};

const TILE_W: i32 = 64;
const TILE_H: i32 = 32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    fn and(self, o: Self) -> Self {
        Self { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

/// Atlas de letras. Solo se guarda la cobertura: un byte por píxel en vez de cuatro.
#[derive(Default)]
struct Atlas {
    w: usize,
    h: usize,
    cover: Vec<u8>,
}

struct Tri {
    v: [Vertex; 3],
    area: Area,
}

#[derive(Default)]
pub struct Raster {
    atlas: Atlas,
    tiles: Vec<u64>,
    size: (i32, i32),
    tris: Vec<Tri>,
}

impl Raster {
    pub fn textures(&mut self, delta: &TexturesDelta) {
        for d in delta.set.values().flatten() {
            let ImageData::Color(img) = &d.image;
            let [w, h] = img.resolution();
            let (x, y) = match d.pos {
                Some([x, y]) => (x, y),
                None => {
                    self.atlas = Atlas { w, h, cover: vec![0; w * h] };
                    self.tiles.clear(); // las letras pudieron cambiar de sitio: se repinta todo
                    (0, 0)
                }
            };
            for row in 0..h.min(self.atlas.h.saturating_sub(y)) {
                let to = &mut self.atlas.cover[(y + row) * self.atlas.w + x..][..w];
                for (o, c) in to.iter_mut().zip(&img.pixels()[row * w..][..w]) {
                    *o = c.a();
                }
            }
        }
    }

    /// Obliga a repintar todo en el próximo fotograma.
    pub fn invalidate(&mut self) {
        self.tiles.clear();
    }

    /// Pinta sobre `px` (0x00RRGGBB) y devuelve las zonas que cambiaron.
    pub fn paint(&mut self, prims: &[ClippedPrimitive], ppp: f32, px: &mut [u32], w: i32, h: i32, bg: u32) -> Vec<Area> {
        let full = Area { x0: 0, y0: 0, x1: w, y1: h };
        let (cols, rows) = ((w + TILE_W - 1) / TILE_W, (h + TILE_H - 1) / TILE_H);
        let n = (cols * rows) as usize;
        let fresh = self.size != (w, h) || self.tiles.len() != n;
        self.size = (w, h);
        let mut now = vec![0xCBF2_9CE4_8422_2325u64; n];

        self.tris.clear();
        for p in prims {
            let Primitive::Mesh(m) = &p.primitive else { continue };
            let c = p.clip_rect;
            let at = |v: f32| (v * ppp).round() as i32;
            let clip = Area { x0: at(c.min.x), y0: at(c.min.y), x1: at(c.max.x), y1: at(c.max.y) }.and(full);
            if clip.is_empty() {
                continue;
            }
            for t in m.indices.as_chunks::<3>().0 {
                let v = t.map(|i| {
                    let mut v = m.vertices[i as usize];
                    v.pos = (v.pos.to_vec2() * ppp).to_pos2();
                    v
                });
                if v.iter().all(|v| v.color == egui::Color32::TRANSPARENT) {
                    continue;
                }
                let min = v[0].pos.min(v[1].pos).min(v[2].pos);
                let max = v[0].pos.max(v[1].pos).max(v[2].pos);
                if !(min.is_finite() && max.is_finite()) {
                    continue;
                }
                let area = Area {
                    x0: (min.x - 0.5).ceil() as i32,
                    y0: (min.y - 0.5).ceil() as i32,
                    x1: (max.x - 0.5).ceil() as i32,
                    y1: (max.y - 0.5).ceil() as i32,
                }
                .and(clip);
                if area.is_empty() {
                    continue;
                }
                let k = fingerprint(&v, area);
                for ty in area.y0 / TILE_H..=(area.y1 - 1) / TILE_H {
                    for tx in area.x0 / TILE_W..=(area.x1 - 1) / TILE_W {
                        let s = &mut now[(ty * cols + tx) as usize];
                        *s = (s.rotate_left(7) ^ k).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    }
                }
                self.tris.push(Tri { v, area });
            }
        }

        let mut dirty: Vec<Area> = vec![];
        if fresh {
            dirty.push(full);
        } else {
            for ty in 0..rows {
                let mut tx = 0;
                while tx < cols {
                    let changed = |x: i32| now[(ty * cols + x) as usize] != self.tiles[(ty * cols + x) as usize];
                    if !changed(tx) {
                        tx += 1;
                        continue;
                    }
                    let start = tx;
                    while tx < cols && changed(tx) {
                        tx += 1;
                    }
                    let a = Area { x0: start * TILE_W, y0: ty * TILE_H, x1: tx * TILE_W, y1: (ty + 1) * TILE_H }.and(full);
                    // Une con la franja de arriba si ocupa las mismas columnas.
                    match dirty.iter_mut().rev().find(|d| d.y1 == a.y0 && d.x0 == a.x0 && d.x1 == a.x1) {
                        Some(d) => d.y1 = a.y1,
                        None => dirty.push(a),
                    }
                }
            }
        }
        self.tiles = now;

        for d in &dirty {
            for y in d.y0..d.y1 {
                px[(y * w + d.x0) as usize..(y * w + d.x1) as usize].fill(bg);
            }
            for t in &self.tris {
                let a = t.area.and(*d);
                if !a.is_empty() {
                    triangle(&t.v, a, px, w, &self.atlas);
                }
            }
        }
        dirty
    }
}

fn fingerprint(v: &[Vertex; 3], a: Area) -> u64 {
    let mut h = (a.x0 as u64) | (a.y0 as u64) << 16 | (a.x1 as u64) << 32 | (a.y1 as u64) << 48;
    for p in v {
        for w in [
            p.pos.x.to_bits() as u64 | (p.pos.y.to_bits() as u64) << 32,
            p.uv.x.to_bits() as u64 | (p.uv.y.to_bits() as u64) << 32,
            u32::from_le_bytes(p.color.to_array()) as u64,
        ] {
            h = (h.rotate_left(5) ^ w).wrapping_mul(0x517C_C1B7_2722_0A95);
        }
    }
    h
}

/// Mezcla con alfa premultiplicado. `s` lleva 0xAARRGGBB.
#[inline(always)]
fn over(d: u32, s: u32) -> u32 {
    let a = s >> 24;
    let k = 256 - (a + (a >> 7));
    let rb = (((d & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
    let g = (((d & 0x0000_FF00) * k) >> 8) & 0x0000_FF00;
    (rb + g + (s & 0x00FF_FFFF)) & 0x00FF_FFFF
}

/// Multiplica los cuatro canales por `c`/255.
#[inline(always)]
fn scale(s: u32, c: u32) -> u32 {
    let c = c + (c >> 7);
    let rb = (((s & 0x00FF_00FF) * c) >> 8) & 0x00FF_00FF;
    let ag = ((s >> 8 & 0x00FF_00FF) * c) & 0xFF00_FF00;
    rb | ag
}

fn argb(c: egui::Color32) -> u32 {
    (c.a() as u32) << 24 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32
}

fn triangle(v: &[Vertex; 3], clip: Area, px: &mut [u32], stride: i32, atlas: &Atlas) {
    // De arriba abajo. Cada arista se evalúa siempre desde su extremo superior, de modo que dos
    // triángulos vecinos calculan el mismo borde y no dejan huecos ni píxeles pintados dos veces.
    let mut s = [&v[0], &v[1], &v[2]];
    s.sort_by(|a, b| (a.pos.y, a.pos.x).partial_cmp(&(b.pos.y, b.pos.x)).unwrap());
    let [a, b, c] = s.map(|v| v.pos);
    let slope = |p: egui::Pos2, q: egui::Pos2| if q.y > p.y { (q.x - p.x) / (q.y - p.y) } else { 0.0 };
    let (ac, ab, bc) = (slope(a, c), slope(a, b), slope(b, c));

    let det = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
    if det.abs() < 1e-6 {
        return;
    }
    let flat = s[0].color == s[1].color && s[1].color == s[2].color;
    let solid = s.iter().all(|v| v.uv == egui::epaint::WHITE_UV);
    // Plano que interpola un valor: (d/dx, d/dy).
    let plane = |p: f32, q: f32, r: f32| {
        let (q, r) = (q - p, r - p);
        ((q * (c.y - a.y) - r * (b.y - a.y)) / det, (r * (b.x - a.x) - q * (c.x - a.x)) / det)
    };
    let color = argb(s[0].color);
    if flat && solid && color == 0 {
        return;
    }
    let chan = |i: usize| s.map(|v| v.color.to_array()[i] as f32);
    let shades = if flat { [(0.0, 0.0); 4] } else { [0, 1, 2, 3].map(|i| plane(chan(i)[0], chan(i)[1], chan(i)[2])) };
    let base = [0, 1, 2, 3].map(|i| chan(i)[0]);
    let (aw, ah) = (atlas.w as f32, atlas.h as f32);
    let (du, dv) = if solid {
        ((0.0, 0.0), (0.0, 0.0))
    } else {
        (plane(s[0].uv.x * aw, s[1].uv.x * aw, s[2].uv.x * aw), plane(s[0].uv.y * ah, s[1].uv.y * ah, s[2].uv.y * ah))
    };

    for y in clip.y0..clip.y1 {
        let yc = y as f32 + 0.5;
        let long = a.x + (yc - a.y) * ac;
        let short = if yc < b.y { a.x + (yc - a.y) * ab } else { b.x + (yc - b.y) * bc };
        let (l, r) = if long < short { (long, short) } else { (short, long) };
        let x0 = ((l - 0.5).ceil() as i32).max(clip.x0);
        let x1 = ((r - 0.5).ceil() as i32).min(clip.x1);
        if x0 >= x1 {
            continue;
        }
        let row = &mut px[(y * stride + x0) as usize..(y * stride + x1) as usize];
        if flat && solid {
            if color >> 24 == 255 {
                row.fill(color & 0x00FF_FFFF);
            } else {
                row.iter_mut().for_each(|d| *d = over(*d, color));
            }
            continue;
        }
        let (dx, dy) = (x0 as f32 + 0.5 - a.x, yc - a.y);
        // Coma fija 16.16: la fila entera avanza con sumas enteras.
        const ONE: f32 = 65536.0;
        let mut k = [0, 1, 2, 3].map(|i| ((base[i] + shades[i].0 * dx + shades[i].1 * dy + 0.5) * ONE) as i32);
        let step = shades.map(|s| (s.0 * ONE) as i32);
        let mut u = ((s[0].uv.x * aw + du.0 * dx + du.1 * dy) * ONE) as i64;
        let mut t = ((s[0].uv.y * ah + dv.0 * dx + dv.1 * dy) * ONE) as i64;
        let (su, st) = ((du.0 * ONE) as i64, (dv.0 * ONE) as i64);
        for d in row {
            let mut c = color;
            if !flat {
                let q = k.map(|v| (v >> 16).clamp(0, 255) as u32);
                let a = q[3]; // ningún canal puede superar al alfa, o se derramaría en el vecino
                c = a << 24 | q[0].min(a) << 16 | q[1].min(a) << 8 | q[2].min(a);
                for i in 0..4 {
                    k[i] += step[i];
                }
            }
            if !solid {
                let (x, y) = ((u >> 16).clamp(0, atlas.w as i64 - 1), (t >> 16).clamp(0, atlas.h as i64 - 1));
                c = scale(c, atlas.cover[y as usize * atlas.w + x as usize] as u32);
                u += su;
                t += st;
            }
            if c != 0 {
                *d = over(*d, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, Pos2, Rect, Shape, pos2, vec2};

    fn frame(r: &mut Raster, px: &mut [u32], w: i32, h: i32, shapes: Vec<Shape>) -> Vec<Area> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        r.textures(&out.textures_delta);
        out.textures_delta.clear();
        let clip = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32));
        let prims = ctx.tessellate(shapes.into_iter().map(|shape| egui::epaint::ClippedShape { clip_rect: clip, shape, transform_after_tessellation: Default::default() }).collect(), 1.0);
        r.paint(&prims, 1.0, px, w, h, 0x101010)
    }

    #[test]
    fn solid_rect_covers_exact_pixels() {
        let (mut r, mut px) = (Raster::default(), vec![0u32; 200 * 100]);
        let rect = Rect::from_min_max(pos2(10.0, 20.0), pos2(50.0, 40.0));
        frame(&mut r, &mut px, 200, 100, vec![Shape::rect_filled(rect, 0.0, Color32::from_rgb(200, 30, 60))]);
        // Dentro, sin costuras en la diagonal que separa los dos triángulos.
        for y in 22..38 {
            for x in 12..48 {
                assert_eq!(px[y * 200 + x], 0xC81E3C, "{x},{y}");
            }
        }
        assert_eq!(px[5 * 200 + 5], 0x101010);
        assert_eq!(px[60 * 200 + 100], 0x101010);
    }

    #[test]
    fn translucent_shapes_have_no_seams() {
        let (mut r, mut px) = (Raster::default(), vec![0u32; 200 * 200]);
        let c = Color32::from_rgba_unmultiplied(255, 255, 255, 100);
        frame(&mut r, &mut px, 200, 200, vec![Shape::circle_filled(pos2(100.0, 100.0), 70.0, c)]);
        let mid = px[100 * 200 + 100];
        for y in 60..140usize {
            for x in 60..140usize {
                assert_eq!(px[y * 200 + x], mid, "costura en {x},{y}");
            }
        }
    }

    #[test]
    fn only_changed_tiles_are_repainted() {
        let (mut r, mut px) = (Raster::default(), vec![0u32; 640 * 320]);
        let dot = |x: f32| Shape::circle_filled(pos2(x, 40.0), 6.0, Color32::WHITE);
        let wall = Shape::rect_filled(Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 320.0)), 0.0, Color32::from_rgb(9, 9, 9));
        assert_eq!(frame(&mut r, &mut px, 640, 320, vec![wall.clone(), dot(30.0)]).len(), 1);
        r.textures(&Default::default());
        let keep = r.tiles.clone();
        assert!(!keep.is_empty());
        let mut again = Raster { atlas: std::mem::take(&mut r.atlas), tiles: keep, size: r.size, tris: vec![] };
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        let clip = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 320.0));
        let go = |again: &mut Raster, px: &mut Vec<u32>, s: Vec<Shape>| {
            let p = ctx.tessellate(s.into_iter().map(|shape| egui::epaint::ClippedShape { clip_rect: clip, shape, transform_after_tessellation: Default::default() }).collect(), 1.0);
            again.paint(&p, 1.0, px, 640, 320, 0)
        };
        go(&mut again, &mut px, vec![wall.clone(), dot(30.0)]);
        assert!(go(&mut again, &mut px, vec![wall.clone(), dot(30.0)]).is_empty(), "nada cambió");
        let d = go(&mut again, &mut px, vec![wall, dot(34.0)]);
        let painted: i32 = d.iter().map(|a| (a.x1 - a.x0) * (a.y1 - a.y0)).sum();
        assert!(!d.is_empty() && painted < 640 * 320 / 10, "{painted}");
    }
}
