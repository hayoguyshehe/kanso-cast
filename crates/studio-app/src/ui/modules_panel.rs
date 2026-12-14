use core_types::{
    AiProviderKind, ChatPlatform, LayerFilter, LayerTransform, LayerVisibility, ModuleCategory,
    ModuleInstallState, SceneLayer, SourceKind,
};
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;
use kanso_modules::{list_hid_keyboards, ClipExportMode, PngTuberState, SceneSwitchRule, SubtitleBackend, MAX_GUEST_SLOTS};

use super::palette::*;
use super::{
    KansoApp, AMBER, BG_CARD, BG_CONTROL, BORDER_SUBTLE, CYAN, EMERALD, INDIGO, ON_ACCENT, ROSE,
    TEXT_MUTED, TEXT_PRIMARY,
};

fn category_label(cat: ModuleCategory) -> (&'static str, Color32) {
    match cat {
        ModuleCategory::Remote => ("Remote & Control", CYAN()),
        ModuleCategory::CreatorAi => ("Creator & AI", INDIGO()),
        ModuleCategory::MediaAudio => ("Media & Subtitles", EMERALD()),
        ModuleCategory::Vtuber => ("VTuber Suite", Color32::from_rgb(244, 114, 182)),
    }
}

fn draw_qr_widget(ui: &mut egui::Ui, width: usize, cells: &[bool], pixel_size: f32) {
    if width == 0 || cells.len() != width * width {
        return;
    }
    let quiet = 2usize;
    let total_modules = width + quiet * 2;
    let step = (pixel_size / total_modules as f32).max(2.0);
    let side = step * total_modules as f32;
    let (rect, _resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(rad(4)), Color32::WHITE);
    for y in 0..width {
        for x in 0..width {
            if cells[y * width + x] {
                let min = Pos2::new(
                    rect.min.x + (x + quiet) as f32 * step,
                    rect.min.y + (y + quiet) as f32 * step,
                );
                let cell_rect = Rect::from_min_size(min, Vec2::splat(step.ceil()));
                painter.rect_filled(cell_rect, CornerRadius::ZERO, Color32::from_rgb(11, 14, 20));
            }
        }
    }
}

pub fn show_discover_modules_section(app: &mut KansoApp, ui: &mut egui::Ui) {
    let modules = app.controller.module_catalog();
    ui.label(
        RichText::new("On-Demand Feature Modules (Zero-Bloat)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    ui.label(
        RichText::new("Uninstalled modules consume 0 MB RAM, 0% CPU, and 0 network sockets.")
            .size(fs(9.5))
            .color(TEXT_MUTED()),
    );
    ui.add_space(4.0);

    for m in modules {
        let installed = m.install_state != ModuleInstallState::NotInstalled;
        let (cat_name, cat_col) = category_label(m.category);
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(
                1.0_f32,
                if installed { EMERALD() } else { BORDER_SUBTLE() },
            ))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&m.name).strong().size(fs(11.0)).color(TEXT_PRIMARY()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if installed {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Uninstall").size(fs(9.5)).color(ROSE()),
                                    )
                                    .fill(BG_CONTROL()),
                                )
                                .clicked()
                            {
                                match app.controller.uninstall_module(&m.id) {
                                    Ok(()) => {
                                        if app.active_dock_tab == m.id {
                                            app.active_dock_tab = "discover".to_string();
                                        }
                                        app.discover_msg =
                                            Some((true, format!("Uninstalled & cleaned '{}'", m.name)));
                                    }
                                    Err(e) => app.discover_msg = Some((false, e.to_string())),
                                }
                            }
                            if module_has_dock_tab(&m.id) && ui.small_button("Open").clicked() {
                                app.active_dock_tab = m.id.clone();
                            }
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Install")
                                        .size(fs(9.5))
                                        .strong()
                                        .color(ON_ACCENT()),
                                )
                                .fill(INDIGO()),
                            )
                            .clicked()
                        {
                            match app.controller.install_module(&m.id) {
                                Ok(()) => {
                                    app.discover_msg =
                                        Some((true, format!("Installed '{}'", m.name)));
                                    if module_has_dock_tab(&m.id) {
                                        app.active_dock_tab = m.id.clone();
                                    }
                                }
                                Err(e) => app.discover_msg = Some((false, e.to_string())),
                            }
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.label(RichText::new(cat_name).size(fs(9.0)).color(cat_col));
                    ui.label(RichText::new("•").size(fs(9.0)).color(TEXT_MUTED()));
                    if installed {
                        ui.label(
                            RichText::new(format!("Active ({} B)", m.disk_bytes))
                                .size(fs(9.0))
                                .color(EMERALD()),
                        );
                    } else {
                        ui.label(
                            RichText::new("Not Installed (0 MB)")
                                .size(fs(9.0))
                                .color(TEXT_MUTED()),
                        );
                    }
                });

                ui.label(RichText::new(&m.summary).size(fs(9.5)).color(TEXT_MUTED()));

                if installed && !m.runtime_assets.is_empty() {
                    ui.add_space(3.0);
                    for asset in &m.runtime_assets {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{} ({})", asset.label, asset.approx_size))
                                    .size(fs(9.0))
                                    .color(if asset.installed { EMERALD() } else { AMBER() }),
                            );
                            if asset.installed {
                                ui.label(RichText::new("✓ Ready").size(fs(9.0)).color(EMERALD()));
                            } else if !asset.download_url.is_empty()
                                && ui.small_button("Download").clicked()
                            {
                                match app.controller.download_module_asset(&m.id, &asset.id) {
                                    Ok(p) => {
                                        app.discover_msg =
                                            Some((true, format!("Downloaded {:?}", p)));
                                    }
                                    Err(e) => app.discover_msg = Some((false, e.to_string())),
                                }
                            }
                        });
                    }
                }
            });
        ui.add_space(4.0);
    }
}

pub fn module_has_dock_tab(id: &str) -> bool {
    matches!(
        id,
        "mod.stream-deck"
            | "mod.cast-device"
            | "mod.ai-seo"
            | "mod.overlay-builder"
            | "mod.live-chat-pro"
            | "mod.auto-subtitle"
            | "mod.pngtuber"
            | "mod.vrm-vtuber"
            | "mod.live2d-vtuber"
            | "mod.clip-trimmer"
            | "mod.soundboard-tts"
            | "mod.auto-switcher"
            | "mod.virtual-camera"
            | "mod.browser-source"
            | "mod.guest-collab"
    )
}

