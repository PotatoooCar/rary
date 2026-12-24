#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod i18n;
mod icons;
mod views;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // Pre-warm the inventory and register the Start Menu shortcut on background threads.
    rid_core::inventory::warm_up();
    std::thread::spawn(|| {
        let _ = rid_core::shell::register_start_menu();
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rary")
            .with_inner_size([1000.0, 660.0])
            .with_min_inner_size([620.0, 440.0])
            .with_icon(app::window_icon().expect("the built-in icon to load")),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "Rary",
        options,
        Box::new(|cc| Ok(Box::new(app::RidApp::new(cc)))),
    )
}
