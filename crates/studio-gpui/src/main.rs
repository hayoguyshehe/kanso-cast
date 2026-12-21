#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use gpui::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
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
        let main_win_id: std::rc::Rc<std::cell::Cell<Option<gpui::WindowId>>> =
            std::rc::Rc::new(std::cell::Cell::new(None));
        let main_win_id_close = main_win_id.clone();
        cx.on_window_closed(move |cx, closed_id| {
            if main_win_id_close.get() == Some(closed_id) || cx.windows().is_empty() {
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
        let main_ctrl_island = controller.clone();
        let main_win_task = cx.open_window(options, move |_, cx| {
            cx.new(|cx| KansoCastApp::new(init_ctrl.clone(), true, cx))
        });
        cx.spawn(async move |cx| {
            match main_win_task.await {
                Ok(handle) => {
                    main_win_id.set(Some(handle.window_id()));
                    cx.update(|cx| {
                        if main_ctrl_island.is_island_active()
                            && main_ctrl_island.island_config().floating_desktop
                        {
                            kansocast::island_window::open_kanso_island_window(
                                main_ctrl_island.clone(),
                                cx,
                            );
                        }
                    });
                }
                Err(err) => {
                    tracing::error!("Gagal membuka jendela utama KansoCast: {err}");
                    cx.update(|cx| cx.quit());
                }
            }
        })
        .detach();

        cx.activate(true);
    });
}
