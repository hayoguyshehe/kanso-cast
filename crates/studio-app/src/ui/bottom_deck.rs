use core_types::{
    AudioSourceKind, LayerFilter, LayerTransform, LayerVisibility, OutputContainer, SceneLayer,
    SourceKind, TransitionKind,
};
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::palette::*;
use super::{
    KansoApp, AMBER, BG_CARD, BG_CONTROL, BORDER_SUBTLE, CYAN, EMERALD, INDIGO, ON_ACCENT, ROSE,
    TEXT_MUTED, TEXT_PRIMARY,
};

fn next_visibility(v: LayerVisibility) -> LayerVisibility {
    match v {
        LayerVisibility::Both => LayerVisibility::StreamOnly,
        LayerVisibility::StreamOnly => LayerVisibility::RecordOnly,
        LayerVisibility::RecordOnly => LayerVisibility::Both,
    }
}

fn visibility_meta(v: LayerVisibility) -> (&'static str, Color32) {
    match v {
        LayerVisibility::Both => ("Semua", EMERALD()),
        LayerVisibility::StreamOnly => ("Live", CYAN()),
        LayerVisibility::RecordOnly => ("Rekam", AMBER()),
    }
}

fn db_to_frac(db: f32) -> f32 {
    ((db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn unique_layer_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("layer-{prefix}-{nanos}")
}

pub fn show(app: &mut KansoApp, ui: &mut egui::Ui) {
    let total_w = ui.available_width();
    let total_h = ui.available_height();
    let gap = 8.0;
    let usable = (total_w - gap * 3.0).max(520.0);
    let w_scenes = (usable * 0.17).clamp(130.0, 220.0);
    let w_layers = (usable * 0.25).max(170.0);
    let w_audio = (usable * 0.30).max(200.0);
    let w_output = (usable - w_scenes - w_layers - w_audio).max(190.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        deck_column(ui, w_scenes, total_h, CYAN(), |ui| {
            show_scenes_body(app, ui);
        });
        deck_column(ui, w_layers, total_h, INDIGO(), |ui| {
            show_layers_body(app, ui);
        });
        deck_column(ui, w_audio, total_h, EMERALD(), |ui| {
            show_audio_body(app, ui);
        });
        deck_column(ui, w_output, total_h, CYAN(), |ui| {
            show_output_body(app, ui);
        });
    });
}

fn deck_column(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    accent: Color32,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            ui.set_min_size(Vec2::new(width, height));
            ui.set_max_size(Vec2::new(width, height));
            card_frame_styled(ui, Some(accent), |ui| {
                let inner_w = (width - 24.0).max(60.0);
                let inner_h = (height - 24.0).max(60.0);
                ui.set_width(inner_w);
                ui.set_min_height(inner_h);
                ui.set_max_height(inner_h);
                body(ui);
            });
        },
    );
}

fn show_scenes_body(app: &mut KansoApp, ui: &mut egui::Ui) {
    let scenes = app.controller.scenes();
    let active_scene_id = app.controller.active_scene_id();

    section_heading(ui, ph::FILM_SLATE, "Adegan", CYAN());
    ui.separator();

    let scroll_h = if app.simple_mode {
        (ui.available_height() - 4.0).max(60.0)
    } else {
        (ui.available_height() - 72.0).max(52.0)
    };
    egui::ScrollArea::vertical()
        .id_salt("scenes_scroll")
        .auto_shrink([false, false])
        .max_height(scroll_h)
        .show(ui, |ui| {
            for scene in &scenes {
                let active = scene.id == active_scene_id;
                let (sc_fg, sc_fill, sc_stroke) = if active && is_brutalist() {
                    (ON_ACCENT(), CYAN(), BORDER_SUBTLE())
                } else if active {
                    (CYAN(), tint(CYAN(), 32), CYAN())
                } else {
                    (TEXT_PRIMARY(), BG_CARD(), BORDER_SUBTLE())
                };
                let btn = egui::Button::new(
                    RichText::new(&scene.name)
                        .size(fs(11.0))
                        .strong()
                        .color(sc_fg),
                )
                .min_size(Vec2::new(ui.available_width(), 28.0))
                .fill(sc_fill)
                .stroke(Stroke::new(sw(1.0), sc_stroke));
                if ui.add(btn).clicked() {
                    app.controller.set_active_scene(&scene.id);
                    app.selected_layer_id = scene.layers.last().map(|l| l.id.clone());
                }
            }
        });

    if !app.simple_mode {
        let mut trans = app.controller.transition_config();
        let mut trans_changed = false;
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Efek:").size(fs(10.0)).color(TEXT_MUTED()));
            let t_label = match trans.kind {
                TransitionKind::Cut => "Cut",
                TransitionKind::Fade => "Fade",
                TransitionKind::SlideLeft => "Slide",
                TransitionKind::MoveMorph => "Morph",
            };
            egui::ComboBox::from_id_salt("scene_transition_combo")
                .selected_text(t_label)
                .width(72.0)
                .show_ui(ui, |ui| {
                    trans_changed |= ui
                        .selectable_value(&mut trans.kind, TransitionKind::Cut, "Cut")
                        .changed();
                    trans_changed |= ui
                        .selectable_value(&mut trans.kind, TransitionKind::Fade, "Fade")
                        .changed();
                    trans_changed |= ui
                        .selectable_value(&mut trans.kind, TransitionKind::SlideLeft, "Slide")
                        .changed();
                    trans_changed |= ui
                        .selectable_value(&mut trans.kind, TransitionKind::MoveMorph, "Morph")
                        .changed();
                });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for ms in [150u32, 300u32, 600u32] {
                if ui
                    .selectable_label(trans.duration_ms == ms, format!("{ms}"))
                    .clicked()
                {
                    trans.duration_ms = ms;
                    trans_changed = true;
                }
            }
        });
        if trans_changed {
            app.controller.set_transition_config(trans);
        }
    }
}

