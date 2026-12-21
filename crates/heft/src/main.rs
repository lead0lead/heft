mod app;
mod desktop;
mod goto;
mod gpu;
mod info;
mod picker;
mod preview;
mod scene;
mod style;
mod theme;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let (root, place) = match std::env::args_os().nth(1) {
        Some(path) => {
            let path = PathBuf::from(path);
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            (path, name)
        }
        None => (
            std::env::home_dir().unwrap_or_else(|| PathBuf::from("/")),
            "Home".to_owned(),
        ),
    };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("heft")
            .with_inner_size([1200.0, 800.0])
            .with_app_id("heft"),
        ..Default::default()
    };
    eframe::run_native(
        "heft",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, root, place)))),
    )
}
