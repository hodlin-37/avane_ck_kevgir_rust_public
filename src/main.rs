mod config;
mod schemas;
mod services;
mod gui;
use eframe::NativeOptions;
use avane_ck_rust_lib::utils::logger::setup_logger;

fn main() -> eframe::Result<()> {
    let _ = setup_logger();

    // Eğer uygulama exit olmadıysa, GUI'yi başlat
    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(egui::vec2(1200.0, 800.0))
            .with_min_inner_size(egui::vec2(800.0, 600.0))
            .with_title("Kevgir"),
        vsync: true,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Kevgir",
        options,
        Box::new(|_cc| Ok(Box::new(gui::main_window::MyApp::default()))),
    )
}