pub fn module_short_tab_label(id: &str) -> &'static str {
    match id {
        "mod.stream-deck" => "Deck",
        "mod.cast-device" => "Cast",
        "mod.ai-seo" => "AI SEO",
        "mod.overlay-builder" => "Overlays",
        "mod.live-chat-pro" => "Chat Pro",
        "mod.auto-subtitle" => "Subtitles",
        "mod.pngtuber" => "PNGTuber",
        "mod.vrm-vtuber" => "VRM 3D",
        "mod.live2d-vtuber" => "Live2D",
        "mod.clip-trimmer" => "Clips",
        "mod.soundboard-tts" => "Soundboard",
        "mod.auto-switcher" => "Auto-Switch",
        "mod.virtual-camera" => "Virtual Cam",
        "mod.browser-source" => "Browser",
        "mod.guest-collab" => "Guests",
        _ => "Module",
    }
}

pub fn show_module_tab(app: &mut KansoApp, ui: &mut egui::Ui, mod_id: &str) {
    egui::ScrollArea::vertical()
        .id_salt(format!("scroll_{mod_id}"))
        .show(ui, |ui| match mod_id {
            "mod.stream-deck" => show_stream_deck_tab(app, ui),
            "mod.cast-device" => show_cast_device_tab(app, ui),
            "mod.ai-seo" => show_ai_seo_tab(app, ui),
            "mod.overlay-builder" => show_overlay_builder_tab(app, ui),
            "mod.live-chat-pro" => show_live_chat_pro_tab(app, ui),
            "mod.auto-subtitle" => show_auto_subtitle_tab(app, ui),
            "mod.pngtuber" => show_pngtuber_tab(app, ui),
            "mod.vrm-vtuber" => show_vrm_vtuber_tab(app, ui),
            "mod.live2d-vtuber" => show_live2d_vtuber_tab(app, ui),
            "mod.clip-trimmer" => show_clip_trimmer_tab(app, ui),
            "mod.soundboard-tts" => show_soundboard_tts_tab(app, ui),
            "mod.auto-switcher" => show_auto_switcher_tab(app, ui),
            "mod.virtual-camera" => show_virtual_cam_tab(app, ui),
            "mod.browser-source" => show_browser_source_tab(app, ui),
            "mod.guest-collab" => show_guest_collab_tab(app, ui),
            _ => {
                ui.label(RichText::new("Module ready.").color(TEXT_MUTED()));
            }
        });
}

