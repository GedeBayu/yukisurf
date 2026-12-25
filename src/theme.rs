//! Tema Yukino Glass: navy glassmorphism, aksen ice-blue.
//! Palet dari template tema pemilik (docs/DESIGN.md). Tanpa aksen hijau,
//! tanpa nomor versi dan tanpa sebutan teknologi di UI utama.

use egui::{Color32, CornerRadius, Frame, Margin, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x12, 0x20);
pub const ACCENT: Color32 = Color32::from_rgb(0x7F, 0xD4, 0xFF);
pub const TEXT: Color32 = Color32::from_rgb(0xF5, 0xF9, 0xFF);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xA9, 0xBC, 0xD6);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0x9E, 0x9E);

/// Kartu kaca: navy semi-transparan, radius 20, border ice-blue tipis.
pub fn glass_card() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(16, 28, 51, 150))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(127, 212, 255, 90),
        ))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(16))
}

/// Panel toolbar/tab: lebih pekat supaya teks terbaca, radius kecil
/// karena layout browser harus ringkas tanpa ruang terbuang.
pub fn glass_bar() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(10, 18, 34, 235))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(127, 212, 255, 40),
        ))
        .inner_margin(Margin::symmetric(6, 4))
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = Color32::from_rgb(0x07, 0x0D, 0x18);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(127, 212, 255, 70);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(10);
        w.fg_stroke = Stroke::new(1.0, TEXT);
    }
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(127, 212, 255, 30);
    visuals.widgets.inactive.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(127, 212, 255, 70));
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(127, 212, 255, 62);
    visuals.widgets.hovered.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(127, 212, 255, 140));
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(127, 212, 255, 105);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.open.bg_fill = Color32::from_rgba_unmultiplied(127, 212, 255, 80);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    ctx.set_global_style(style);
}

/// Aksen snowflake kecil digambar manual (font bawaan tidak punya glyph-nya).
pub fn snowflake(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    for i in 0..6 {
        let a = std::f32::consts::TAU * i as f32 / 6.0;
        let dir = egui::vec2(a.cos(), a.sin());
        let tip = center + dir * radius;
        painter.line_segment([center, tip], stroke);
        for s in [-1.0_f32, 1.0] {
            let ba = a + s * 0.7;
            let bdir = egui::vec2(ba.cos(), ba.sin());
            let base = center + dir * radius * 0.62;
            painter.line_segment([base, base + bdir * radius * 0.38], stroke);
        }
    }
}
