#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activity_db;
mod app;
mod compare;
mod editors;
mod mcp;
mod p4ignore;
mod theme;
mod ui;
mod vcs_p4;
mod win_walk;

use app::VersioningApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--mcp") {
        let _ = mcp::run_stdio_server();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DepotLens")
            .with_decorations(false)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "DepotLens",
        options,
        Box::new(|cc| Ok(Box::new(VersioningApp::new(cc)))),
    )
}
