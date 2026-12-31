// Tanpa jendela konsol di build release Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod address;
mod app;
mod clipboard;
mod daily;
mod default_browser;
mod freeze;
mod instance;
mod scriptlets;
// Logika murni Shorts dicerminkan JS di halaman; di Rust hanya
// diuji unit, jadi dead_code diizinkan untuk modul ini.
#[allow(dead_code)]
mod shorts;
mod store;
mod theme;
mod toolbar;
mod updater;
mod web;

use eframe::egui;

fn window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/yukisurf.png"))
        .ok()?
        .resize(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    Some(egui::IconData {
        rgba: img.clone().into_raw(),
        width: img.width(),
        height: img.height(),
    })
}

fn main() -> eframe::Result<()> {
    // Milestone 6: satu instance. Argumen URL/berkas .html
    // (browser default, Explorer) dibuka sebagai tab; bila
    // instance lain sudah berjalan, target diteruskan ke sana
    // dan proses ini keluar diam.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after_update = instance::wants_after_update(args.iter().map(String::as_str));
    let targets = instance::parse_targets(args.iter().map(String::as_str));
    let Some(_instance_guard) = instance::acquire(&targets, after_update) else {
        return Ok(());
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("YukiSurf")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([760.0, 480.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "YukiSurf",
        options,
        Box::new(move |cc| Ok(Box::new(app::YukiSurfApp::new(cc, targets)))),
    )
}
