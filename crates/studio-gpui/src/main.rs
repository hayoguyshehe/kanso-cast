#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use gpui::{App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;
use kansocast::KansoCastApp;
use studio_core::controller::StudioController;
use studio_core::hardening::install_crash_hook;
use tracing_subscriber::EnvFilter;

fn main() {
    install_crash_hook();

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let controller = StudioController::initialize();
    let ctrl_on_quit = controller.clone();

    application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let shutdown_ctrl = ctrl_on_quit.clone();
        cx.on_app_quit(move |_| {
            let ctrl = shutdown_ctrl.clone();
            async move {
                ctrl.shutdown();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1380.0), px(860.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(760.0), px(580.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("KansoCast v2.3 — GPUI Native".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let init_ctrl = controller.clone();
        cx.open_window(options, move |_, cx| {
            cx.new(|cx| KansoCastApp::new(init_ctrl.clone(), true, cx))
        })
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
