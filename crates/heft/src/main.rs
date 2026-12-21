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

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use std::sync::Arc;

use eframe::{egui, egui_wgpu};

const USAGE: &str = "\
usage: heft [folder | scan.json]

Shows how a folder's disk space is used, as a map. Without a folder, your
home folder. A .json file is a scan saved by heft-scan, shown as it was.";

fn main() -> ExitCode {
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    let flag = |short: &str, long: &str| {
        arg.as_deref()
            .is_some_and(|a| a == Path::new(short) || a == Path::new(long))
    };
    if flag("-h", "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if flag("-V", "--version") {
        println!("heft {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let (root, saved) = match arg {
        Some(file) if file.extension().is_some_and(|e| e == "json") && file.is_file() => {
            match std::fs::File::open(&file).and_then(heft_scan::read_json) {
                Ok(saved) => (saved.root.clone(), Some(saved)),
                Err(e) => {
                    eprintln!("heft: {}: {e}", file.display());
                    return ExitCode::FAILURE;
                }
            }
        }
        Some(folder) if !folder.exists() => {
            eprintln!("heft: {}: no such folder or file", folder.display());
            return ExitCode::FAILURE;
        }
        Some(folder) => (std::path::absolute(&folder).unwrap_or(folder), None),
        None => (home.clone(), None),
    };
    let place = if root == home || saved.as_ref().is_some_and(|_| is_home(&root)) {
        "Home".to_owned()
    } else {
        root.file_name().map_or_else(
            || root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    // egui asks an OpenGL device for WebGL2's limits, which allow no
    // storage buffers in compute shaders, and vello can't start. Without
    // Vulkan (a virtual display, some older GPUs) wgpu falls back to
    // OpenGL, so heft asks for what the GPU itself supports instead.
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.device_descriptor = Arc::new(|adapter| egui_wgpu::wgpu::DeviceDescriptor {
        label: Some("heft"),
        required_limits: adapter.limits(),
        ..Default::default()
    });
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        viewport: egui::ViewportBuilder::default()
            .with_title("heft")
            .with_inner_size([1200.0, 800.0])
            .with_app_id("heft")
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native(
        "heft",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, root, place, saved)))),
    )
    .map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS)
}

/// The window icon, for X11; on Wayland the desktop entry's icon is used.
fn icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/heft-256.png"))
        .expect("the icon is a valid PNG")
        .into_rgba8();
    egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

/// Someone's home folder, as a saved scan from another machine names it.
fn is_home(path: &Path) -> bool {
    path == Path::new("/root") || (path.parent() == Some(Path::new("/home")))
}
