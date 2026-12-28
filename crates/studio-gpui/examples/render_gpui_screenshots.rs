use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_types::{
    CanvasPreset, ChatPlatform, LayerFilter, LayerTransform, LayerVisibility, SceneLayer,
    SourceKind, builtin_themes,
};
use gpui::{AppContext, HeadlessAppContext, SharedString, px, size};
use kansocast::KansoCastApp;
use kansocast::live_dock::{LayoutPreset, LiveFeedTab, MergedDeckTab, WorkspaceMode};
use kansocast::popouts::LiveFeedPopoutView;
use kansocast::sakuga_vfx::SakugaFxKind;
use studio_core::controller::StudioController;

fn find_theme(name: &str) -> core_types::KansoTheme {
    builtin_themes()
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("Unknown builtin theme: {name}"))
}

fn render_main_viewport(
    cx: &mut HeadlessAppContext,
    controller: &Arc<StudioController>,
    width: f32,
    height: f32,
    out_path: &PathBuf,
    configure: impl FnOnce(&mut KansoCastApp),
) -> anyhow::Result<()> {
    let ctrl = controller.clone();
    let window = cx.open_window(size(px(width), px(height)), move |_, cx| {
        cx.new(|cx| KansoCastApp::new(ctrl.clone(), false, cx))
    })?;
    let view = window.entity(cx)?;

    cx.update(|cx| {
        view.update(cx, |app, cx| {
            app.onboarding_open = false;
            app.cmd_palette_open = false;
            app.output_popover_open = false;
            app.scene_rename_open = false;
            app.theme_menu_open = false;
            app.menu_open = false;
            app.optimizer_open = false;
            app.source_menu_open = false;
            app.app_audio_menu_open = false;
            app.shortcuts_open = false;
            app.preflight_open = false;
            app.recap_open = false;
            app.template_gallery_open = false;
            app.active_module_tab = None;
            app.active_plugin_tab = None;
            app.focus_mode = false;
            app.simple_mode = false;
            if app.activity_feed.is_empty() {
                app.push_activity(
                    "Saweria",
                    "warn",
                    "DinaKawaii • Rp 50.000",
                    "Semangat stream-nya kak!",
                );
            }
            configure(app);
            cx.notify();
        });
    });

    cx.run_until_parked();
    let img = cx.capture_screenshot(window.into())?;
    img.save(out_path)?;
    println!(
        "Saved GPUI v2.3 screenshot ({width:.0}x{height:.0}) -> {}",
        out_path.display()
    );
    Ok(())
}

fn render_template_screenshots(
    cx: &mut HeadlessAppContext,
    controller: &Arc<StudioController>,
    out_dir: &PathBuf,
) -> anyhow::Result<()> {
    let ovl_was_installed = controller.is_module_installed("mod.overlay-builder");
    let _ = controller.install_module("mod.overlay-builder");
    let prev_active_pack = controller.active_overlay_pack_id();

    // 1. Dark Gallery Modal (Obsidian Craft 1380x860)
    controller.set_active_overlay_pack(Some("pack-solari-07".to_string()));
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("01_gallery_modal_dark_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.open_template_studio(true, 0);
            app.overlay_template_category = SharedString::from("Semua");
            app.selected_overlay_template_id = Some("tpl-cyberpunk-oni".to_string());
        },
    )?;

    // 2. Light Laptop Gallery Modal (Alabaster Studio 1280x720)
    controller.set_active_overlay_pack(Some("pack-cozy-grove".to_string()));
    render_main_viewport(
        cx,
        controller,
        1280.0,
        720.0,
        &out_dir.join("02_gallery_modal_light_1280x720.png"),
        |app| {
            app.controller.set_theme(find_theme("Alabaster Studio (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::LaptopSingle);
            app.open_template_studio(true, 0);
            app.overlay_template_category = SharedString::from("Anti-Mainstream");
            app.selected_overlay_template_id = Some("tpl-solari-07".to_string());
            app.overlay_dup_prompt_open = true;
        },
    )?;

    // 3. Dark Right Dock — Edit Aktif Tab beside Live Canvas (1380x860)
    controller.set_active_overlay_pack(Some("pack-cozy-grove".to_string()));
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("03_dock_edit_aktif_dark_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.open_template_studio(false, 1);
            kansocast::template_studio::sync_widget_inputs_from_pack(app, "pack-cozy-grove", 0);
        },
    )?;

    // 4. Light Right Dock — Galeri Tab with Expanded Opsi (Alabaster Studio 1380x860)
    controller.set_active_overlay_pack(Some("pack-solari-07".to_string()));
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("04_dock_galeri_light_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Alabaster Studio (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.open_template_studio(false, 0);
            app.overlay_template_category = SharedString::from("Semua");
            app.selected_overlay_template_id = Some("tpl-nocturne-seance".to_string());
        },
    )?;

    // 5. Dark Laptop Right Dock — Kelola & AI Tab (1280x720)
    controller.set_active_overlay_pack(None);
    render_main_viewport(
        cx,
        controller,
        1280.0,
        720.0,
        &out_dir.join("05_dock_kelola_ai_dark_1280x720.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::LaptopSingle);
            app.open_template_studio(false, 2);
        },
    )?;

    controller.set_active_overlay_pack(prev_active_pack);
    if !ovl_was_installed {
        let _ = controller.uninstall_module("mod.overlay-builder");
    }
    Ok(())
}

