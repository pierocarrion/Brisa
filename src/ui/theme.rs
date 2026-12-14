//! Paleta y tipografía. El azul hielo es aire (velocidad, uso); el cobre es solo calor.

use egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use std::sync::Arc;

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BG: Color32 = c(0x16232B);
pub const SIDE: Color32 = c(0x101B21);
pub const RAISED: Color32 = c(0x1E303A);
pub const HOVER: Color32 = c(0x274049);
pub const LINE: Color32 = c(0x2A3F49);
pub const TRACK: Color32 = c(0x2C424D);
pub const INK: Color32 = c(0xEAF1F2);
pub const INK2: Color32 = c(0xAABDC3);
pub const INK3: Color32 = c(0x7D969F);
pub const AIR: Color32 = c(0x5EC8E4);
pub const AIR_LINE: Color32 = c(0x1FA3CC);
pub const HEAT: Color32 = c(0xD9804A);
pub const ALERT: Color32 = c(0xF07362);
pub const WARN: Color32 = c(0xE5B454);
pub const GOOD: Color32 = c(0x55BE8B);
pub const NICKEL: Color32 = c(0xC9D8DC);

/// Verde, amarillo o rojo según lo cerca que esté una temperatura de su límite.
pub fn heat(t: f32, warm: f32, hot: f32) -> Color32 {
    if t >= hot {
        ALERT
    } else if t >= warm {
        WARN
    } else {
        GOOD
    }
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn num(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("num".into()))
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    let faces: [(&str, &'static [u8]); 3] = [
        ("barlow", include_bytes!("../../assets/fonts/Barlow-Medium.ttf")),
        ("barlow-b", include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf")),
        ("condensed-b", include_bytes!("../../assets/fonts/BarlowSemiCondensed-SemiBold.ttf")),
    ];
    for (n, d) in faces {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(d)));
    }
    let mut fam = |k: FontFamily, v: &str| f.families.insert(k, vec![v.into(), "barlow".into()]);
    fam(FontFamily::Proportional, "barlow");
    fam(FontFamily::Monospace, "condensed-b");
    fam(FontFamily::Name("bold".into()), "barlow-b");
    fam(FontFamily::Name("num".into()), "condensed-b");
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    // Los círculos se dibujan como polígonos: el atlas solo lleva letras y ocupa menos.
    ctx.tessellation_options_mut(|o| o.prerasterized_discs = false);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = RAISED;
        v.extreme_bg_color = SIDE;
        v.override_text_color = Some(INK);
        v.selection.bg_fill = fade(AIR, 0.35);
        v.selection.stroke = Stroke::new(1.0, AIR);
        s.spacing.item_spacing = egui::vec2(0.0, 0.0);
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;
    });
}
