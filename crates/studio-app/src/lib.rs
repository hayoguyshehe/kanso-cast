pub use studio_core::{controller, hardening, updater};
pub mod ui;

use std::sync::Arc;

use tracing_subscriber::EnvFilter;

use crate::controller::StudioController;
use crate::ui::KansoApp;

fn load_app_icon() -> egui::IconData {
    let bytes = include_bytes!("../icons/128x128.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        return egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
    }
    egui::IconData::default()
}

pub fn run() {
    hardening::install_crash_hook();

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn,eframe=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let controller = StudioController::initialize();

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("KansoCast v1.2.0")
            .with_inner_size([1380.0, 860.0])
            .with_min_inner_size([1080.0, 700.0])
            .with_icon(Arc::new(load_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "KansoCast v1.2.0",
        options,
        Box::new(move |cc| Ok(Box::new(KansoApp::new(cc, controller)))),
    )
    .expect("Failed to launch KansoCast Pure Rust UI");
}