fn render_showcase_screenshots(
    cx: &mut HeadlessAppContext,
    controller: &Arc<StudioController>,
    out_dir: &PathBuf,
    pip_id: &str,
) -> anyhow::Result<()> {
    // 7. Sakuga Paper Anime Theme + Active Pure Rust Zubaan Burst (1380x860)
    let pip_7 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_07_sakuga_paper_vfx_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Sakuga Paper (Sakuga Anime)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("inspector");
            app.selected_layer_id = Some(pip_7);
            app.sakuga_vfx.enabled = true;
            app.sakuga_vfx.spawn_at(
                SakugaFxKind::Zubaan,
                true,
                Instant::now() - Duration::from_millis(160),
            );
            app.status_toast = Some((
                true,
                "Tema Sakuga Paper aktif — Kanvas bersih + Stamp Aksi Sakuga opsional"
                    .to_string(),
            ));
        },
    )?;

    // 8. Sakuga Manga Ink Theme + 15-Theme 60:30:10 Picker & VFX Toggle (1380x860)
    let pip_8 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_08_sakuga_manga_ink_theme_menu_1380x860.png"),
        |app| {
            app.controller
                .set_theme(find_theme("Sakuga Manga Ink (Sakuga Anime)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("stream");
            app.selected_layer_id = Some(pip_8);
            app.theme_menu_open = true;
            app.sakuga_vfx.enabled = false;
        },
    )?;

    // 9. Beginner Toolkit: 15-Second Pre-Flight Check Modal (1380x860)
    let pip_9 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_09_preflight_beginner_toolkit_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.selected_layer_id = Some(pip_9);
            app.preflight_open = true;
            app.preflight_tab = 0;
            app.preflight_report = Some(app.controller.run_preflight_check(false));
        },
    )?;

    // 10. Broadcast Overlay Gallery (20 Free Editable Templates incl. Sakuga-20) (1380x860)
    let ovl_was_installed = controller.is_module_installed("mod.overlay-builder");
    let _ = controller.install_module("mod.overlay-builder");
    let prev_active_pack = controller.active_overlay_pack_id();
    controller.set_active_overlay_pack(Some("pack-sakuga-vfx".to_string()));
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_10_overlay_gallery_20_templates_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.open_template_studio(true, 0);
            app.overlay_template_category = SharedString::from("Anti-Mainstream");
            app.selected_overlay_template_id = Some("tpl-sakuga-vfx".to_string());
        },
    )?;
    controller.set_active_overlay_pack(prev_active_pack);
    if !ovl_was_installed {
        let _ = controller.uninstall_module("mod.overlay-builder");
    }

    // 11. Mobile Webcam (Wired USB ADB/scrcpy + Wireless Wi-Fi QR) Dock (1380x860)
    let cast_was_installed = controller.is_module_installed("mod.cast-device");
    let _ = controller.install_module("mod.cast-device");
    let pip_11 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_11_mobile_webcam_qr_usb_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Alabaster Studio (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("discover");
            app.active_module_tab = Some("mod.cast-device".to_string());
            app.selected_layer_id = Some(pip_11);
        },
    )?;
    if !cast_was_installed {
        let _ = controller.uninstall_module("mod.cast-device");
    }

    // 12. Command Palette (Ctrl+K) Filtered Search in Sakuga Paper + Stream Controls (1380x860)
    let pip_12 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_12_command_palette_ctrl_k_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Sakuga Paper (Sakuga Anime)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("stream");
            app.selected_layer_id = Some(pip_12);
            app.cmd_palette_open = true;
            app.cmd_selected_idx = 0;
            app.inputs.set("cmd.query", "webcam");
            app.inputs.focus("cmd.query", "webcam");
        },
    )?;

    // 13. Zero-Bloat On-Demand Multi-Language Pack Manager (8 Languages: 2 Built-in + 6 Downloadable) (1380x860)
    let pip_13 = pip_id.to_string();
    render_main_viewport(
        cx,
        controller,
        1380.0,
        860.0,
        &out_dir.join("v23_13_language_pack_manager_1380x860.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.selected_layer_id = Some(pip_13);
            app.language_modal_open = true;
        },
    )?;

    Ok(())
}