fn show_stream_deck_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Extended Stream Deck (Device / Screen / 2nd Keyboard)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );

    if let Some((url, _port, qr_opt, bound_kbd)) = app.controller.deck_status() {
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Phone / Tablet / 2nd Screen URL").size(fs(10.5)).strong());
                ui.label(RichText::new(&url).size(fs(10.5)).color(EMERALD()));
                if let Some((qw, ref cells)) = qr_opt {
                    ui.add_space(4.0);
                    draw_qr_widget(ui, qw, cells, 128.0);
                }
                ui.label(
                    RichText::new("Scan QR or open URL on your phone / 2nd monitor browser.")
                        .size(fs(9.0))
                        .color(TEXT_MUTED()),
                );
            });

        ui.add_space(6.0);

        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("2nd Keyboard Dedicated Macro Deck (Win32 Raw Input)")
                        .size(fs(10.5))
                        .strong()
                        .color(CYAN()),
                );
                let keyboards = list_hid_keyboards();
                if keyboards.is_empty() {
                    ui.label(RichText::new("No HID keyboards enumerated").size(fs(9.5)).color(TEXT_MUTED()));
                } else {
                    for kbd in keyboards {
                        let is_bound = bound_kbd == Some(kbd.handle_id);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&kbd.label).size(fs(9.5)).color(if is_bound {
                                EMERALD()
                            } else {
                                TEXT_PRIMARY()
                            }));
                            if is_bound {
                                if ui.small_button("Unbind").clicked() {
                                    app.controller.deck_unbind_keyboard();
                                }
                            } else if ui.small_button("Bind as Deck #2").clicked() {
                                match app.controller.deck_bind_keyboard(kbd.handle_id) {
                                    Ok(()) => {
                                        app.module_status_msg = Some((
                                            true,
                                            format!("Bound {} (F1-F8 trigger macros)", kbd.label),
                                        ));
                                    }
                                    Err(e) => {
                                        app.module_status_msg = Some((false, e.to_string()));
                                    }
                                }
                            }
                        });
                    }
                }
            });

        ui.add_space(6.0);
        ui.label(RichText::new("Quick Test Macro Pads (F1–F8 on Keyboard #2)").size(fs(10.5)).strong());
        let buttons = app.controller.deck_buttons();
        ui.horizontal_wrapped(|ui| {
            for b in buttons {
                let col = Color32::from_rgb(b.color[0], b.color[1], b.color[2]);
                if ui
                    .add(
                        egui::Button::new(RichText::new(&b.label).size(fs(10.0)).strong().color(ON_ACCENT()))
                            .fill(BG_CONTROL())
                            .stroke(Stroke::new(1.5_f32, col)),
                    )
                    .clicked()
                {
                    app.controller.dispatch_deck_action(b.action.clone());
                }
            }
        });
    }

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(4.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_cast_device_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Cast External Device (Wireless & Wired)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    if let Some((url, qr_opt, stats)) = app.controller.cast_status() {
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Wireless Browser Cast (QR Pairing)").size(fs(10.5)).strong());
                ui.label(RichText::new(&url).size(fs(10.5)).color(EMERALD()));
                ui.label(
                    RichText::new(format!(
                        "Frames: {} | Resolution: {}",
                        stats.wireless_frames, stats.wireless_resolution
                    ))
                    .size(fs(9.5))
                    .color(TEXT_MUTED()),
                );
                if let Some((qw, ref cells)) = qr_opt {
                    ui.add_space(4.0);
                    draw_qr_widget(ui, qw, cells, 128.0);
                }
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Add Wireless Cast Layer to Scene")
                                .size(fs(10.0))
                                .strong()
                                .color(ON_ACCENT()),
                        )
                        .fill(INDIGO()),
                    )
                    .clicked()
                {
                    let scene_id = app.controller.active_scene_id();
                    let layer_id = format!("cast-w-{}", uuid::Uuid::new_v4().simple());
                    app.controller.add_layer(
                        &scene_id,
                        SceneLayer {
                            id: layer_id.clone(),
                            name: "Wireless Cast Device".to_string(),
                            source_kind: SourceKind::ModuleFeed {
                                module_id: "mod.cast-device".to_string(),
                                feed_id: "wireless".to_string(),
                            },
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: LayerTransform::pip_bottom_right(),
                            portrait: LayerTransform::portrait_top_webcam(),
                            filter: LayerFilter::default(),
                        },
                    );
                    app.selected_layer_id = Some(layer_id);
                }
            });

        ui.add_space(6.0);

        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("LAN Stream Pull (SRT / RTSP / HTTP MJPEG)").size(fs(10.5)).strong());
                ui.add(
                    egui::TextEdit::singleline(&mut app.cast_net_url)
                        .hint_text("rtsp://192.168.1.50:8080/h264_ulaw.sdp")
                        .desired_width(ui.available_width()),
                );
                ui.horizontal(|ui| {
                    if stats.network_pull_active {
                        if ui.button("Stop Stream Pull").clicked() {
                            app.controller.cast_stop_network_pull();
                        }
                    } else if ui.button("Connect Stream").clicked() {
                        match app.controller.cast_start_network_pull(&app.cast_net_url) {
                            Ok(()) => {
                                let scene_id = app.controller.active_scene_id();
                                let layer_id = format!("cast-n-{}", uuid::Uuid::new_v4().simple());
                                app.controller.add_layer(
                                    &scene_id,
                                    SceneLayer {
                                        id: layer_id,
                                        name: "Network Cast Feed".to_string(),
                                        source_kind: SourceKind::ModuleFeed {
                                            module_id: "mod.cast-device".to_string(),
                                            feed_id: "network".to_string(),
                                        },
                                        enabled: true,
                                        visibility: LayerVisibility::Both,
                                        landscape: LayerTransform::pip_bottom_right(),
                                        portrait: LayerTransform::portrait_top_webcam(),
                                        filter: LayerFilter::default(),
                                    },
                                );
                                app.module_status_msg =
                                    Some((true, "Network Cast Pull active".to_string()));
                            }
                            Err(e) => app.module_status_msg = Some((false, e.to_string())),
                        }
                    }
                    ui.label(
                        RichText::new(format!("{} frames", stats.network_frames))
                            .size(fs(9.5))
                            .color(TEXT_MUTED()),
                    );
                });
            });

        ui.add_space(6.0);

        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Wired Android USB Mirroring (ADB / scrcpy)").size(fs(10.5)).strong());
                ui.label(
                    RichText::new(if stats.scrcpy_available {
                        format!("scrcpy ready | ADB devices: {:?}", stats.adb_devices)
                    } else {
                        "Place optional scrcpy.exe & adb.exe in modules/mod.cast-device/runtime/ (or use UVC Capture Card via + Add Source -> Webcam)."
                            .to_string()
                    })
                    .size(fs(9.0))
                    .color(TEXT_MUTED()),
                );
                if stats.scrcpy_available && ui.small_button("Launch Android USB Mirror").clicked() {
                    let serial = stats.adb_devices.first().map(String::as_str);
                    if let Err(e) = app.controller.cast_launch_android_scrcpy(serial) {
                        app.module_status_msg = Some((false, e.to_string()));
                    }
                }
            });
    }

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(4.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_ai_seo_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("AI Stream SEO Generator (Bring Your Own Key)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let mut cfg = app.controller.ai_config();
    let mut cfg_changed = false;

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new("AI Provider & API Key").size(fs(10.5)).strong());
            egui::ComboBox::from_id_salt("ai_provider_combo")
                .selected_text(cfg.provider.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for p in [
                        AiProviderKind::Gemini,
                        AiProviderKind::OpenAi,
                        AiProviderKind::DeepSeek,
                        AiProviderKind::Anthropic,
                        AiProviderKind::OpenRouter,
                        AiProviderKind::CustomOpenAi,
                    ] {
                        if ui.selectable_label(cfg.provider == p, p.label()).clicked() {
                            cfg.provider = p;
                            cfg.model = p.default_model().to_string();
                            cfg_changed = true;
                        }
                    }
                });
            cfg_changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut cfg.api_key)
                        .password(true)
                        .hint_text("Paste your API Key (stored locally)...")
                        .desired_width(ui.available_width()),
                )
                .changed();
            cfg_changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut cfg.model)
                        .hint_text("Model (e.g. gemini-2.5-flash)")
                        .desired_width(ui.available_width()),
                )
                .changed();
            cfg_changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut cfg.custom_base_url)
                        .hint_text("Optional custom base URL")
                        .desired_width(ui.available_width()),
                )
                .changed();
            if cfg_changed {
                app.controller.set_ai_config(cfg.clone());
            }
        });

    ui.add_space(6.0);
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new("Stream Details").size(fs(10.5)).strong());
            ui.add(
                egui::TextEdit::singleline(&mut app.seo_req.topic)
                    .hint_text("Stream Topic / Main Hook")
                    .desired_width(ui.available_width()),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.seo_req.game_or_category)
                    .hint_text("Game / Category (e.g. Valorant, Just Chatting)")
                    .desired_width(ui.available_width()),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.seo_req.language)
                        .hint_text("Language")
                        .desired_width(95.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.seo_req.target_platform)
                        .hint_text("Platform")
                        .desired_width(95.0),
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Generate AI SEO")
                                .size(fs(10.0))
                                .strong()
                                .color(ON_ACCENT()),
                        )
                        .fill(INDIGO()),
                    )
                    .clicked()
                {
                    match app.controller.run_ai_seo(&app.seo_req, true) {
                        Ok(_) => app.module_status_msg = Some((true, "AI SEO generated!".into())),
                        Err(e) => app.module_status_msg = Some((false, e.to_string())),
                    }
                }
                if ui.button("Offline Template").clicked() {
                    let _ = app.controller.run_ai_seo(&app.seo_req, false);
                    app.module_status_msg =
                        Some((true, "Offline SEO draft ready (no API key used)".into()));
                }
            });
        });

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }

    if let Some(res) = app.controller.last_ai_seo() {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), EMERALD()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SEO Output").strong().size(fs(11.0)).color(EMERALD()));
                    if ui.small_button("Copy All").clicked() {
                        let combined = format!(
                            "TITLES:\n- {}\n\nDESCRIPTION:\n{}\n\nTAGS:\n{}\n\nHASHTAGS:\n{}\n\nCHAPTERS:\n{}",
                            res.titles.join("\n- "),
                            res.description,
                            res.tags.join(", "),
                            res.hashtags.join(" "),
                            res.chapters.join("\n")
                        );
                        ui.ctx().copy_text(combined);
                    }
                });
                for (i, t) in res.titles.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}. {t}", i + 1)).size(fs(9.5)));
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(t.clone());
                        }
                    });
                }
                ui.separator();
                ui.label(RichText::new(&res.description).size(fs(9.5)).color(TEXT_MUTED()));
                ui.label(
                    RichText::new(format!("Hashtags: {}", res.hashtags.join(" ")))
                        .size(fs(9.5))
                        .color(CYAN()),
                );
                ui.label(
                    RichText::new(format!("Tags: {}", res.tags.join(", ")))
                        .size(fs(9.0))
                        .color(TEXT_MUTED()),
                );
            });
    }
}

