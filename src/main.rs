mod audio;
mod config;
mod playlist;
mod radio;
mod ui;

use eframe::egui;
use ui::ShaxAmpApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ShaxAmp – Classic Music Player")
            .with_inner_size([460.0, 550.0])
            .with_min_inner_size([440.0, 430.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ShaxAmp",
        options,
        Box::new(|cc| Ok(Box::new(ShaxAmpApp::new(cc)))),
    )
}