fn main() -> anyhow::Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();
    let templates_mode = raw_args.iter().any(|a| a == "--templates");
    let showcase_mode = raw_args.iter().any(|a| a == "--showcase");
    let out_dir = raw_args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("screenshots"));
    std::fs::create_dir_all(&out_dir)?;

    // Keep `_platform` alive for the full lifetime of `cx` so `OleUninitialize()`
    // does not run while `DirectWriteTextSystem` is still active.
    let _platform = gpui_platform::current_platform(false);
    let text_system = _platform.text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
        gpui_renderer_wgpu::WgpuHeadlessRenderer::new()
            .map(|r| Some(Box::new(r) as Box<dyn gpui::PlatformHeadlessRenderer>))
    });

    let controller = StudioController::initialize();
    let original_profile = controller.build_profile_snapshot();
    let chat_was_installed = controller.is_module_installed("mod.live-chat-pro");
    if !chat_was_installed {
        let _ = controller.install_module("mod.live-chat-pro");
    }
    if controller.chat_pro_messages().is_empty() {
        controller.chat_pro_push_test(
            ChatPlatform::YouTube,
            "RakaGaming",
            "Gambar stream mulus banget 60fps tanpa drop!",
        );
        controller.chat_pro_push_test(
            ChatPlatform::TikTok,
            "NadiaVibes",
            "Halo kak! Suara mic-nya jernih banget pakai RNNoise",
        );
        controller.chat_pro_push_test(
            ChatPlatform::Twitch,
            "BimaDev",
            "Mode On-Air dock chat sebelah preview bikin gampang baca chat",
        );
        controller.chat_pro_push_test(
            ChatPlatform::YouTube,
            "KiraVTuber",
            "Popout Monitor 2 & canvas snap 1/3 bikin rapi banget!",
        );
    }

    let active_sid = controller.active_scene_id();
    let pip_id = "v23-demo-pip".to_string();
    let pip_tr = LayerTransform {
        x: 1.0 / 3.0,
        y: 0.54,
        w: 0.30,
        h: 0.34,
        corner_radius: 16.0,
        ..LayerTransform::pip_bottom_right()
    };
    controller.add_layer(
        &active_sid,
        SceneLayer {
            id: pip_id.clone(),
            name: "Kamera PiP".to_string(),
            source_kind: SourceKind::ColorBackdrop {
                color_a: [68, 92, 232, 235],
                color_b: [236, 72, 153, 235],
            },
            enabled: true,
            visibility: LayerVisibility::Both,
            landscape: pip_tr.clone(),
            portrait: pip_tr,
            filter: LayerFilter::default(),
        },
    );

    println!(
        "Resolved Phosphor font family: {}",
        kansocast::icons::phosphor_font_family()
    );

    if templates_mode {
        render_template_screenshots(&mut cx, &controller, &out_dir)?;
        controller.set_studio_mode(false);
        controller.apply_profile_snapshot(original_profile);
        if !chat_was_installed {
            let _ = controller.uninstall_module("mod.live-chat-pro");
        }
        controller.save_profile();
        controller.shutdown();
        drop(cx);
        return Ok(());
    }

    if showcase_mode {
        render_showcase_screenshots(&mut cx, &controller, &out_dir, &pip_id)?;
        controller.set_studio_mode(false);
        controller.apply_profile_snapshot(original_profile);
        if !chat_was_installed {
            let _ = controller.uninstall_module("mod.live-chat-pro");
        }
        controller.save_profile();
        controller.shutdown();
        drop(cx);
        return Ok(());
    }

    // 1. Ultrawide 21:9 (2560x1080): 3 columns + Dual Right Dock + Direct Canvas Overlay
    let pip_1 = pip_id.clone();
    render_main_viewport(
        &mut cx,
        &controller,
        2560.0,
        1080.0,
        &out_dir.join("v23_01_ultrawide_2560x1080.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.controller.set_studio_mode(false);
            app.workspace_mode = WorkspaceMode::Setup;
            app.persisted_layout.ultrawide_dual_dock = true;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("inspector");
            app.selected_layer_id = Some(pip_1);
            app.show_canvas_handles = true;
            app.show_safe_zone = true;
        },
    )?;

    // 2. Portrait Vertical Monitor (1080x1920): Top Stage -> Compact Deck -> Full-Width On-Air Chat Dock
    render_main_viewport(
        &mut cx,
        &controller,
        1080.0,
        1920.0,
        &out_dir.join("v23_02_portrait_1080x1920.png"),
        |app| {
            app.controller.set_theme(find_theme("Obsidian Craft (Craft)"));
            app.apply_layout_preset(LayoutPreset::VerticalTikTok);
            app.controller.set_studio_mode(false);
            app.workspace_mode = WorkspaceMode::OnAir;
            app.live_feed_tab = LiveFeedTab::Chat;
            app.hub_open = true;
            app.show_canvas_handles = false;
        },
    )?;

    // 3. Half-Screen 50% Desktop Snap (960x1040): Merged Adegan|Layar Card + Compact Audio/Output
    let pip_3 = pip_id.clone();
    render_main_viewport(
        &mut cx,
        &controller,
        960.0,
        1040.0,
        &out_dir.join("v23_03_halfscreen_960x1040.png"),
        |app| {
            app.controller.set_theme(find_theme("Graphite Deck (Console)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.controller.set_studio_mode(false);
            app.workspace_mode = WorkspaceMode::Setup;
            app.merged_deck_tab = MergedDeckTab::Layers;
            app.hub_open = false;
            app.selected_layer_id = Some(pip_3);
            app.show_canvas_handles = true;
        },
    )?;

    // 4. Laptop 1280x720 On-Air Mode
    render_main_viewport(
        &mut cx,
        &controller,
        1280.0,
        720.0,
        &out_dir.join("v23_04_laptop_1280x720_onair.png"),
        |app| {
            app.controller.set_theme(find_theme("Field Console (Console)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::LaptopSingle);
            app.controller.set_studio_mode(false);
            app.workspace_mode = WorkspaceMode::OnAir;
            app.live_feed_tab = LiveFeedTab::Chat;
            app.hub_open = true;
            app.show_canvas_handles = false;
        },
    )?;

    // 5. Standard Desktop (1380x860) — Direct Canvas Manipulation + 1/3 Magnetic Snap Guide (Light Theme)
    let pip_5 = pip_id.clone();
    render_main_viewport(
        &mut cx,
        &controller,
        1380.0,
        860.0,
        &out_dir.join("v23_05_standard_1380x860_canvas_edit.png"),
        |app| {
            app.controller.set_theme(find_theme("Alabaster Studio (Craft)"));
            let _ = app.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
            app.apply_layout_preset(LayoutPreset::CreatorStudio);
            app.controller.set_studio_mode(false);
            app.workspace_mode = WorkspaceMode::Setup;
            app.hub_open = true;
            app.active_dock_tab = SharedString::from("inspector");
            app.selected_layer_id = Some(pip_5);
            app.show_canvas_handles = true;
            app.snap_enabled = true;
            app.show_safe_zone = true;
            app.active_snap_guides = (Some(1.0 / 3.0), None);
        },
    )?;

    // 6. Native Monitor-2 Popout Window (LiveFeedPopoutView, 420x760)
    controller.set_theme(find_theme("Obsidian Craft (Craft)"));
    let ctrl_pop = controller.clone();
    let pop_win = cx.open_window(size(px(420.0), px(760.0)), move |_, cx| {
        cx.new(|cx| LiveFeedPopoutView::new(ctrl_pop.clone(), false, cx))
    })?;
    cx.run_until_parked();
    let img_pop = cx.capture_screenshot(pop_win.into())?;
    let pop_path = out_dir.join("v23_06_popout_live_feed_420x760.png");
    img_pop.save(&pop_path)?;
    println!("Saved GPUI v2.3 screenshot (420x760 Popout) -> {}", pop_path.display());

    // Restore clean user profile state on disk
    controller.set_studio_mode(false);
    controller.apply_profile_snapshot(original_profile);
    if !chat_was_installed {
        let _ = controller.uninstall_module("mod.live-chat-pro");
    }
    controller.save_profile();
    controller.shutdown();
    drop(cx);
    Ok(())
}