fn show_overlay_builder_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Custom Overlay Builder (Manual + AI)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let packs = app.controller.overlay_packs();
    let active_id = app.controller.active_overlay_pack_id();

    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(active_id.is_none(), "Off").clicked() {
            app.controller.set_active_overlay_pack(None);
        }
        for p in &packs {
            if ui
                .selectable_label(active_id.as_deref() == Some(&p.id), &p.name)
                .clicked()
            {
                app.controller.set_active_overlay_pack(Some(p.id.clone()));
            }
        }
    });

    ui.add_space(4.0);
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Generate Overlay Pack from Prompt (AI Key or Offline)")
                    .size(fs(10.0))
                    .strong(),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.overlay_ai_prompt)
                    .hint_text("e.g. Sakura Pink VTuber frame with Follower Goal")
                    .desired_width(ui.available_width()),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Create & Apply Pack")
                            .size(fs(10.0))
                            .strong()
                            .color(ON_ACCENT()),
                    )
                    .fill(INDIGO()),
                )
                .clicked()
            {
                match app.controller.generate_overlay_with_ai(&app.overlay_ai_prompt) {
                    Ok(p) => {
                        app.module_status_msg =
                            Some((true, format!("Applied overlay '{}'", p.name)));
                    }
                    Err(e) => app.module_status_msg = Some((false, e.to_string())),
                }
            }
        });

    if let Some(aid) = active_id {
        if let Some(mut pack) = packs.into_iter().find(|p| p.id == aid) {
            ui.add_space(6.0);
            let mut changed = false;
            for w in &mut pack.widgets {
                egui::Frame::new()
                    .fill(BG_CARD())
                    .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                    .corner_radius(CornerRadius::same(rad(6)))
                    .inner_margin(egui::Margin::same(7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut w.visible, &w.label).changed();
                        });
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut w.title)
                                    .desired_width(ui.available_width()),
                            )
                            .changed();
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(egui::Slider::new(&mut w.x, 0.0..=0.9).text("X"))
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(&mut w.y, 0.0..=0.95).text("Y"))
                                .changed();
                        });
                    });
                ui.add_space(3.0);
            }
            if changed {
                app.controller.upsert_overlay_pack(pack);
            }
        }
    }

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_live_chat_pro_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Multi-Platform Live Chat & Custom UI (YT / Twitch / TikTok)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let st = app.controller.chat_pro_status();

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new(format!("Twitch: {}", st.twitch_status)).size(fs(9.5)).color(Color32::from_rgb(192, 132, 252)));
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 78.0).max(100.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.chat_twitch_ch)
                        .hint_text("twitch channel")
                        .desired_width(w),
                );
                if ui.small_button("Connect TW").clicked() {
                    if let Err(e) = app.controller.chat_pro_connect_twitch(&app.chat_twitch_ch) {
                        app.module_status_msg = Some((false, e.to_string()));
                    }
                }
            });

            ui.separator();
            ui.label(RichText::new(format!("YouTube: {}", st.youtube_status)).size(fs(9.5)).color(ROSE()));
            ui.add(
                egui::TextEdit::singleline(&mut app.chat_yt_url)
                    .hint_text("YouTube Live URL or Video ID")
                    .desired_width(ui.available_width()),
            );
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 78.0).max(100.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.chat_yt_key)
                        .password(true)
                        .hint_text("YouTube Data API v3 Key")
                        .desired_width(w),
                );
                if ui.small_button("Connect YT").clicked() {
                    if let Err(e) = app
                        .controller
                        .chat_pro_connect_youtube(&app.chat_yt_url, &app.chat_yt_key)
                    {
                        app.module_status_msg = Some((false, e.to_string()));
                    }
                }
            });

            ui.separator();
            ui.label(RichText::new(format!("TikTok: {}", st.tiktok_status)).size(fs(9.5)).color(CYAN()));
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 78.0).max(100.0);
                ui.add(
                    egui::TextEdit::singleline(&mut app.chat_tiktok_ws)
                        .hint_text("ws://127.0.0.1:21213")
                        .desired_width(w),
                );
                if ui.small_button("Connect TT").clicked() {
                    if let Err(e) = app
                        .controller
                        .chat_pro_connect_tiktok(&app.chat_tiktok_ws, "tiktok")
                    {
                        app.module_status_msg = Some((false, e.to_string()));
                    }
                }
            });

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                if ui.small_button("Test Chat").clicked() {
                    app.controller.chat_pro_push_test(
                        ChatPlatform::YouTube,
                        "ViewerBot",
                        "Halo KansoCast! Audio & video jernih!",
                    );
                }
                if ui.small_button("Disconnect All").clicked() {
                    app.controller.chat_pro_disconnect_all();
                }
                let mut vis = app.controller.chat_pro_overlay_visible();
                if ui.checkbox(&mut vis, "Show on Canvas").changed() {
                    app.controller.set_chat_pro_overlay_visible(vis);
                }
            });
        });

    ui.add_space(4.0);
    let mut theme = app.controller.chat_pro_theme();
    let mut th_changed = false;
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new("Custom Chat UI Theme").size(fs(10.5)).strong());
            th_changed |= ui
                .add(egui::Slider::new(&mut theme.font_size, 10.0..=24.0).text("Font Size"))
                .changed();
            let mut max_m = theme.max_messages as u32;
            if ui
                .add(egui::Slider::new(&mut max_m, 2..=12).text("Visible Rows"))
                .changed()
            {
                theme.max_messages = max_m as usize;
                th_changed = true;
            }
            th_changed |= ui.checkbox(&mut theme.show_badges, "Show Badges").changed();
            th_changed |= ui
                .checkbox(&mut theme.show_timestamps, "Show Time")
                .changed();
            if th_changed {
                app.controller.set_chat_pro_theme(theme);
            }
        });

    ui.add_space(4.0);
    for msg in app.controller.chat_pro_messages().into_iter().rev().take(18) {
        let pcol = match msg.platform {
            ChatPlatform::YouTube => ROSE(),
            ChatPlatform::Twitch => Color32::from_rgb(192, 132, 252),
            ChatPlatform::TikTok => CYAN(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&msg.author).strong().size(fs(9.5)).color(pcol));
            ui.label(RichText::new(&msg.text).size(fs(9.5)).color(TEXT_PRIMARY()));
        });
    }

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_auto_subtitle_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Live Auto-Subtitle & Transcript (.srt/.vtt)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let mut cfg = app.controller.subtitle_config();
    let mut changed = false;

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("Status: {}", app.controller.subtitle_status()))
                    .size(fs(9.5))
                    .color(EMERALD()),
            );
            egui::ComboBox::from_id_salt("sub_backend_combo")
                .selected_text(cfg.backend.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for b in [
                        SubtitleBackend::OpenAiWhisper,
                        SubtitleBackend::Deepgram,
                        SubtitleBackend::GeminiAudio,
                        SubtitleBackend::LocalWhisperCli,
                    ] {
                        if ui.selectable_label(cfg.backend == b, b.label()).clicked() {
                            cfg.backend = b;
                            changed = true;
                        }
                    }
                });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lang:").size(fs(9.5)).color(TEXT_MUTED()));
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut cfg.language).desired_width(60.0))
                    .changed();
                changed |= ui
                    .checkbox(&mut cfg.overlay_enabled, "Show Captions on Canvas")
                    .changed();
            });
            if cfg.backend != SubtitleBackend::LocalWhisperCli {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut cfg.api_key)
                            .password(true)
                            .hint_text("Speech-to-Text API Key")
                            .desired_width(ui.available_width()),
                    )
                    .changed();
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("GGML Model:").size(fs(9.5)).color(TEXT_MUTED()));
                    for m in ["ggml-tiny.bin", "ggml-base.bin"] {
                        if ui
                            .selectable_label(cfg.local_model_filename == m, m)
                            .clicked()
                        {
                            cfg.local_model_filename = m.to_string();
                            changed = true;
                        }
                    }
                });
            }
            changed |= ui
                .add(egui::Slider::new(&mut cfg.font_size, 14.0..=32.0).text("Font Size"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut cfg.y_norm, 0.08..=0.90).text("Y Position"))
                .changed();
            if changed {
                app.controller.set_subtitle_config(cfg);
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.small_button("Test Caption").clicked() {
                    app.controller
                        .subtitle_push_test_cue("Halo semuanya! Auto-subtitle KansoCast aktif.");
                }
                if ui.small_button("Export .SRT / .VTT").clicked() {
                    match app.controller.subtitle_export_now() {
                        Ok((srt, _vtt)) => {
                            app.module_status_msg = Some((true, format!("Saved {:?}", srt)));
                        }
                        Err(e) => app.module_status_msg = Some((false, e.to_string())),
                    }
                }
                if ui.small_button("Clear").clicked() {
                    app.controller.subtitle_clear();
                }
            });
        });

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }

    ui.add_space(4.0);
    for cue in app.controller.subtitle_cues().into_iter().rev().take(12) {
        ui.label(RichText::new(format!("• {}", cue.text)).size(fs(9.5)).color(TEXT_PRIMARY()));
    }
}

