#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! vcode — a fast, simple, native code editor for Windows.

mod ai;
mod app;
mod arabic;
mod icons;
mod config;
mod editor;
mod explorer;
mod find;
mod highlight;
mod icon;
mod terminal;
mod theme;
mod vault;

use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let settings = config::Settings::load();
    let initial_files: Vec<std::path::PathBuf> = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .filter(|path| path.exists())
        .collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("vcode")
        .with_app_id("vcode")
        .with_min_inner_size([640.0, 420.0])
        .with_icon(Arc::new(icon::make_icon()));
    match settings.window_size {
        Some([width, height]) => {
            viewport = viewport.with_inner_size([width, height]);
        }
        None => {
            viewport = viewport.with_inner_size([900.0, 600.0]);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "vcode",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::VcodeApp::new(
                cc,
                settings,
                initial_files,
            )))
        }),
    )
}