fn show_layers_body(app: &mut KansoApp, ui: &mut egui::Ui) {
    let scenes = app.controller.scenes();
    let active_scene_id = app.controller.active_scene_id();

    ui.horizontal(|ui| {
        section_heading(ui, ph::STACK, "Isi Layar", INDIGO());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let webcams = app.controller.webcams();
                        ui.menu_button(
                            RichText::new(format!("{} Tambah", ph::PLUS_CIRCLE))
                                .size(fs(10.5))
                                .strong()
                                .color(CYAN()),
                            |ui| {
                                ui.set_min_width(210.0);
                                if ui
                                    .button(format!("{} Layar / Game (WGC)", ph::MONITOR))
                                    .clicked()
                                {
                                    let id = unique_layer_id("disp");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
                                            name: "Layar / Game".to_string(),
                                            source_kind: SourceKind::DisplayCapture,
                                            enabled: true,
                                            visibility: LayerVisibility::Both,
                                            landscape: LayerTransform::full_canvas(),
                                            portrait: LayerTransform::portrait_bottom_game(),
                                            filter: LayerFilter::default(),
                                        },
                                    );
                                    app.selected_layer_id = Some(id);
                                    ui.close_menu();
                                }

                                ui.menu_button(
                                    format!("{} Kamera Webcam ({})", ph::VIDEO_CAMERA, webcams.len()),
                                    |ui| {
                                        if webcams.is_empty() {
                                            ui.label(
                                                RichText::new("Belum ada kamera terdeteksi")
                                                    .color(TEXT_MUTED()),
                                            );
                                        } else {
                                            for wc in &webcams {
                                                if ui
                                                    .button(format!("{}: {}", wc.index, wc.name))
                                                    .clicked()
                                                {
                                                    let id = unique_layer_id("cam");
                                                    app.controller.add_layer(
                                                        &active_scene_id,
                                                        SceneLayer {
                                                            id: id.clone(),
                                                            name: wc.name.clone(),
                                                            source_kind: SourceKind::Webcam {
                                                                device_index: wc.index,
                                                                device_name: wc.name.clone(),
                                                            },
                                                            enabled: true,
                                                            visibility: LayerVisibility::Both,
                                                            landscape:
                                                                LayerTransform::pip_bottom_right(),
                                                            portrait:
                                                                LayerTransform::portrait_top_webcam(
                                                                ),
                                                            filter: LayerFilter::default(),
                                                        },
                                                    );
                                                    app.selected_layer_id = Some(id);
                                                    app.active_dock_tab = "inspector".to_string();
                                                    ui.close_menu();
                                                }
                                            }
                                        }
                                        ui.separator();
                                        if ui
                                            .button(format!("{} Muat Ulang Kamera", ph::ARROWS_CLOCKWISE))
                                            .clicked()
                                        {
                                            app.controller.refresh_webcams();
                                        }
                                    },
                                );

                                if ui.button(format!("{} Teks Judul / Banner", ph::TEXT_T)).clicked() {
                                    let id = unique_layer_id("txt");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
                                            name: "Teks Banner".to_string(),
                                            source_kind: SourceKind::Text {
                                                content: "KANSOCAST • LIVE".to_string(),
                                                font_size: 30.0,
                                                color: [248, 250, 252, 255],
                                                bg_color: Some([14, 116, 144, 210]),
                                            },
                                            enabled: true,
                                            visibility: LayerVisibility::Both,
                                            landscape: LayerTransform::lower_third(),
                                            portrait: LayerTransform {
                                                x: 0.06,
                                                y: 0.03,
                                                w: 0.88,
                                                h: 0.06,
                                                ..LayerTransform::lower_third()
                                            },
                                            filter: LayerFilter::default(),
                                        },
                                    );
                                    app.selected_layer_id = Some(id);
                                    app.active_dock_tab = "inspector".to_string();
                                    ui.close_menu();
                                }

                                if ui
                                    .button(format!("{} Gambar / Logo (PNG/JPG)", ph::IMAGE))
                                    .clicked()
                                {
                                    let id = unique_layer_id("img");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
                                            name: "Gambar / Logo".to_string(),
                                            source_kind: SourceKind::Image {
                                                path: String::new(),
                                            },
                                            enabled: true,
                                            visibility: LayerVisibility::Both,
                                            landscape: LayerTransform::pip_bottom_right(),
                                            portrait: LayerTransform::portrait_top_webcam(),
                                            filter: LayerFilter::default(),
                                        },
                                    );
                                    app.selected_layer_id = Some(id);
                                    app.active_dock_tab = "inspector".to_string();
                                    ui.close_menu();
                                }

                                if ui
                                    .button(format!("{} Latar Gradasi Warna", ph::GRADIENT))
                                    .clicked()
                                {
                                    let id = unique_layer_id("grad");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
                                            name: "Latar Gradasi".to_string(),
                                            source_kind: SourceKind::ColorBackdrop {
                                                color_a: [40, 36, 52, 255],
                                                color_b: [122, 108, 184, 255],
                                            },
                                            enabled: true,
                                            visibility: LayerVisibility::Both,
                                            landscape: LayerTransform::full_canvas(),
                                            portrait: LayerTransform::full_canvas(),
                                            filter: LayerFilter::default(),
                                        },
                                    );
                                    app.selected_layer_id = Some(id);
                                    ui.close_menu();
                                }

                                if app.controller.is_module_installed("mod.cast-device")
                                    || app.controller.is_module_installed("mod.pngtuber")
                                    || app.controller.is_module_installed("mod.vrm-vtuber")
                                    || app.controller.is_module_installed("mod.browser-source")
                                    || app.controller.is_module_installed("mod.guest-collab")
                                {
                                    ui.separator();
                                    ui.label(
                                        RichText::new("Dari Modul Terpasang")
                                            .size(fs(9.5))
                                            .color(TEXT_MUTED()),
                                    );
                                }

                                if app.controller.is_module_installed("mod.cast-device")
                                    && ui
                                        .button(format!("{} Layar HP Wireless Cast", ph::DEVICE_MOBILE))
                                        .clicked()
                                {
                                    let id = unique_layer_id("cast");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
                                            name: "Wireless Cast".to_string(),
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
                                    app.selected_layer_id = Some(id);
                                    app.active_dock_tab = "mod.cast-device".to_string();
                                    ui.close_menu();
                                }

                                if app.controller.is_module_installed("mod.pngtuber")
                                    && ui.button("PNGTuber Avatar").clicked()
                                {
                                    let id = unique_layer_id("pngt");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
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
                                    app.selected_layer_id = Some(id);
                                    app.active_dock_tab = "mod.pngtuber".to_string();
                                    ui.close_menu();
                                }

                                if app.controller.is_module_installed("mod.vrm-vtuber")
                                    && ui.button("VRM 3D VTuber").clicked()
                                {
                                    let id = unique_layer_id("vrm");
                                    app.controller.add_layer(
                                        &active_scene_id,
                                        SceneLayer {
                                            id: id.clone(),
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
                                    app.selected_layer_id = Some(id);
                                    app.active_dock_tab = "mod.vrm-vtuber".to_string();
                                    ui.close_menu();
                                }

                                if app.controller.is_module_installed("mod.browser-source")
                                    && ui.button("Browser Overlay (Web)").clicked()
                                {
                                    let id = unique_layer_id("web");
                                    app.controller.add_layer(
                                        &active_scene_id,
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
                                    app.active_dock_tab = "mod.browser-source".to_string();
                                    ui.close_menu();
                                }

                                if app.controller.is_module_installed("mod.guest-collab") {
                                    ui.menu_button("Kamera Tamu (Guest)", |ui| {
                                        for slot in 1..=4 {
                                            if ui.button(format!("Tamu #{slot}")).clicked() {
                                                let id = unique_layer_id(&format!("guest{slot}"));
                                                app.controller.add_layer(
                                                    &active_scene_id,
                                                    SceneLayer {
                                                        id: id.clone(),
                                                        name: format!("Tamu #{slot}"),
                                                        source_kind: SourceKind::ModuleFeed {
                                                            module_id: "mod.guest-collab"
                                                                .to_string(),
                                                            feed_id: format!("guest-{slot}"),
                                                        },
                                                        enabled: true,
                                                        visibility: LayerVisibility::Both,
                                                        landscape:
                                                            LayerTransform::pip_bottom_right(),
                                                        portrait:
                                                            LayerTransform::portrait_top_webcam(),
                                                        filter: LayerFilter::default(),
                                                    },
                                                );
                                                app.selected_layer_id = Some(id);
                                                app.active_dock_tab =
                                                    "mod.guest-collab".to_string();
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                }
                            },
                        );
                    });
                });
                ui.separator();

                let active_scene = scenes
                    .iter()
                    .find(|s| s.id == active_scene_id)
                    .or_else(|| scenes.first());

                egui::ScrollArea::vertical()
                    .id_salt("sources_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(scene) = active_scene {
                            for layer in scene.layers.iter().rev() {
                                let is_sel = app.selected_layer_id.as_deref() == Some(&layer.id);
                                let locked = layer.transform_for(app.editing_portrait_canvas).locked;

                                egui::Frame::new()
                                    .fill(if is_sel {
                                        if is_brutalist() {
                                            BG_CONTROL()
                                        } else {
                                            tint(CYAN(), 22)
                                        }
                                    } else {
                                        BG_CARD()
                                    })
                                    .stroke(Stroke::new(
                                        sw(1.0),
                                        if is_brutalist() {
                                            BORDER_SUBTLE()
                                        } else if is_sel {
                                            CYAN()
                                        } else {
                                            BORDER_SUBTLE()
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(rad(7)))
                                    .inner_margin(egui::Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        // Row 1: Visibility eye + truncated name + delete
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let eye_icon = if layer.enabled {
                                                ph::EYE
                                            } else {
                                                ph::EYE_SLASH
                                            };
                                            let eye_col = if layer.enabled {
                                                CYAN()
                                            } else {
                                                TEXT_MUTED()
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(eye_icon)
                                                            .size(fs(11.5))
                                                            .color(eye_col),
                                                    )
                                                    .fill(BG_CONTROL())
                                                    .min_size(Vec2::new(24.0, 22.0)),
                                                )
                                                .on_hover_text(if layer.enabled {
                                                    "Sembunyikan layer"
                                                } else {
                                                    "Tampilkan layer"
                                                })
                                                .clicked()
                                            {
                                                app.controller
                                                    .toggle_layer_enabled(&scene.id, &layer.id);
                                            }

                                            let name_lbl = if locked {
                                                format!("{} {}", ph::LOCK, layer.name)
                                            } else {
                                                layer.name.clone()
                                            };

                                            // Reserve right width for Delete so name never overlaps it.
                                            let name_w = (ui.available_width() - 32.0).max(40.0);
                                            let resp = ui.add_sized(
                                                Vec2::new(name_w, 22.0),
                                                egui::Label::new(
                                                    RichText::new(name_lbl)
                                                        .size(fs(11.0))
                                                        .color(if layer.enabled {
                                                            TEXT_PRIMARY()
                                                        } else {
                                                            TEXT_MUTED()
                                                        }),
                                                )
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                            );
                                            if resp.clicked() {
                                                app.selected_layer_id = Some(layer.id.clone());
                                            }

                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(ph::TRASH)
                                                                    .size(fs(11.0))
                                                                    .color(ROSE()),
                                                            )
                                                            .frame(false)
                                                            .min_size(Vec2::new(22.0, 22.0)),
                                                        )
                                                        .on_hover_text("Hapus layer ini")
                                                        .clicked()
                                                    {
                                                        app.controller
                                                            .remove_layer(&scene.id, &layer.id);
                                                    }
                                                },
                                            );
                                        });

                                        // Row 2 (non-overlapping actions for selected layer or Pro mode)
                                        if is_sel || !app.simple_mode {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(ph::CARET_UP)
                                                                .size(fs(10.5)),
                                                        )
                                                        .min_size(Vec2::new(24.0, 22.0)),
                                                    )
                                                    .on_hover_text("Naikkan urutan layer")
                                                    .clicked()
                                                {
                                                    app.controller
                                                        .move_layer(&scene.id, &layer.id, 1);
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(ph::CARET_DOWN)
                                                                .size(fs(10.5)),
                                                        )
                                                        .min_size(Vec2::new(24.0, 22.0)),
                                                    )
                                                    .on_hover_text("Turunkan urutan layer")
                                                    .clicked()
                                                {
                                                    app.controller
                                                        .move_layer(&scene.id, &layer.id, -1);
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(format!(
                                                                "{} Edit",
                                                                ph::SLIDERS
                                                            ))
                                                            .size(fs(10.0))
                                                            .color(CYAN()),
                                                        )
                                                        .min_size(Vec2::new(48.0, 22.0)),
                                                    )
                                                    .on_hover_text(
                                                        "Buka pengaturan warna, sensor & ukuran",
                                                    )
                                                    .clicked()
                                                {
                                                    app.selected_layer_id = Some(layer.id.clone());
                                                    app.active_dock_tab = "inspector".to_string();
                                                }

                                                if !app.simple_mode {
                                                    let (v_lbl, v_col) =
                                                        visibility_meta(layer.visibility);
                                                    let v_btn = egui::Button::new(
                                                        RichText::new(v_lbl)
                                                            .size(fs(9.5))
                                                            .strong()
                                                            .color(v_col),
                                                    )
                                                    .min_size(Vec2::new(44.0, 22.0))
                                                    .fill(tint(v_col, 26))
                                                    .stroke(Stroke::new(
                                                        sw(1.0),
                                                        if is_brutalist() {
                                                            BORDER_SUBTLE()
                                                        } else {
                                                            v_col
                                                        },
                                                    ));
                                                    if ui
                                                        .add(v_btn)
                                                        .on_hover_text(
                                                            "Tampil di Live saja / Rekam saja / Semua",
                                                        )
                                                        .clicked()
                                                    {
                                                        app.controller.set_layer_visibility(
                                                            &scene.id,
                                                            &layer.id,
                                                            next_visibility(layer.visibility),
                                                        );
                                                    }
                                                }
                                            });
                                        }
                                    });
                            }
                        }
                    });
}