fn show_pngtuber_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("PNGTuber Reactive Avatar (Zero External Deps)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let mut cfg = app.controller.pngtuber_config();
    let mut changed = false;
    let st = app.controller.pngtuber_state().unwrap_or(PngTuberState::Idle);
    let st_label = match st {
        PngTuberState::Idle => "IDLE",
        PngTuberState::Talk => "TALKING",
        PngTuberState::Blink => "BLINK",
        PngTuberState::TalkBlink => "TALK + BLINK",
        PngTuberState::Scream => "SCREAM",
        PngTuberState::CustomExpression => "EXPRESSION",
    };

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("State: {st_label}")).strong().size(fs(10.5)).color(EMERALD()));
                if ui.small_button("Trigger Joy").clicked() {
                    app.controller.pngtuber_trigger_expression("Joy");
                }
                if ui.small_button("+ Add Layer").clicked() {
                    let scene_id = app.controller.active_scene_id();
                    let layer_id = format!("pngt-{}", uuid::Uuid::new_v4().simple());
                    app.controller.add_layer(
                        &scene_id,
                        SceneLayer {
                            id: layer_id.clone(),
                            name: "PNGTuber Avatar".to_string(),
                            source_kind: SourceKind::ModuleFeed {
                                module_id: "mod.pngtuber".to_string(),
                                feed_id: "avatar".to_string(),
                            },
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: LayerTransform::pip_bottom_right(),
                            portrait: LayerTransform::portrait_top_webcam(),
                            filter: LayerFilter::default(),
                        },
                    );
                    app.selected_layer_id = Some(layer_id);
                }
            });
            ui.add_space(3.0);
            for (lbl, field) in [
                ("Idle PNG (blank = Built-in Mascot)", &mut cfg.idle_path),
                ("Talk PNG", &mut cfg.talk_path),
                ("Blink PNG", &mut cfg.blink_path),
                ("Scream PNG", &mut cfg.scream_path),
            ] {
                ui.label(RichText::new(lbl).size(fs(9.0)).color(TEXT_MUTED()));
                changed |= ui
                    .add(egui::TextEdit::singleline(field).hint_text(r"C:\path\sprite.png").desired_width(ui.available_width()))
                    .changed();
            }
            changed |= ui
                .add(egui::Slider::new(&mut cfg.talk_threshold_db, -55.0..=-15.0).suffix(" dB").text("Talk Thresh"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut cfg.scream_threshold_db, -25.0..=-1.0).suffix(" dB").text("Scream Thresh"))
                .changed();
            changed |= ui
                .add(egui::Slider::new(&mut cfg.bounce_px, 0.0..=35.0).suffix(" px").text("Bounce"))
                .changed();
            if changed {
                app.controller.set_pngtuber_config(cfg);
            }
        });
}

