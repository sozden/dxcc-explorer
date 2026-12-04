#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adif;
mod app;
mod clublog;
mod data;
mod i18n;
mod map;
mod prefix;
mod secrets;
mod theme;
mod widgets;

/// Window and taskbar icon (made by tools/make_icon.ps1).
fn icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()
}

fn main() -> eframe::Result {
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("DXCC Explorer")
        .with_app_id("dxcc-explorer")
        .with_inner_size([1500.0, 880.0])
        .with_min_inner_size([900.0, 560.0])
        .with_icon(icon());
    let options = eframe::NativeOptions {
        viewport,
        persistence_path: data::storage_dir().map(|d| d.join("app.ron")),
        ..Default::default()
    };
    eframe::run_native("DXCC Explorer", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