fn show_audio_body(app: &mut KansoApp, ui: &mut egui::Ui) {
    let channels = app.controller.audio_channels();
    let procs = app.controller.audio_processes();

    ui.horizontal(|ui| {
            section_heading(ui, ph::MICROPHONE, "Suara", EMERALD());

            let lufs = app.controller.master_lufs();
            let (lufs_txt, lufs_col) = if app.simple_mode {
                if lufs > -6.0 {
                    ("Terlalu Keras", ROSE())
                } else if lufs >= -24.0 {
                    ("Suara Aman", EMERALD())
                } else {
                    ("Hening", TEXT_MUTED())
                }
            } else {
                ("", TEXT_MUTED())
            };
            let badge_txt = if app.simple_mode {
                lufs_txt.to_string()
            } else {
                format!("{:.1} LUFS", lufs)
            };
            let badge_col = if app.simple_mode {
                lufs_col
            } else if lufs > -6.0 {
                ROSE()
            } else if lufs >= -18.0 {
                EMERALD()
            } else {
                TEXT_MUTED()
            };
            ui.label(
                RichText::new(badge_txt)
                    .size(fs(10.0))
                    .strong()
                    .color(badge_col),
            )
            .on_hover_text("Kenyaringan suara utama (target siaran: -14 LUFS)");

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(
                    RichText::new(format!("{} App", ph::PLUS))
                        .size(fs(10.5))
                        .strong()
                        .color(EMERALD()),
                    |ui| {
                        if ui
                            .button(format!("{} Muat Ulang Aplikasi", ph::ARROWS_CLOCKWISE))
                            .clicked()
                        {
                            app.controller.refresh_audio_processes();
                        }
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("app_audio_picker")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for p in &procs {
                                    if ui
                                        .button(format!("{} (PID {})", p.name, p.pid))
                                        .clicked()
                                    {
                                        match app
                                            .controller
                                            .add_app_audio_channel(p.pid, p.name.clone())
                                        {
                                            Ok(ch_id) => {
                                                app.selected_audio_channel_id = ch_id;
                                                app.active_dock_tab = "audio".to_string();
                                            }
                                            Err(err) => {
                                                app.controller.set_last_error(err.to_string());
                                            }
                                        }
                                        ui.close_menu();
                                    }
                                }
                            });
                    },
                );
            });
        });
        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt("audio_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for ch in &channels {
                    let is_mic = matches!(ch.source_kind, AudioSourceKind::Microphone);
                    let kind_icon = if is_mic {
                        ph::MICROPHONE
                    } else {
                        ph::SPEAKER_HIGH
                    };
                    let mut badges = Vec::new();
                    if ch.dsp.noise_suppression {
                        badges.push("RN");
                    }
                    if ch.dsp.compressor_enabled {
                        badges.push("CMP");
                    }
                    if ch.dsp.monitor_enabled {
                        badges.push("MON");
                    }

                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(
                            sw(1.0),
                            if is_brutalist() {
                                BORDER_SUBTLE()
                            } else if app.selected_audio_channel_id == ch.id
                                && app.active_dock_tab == "audio"
                            {
                                CYAN()
                            } else {
                                BORDER_SUBTLE()
                            },
                        ))
                        .corner_radius(CornerRadius::same(rad(8)))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            // Row 1: Channel icon + truncated label + right controls (FX & Mute)
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(
                                    RichText::new(kind_icon)
                                        .size(fs(12.0))
                                        .color(if ch.active { EMERALD() } else { AMBER() }),
                                );

                                let label_txt = if app.simple_mode || badges.is_empty() {
                                    ch.label.clone()
                                } else {
                                    format!("{} ({})", ch.label, badges.join(" "))
                                };
                                let label_w = (ui.available_width() - 96.0).max(50.0);
                                ui.add_sized(
                                    Vec2::new(label_w, 20.0),
                                    egui::Label::new(
                                        RichText::new(label_txt)
                                            .size(fs(11.0))
                                            .strong()
                                            .color(TEXT_PRIMARY()),
                                    )
                                    .truncate(),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if matches!(
                                            ch.source_kind,
                                            AudioSourceKind::ProcessLoopback { .. }
                                        ) && ui
                                            .small_button(RichText::new(ph::X).color(ROSE()))
                                            .on_hover_text("Hapus sumber suara aplikasi")
                                            .clicked()
                                        {
                                            app.controller.remove_app_audio_channel(&ch.id);
                                        }

                                        let mute_lbl = if ch.muted {
                                            format!("{} Bisu", ph::SPEAKER_SLASH)
                                        } else {
                                            "Aktif".to_string()
                                        };
                                        let mute_btn = egui::Button::new(
                                            RichText::new(mute_lbl)
                                                .size(fs(10.0))
                                                .strong()
                                                .color(if ch.muted {
                                                    ROSE()
                                                } else {
                                                    TEXT_PRIMARY()
                                                }),
                                        )
                                        .min_size(Vec2::new(50.0, 22.0))
                                        .fill(if ch.muted {
                                            tint(ROSE(), 36)
                                        } else {
                                            BG_CONTROL()
                                        });
                                        if ui.add(mute_btn).clicked() {
                                            app.controller.set_audio_channel(
                                                &ch.id,
                                                ch.volume,
                                                !ch.muted,
                                            );
                                        }

                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(ph::SLIDERS)
                                                        .size(fs(11.0))
                                                        .color(CYAN()),
                                                )
                                                .min_size(Vec2::new(24.0, 22.0)),
                                            )
                                            .on_hover_text("Filter suara & peredam bising")
                                            .clicked()
                                        {
                                            app.selected_audio_channel_id = ch.id.clone();
                                            app.active_dock_tab = "audio".to_string();
                                        }
                                    },
                                );
                            });

                            // Row 2: VU level bar + clean non-overlapping dB readout
                            ui.horizontal(|ui| {
                                let bar_w = (ui.available_width() - 52.0).max(50.0);
                                let (meter_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(bar_w, 8.0),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter();
                                p.rect_filled(meter_rect, 4.0, BORDER_SUBTLE());
                                if !ch.muted {
                                    let rms_f = db_to_frac(ch.rms_db);
                                    if rms_f > 0.01 {
                                        let fill_w = meter_rect.width() * rms_f;
                                        let bar_col = if ch.peak_db > -6.0 {
                                            ROSE()
                                        } else if ch.peak_db > -18.0 {
                                            AMBER()
                                        } else {
                                            EMERALD()
                                        };
                                        p.rect_filled(
                                            Rect::from_min_size(
                                                meter_rect.min,
                                                Vec2::new(fill_w, meter_rect.height()),
                                            ),
                                            4.0,
                                            bar_col,
                                        );
                                    }
                                    let peak_x = meter_rect.left()
                                        + meter_rect.width() * db_to_frac(ch.peak_db);
                                    p.line_segment(
                                        [
                                            Pos2::new(peak_x, meter_rect.top()),
                                            Pos2::new(peak_x, meter_rect.bottom()),
                                        ],
                                        Stroke::new(1.5_f32, TEXT_PRIMARY()),
                                    );
                                }

                                let db_txt = if ch.muted {
                                    "BISU".to_string()
                                } else {
                                    format!("{:.0} dB", ch.peak_db)
                                };
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(db_txt)
                                                .monospace()
                                                .size(fs(9.5))
                                                .color(TEXT_MUTED()),
                                        );
                                    },
                                );
                            });

                            // Row 3: Volume fader
                            ui.spacing_mut().slider_width = (ui.available_width() - 88.0).max(60.0);
                            let mut vol_pct = (ch.volume * 100.0).round();
                            if ui
                                .add(
                                    egui::Slider::new(&mut vol_pct, 0.0..=200.0)
                                        .suffix("%")
                                        .text("Vol"),
                                )
                                .changed()
                            {
                                app.controller.set_audio_channel(
                                    &ch.id,
                                    vol_pct / 100.0,
                                    ch.muted,
                                );
                            }
                        });
                }
            });
}