fn show_vrm_vtuber_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("VRM 3D VTuber (wgpu Cel-Shader + VMC / VSeeFace)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let mut cfg = app.controller.vrm_config();
    let mut changed = false;

    if let Some((vmc_port, model_lbl, track)) = app.controller.vrm_status() {
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Model: {model_lbl}")).size(fs(10.5)).color(EMERALD()));
                ui.label(
                    RichText::new(format!(
                        "VMC UDP Port: {vmc_port} | Tracking Packets: {}",
                        track.packets_received
                    ))
                    .size(fs(9.5))
                    .color(TEXT_MUTED()),
                );
                ui.horizontal(|ui| {
                    if ui.small_button("+ Add 3D Avatar Layer").clicked() {
                        let scene_id = app.controller.active_scene_id();
                        let layer_id = format!("vrm-{}", uuid::Uuid::new_v4().simple());
                        app.controller.add_layer(
                            &scene_id,
                            SceneLayer {
                                id: layer_id.clone(),
                                name: "VRM 3D VTuber".to_string(),
                                source_kind: SourceKind::ModuleFeed {
                                    module_id: "mod.vrm-vtuber".to_string(),
                                    feed_id: "avatar".to_string(),
                                },
                                enabled: true,
                                visibility: LayerVisibility::Both,
                                landscape: LayerTransform::pip_bottom_right(),
                                portrait: LayerTransform::portrait_top_webcam(),
                                filter: LayerFilter::default(),
                            },
                        );
                        app.selected_layer_id = Some(layer_id);
                    }
                    if ui.small_button("Use Built-in 3D Mascot").clicked() {
                        app.controller.vrm_clear_model();
                    }
                });
                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut app.vrm_model_path_input)
                        .hint_text(r"C:\path\avatar.vrm or .glb")
                        .desired_width(ui.available_width()),
                );
                if ui.small_button("Load .VRM / .GLB File").clicked() {
                    let p = std::path::PathBuf::from(app.vrm_model_path_input.trim());
                    match app.controller.vrm_load_model(&p) {
                        Ok(n) => app.module_status_msg = Some((true, format!("Loaded 3D '{n}'"))),
                        Err(e) => app.module_status_msg = Some((false, e.to_string())),
                    }
                }
                ui.separator();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.camera_distance, 1.3..=6.0).text("Camera Dist"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.camera_y_offset, -1.5..=1.5).text("Camera Y"))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut cfg.model_yaw_deg, -180.0..=180.0).text("Yaw Deg"))
                    .changed();
                changed |= ui
                    .checkbox(&mut cfg.mic_lipsync_enabled, "Mic Auto Lip-Sync")
                    .changed();
                if changed {
                    app.controller.set_vrm_config(cfg);
                }
            });
    }

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_live2d_vtuber_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Live2D Hybrid (VTube Studio Bridge + BYO-SDK)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let mut url = app.controller.live2d_vts_url();
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new("Path A: VTube Studio WebSocket Plugin API").size(fs(10.5)).strong().color(EMERALD()));
            ui.label(RichText::new(format!("Status: {}", app.controller.live2d_vts_status())).size(fs(9.5)).color(TEXT_MUTED()));
            if ui
                .add(egui::TextEdit::singleline(&mut url).desired_width(ui.available_width()))
                .changed()
            {
                app.controller.set_live2d_vts_url(&url);
            }
            ui.horizontal(|ui| {
                if ui.small_button("Connect & Sync Hotkeys").clicked() {
                    match app.controller.live2d_sync_hotkeys() {
                        Ok(hks) => app.module_status_msg = Some((true, format!("Synced {} hotkeys", hks.len()))),
                        Err(e) => app.module_status_msg = Some((false, e.to_string())),
                    }
                }
                if ui.small_button("+ Transparent Chroma Layer").clicked() {
                    let scene_id = app.controller.active_scene_id();
                    let layer_id = format!("l2d-vts-{}", uuid::Uuid::new_v4().simple());
                    app.controller.add_layer(
                        &scene_id,
                        SceneLayer {
                            id: layer_id.clone(),
                            name: "VTube Studio Capture".to_string(),
                            source_kind: SourceKind::WindowCapture,
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: LayerTransform::pip_bottom_right(),
                            portrait: LayerTransform::portrait_top_webcam(),
                            filter: LayerFilter {
                                chroma_key_enabled: true,
                                ..LayerFilter::default()
                            },
                        },
                    );
                    app.selected_layer_id = Some(layer_id);
                }
            });
            ui.horizontal_wrapped(|ui| {
                for hk in app.controller.live2d_hotkeys() {
                    if ui.small_button(&hk.name).clicked() {
                        let _ = app.controller.live2d_trigger_hotkey(&hk.hotkey_id);
                    }
                }
            });
        });

    ui.add_space(5.0);
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(7)))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.label(RichText::new("Path B: Native Cubism BYO-SDK (Optional)").size(fs(10.5)).strong().color(AMBER()));
            if let Some(probe) = app.controller.live2d_probe_sdk() {
                ui.label(RichText::new(&probe.message).size(fs(9.0)).color(if probe.symbols_verified { EMERALD() } else { TEXT_MUTED() }));
            }
            ui.add(
                egui::TextEdit::singleline(&mut app.live2d_model3_path_input)
                    .hint_text(r"C:\path\model.model3.json")
                    .desired_width(ui.available_width()),
            );
            if ui.small_button("Inspect .model3.json").clicked() {
                let p = std::path::PathBuf::from(app.live2d_model3_path_input.trim());
                match app.controller.live2d_inspect_model3(&p) {
                    Ok(m) => {
                        app.module_status_msg = Some((
                            true,
                            format!(
                                "MOC3: {:?} | Textures: {} | Expressions: {}",
                                m.moc3_path,
                                m.texture_paths.len(),
                                m.expression_count
                            ),
                        ));
                    }
                    Err(e) => app.module_status_msg = Some((false, e.to_string())),
                }
            }
        });

    if let Some((ok, ref msg)) = app.module_status_msg {
        ui.add_space(3.0);
        ui.label(RichText::new(msg).size(fs(9.5)).color(if ok { EMERALD() } else { ROSE() }));
    }
}