fn show_output_body(app: &mut KansoApp, ui: &mut egui::Ui) {
    let caps = app.controller.capabilities();
    let mut cfg = app.controller.config();
    let stats = app.controller.recording_stats();
    let s_stats = app.controller.stream_stats();
    let r_stats = app.controller.replay_stats();

    section_heading(ui, ph::BROADCAST, "Siaran & Rekam", CYAN());
    ui.separator();

    // Top-down primary controls (never overlaps content!)
    let half_w = ((ui.available_width() - 6.0) * 0.5).max(80.0);

    let cta_stroke = if is_brutalist() {
        Stroke::new(sw(1.0), BORDER_SUBTLE())
    } else {
        Stroke::NONE
    };

    // Row 1: Primary Live + Record buttons
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
            if s_stats.is_streaming {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{} Stop Live", ph::STOP))
                                .strong()
                                .size(fs(11.5))
                                .color(ON_ACCENT()),
                        )
                        .fill(ROSE())
                        .stroke(cta_stroke)
                        .min_size(Vec2::new(half_w, 34.0)),
                    )
                    .clicked()
                {
                    if let Err(err) = app.controller.stop_streaming() {
                        app.controller.set_last_error(err.to_string());
                    }
                }
            } else {
                let go = egui::Button::new(
                    RichText::new(format!("{} Mulai Live", ph::BROADCAST))
                        .strong()
                        .size(fs(11.5))
                        .color(ON_ACCENT()),
                )
                .fill(EMERALD())
                .stroke(cta_stroke)
                .min_size(Vec2::new(half_w, 34.0));
                if ui
                    .add_enabled(caps.ffmpeg_path.is_some(), go)
                    .on_hover_text("Mulai siaran langsung (atur Stream Key di Panel -> Siaran)")
                    .clicked()
                {
                    if let Err(err) = app.controller.start_streaming() {
                        app.controller.set_last_error(err.to_string());
                        app.active_dock_tab = "stream".to_string();
                    }
                }
            }

            if stats.is_recording {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{} Stop Rekam", ph::STOP))
                                .strong()
                                .size(fs(11.5))
                                .color(ON_ACCENT()),
                        )
                        .fill(ROSE())
                        .stroke(cta_stroke)
                        .min_size(Vec2::new(half_w, 34.0)),
                    )
                    .clicked()
                {
                    if let Err(err) = app.controller.stop_recording() {
                        app.controller.set_last_error(err.to_string());
                    }
                }
            } else {
                let rec_btn = egui::Button::new(
                    RichText::new(format!("{} Mulai Rekam", ph::RECORD))
                        .strong()
                        .size(fs(11.5))
                        .color(ON_ACCENT()),
                )
                .fill(CYAN())
                .stroke(cta_stroke)
                .min_size(Vec2::new(half_w, 34.0));
                if ui
                    .add_enabled(caps.ffmpeg_path.is_some(), rec_btn)
                    .on_hover_text("Rekam video ke folder komputer")
                    .clicked()
                {
                    if let Err(err) = app.controller.start_recording() {
                        app.controller.set_last_error(err.to_string());
                    }
                }
            }
        });

        // Row 2: Secondary Replay + Folder buttons
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if r_stats.is_running {
                let save_w = (half_w * 0.68).max(60.0);
                let stop_w = (half_w - save_w - 4.0).max(30.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{} Simpan Klip", ph::FILM_STRIP))
                                .strong()
                                .size(fs(10.5))
                                .color(ON_ACCENT()),
                        )
                        .fill(AMBER())
                        .stroke(cta_stroke)
                        .min_size(Vec2::new(save_w, 28.0)),
                    )
                    .clicked()
                {
                    if let Err(err) = app.controller.save_replay_clip() {
                        app.controller.set_last_error(err.to_string());
                    }
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new(ph::X).size(fs(10.5)).color(ROSE()))
                            .min_size(Vec2::new(stop_w, 28.0)),
                    )
                    .on_hover_text("Matikan Klip Cepat")
                    .clicked()
                {
                    app.controller.stop_replay_buffer();
                }
            } else if ui
                .add_enabled(
                    caps.ffmpeg_path.is_some(),
                    egui::Button::new(
                        RichText::new(format!("{} Klip Cepat", ph::FILM_STRIP)).size(fs(10.5)),
                    )
                    .min_size(Vec2::new(half_w, 28.0)),
                )
                .on_hover_text("Aktifkan penyimpanan momen 30 detik terakhir ke RAM")
                .clicked()
            {
                if let Err(err) = app.controller.start_replay_buffer() {
                    app.controller.set_last_error(err.to_string());
                }
            }

            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Buka Folder", ph::FOLDER_OPEN)).size(fs(10.5)),
                    )
                    .min_size(Vec2::new(half_w, 28.0)),
                )
                .on_hover_text("Buka folder hasil rekaman")
                .clicked()
            {
                app.controller.open_output_folder();
            }
        });

        // Row 3: Clean Status Strip
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(7)))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if app.simple_mode {
                    let info = if stats.is_recording {
                        format!(
                            "Sedang merekam • Ukuran {}",
                            format_bytes(stats.output_bytes)
                        )
                    } else if s_stats.is_streaming {
                        format!("Sedang live • {} kbps", s_stats.active_bitrate_kbps)
                    } else {
                        format!(
                            "Siap • Otomatis ({}, {} FPS)",
                            cfg.encoder.display_name(),
                            cfg.fps
                        )
                    };
                    ui.add(egui::Label::new(RichText::new(info).size(fs(10.5)).color(TEXT_MUTED())).wrap());
                } else {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Enc: {}f", stats.frames_encoded))
                                .monospace()
                                .size(fs(10.0))
                                .color(TEXT_PRIMARY()),
                        );
                        ui.label(RichText::new("|").color(BORDER_SUBTLE()));
                        ui.label(
                            RichText::new(format!("Drop: {}f", stats.frames_dropped))
                                .monospace()
                                .size(fs(10.0))
                                .color(if stats.frames_dropped > 0 {
                                    AMBER()
                                } else {
                                    EMERALD()
                                }),
                        );
                        ui.label(RichText::new("|").color(BORDER_SUBTLE()));
                        ui.label(
                            RichText::new(format_bytes(stats.output_bytes))
                                .monospace()
                                .size(fs(10.0))
                                .color(TEXT_PRIMARY()),
                        );
                    });
                }
            });

        if let Some(ref err) = stats.last_error.as_ref().or(s_stats.last_error.as_ref()) {
            ui.add(
                egui::Label::new(RichText::new(*err).size(fs(10.0)).color(ROSE())).wrap(),
            );
        }

        // Row 4: Pro-only manual quality controls
        if !app.simple_mode {
            let mut changed = false;
            egui::ScrollArea::vertical()
                .id_salt("output_pro_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Enc:").size(fs(10.5)).color(TEXT_MUTED()));
                        ui.add_enabled_ui(!stats.is_recording, |ui| {
                            egui::ComboBox::from_id_salt("encoder_combo")
                                .selected_text(cfg.encoder.display_name())
                                .width((ui.available_width() - 8.0).max(90.0))
                                .show_ui(ui, |ui| {
                                    for enc in &caps.available_encoders {
                                        if ui
                                            .selectable_value(
                                                &mut cfg.encoder,
                                                *enc,
                                                enc.display_name(),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });

                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!stats.is_recording, |ui| {
                            ui.label(RichText::new("FPS:").size(fs(10.5)).color(TEXT_MUTED()));
                            for fps in [30u32, 60u32] {
                                if ui
                                    .selectable_label(cfg.fps == fps, format!("{fps}"))
                                    .clicked()
                                {
                                    cfg.fps = fps;
                                    changed = true;
                                }
                            }
                            ui.separator();
                            for cont in [OutputContainer::Mkv, OutputContainer::Mp4] {
                                if ui
                                    .selectable_label(
                                        cfg.container == cont,
                                        cont.extension().to_uppercase(),
                                    )
                                    .clicked()
                                {
                                    cfg.container = cont;
                                    changed = true;
                                }
                            }
                        });
                    });

                    ui.add_enabled_ui(!stats.is_recording, |ui| {
                        ui.spacing_mut().slider_width = (ui.available_width() - 108.0).max(60.0);
                        let mut kbps = cfg.video_bitrate_kbps as f32;
                        if ui
                            .add(
                                egui::Slider::new(&mut kbps, 2500.0..=25000.0)
                                    .step_by(500.0)
                                    .suffix(" kbps")
                                    .text("Bitrate"),
                            )
                            .changed()
                        {
                            cfg.video_bitrate_kbps = kbps as u32;
                            changed = true;
                        }
                    });
                });

            if changed {
                if let Err(err) = app.controller.update_recording_config(cfg) {
                    app.controller.set_last_error(err.to_string());
                }
            }
        }
}