fn show_clip_trimmer_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Instant Clip Trimmer & 9:16 Shorts Exporter")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.marker_label_input)
                .hint_text("Highlight marker note")
                .desired_width(170.0),
        );
        if ui.button(format!("{} Tandai Momen", ph::FLAG)).clicked() {
            let mk = app.controller.drop_highlight_marker(&app.marker_label_input);
            app.module_status_msg = Some((
                true,
                format!("Marker dropped at {}s ({})", mk.timestamp_secs, mk.label),
            ));
        }
    });
    let markers = app.controller.highlight_markers();
    if !markers.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for m in markers.iter().rev().take(6) {
                if ui
                    .small_button(format!("{}s: {}", m.timestamp_secs, m.label))
                    .clicked()
                {
                    app.clip_start_secs = (m.timestamp_secs as f32 - 10.0).max(0.0);
                    app.clip_end_secs = (m.timestamp_secs as f32 + 5.0).max(app.clip_start_secs + 1.0);
                    app.clip_title_input = m.label.clone();
                }
            }
        });
    }

    ui.separator();
    let clips = app.controller.clip_list_media();
    if app.clip_selected_path.is_empty() {
        if let Some(first) = clips.first() {
            app.clip_selected_path = first.path.to_string_lossy().into_owned();
        }
    }
    ui.label(RichText::new(format!("Recorded Clips ({})", clips.len())).size(fs(10.5)).strong());
    for c in clips.iter().take(6) {
        let p_str = c.path.to_string_lossy().into_owned();
        let selected = app.clip_selected_path == p_str;
        if ui
            .selectable_label(selected, format!("{} ({:.1} MB)", c.name, c.size_bytes as f64 / (1024.0 * 1024.0)))
            .clicked()
        {
            app.clip_selected_path = p_str;
        }
    }

    ui.separator();
    ui.add(
        egui::TextEdit::singleline(&mut app.clip_selected_path)
            .hint_text(r"C:\path\to\recording.mkv")
            .desired_width(ui.available_width()),
    );
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut app.clip_start_secs).speed(0.5).range(0.0..=36000.0).prefix("In: ").suffix("s"));
        ui.add(egui::DragValue::new(&mut app.clip_end_secs).speed(0.5).range(0.5..=36000.0).prefix("Out: ").suffix("s"));
    });
    ui.add(
        egui::TextEdit::singleline(&mut app.clip_title_input)
            .hint_text("Output clip title")
            .desired_width(ui.available_width()),
    );

    let st = app.controller.clip_job_status();
    ui.add_enabled_ui(!st.busy && !app.clip_selected_path.trim().is_empty(), |ui| {
        ui.horizontal(|ui| {
            if ui.button(format!("{} Potong Cepat (Lossless)", ph::SCISSORS)).clicked() {
                app.controller.clip_export_async(
                    std::path::PathBuf::from(app.clip_selected_path.trim()),
                    app.clip_start_secs,
                    app.clip_end_secs,
                    ClipExportMode::LosslessTrim,
                    app.clip_title_input.clone(),
                );
            }
            if ui.button(format!("{} Ekspor 9:16 Short", ph::DEVICE_MOBILE)).clicked() {
                app.controller.clip_export_async(
                    std::path::PathBuf::from(app.clip_selected_path.trim()),
                    app.clip_start_secs,
                    app.clip_end_secs,
                    ClipExportMode::Vertical9x16,
                    app.clip_title_input.clone(),
                );
            }
        });
    });
    if st.busy {
        ui.label(RichText::new("Exporting via FFmpeg...").color(AMBER()).size(fs(10.0)));
    } else if let Some(ref p) = st.last_output {
        ui.label(RichText::new(format!("Saved: {:?}", p)).color(EMERALD()).size(fs(9.5)));
    } else if let Some(ref err) = st.last_error {
        ui.label(RichText::new(err).color(ROSE()).size(fs(9.5)));
    }
}

fn show_soundboard_tts_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Soundboard Pad & Offline SAPI TTS")
            .strong()
            .size(fs(12.0))
            .color(EMERALD()),
    );
    let pads = app.controller.soundboard_pads();
    ui.horizontal_wrapped(|ui| {
        for pad in pads {
            let col = Color32::from_rgb(pad.color[0], pad.color[1], pad.color[2]);
            let btn = egui::Button::new(RichText::new(&pad.label).strong().size(fs(10.5)).color(TEXT_PRIMARY()))
                .fill(BG_CONTROL())
                .stroke(Stroke::new(sw(1.0), col))
                .min_size(Vec2::new(92.0, 32.0));
            if ui.add(btn).clicked() {
                if let Err(err) = app.controller.soundboard_play_pad(&pad.id) {
                    app.module_status_msg = Some((false, err.to_string()));
                }
            }
        }
    });

    ui.separator();
    ui.label(RichText::new("Offline Windows SAPI Text-to-Speech").size(fs(10.5)).strong());
    ui.add(
        egui::TextEdit::multiline(&mut app.tts_text_input)
            .desired_rows(2)
            .desired_width(ui.available_width()),
    );
    ui.add(egui::Slider::new(&mut app.tts_rate, -4..=4).text("Speed"));
    if ui.button(format!("{} Putar Suara ke Live (Track 1)", ph::SPEAKER_HIGH)).clicked() {
        match app.controller.soundboard_speak_tts(&app.tts_text_input, app.tts_rate) {
            Ok(()) => app.module_status_msg = Some((true, "Spoke TTS into Track 1 + Monitor".into())),
            Err(e) => app.module_status_msg = Some((false, e.to_string())),
        }
    }
}

fn show_auto_switcher_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Auto Scene Switcher (Win32 Active Window Rules)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    let Some((mut enabled, fg, mut rules)) = app.controller.auto_switcher_state() else {
        return;
    };
    if ui.checkbox(&mut enabled, "Enable Automatic Scene Switching").changed() {
        app.controller.auto_switcher_set_enabled(enabled);
    }
    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(6)))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Foreground Process: {} | Title: {}",
                    if fg.process_name.is_empty() { "-" } else { &fg.process_name },
                    if fg.title.is_empty() { "-" } else { &fg.title }
                ))
                .size(fs(9.5))
                .color(EMERALD()),
            );
        });

    let scenes = app.controller.scenes();
    ui.separator();
    ui.add(
        egui::TextEdit::singleline(&mut app.switcher_pattern_input)
            .hint_text("Process/Title substring (e.g. Valorant, chrome.exe)")
            .desired_width(ui.available_width()),
    );
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.switcher_match_process, "Match Process");
        if !scenes.is_empty() {
            app.switcher_scene_idx = app.switcher_scene_idx.min(scenes.len() - 1);
            egui::ComboBox::from_id_salt("auto_switch_scene")
                .selected_text(&scenes[app.switcher_scene_idx].name)
                .width(120.0)
                .show_ui(ui, |ui| {
                    for (i, sc) in scenes.iter().enumerate() {
                        ui.selectable_value(&mut app.switcher_scene_idx, i, &sc.name);
                    }
                });
        }
        if ui.button("+ Add Rule").clicked()
            && !app.switcher_pattern_input.trim().is_empty()
            && !scenes.is_empty()
        {
            rules.push(SceneSwitchRule {
                id: uuid::Uuid::new_v4().to_string(),
                pattern: app.switcher_pattern_input.trim().to_string(),
                match_process: app.switcher_match_process,
                target_scene_id: scenes[app.switcher_scene_idx].id.clone(),
                enabled: true,
            });
            app.controller.auto_switcher_set_rules(rules.clone());
        }
    });

    let mut changed = false;
    let mut remove_idx = None;
    for (i, r) in rules.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if ui.checkbox(&mut r.enabled, "").changed() {
                changed = true;
            }
            ui.label(
                RichText::new(format!(
                    "[{}] '{}' -> {}",
                    if r.match_process { "Proc" } else { "Title" },
                    r.pattern,
                    r.target_scene_id
                ))
                .size(fs(10.0)),
            );
            if ui.small_button("×").clicked() {
                remove_idx = Some(i);
            }
        });
    }
    if let Some(ri) = remove_idx {
        rules.remove(ri);
        changed = true;
    }
    if changed {
        app.controller.auto_switcher_set_rules(rules);
    }
}

fn show_virtual_cam_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Virtual Camera Output (Zero-Driver MJPEG + DShow)")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    if let Some((stats, qr_opt)) = app.controller.virtual_cam_status() {
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Browser / OBS / LAN MJPEG Feed:").size(fs(10.5)).strong());
                ui.label(RichText::new(&stats.mjpeg_url).size(fs(10.0)).color(EMERALD()));
                ui.label(
                    RichText::new(format!(
                        "Viewers: {} • Served Frames: {}",
                        stats.connected_clients, stats.frames_served
                    ))
                    .size(fs(9.5))
                    .color(TEXT_MUTED()),
                );
                if let Some((qw, ref cells)) = qr_opt {
                    ui.add_space(4.0);
                    draw_qr_widget(ui, qw, cells, 120.0);
                }
            });
        ui.add_space(5.0);
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Detected DirectShow Virtual Cam Drivers:").size(fs(10.0)).strong());
                if stats.directshow_devices.is_empty() {
                    ui.label(
                        RichText::new("None installed locally — MJPEG URL works out-of-the-box.")
                            .size(fs(9.5))
                            .color(TEXT_MUTED()),
                    );
                } else {
                    for d in &stats.directshow_devices {
                        ui.label(RichText::new(format!("• {d}")).size(fs(9.5)).color(EMERALD()));
                    }
                }
            });
    }
}

fn show_browser_source_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Lightweight Browser Source (System Edge/Chrome)")
            .strong()
            .size(fs(12.0))
            .color(INDIGO()),
    );
    let Some((mut cfg, status, browser_bin, frames)) = app.controller.browser_source_info() else {
        return;
    };
    ui.label(
        RichText::new(format!(
            "Runtime: {} | Frames: {frames}",
            browser_bin.as_deref().unwrap_or("Built-in HTTP Card Mode")
        ))
        .size(fs(9.5))
        .color(TEXT_MUTED()),
    );
    ui.label(RichText::new(&status).size(fs(9.5)).color(EMERALD()));
    ui.add(
        egui::TextEdit::singleline(&mut app.browser_url_input)
            .hint_text("https://widget-url.example/overlay")
            .desired_width(ui.available_width()),
    );
    ui.horizontal(|ui| {
        if ui.button("Apply URL & Refresh").clicked() {
            cfg.url = app.browser_url_input.trim().to_string();
            app.controller.browser_source_set_config(cfg.clone());
        }
        if ui.checkbox(&mut cfg.use_headless_browser, "Use System Edge/Chrome Headless").changed() {
            app.controller.browser_source_set_config(cfg);
        }
    });
    if ui.small_button("+ Add Browser Overlay to Active Scene").clicked() {
        let scene_id = app.controller.active_scene_id();
        let id = format!("web-{}", uuid::Uuid::new_v4().simple());
        app.controller.add_layer(
            &scene_id,
            SceneLayer {
                id: id.clone(),
                name: "Browser Overlay".to_string(),
                source_kind: SourceKind::ModuleFeed {
                    module_id: "mod.browser-source".to_string(),
                    feed_id: "web".to_string(),
                },
                enabled: true,
                visibility: LayerVisibility::Both,
                landscape: LayerTransform::lower_third(),
                portrait: LayerTransform::portrait_top_webcam(),
                filter: LayerFilter::default(),
            },
        );
        app.selected_layer_id = Some(id);
    }
}

fn show_guest_collab_tab(app: &mut KansoApp, ui: &mut egui::Ui) {
    ui.label(
        RichText::new("Remote Guest Collab Studio & ASIO Prober")
            .strong()
            .size(fs(12.0))
            .color(CYAN()),
    );
    if let Some((invite_url, qr_opt, slots, asio)) = app.controller.guest_collab_info() {
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new("Browser Guest Invite (Slot 1):").size(fs(10.0)).strong());
                ui.label(RichText::new(&invite_url).size(fs(9.5)).color(EMERALD()));
                if let Some((qw, ref cells)) = qr_opt {
                    ui.add_space(4.0);
                    draw_qr_widget(ui, qw, cells, 118.0);
                }
            });

        ui.add_space(4.0);
        for st in slots {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{}: {} ({}f)",
                        st.label, st.resolution, st.frames_received
                    ))
                    .size(fs(9.5))
                    .color(if st.frames_received > 0 { EMERALD() } else { TEXT_MUTED() }),
                );
                if ui.small_button("+ Layer").clicked() && st.slot_index <= MAX_GUEST_SLOTS {
                    let scene_id = app.controller.active_scene_id();
                    let id = format!("guest-{}-{}", st.slot_index, uuid::Uuid::new_v4().simple());
                    app.controller.add_layer(
                        &scene_id,
                        SceneLayer {
                            id: id.clone(),
                            name: st.label.clone(),
                            source_kind: SourceKind::ModuleFeed {
                                module_id: "mod.guest-collab".to_string(),
                                feed_id: format!("guest-{}", st.slot_index),
                            },
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: LayerTransform::pip_bottom_right(),
                            portrait: LayerTransform::portrait_top_webcam(),
                            filter: LayerFilter::default(),
                        },
                    );
                    app.selected_layer_id = Some(id);
                }
            });
        }

        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.guest_srt_input)
                .hint_text("Optional Guest SRT URL (srt://...:9000)")
                .desired_width(ui.available_width()),
        );
        ui.horizontal(|ui| {
            if ui.small_button("Pull SRT -> Guest 1").clicked() {
                if let Err(e) = app.controller.guest_collab_start_srt(1, &app.guest_srt_input) {
                    app.module_status_msg = Some((false, e.to_string()));
                }
            }
            if ui.small_button("Stop SRT").clicked() {
                app.controller.guest_collab_stop_srt();
            }
        });

        ui.separator();
        ui.label(RichText::new(format!("ASIO Drivers Detected ({}):", asio.len())).size(fs(10.0)).strong());
        if asio.is_empty() {
            ui.label(RichText::new("No HKLM\\SOFTWARE\\ASIO devices found.").size(fs(9.0)).color(TEXT_MUTED()));
        } else {
            for drv in asio {
                ui.label(RichText::new(format!("• {}", drv.name)).size(fs(9.5)).color(EMERALD()));
            }
        }
    }
}
