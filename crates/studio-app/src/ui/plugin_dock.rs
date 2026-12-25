use core_types::{
    builtin_themes, LayerFilter, LayerTransform, LayerVisibility, PluginRuntimeKind, PluginStatus,
    PluginUiItem, SourceKind, StreamCanvasTarget, StreamProtocol, StreamTarget,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::palette::*;
use super::{
    style_label, KansoApp, AMBER, BG_CARD, BG_CONTROL, BORDER_SUBTLE, CYAN, EMERALD, INDIGO,
    ON_ACCENT, ROSE, TEXT_MUTED, TEXT_PRIMARY,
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
        LayerVisibility::Both => ("Both", EMERALD()),
        LayerVisibility::StreamOnly => ("Stream", CYAN()),
        LayerVisibility::RecordOnly => ("Rec Only", AMBER()),
    }
}

pub fn show(app: &mut KansoApp, ui: &mut egui::Ui) {
    let plugins = app.controller.plugins();

    // Clean Panel Header + Style Badge ("Anime" / "Retro" / "Neo-Brutal")
    ui.horizontal(|ui| {
        section_heading(ui, ph::SIDEBAR_SIMPLE, "Panel Studio", CYAN());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (badge_fill, badge_stroke, badge_fg) = if is_brutalist() {
                (CYAN(), BORDER_SUBTLE(), ON_ACCENT())
            } else {
                let st_col = if is_retro() { AMBER() } else { INDIGO() };
                (tint(st_col, 32), st_col, st_col)
            };
            egui::Frame::new()
                .fill(badge_fill)
                .stroke(Stroke::new(sw(1.0), badge_stroke))
                .corner_radius(CornerRadius::same(rad(6)))
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(style_label())
                            .size(fs(10.0))
                            .strong()
                            .color(badge_fg),
                    );
                });
        });
    });

    ui.add_space(4.0);

    // Uniform Single-Row 5-Tab Segmented Navigation Bar
    let in_modul_group =
        app.active_dock_tab == "discover" || app.active_dock_tab.starts_with("mod.");
    let in_plugin_group = app.active_dock_tab == "plugins"
        || plugins
            .iter()
            .any(|p| p.manifest.id == app.active_dock_tab && p.enabled && p.status == PluginStatus::Active);

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(9)))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            let tab_w = ((ui.available_width() - 16.0) / 5.0).max(48.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (key, icon, label, active, col) in [
                    ("inspector", ph::SLIDERS, "Edit", app.active_dock_tab == "inspector", CYAN()),
                    ("stream", ph::BROADCAST, "Siaran", app.active_dock_tab == "stream", INDIGO()),
                    ("audio", ph::WAVEFORM, "Suara", app.active_dock_tab == "audio", EMERALD()),
                    ("plugins", ph::PUZZLE_PIECE, "Plugin", in_plugin_group, CYAN()),
                    ("discover", ph::SQUARES_FOUR, "Modul", in_modul_group, EMERALD()),
                ] {
                    let tab_fg = if active {
                        if is_brutalist() { ON_ACCENT() } else { col }
                    } else {
                        TEXT_MUTED()
                    };
                    let tab_fill = if active {
                        if is_brutalist() { col } else { tint(col, 32) }
                    } else {
                        Color32::TRANSPARENT
                    };
                    let tab_stroke = if active {
                        Stroke::new(sw(1.0), if is_brutalist() { BORDER_SUBTLE() } else { col })
                    } else {
                        Stroke::NONE
                    };
                    let b = egui::Button::new(
                        RichText::new(format!("{icon}\n{label}"))
                            .size(fs(9.8))
                            .strong()
                            .color(tab_fg),
                    )
                    .min_size(Vec2::new(tab_w, 36.0))
                    .corner_radius(CornerRadius::same(rad(7)))
                    .fill(tab_fill)
                    .stroke(tab_stroke);
                    if ui.add(b).clicked() {
                        app.active_dock_tab = key.to_string();
                    }
                }
            });
        });

    // Clean contextual sub-bar when Modul or Plugin group is open
    if in_modul_group {
        let installed: Vec<_> = app
            .controller
            .module_catalog()
            .into_iter()
            .filter(|m| {
                m.install_state != core_types::ModuleInstallState::NotInstalled
                    && super::modules_panel::module_has_dock_tab(&m.id)
            })
            .collect();
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            let is_cat = app.active_dock_tab == "discover";
            if ui
                .selectable_label(is_cat, format!("{} Katalog (17)", ph::SQUARES_FOUR))
                .clicked()
            {
                app.active_dock_tab = "discover".to_string();
            }
            for m in installed {
                let act = app.active_dock_tab == m.id;
                let lbl = super::modules_panel::module_short_tab_label(&m.id);
                if ui.selectable_label(act, lbl).clicked() {
                    app.active_dock_tab = m.id;
                }
            }
        });
    } else if in_plugin_group {
        let dock_plugins: Vec<_> = plugins
            .iter()
            .filter(|p| {
                p.enabled
                    && p.status == PluginStatus::Active
                    && p.manifest.capabilities.iter().any(|c| c == "dock_panel")
            })
            .collect();
        if !dock_plugins.is_empty() {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                if ui
                    .selectable_label(app.active_dock_tab == "plugins", "Daftar Plugin")
                    .clicked()
                {
                    app.active_dock_tab = "plugins".to_string();
                }
                for p in dock_plugins {
                    if ui
                        .selectable_label(app.active_dock_tab == p.manifest.id, &p.manifest.name)
                        .clicked()
                    {
                        app.active_dock_tab = p.manifest.id.clone();
                    }
                }
            });
        }
    }

    ui.separator();

    if app.active_dock_tab == "inspector" {
        show_layer_inspector(app, ui);
    } else if app.active_dock_tab == "stream" {
        show_stream_panel(app, ui);
    } else if app.active_dock_tab == "audio" {
        show_audio_fx_panel(app, ui);
    } else if app.active_dock_tab == "discover" {
        show_discover_and_themes_panel(app, ui);
    } else if app.active_dock_tab.starts_with("mod.")
        && app.controller.is_module_installed(&app.active_dock_tab)
    {
        let mod_id = app.active_dock_tab.clone();
        super::modules_panel::show_module_tab(app, ui, &mod_id);
    } else if app.active_dock_tab == "plugins"
        || !plugins
            .iter()
            .any(|p| p.manifest.id == app.active_dock_tab && p.enabled && p.status == PluginStatus::Active)
    {
        app.active_dock_tab = "plugins".to_string();
        show_plugin_manager(app, ui, &plugins);
    } else {
        let active_id = app.active_dock_tab.clone();
        show_active_plugin_panel(app, ui, &active_id);
    }
}

fn show_layer_inspector(app: &mut KansoApp, ui: &mut egui::Ui) {
    let scene_id = app.controller.active_scene_id();
    let scenes = app.controller.scenes();
    let layer_opt = scenes
        .iter()
        .find(|s| s.id == scene_id)
        .and_then(|s| {
            app.selected_layer_id
                .as_ref()
                .and_then(|lid| s.layers.iter().find(|l| &l.id == lid))
                .or_else(|| s.layers.last())
        })
        .cloned();

    let Some(layer) = layer_opt else {
        ui.label(RichText::new("Select a layer in Sources or Preview to inspect.").color(TEXT_MUTED()));
        return;
    };
    app.selected_layer_id = Some(layer.id.clone());

    egui::ScrollArea::vertical()
        .id_salt("inspector_scroll")
        .show(ui, |ui| {
            // Selected Layer Header + Canvas Target Switch
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(&layer.name)
                            .strong()
                            .size(fs(12.5))
                            .color(CYAN()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Canvas:").size(fs(10.5)).color(TEXT_MUTED()));
                        if ui
                            .selectable_label(!app.editing_portrait_canvas, "16:9 Landscape")
                            .clicked()
                        {
                            app.editing_portrait_canvas = false;
                        }
                        if ui
                            .selectable_label(app.editing_portrait_canvas, "9:16 Portrait")
                            .clicked()
                        {
                            app.editing_portrait_canvas = true;
                        }
                    });
                });

            ui.add_space(4.0);

            // Transform + Quick Layouts
            let mut tr = layer.transform_for(app.editing_portrait_canvas).clone();
            let mut tr_changed = false;

            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Transform").strong().size(fs(11.5)).color(TEXT_PRIMARY()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.checkbox(&mut tr.locked, "Lock").changed() {
                                tr_changed = true;
                            }
                        });
                    });

                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Full").clicked() {
                            tr = LayerTransform::full_canvas();
                            tr_changed = true;
                        }
                        if ui.small_button("PiP").clicked() {
                            tr = LayerTransform::pip_bottom_right();
                            tr_changed = true;
                        }
                        if ui.small_button("Top 9:16").clicked() {
                            tr = LayerTransform::portrait_top_webcam();
                            tr_changed = true;
                        }
                        if ui.small_button("Bot 9:16").clicked() {
                            tr = LayerTransform::portrait_bottom_game();
                            tr_changed = true;
                        }
                        if ui.small_button("Lower 3rd").clicked() {
                            tr = LayerTransform::lower_third();
                            tr_changed = true;
                        }
                    });

                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.x, -0.5..=1.0).text("X"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.y, -0.5..=1.0).text("Y"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.w, 0.05..=1.5).text("Width"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.h, 0.05..=1.5).text("Height"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.opacity, 0.0..=1.0).text("Opacity"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.corner_radius, 0.0..=64.0).text("Radius px"))
                        .changed();

                    ui.separator();
                    ui.label(RichText::new("Crop (0..0.45)").size(fs(10.5)).color(TEXT_MUTED()));
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.crop_left, 0.0..=0.45).text("Left"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.crop_right, 0.0..=0.45).text("Right"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.crop_top, 0.0..=0.45).text("Top"))
                        .changed();
                    tr_changed |= ui
                        .add(egui::Slider::new(&mut tr.crop_bottom, 0.0..=0.45).text("Bottom"))
                        .changed();
                });

            if tr_changed {
                app.controller.update_layer_transform(
                    &scene_id,
                    &layer.id,
                    app.editing_portrait_canvas,
                    tr,
                );
                app.controller.save_profile();
            }

            ui.add_space(4.0);

            // GPU Filters: Chroma Key & Color Grading
            let mut filter = layer.filter.clone();
            let mut f_changed = false;

            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("GPU Filters & Chroma Key")
                                .strong()
                                .size(fs(11.5))
                                .color(TEXT_PRIMARY()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Reset").clicked() {
                                filter = LayerFilter::default();
                                f_changed = true;
                            }
                        });
                    });

                    if ui
                        .checkbox(&mut filter.chroma_key_enabled, "Enable Chroma Key (Green Screen)")
                        .changed()
                    {
                        f_changed = true;
                    }
                    if filter.chroma_key_enabled {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Key:").size(fs(10.5)).color(TEXT_MUTED()));
                            if ui.small_button("Green").clicked() {
                                filter.chroma_key_color = [0, 255, 0];
                                f_changed = true;
                            }
                            if ui.small_button("Blue").clicked() {
                                filter.chroma_key_color = [0, 70, 255];
                                f_changed = true;
                            }
                            if ui.small_button("Magenta").clicked() {
                                filter.chroma_key_color = [255, 0, 255];
                                f_changed = true;
                            }
                        });
                        f_changed |= ui
                            .add(
                                egui::Slider::new(&mut filter.chroma_similarity, 0.05..=0.75)
                                    .text("Similarity"),
                            )
                            .changed();
                        f_changed |= ui
                            .add(
                                egui::Slider::new(&mut filter.chroma_smoothness, 0.01..=0.4)
                                    .text("Smoothness"),
                            )
                            .changed();
                    }

                    ui.separator();
                    f_changed |= ui
                        .add(
                            egui::Slider::new(&mut filter.brightness, -0.5..=0.5)
                                .text("Brightness"),
                        )
                        .changed();
                    f_changed |= ui
                        .add(egui::Slider::new(&mut filter.contrast, 0.2..=2.0).text("Contrast"))
                        .changed();
                    f_changed |= ui
                        .add(
                            egui::Slider::new(&mut filter.saturation, 0.0..=2.0)
                                .text("Saturation"),
                        )
                        .changed();

                    if app.controller.is_module_installed("mod.webcam-enhance") {
                        ui.separator();
                        ui.label(
                            RichText::new("Webcam Enhance Pro (GPU Shader)")
                                .strong()
                                .size(fs(11.0))
                                .color(EMERALD()),
                        );
                        f_changed |= ui
                            .checkbox(&mut filter.enhance.enabled, "Enable GPU Webcam Enhance")
                            .changed();
                        if filter.enhance.enabled {
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(&mut filter.enhance.exposure, -1.5..=1.5)
                                        .text("Exposure (EV)"),
                                )
                                .changed();
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(&mut filter.enhance.temperature, -1.0..=1.0)
                                        .text("Temp (Warm/Cool)"),
                                )
                                .changed();
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(&mut filter.enhance.tint, -1.0..=1.0)
                                        .text("Tint"),
                                )
                                .changed();
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(&mut filter.enhance.skin_smooth, 0.0..=1.0)
                                        .text("Skin Smooth"),
                                )
                                .changed();
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(&mut filter.enhance.sharpen, 0.0..=1.0)
                                        .text("Sharpen"),
                                )
                                .changed();
                            f_changed |= ui
                                .add(
                                    egui::Slider::new(
                                        &mut filter.enhance.bg_blur_strength,
                                        0.0..=1.0,
                                    )
                                    .text("Portrait Bokeh Blur"),
                                )
                                .changed();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("LUT:").size(fs(9.5)).color(TEXT_MUTED()));
                                for (idx, name) in [
                                    (0u32, "Off"),
                                    (1, "Cine"),
                                    (2, "Warm"),
                                    (3, "Cyber"),
                                    (4, "Clean"),
                                ] {
                                    if ui
                                        .selectable_label(filter.enhance.lut_preset == idx, name)
                                        .clicked()
                                    {
                                        filter.enhance.lut_preset = idx;
                                        f_changed = true;
                                    }
                                }
                            });
                        }
                    }

                    ui.separator();
                    ui.label(
                        RichText::new("Privacy Blur / Mosaic Zone (GPU)")
                            .strong()
                            .size(fs(11.0))
                            .color(AMBER()),
                    );
                    f_changed |= ui
                        .checkbox(&mut filter.privacy_blur.enabled, "Blur Sensitive Region")
                        .changed();
                    if filter.privacy_blur.enabled {
                        f_changed |= ui
                            .checkbox(&mut filter.privacy_blur.pixelate, "Pixelate Mosaic Style")
                            .changed();
                        f_changed |= ui
                            .add(egui::Slider::new(&mut filter.privacy_blur.x, 0.0..=0.95).text("X"))
                            .changed();
                        f_changed |= ui
                            .add(egui::Slider::new(&mut filter.privacy_blur.y, 0.0..=0.95).text("Y"))
                            .changed();
                        f_changed |= ui
                            .add(egui::Slider::new(&mut filter.privacy_blur.w, 0.04..=1.0).text("W"))
                            .changed();
                        f_changed |= ui
                            .add(egui::Slider::new(&mut filter.privacy_blur.h, 0.04..=1.0).text("H"))
                            .changed();
                        f_changed |= ui
                            .add(
                                egui::Slider::new(&mut filter.privacy_blur.strength, 0.1..=1.0)
                                    .text("Strength"),
                            )
                            .changed();
                    }
                });

            if f_changed {
                app.controller
                    .update_layer_filter(&scene_id, &layer.id, filter);
            }

            ui.add_space(4.0);

            // Source-Specific Properties
            match layer.source_kind.clone() {
                SourceKind::Text {
                    mut content,
                    mut font_size,
                    color,
                    mut bg_color,
                } => {
                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                        .corner_radius(CornerRadius::same(rad(7)))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Text Source").strong().size(fs(11.5)).color(CYAN()),
                            );
                            let mut changed = ui
                                .add(
                                    egui::TextEdit::singleline(&mut content)
                                        .desired_width(ui.available_width()),
                                )
                                .changed();
                            changed |= ui
                                .add(egui::Slider::new(&mut font_size, 14.0..=96.0).text("Size"))
                                .changed();
                            let mut has_bg = bg_color.is_some();
                            if ui.checkbox(&mut has_bg, "Show Pill Background").changed() {
                                bg_color = if has_bg {
                                    Some([14, 116, 144, 210])
                                } else {
                                    None
                                };
                                changed = true;
                            }
                            if changed {
                                app.controller.update_layer_source(
                                    &scene_id,
                                    &layer.id,
                                    SourceKind::Text {
                                        content,
                                        font_size,
                                        color,
                                        bg_color,
                                    },
                                    None,
                                );
                            }
                        });
                }
                SourceKind::Image { mut path } => {
                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                        .corner_radius(CornerRadius::same(rad(7)))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Image Source Path")
                                    .strong()
                                    .size(fs(11.5))
                                    .color(CYAN()),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut path)
                                    .hint_text(r"C:\path\to\overlay.png")
                                    .desired_width(ui.available_width()),
                            );
                            if ui.button("Load Image File").clicked() {
                                app.controller.update_layer_source(
                                    &scene_id,
                                    &layer.id,
                                    SourceKind::Image { path },
                                    None,
                                );
                            } else if path != match &layer.source_kind {
                                SourceKind::Image { path: orig } => orig.as_str(),
                                _ => "",
                            } {
                                app.controller.update_layer_source(
                                    &scene_id,
                                    &layer.id,
                                    SourceKind::Image { path },
                                    None,
                                );
                            }
                        });
                }
                SourceKind::Webcam {
                    device_index,
                    device_name,
                } => {
                    let webcams = app.controller.webcams();
                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                        .corner_radius(CornerRadius::same(rad(7)))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Webcam Device").strong().size(fs(11.5)).color(CYAN()),
                            );
                            egui::ComboBox::from_id_salt("inspector_webcam_combo")
                                .selected_text(&device_name)
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    for cam in &webcams {
                                        if ui
                                            .selectable_label(cam.index == device_index, &cam.name)
                                            .clicked()
                                        {
                                            app.controller.update_layer_source(
                                                &scene_id,
                                                &layer.id,
                                                SourceKind::Webcam {
                                                    device_index: cam.index,
                                                    device_name: cam.name.clone(),
                                                },
                                                Some(cam.name.clone()),
                                            );
                                        }
                                    }
                                });
                        });
                }
                SourceKind::ColorBackdrop { .. } => {
                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                        .corner_radius(CornerRadius::same(rad(7)))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Gradient Presets")
                                    .strong()
                                    .size(fs(11.5))
                                    .color(CYAN()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                let presets = [
                                    ("KansoCast Dark", [11, 16, 28, 255], [22, 32, 56, 255]),
                                    ("Neon Indigo", [15, 23, 42, 255], [67, 56, 202, 255]),
                                    ("Cyber Teal", [12, 20, 32, 255], [14, 116, 144, 255]),
                                    ("Sunset", [35, 16, 45, 255], [190, 24, 93, 255]),
                                ];
                                for (label, a, b) in presets {
                                    if ui.small_button(label).clicked() {
                                        app.controller.update_layer_source(
                                            &scene_id,
                                            &layer.id,
                                            SourceKind::ColorBackdrop {
                                                color_a: a,
                                                color_b: b,
                                            },
                                            None,
                                        );
                                    }
                                }
                            });
                        });
                }
                SourceKind::ModuleFeed {
                    module_id,
                    feed_id,
                } => {
                    egui::Frame::new()
                        .fill(BG_CARD())
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                        .corner_radius(CornerRadius::same(rad(7)))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("On-Demand Module Video Feed")
                                    .strong()
                                    .size(fs(11.5))
                                    .color(EMERALD()),
                            );
                            ui.label(
                                RichText::new(format!("Module: {module_id} | Feed: {feed_id}"))
                                    .size(fs(9.5))
                                    .color(TEXT_MUTED()),
                            );
                            if super::modules_panel::module_has_dock_tab(&module_id)
                                && ui.small_button("Open Module Settings").clicked()
                            {
                                app.active_dock_tab = module_id;
                            }
                        });
                }
                _ => {}
            }
        });
}

fn show_plugin_manager(
    app: &mut KansoApp,
    ui: &mut egui::Ui,
    plugins: &[core_types::PluginInfo],
) {
    ui.horizontal(|ui| {
        if ui.button(RichText::new("↻ Reload All").size(fs(11.0))).clicked() {
            app.controller.reload_plugins();
        }
        if ui.button(RichText::new("Open Plugins Folder").size(fs(11.0))).clicked() {
            app.controller.open_plugins_folder();
        }
    });

    ui.add(
        egui::Label::new(
            RichText::new(format!("Dir: {}", app.controller.plugins_dir_display()))
                .size(fs(9.5))
                .color(TEXT_MUTED()),
        )
        .truncate(),
    );

    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("plugin_manager_scroll")
        .show(ui, |ui| {
            for plugin in plugins {
                egui::Frame::new()
                    .fill(BG_CARD())
                    .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                    .corner_radius(CornerRadius::same(rad(8)))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&plugin.manifest.name)
                                            .strong()
                                            .size(fs(12.0))
                                            .color(TEXT_PRIMARY()),
                                    );
                                    ui.label(
                                        RichText::new(format!("v{}", plugin.manifest.version))
                                            .size(fs(10.0))
                                            .color(TEXT_MUTED()),
                                    );
                                });
                                ui.label(
                                    RichText::new(&plugin.manifest.id)
                                        .size(fs(9.5))
                                        .monospace()
                                        .color(TEXT_MUTED()),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let on_txt = if plugin.enabled { "ON" } else { "OFF" };
                                    let on_col = if plugin.enabled { EMERALD() } else { TEXT_MUTED() };
                                    let on_btn = egui::Button::new(
                                        RichText::new(on_txt).size(fs(10.0)).strong().color(on_col),
                                    )
                                    .fill(Color32::from_rgba_unmultiplied(
                                        on_col.r(),
                                        on_col.g(),
                                        on_col.b(),
                                        30,
                                    ))
                                    .stroke(Stroke::new(sw(1.0), on_col));
                                    if ui.add(on_btn).clicked() {
                                        app.controller.set_plugin_enabled(
                                            &plugin.manifest.id,
                                            !plugin.enabled,
                                        );
                                    }

                                    let (v_lbl, v_col) = visibility_meta(plugin.visibility);
                                    let vis_btn = egui::Button::new(
                                        RichText::new(v_lbl).size(fs(9.5)).color(v_col),
                                    )
                                    .fill(BG_CONTROL());
                                    if ui
                                        .add(vis_btn)
                                        .on_hover_text("Cycle Selective Recording tag")
                                        .clicked()
                                    {
                                        app.controller.set_plugin_visibility(
                                            &plugin.manifest.id,
                                            next_visibility(plugin.visibility),
                                        );
                                    }
                                },
                            );
                        });

                        if !plugin.manifest.description.is_empty() {
                            ui.label(
                                RichText::new(&plugin.manifest.description)
                                    .size(fs(10.5))
                                    .color(TEXT_MUTED()),
                            );
                        }

                        match &plugin.status {
                            PluginStatus::Active => {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("● ACTIVE").size(fs(9.5)).strong().color(EMERALD()),
                                    );
                                    if plugin
                                        .manifest
                                        .capabilities
                                        .iter()
                                        .any(|c| c == "dock_panel")
                                        && ui
                                            .small_button(RichText::new("Open Tab →").color(CYAN()))
                                            .clicked()
                                    {
                                        app.active_dock_tab = plugin.manifest.id.clone();
                                    }
                                    if ui
                                        .small_button(RichText::new("Pack").color(TEXT_MUTED()))
                                        .on_hover_text("Export .kansoplugin archive with SHA-256")
                                        .clicked()
                                    {
                                        let slug = plugin
                                            .manifest
                                            .id
                                            .replace('.', "-");
                                        let out_dir = std::path::PathBuf::from(
                                            app.controller.config().output_dir,
                                        );
                                        let pkg = out_dir.join(format!("{slug}.kansoplugin"));
                                        match app
                                            .controller
                                            .pack_plugin(&plugin.manifest.id, &pkg)
                                        {
                                            Ok(sha) => {
                                                app.discover_msg = Some((
                                                    true,
                                                    format!("Packed {:?} (sha256:{sha})", pkg),
                                                ));
                                                app.active_dock_tab = "discover".to_string();
                                            }
                                            Err(err) => {
                                                app.controller.set_last_error(err.to_string());
                                            }
                                        }
                                    }
                                });
                            }
                            PluginStatus::Disabled => {
                                ui.label(
                                    RichText::new("○ DISABLED (Detached)")
                                        .size(fs(9.5))
                                        .color(TEXT_MUTED()),
                                );
                            }
                            PluginStatus::Error(err) => {
                                ui.label(
                                    RichText::new(format!("▲ ERROR ISOLATED: {err}"))
                                        .size(fs(10.0))
                                        .color(ROSE()),
                                );
                            }
                        }
                    });
                ui.add_space(4.0);
            }

            ui.separator();

            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), INDIGO()))
                .corner_radius(CornerRadius::same(rad(8)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("+ Create New User Plugin")
                            .strong()
                            .size(fs(11.5))
                            .color(CYAN()),
                    );
                    ui.label(
                        RichText::new(
                            "Generates plugins/<slug>/main.rhai & activates it immediately.",
                        )
                        .size(fs(10.0))
                        .color(TEXT_MUTED()),
                    );
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Slug:").size(fs(10.5)).color(TEXT_MUTED()));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.new_plugin_slug)
                                .hint_text("lower-third")
                                .desired_width(ui.available_width()),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name:").size(fs(10.5)).color(TEXT_MUTED()));
                        ui.add(
                            egui::TextEdit::singleline(&mut app.new_plugin_name)
                                .hint_text("My Lower Third")
                                .desired_width(ui.available_width()),
                        );
                    });

                    ui.add_space(4.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Create & Hot-Load Plugin")
                                    .strong()
                                    .size(fs(11.0))
                                    .color(ON_ACCENT()),
                            )
                            .fill(INDIGO())
                            .min_size(Vec2::new(ui.available_width(), 26.0)),
                        )
                        .clicked()
                    {
                        let slug = app.new_plugin_slug.trim().to_string();
                        let name = app.new_plugin_name.trim().to_string();
                        match app.controller.create_user_plugin(&slug, &name) {
                            Ok(dir) => {
                                let clean_id = format!(
                                    "user.{}",
                                    dir.file_name()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&slug)
                                );
                                app.plugin_create_msg =
                                    Some((true, format!("Created & loaded: {clean_id}")));
                                app.new_plugin_slug.clear();
                                app.new_plugin_name.clear();
                                app.active_dock_tab = clean_id;
                            }
                            Err(err) => {
                                app.plugin_create_msg = Some((false, err.to_string()));
                            }
                        }
                    }

                    if let Some((ok, ref msg)) = app.plugin_create_msg {
                        ui.label(
                            RichText::new(msg)
                                .size(fs(10.0))
                                .color(if ok { EMERALD() } else { ROSE() }),
                        );
                    }
                });
        });
}

fn show_active_plugin_panel(app: &mut KansoApp, ui: &mut egui::Ui, plugin_id: &str) {
    let items = app.controller.render_plugin_ui(plugin_id);

    egui::ScrollArea::vertical()
        .id_salt(("plugin_ui_scroll", plugin_id))
        .show(ui, |ui| {
            for item in items {
                match item {
                    PluginUiItem::Heading(text) => {
                        ui.add_space(2.0);
                        ui.label(RichText::new(text).strong().size(fs(12.5)).color(CYAN()));
                    }
                    PluginUiItem::Label(text) => {
                        egui::Frame::new()
                            .fill(BG_CARD())
                            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                            .corner_radius(CornerRadius::same(rad(5)))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new(text).size(fs(11.0)).color(TEXT_PRIMARY()));
                            });
                    }
                    PluginUiItem::KeyValue { key, value } => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{key}:")).size(fs(11.0)).color(TEXT_MUTED()));
                            ui.label(
                                RichText::new(value)
                                    .size(fs(11.0))
                                    .strong()
                                    .color(TEXT_PRIMARY()),
                            );
                        });
                    }
                    PluginUiItem::Button { action_id, label } => {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).size(fs(11.5)).strong())
                                    .min_size(Vec2::new(ui.available_width(), 26.0)),
                            )
                            .clicked()
                        {
                            app.controller
                                .dispatch_plugin_action(plugin_id, &action_id, "");
                        }
                    }
                    PluginUiItem::Toggle { key, label, value } => {
                        let mut current = value;
                        if ui
                            .checkbox(&mut current, RichText::new(label).size(fs(11.5)))
                            .changed()
                        {
                            app.controller
                                .dispatch_plugin_toggle(plugin_id, &key, current);
                        }
                    }
                    PluginUiItem::TextInputAction {
                        action_id,
                        placeholder,
                        button_label,
                    } => {
                        let buf_key = (plugin_id.to_string(), action_id.clone());
                        let text = app.plugin_inputs.entry(buf_key).or_default();
                        ui.horizontal(|ui| {
                            let edit_w = (ui.available_width() - 68.0).max(110.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(text)
                                    .hint_text(placeholder)
                                    .desired_width(edit_w),
                            );
                            let submit_enter = resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button(RichText::new(button_label).size(fs(11.0))).clicked()
                                || submit_enter
                            {
                                let payload = text.clone();
                                text.clear();
                                app.controller
                                    .dispatch_plugin_action(plugin_id, &action_id, &payload);
                            }
                        });
                    }
                    PluginUiItem::Separator => {
                        ui.separator();
                    }
                }
            }
        });
}

fn show_stream_panel(app: &mut KansoApp, ui: &mut egui::Ui) {
    let mut s_cfg = app.controller.stream_config();
    let s_stats = app.controller.stream_stats();
    let mut r_cfg = app.controller.replay_config();
    let r_stats = app.controller.replay_stats();
    let mut s_changed = false;
    let mut r_changed = false;

    egui::ScrollArea::vertical()
        .id_salt("stream_panel_scroll")
        .show(ui, |ui| {
            // Live Multistream Destinations
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Free Native Multistream")
                                .strong()
                                .size(fs(12.0))
                                .color(CYAN()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !s_stats.is_streaming && ui.small_button("+ Add Target").clicked() {
                                let idx = s_cfg.targets.len() + 1;
                                s_cfg.targets.push(StreamTarget {
                                    id: format!("custom-{idx}"),
                                    name: format!("Custom RTMP #{idx}"),
                                    platform: "Custom".to_string(),
                                    protocol: StreamProtocol::Rtmp,
                                    ingest_url: "rtmp://".to_string(),
                                    stream_key: String::new(),
                                    enabled: true,
                                    canvas_target: StreamCanvasTarget::Primary16x9,
                                    video_bitrate_kbps: None,
                                });
                                s_changed = true;
                            }
                        });
                    });
                    ui.label(
                        RichText::new("1x GPU encode fans out to all enabled destinations simultaneously.")
                            .size(fs(9.5))
                            .color(TEXT_MUTED()),
                    );
                    ui.add_space(4.0);

                    let mut remove_idx: Option<usize> = None;
                    for (i, t) in s_cfg.targets.iter_mut().enumerate() {
                        egui::Frame::new()
                            .fill(BG_CARD())
                            .stroke(Stroke::new(
                                1.0_f32,
                                if t.enabled { EMERALD() } else { BORDER_SUBTLE() },
                            ))
                            .corner_radius(CornerRadius::same(rad(6)))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.add_enabled_ui(!s_stats.is_streaming, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui.checkbox(&mut t.enabled, "").changed() {
                                            s_changed = true;
                                        }
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut t.name)
                                                    .desired_width(130.0),
                                            )
                                            .changed()
                                        {
                                            s_changed = true;
                                        }
                                        if ui.small_button("×").clicked() {
                                            remove_idx = Some(i);
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("proto", i))
                                            .selected_text(t.protocol.display_name())
                                            .width(86.0)
                                            .show_ui(ui, |ui| {
                                                for p in [
                                                    StreamProtocol::Rtmp,
                                                    StreamProtocol::Rtmps,
                                                    StreamProtocol::Srt,
                                                    StreamProtocol::Whip,
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut t.protocol,
                                                            p,
                                                            p.display_name(),
                                                        )
                                                        .changed()
                                                    {
                                                        s_changed = true;
                                                    }
                                                }
                                            });
                                        let canvas_lbl = match t.canvas_target {
                                            StreamCanvasTarget::Primary16x9 => "16:9",
                                            StreamCanvasTarget::Portrait9x16 => "9:16",
                                        };
                                        egui::ComboBox::from_id_salt(("canvas", i))
                                            .selected_text(canvas_lbl)
                                            .width(62.0)
                                            .show_ui(ui, |ui| {
                                                s_changed |= ui
                                                    .selectable_value(
                                                        &mut t.canvas_target,
                                                        StreamCanvasTarget::Primary16x9,
                                                        "16:9",
                                                    )
                                                    .changed();
                                                s_changed |= ui
                                                    .selectable_value(
                                                        &mut t.canvas_target,
                                                        StreamCanvasTarget::Portrait9x16,
                                                        "9:16",
                                                    )
                                                    .changed();
                                            });
                                    });
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut t.ingest_url)
                                                .hint_text("Ingest URL")
                                                .desired_width(ui.available_width()),
                                        )
                                        .changed()
                                    {
                                        s_changed = true;
                                    }
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut t.stream_key)
                                                .password(true)
                                                .hint_text("Stream Key")
                                                .desired_width(ui.available_width()),
                                        )
                                        .changed()
                                    {
                                        s_changed = true;
                                    }
                                });
                            });
                        ui.add_space(3.0);
                    }
                    if let Some(ri) = remove_idx {
                        s_cfg.targets.remove(ri);
                        s_changed = true;
                    }

                    ui.separator();
                    ui.add_enabled_ui(!s_stats.is_streaming, |ui| {
                        s_changed |= ui
                            .checkbox(&mut s_cfg.auto_reconnect, "Auto-Reconnect on drop")
                            .changed();
                        s_changed |= ui
                            .checkbox(&mut s_cfg.dynamic_bitrate, "Auto Bitrate on congestion")
                            .changed();
                        s_changed |= ui
                            .checkbox(&mut s_cfg.auto_stream_size, "Auto Stream Size (Resolution) on congestion")
                            .changed();
                    });
                });

            ui.add_space(6.0);

            // Live Network Status
            if s_stats.is_streaming {
                egui::Frame::new()
                    .fill(BG_CARD())
                    .stroke(Stroke::new(sw(1.0), EMERALD()))
                    .corner_radius(CornerRadius::same(rad(7)))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Live: {} kbps  •  {:.1} fps  •  Drop {}f",
                                s_stats.active_bitrate_kbps,
                                s_stats.current_fps,
                                s_stats.frames_dropped
                            ))
                            .size(fs(11.0))
                            .color(EMERALD()),
                        );
                        for st in &s_stats.target_statuses {
                            let state = if st.reconnecting {
                                format!("Reconnecting (#{})", st.reconnect_attempts)
                            } else if st.connected {
                                "Connected".to_string()
                            } else {
                                "Disconnected".to_string()
                            };
                            ui.label(
                                RichText::new(format!("• {} -> {state}", st.name))
                                    .size(fs(10.0))
                                    .color(if st.reconnecting { AMBER() } else { TEXT_PRIMARY() }),
                            );
                        }
                    });
                ui.add_space(6.0);
            }

            // RAM Replay Buffer Settings
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("RAM Replay Buffer (Instant Highlight)")
                            .strong()
                            .size(fs(11.5))
                            .color(AMBER()),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Ring Duration:").size(fs(10.5)).color(TEXT_MUTED()));
                        for sec in [15u32, 30, 60, 120] {
                            if ui
                                .selectable_label(r_cfg.duration_secs == sec, format!("{sec}s"))
                                .clicked()
                            {
                                r_cfg.duration_secs = sec;
                                r_changed = true;
                            }
                        }
                    });
                    if r_stats.is_running {
                        ui.label(
                            RichText::new(format!(
                                "Buffered: {:.1}s ({:.1} MB)  •  Saved Clips: {}",
                                r_stats.buffered_secs,
                                r_stats.buffered_bytes as f64 / (1024.0 * 1024.0),
                                r_stats.clips_saved
                            ))
                            .size(fs(10.0))
                            .color(EMERALD()),
                        );
                    }
                    if let Some(ref last) = r_stats.last_saved_path {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Last Clip: {last}"))
                                    .size(fs(9.5))
                                    .color(CYAN()),
                            )
                            .truncate(),
                        );
                    }
                });
        });

    if s_changed {
        if let Err(err) = app.controller.update_stream_config(s_cfg) {
            app.controller.set_last_error(err.to_string());
        }
    }
    if r_changed {
        app.controller.update_replay_config(r_cfg);
    }
}

fn show_audio_fx_panel(app: &mut KansoApp, ui: &mut egui::Ui) {
    let channels = app.controller.audio_channels();
    if channels.is_empty() {
        ui.label(RichText::new("Audio engine initializing...").color(TEXT_MUTED()));
        return;
    }

    let sel_ch = channels
        .iter()
        .find(|c| c.id == app.selected_audio_channel_id)
        .unwrap_or(&channels[0])
        .clone();
    app.selected_audio_channel_id = sel_ch.id.clone();

    let mut dsp = sel_ch.dsp.clone();
    let mut dsp_changed = false;
    let mut cfg = app.controller.config();
    let rec_stats = app.controller.recording_stats();
    let mut cfg_changed = false;
    let mut hk = app.controller.hotkeys();
    let mut hk_changed = false;

    egui::ScrollArea::vertical()
        .id_salt("audio_fx_scroll")
        .show(ui, |ui| {
            // Channel Picker
            ui.horizontal_wrapped(|ui| {
                for ch in &channels {
                    let active = ch.id == sel_ch.id;
                    if ui.selectable_label(active, &ch.label).clicked() {
                        app.selected_audio_channel_id = ch.id.clone();
                    }
                }
            });
            ui.add_space(4.0);

            // DSP Chain Card
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Pro Broadcast DSP — {}", sel_ch.label))
                            .strong()
                            .size(fs(11.5))
                            .color(EMERALD()),
                    );

                    ui.horizontal(|ui| {
                        dsp_changed |= ui
                            .checkbox(&mut dsp.noise_suppression, "AI Noise Suppression (RNNoise)")
                            .changed();
                        if dsp.noise_suppression {
                            ui.label(
                                RichText::new(format!("VAD {:.0}%", sel_ch.vad_speech_prob * 100.0))
                                    .size(fs(9.5))
                                    .color(CYAN()),
                            );
                        }
                    });

                    dsp_changed |= ui
                        .checkbox(&mut dsp.noise_gate_enabled, "Noise Gate")
                        .changed();
                    if dsp.noise_gate_enabled {
                        dsp_changed |= ui
                            .add(
                                egui::Slider::new(&mut dsp.noise_gate_threshold_db, -60.0..=-15.0)
                                    .suffix(" dB")
                                    .text("Gate"),
                            )
                            .changed();
                    }

                    ui.horizontal(|ui| {
                        dsp_changed |= ui
                            .checkbox(&mut dsp.compressor_enabled, "Compressor")
                            .changed();
                        if dsp.compressor_enabled {
                            ui.label(
                                RichText::new(format!("GR -{:.1} dB", sel_ch.gain_reduction_db))
                                    .size(fs(9.5))
                                    .color(AMBER()),
                            );
                        }
                    });
                    if dsp.compressor_enabled {
                        dsp_changed |= ui
                            .add(
                                egui::Slider::new(&mut dsp.compressor_threshold_db, -40.0..=-4.0)
                                    .suffix(" dB")
                                    .text("Thresh"),
                            )
                            .changed();
                        dsp_changed |= ui
                            .add(
                                egui::Slider::new(&mut dsp.compressor_ratio, 1.5..=12.0)
                                    .suffix(":1")
                                    .text("Ratio"),
                            )
                            .changed();
                    }

                    dsp_changed |= ui
                        .checkbox(&mut dsp.limiter_enabled, "Hard Broadcast Limiter")
                        .changed();
                    if dsp.limiter_enabled {
                        dsp_changed |= ui
                            .add(
                                egui::Slider::new(&mut dsp.limiter_ceiling_db, -12.0..=-0.1)
                                    .suffix(" dB")
                                    .text("Ceiling"),
                            )
                            .changed();
                    }

                    ui.separator();
                    ui.label(RichText::new("3-Band Broadcast EQ").size(fs(10.5)).color(TEXT_MUTED()));
                    dsp_changed |= ui
                        .add(
                            egui::Slider::new(&mut dsp.eq_low_db, -12.0..=12.0)
                                .suffix(" dB")
                                .text("Low 120Hz"),
                        )
                        .changed();
                    dsp_changed |= ui
                        .add(
                            egui::Slider::new(&mut dsp.eq_mid_db, -12.0..=12.0)
                                .suffix(" dB")
                                .text("Mid 1kHz"),
                        )
                        .changed();
                    dsp_changed |= ui
                        .add(
                            egui::Slider::new(&mut dsp.eq_high_db, -12.0..=12.0)
                                .suffix(" dB")
                                .text("High 6kHz"),
                        )
                        .changed();

                    ui.separator();
                    dsp_changed |= ui
                        .add(
                            egui::Slider::new(&mut dsp.sync_offset_ms, 0..=500)
                                .suffix(" ms")
                                .text("Sync Offset"),
                        )
                        .changed();
                    dsp_changed |= ui
                        .checkbox(&mut dsp.monitor_enabled, "Monitor Output (Listen via Speakers)")
                        .changed();

                    if app.controller.is_module_installed("mod.audio-enhance") {
                        ui.separator();
                        ui.label(
                            RichText::new("Audio Enhance Pro FX")
                                .strong()
                                .size(fs(11.0))
                                .color(CYAN()),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for preset in [
                                "Neutral",
                                "Broadcast Radio",
                                "Podcast Warm",
                                "VTuber Crisp",
                                "Anti-Keyboard",
                            ] {
                                if ui
                                    .selectable_label(dsp.enhance.preset == preset, preset)
                                    .clicked()
                                {
                                    audio_engine::apply_audio_enhance_preset(&mut dsp, preset);
                                    dsp_changed = true;
                                }
                            }
                        });
                        dsp_changed |= ui
                            .checkbox(&mut dsp.enhance.deesser_enabled, "De-Esser (Tame Harsh 'S')")
                            .changed();
                        if dsp.enhance.deesser_enabled {
                            dsp_changed |= ui
                                .add(
                                    egui::Slider::new(
                                        &mut dsp.enhance.deesser_amount,
                                        0.0..=1.0,
                                    )
                                    .text("De-Ess Amount"),
                                )
                                .changed();
                        }
                        if sel_ch.id != "mic" {
                            dsp_changed |= ui
                                .checkbox(
                                    &mut dsp.enhance.auto_duck_enabled,
                                    "Auto-Ducking (Lower when Mic talks)",
                                )
                                .changed();
                            if dsp.enhance.auto_duck_enabled {
                                dsp_changed |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut dsp.enhance.auto_duck_db,
                                            -24.0..=-2.0,
                                        )
                                        .suffix(" dB")
                                        .text("Duck Depth"),
                                    )
                                    .changed();
                            }
                        }
                        dsp_changed |= ui
                            .add(
                                egui::Slider::new(&mut dsp.enhance.pitch_semitones, -12.0..=12.0)
                                    .suffix(" st")
                                    .text("Voice Pitch FX"),
                            )
                            .changed();
                    }
                });

            ui.add_space(5.0);

            // 6-Track Audio Matrix + VOD Track Output Selector
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("6-Track Audio Matrix & VOD Splits")
                            .strong()
                            .size(fs(11.5))
                            .color(CYAN()),
                    );
                    ui.horizontal(|ui| {
                        for t in 0..6 {
                            if ui.checkbox(&mut dsp.tracks[t], format!("T{}", t + 1)).changed() {
                                dsp_changed = true;
                            }
                        }
                    });
                    ui.label(
                        RichText::new("T1 = Live Stream Mix • T2 = VOD Anti-DMCA • T3..T6 = Multi-track")
                            .size(fs(9.0))
                            .color(TEXT_MUTED()),
                    );
                    ui.add_enabled_ui(!rec_stats.is_recording, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Rec Tracks:").size(fs(10.0)).color(TEXT_MUTED()));
                            if ui
                                .selectable_label(cfg.audio_tracks == vec![0], "1 Track")
                                .clicked()
                            {
                                cfg.audio_tracks = vec![0];
                                cfg_changed = true;
                            }
                            if ui
                                .selectable_label(cfg.audio_tracks == vec![0, 1], "2 Tracks (VOD)")
                                .clicked()
                            {
                                cfg.audio_tracks = vec![0, 1];
                                cfg_changed = true;
                            }
                            if ui
                                .selectable_label(cfg.audio_tracks == vec![0, 1, 2], "3 Tracks")
                                .clicked()
                            {
                                cfg.audio_tracks = vec![0, 1, 2];
                                cfg_changed = true;
                            }
                        });
                    });
                });

            ui.add_space(5.0);

            // Master Bus (-14 LUFS Meter, Ceiling Limiter & Health Guard)
            let mut mb = app.controller.master_bus();
            let mut mb_changed = false;
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Master Bus (-14 LUFS & Health Guard)")
                                .strong()
                                .size(fs(11.0))
                                .color(EMERALD()),
                        );
                        ui.label(
                            RichText::new(format!("{:.1} LUFS", app.controller.master_lufs()))
                                .monospace()
                                .size(fs(10.0))
                                .color(CYAN()),
                        );
                    });
                    mb_changed |= ui
                        .checkbox(&mut mb.limiter_enabled, "Master Brickwall Limiter")
                        .changed();
                    if mb.limiter_enabled {
                        mb_changed |= ui
                            .add(
                                egui::Slider::new(&mut mb.ceiling_db, -12.0..=-0.1)
                                    .suffix(" dB")
                                    .text("Master Ceiling"),
                            )
                            .changed();
                    }
                    mb_changed |= ui
                        .checkbox(&mut mb.mute_mic_warning_enabled, "Warn when talking on muted mic")
                        .changed();
                    mb_changed |= ui
                        .checkbox(&mut mb.frozen_source_warning_enabled, "Warn on frozen/black capture")
                        .changed();
                });
            if mb_changed {
                app.controller.set_master_bus(mb);
            }

            ui.add_space(5.0);

            // Global Hotkeys
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Global Hotkeys (Windows)")
                            .strong()
                            .size(fs(11.5))
                            .color(CYAN()),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Mic Mode:").size(fs(10.0)).color(TEXT_MUTED()));
                        if ui
                            .selectable_label(hk.push_to_talk_vk.is_none(), "Always On")
                            .clicked()
                        {
                            hk.push_to_talk_vk = None;
                            hk_changed = true;
                        }
                        if ui
                            .selectable_label(hk.push_to_talk_vk == Some(0xA4), "PTT (Left Alt)")
                            .clicked()
                        {
                            hk.push_to_talk_vk = Some(0xA4);
                            hk_changed = true;
                        }
                        if ui
                            .selectable_label(hk.push_to_talk_vk == Some(0x05), "PTT (Mouse4)")
                            .clicked()
                        {
                            hk.push_to_talk_vk = Some(0x05);
                            hk_changed = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Push-to-Mute:").size(fs(10.0)).color(TEXT_MUTED()));
                        if ui
                            .selectable_label(hk.push_to_mute_vk.is_none(), "Off")
                            .clicked()
                        {
                            hk.push_to_mute_vk = None;
                            hk_changed = true;
                        }
                        if ui
                            .selectable_label(hk.push_to_mute_vk == Some(0x06), "Mouse5")
                            .clicked()
                        {
                            hk.push_to_mute_vk = Some(0x06);
                            hk_changed = true;
                        }
                    });
                    ui.label(
                        RichText::new("Save Instant Replay: F9  •  F10 = Toggle Rec")
                            .size(fs(9.5))
                            .color(TEXT_MUTED()),
                    );
                });
        });

    if dsp_changed {
        app.controller.set_channel_dsp(&sel_ch.id, dsp);
    }
    if cfg_changed {
        if let Err(err) = app.controller.update_recording_config(cfg) {
            app.controller.set_last_error(err.to_string());
        }
    }
    if hk_changed {
        app.controller.update_hotkeys(hk);
    }
}

fn show_discover_and_themes_panel(app: &mut KansoApp, ui: &mut egui::Ui) {
    let catalog = app.controller.plugin_catalog();
    let active_theme = app.controller.active_theme();
    let builtins = builtin_themes();

    egui::ScrollArea::vertical()
        .id_salt("discover_scroll")
        .show(ui, |ui| {
            super::modules_panel::show_discover_modules_section(app, ui);
            ui.add_space(6.0);

            // Themes Card (.kansotheme)
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(8)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Skin & Palet Warna (.kansotheme)")
                            .strong()
                            .size(fs(11.5))
                            .color(CYAN()),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for th in builtins {
                            let active = th.name == active_theme.name;
                            if ui.selectable_label(active, &th.name).clicked() {
                                app.controller.set_theme(th);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let edit_w = (ui.available_width() - 96.0).max(100.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.install_theme_path)
                                .hint_text(r"C:\path\custom.kansotheme")
                                .desired_width(edit_w),
                        );
                        if ui.button("Muat Tema").clicked() {
                            let p = std::path::PathBuf::from(app.install_theme_path.trim());
                            match app.controller.load_custom_theme_file(&p) {
                                Ok(t) => {
                                    app.discover_msg =
                                        Some((true, format!("Tema '{}' diterapkan", t.name)));
                                }
                                Err(err) => {
                                    app.discover_msg = Some((false, err.to_string()));
                                }
                            }
                        }
                    });
                });

            ui.add_space(6.0);

            // Install .kansoplugin Package (with SHA-256 verification)
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), INDIGO()))
                .corner_radius(CornerRadius::same(rad(7)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Install .kansoplugin Package (SHA-256 Verified)")
                            .strong()
                            .size(fs(11.5))
                            .color(CYAN()),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.install_pkg_path)
                            .hint_text(r"C:\path\my-addon.kansoplugin")
                            .desired_width(ui.available_width()),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.install_pkg_sha256)
                            .hint_text("Optional expected SHA-256 hex...")
                            .desired_width(ui.available_width()),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Verify & Install Plugin")
                                    .strong()
                                    .color(ON_ACCENT()),
                            )
                            .fill(INDIGO())
                            .min_size(Vec2::new(ui.available_width(), 24.0)),
                        )
                        .clicked()
                    {
                        let p = std::path::PathBuf::from(app.install_pkg_path.trim());
                        let sha = if app.install_pkg_sha256.trim().is_empty() {
                            None
                        } else {
                            Some(app.install_pkg_sha256.trim())
                        };
                        match app.controller.install_plugin_package(&p, sha) {
                            Ok(dest) => {
                                app.discover_msg =
                                    Some((true, format!("Installed cleanly to {:?}", dest)));
                                app.install_pkg_path.clear();
                                app.install_pkg_sha256.clear();
                            }
                            Err(err) => {
                                app.discover_msg = Some((false, err.to_string()));
                            }
                        }
                    }
                });

            if let Some((ok, ref msg)) = app.discover_msg {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(msg)
                        .size(fs(10.0))
                        .color(if ok { EMERALD() } else { ROSE() }),
                );
            }

            ui.add_space(6.0);

            // Official Plugin Catalog
            ui.label(
                RichText::new("Official Creator Catalog (Rhai + WASM)")
                    .strong()
                    .size(fs(11.5))
                    .color(TEXT_PRIMARY()),
            );
            for item in catalog {
                egui::Frame::new()
                    .fill(BG_CARD())
                    .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                    .corner_radius(CornerRadius::same(rad(6)))
                    .inner_margin(egui::Margin::same(7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&item.name)
                                    .strong()
                                    .size(fs(11.0))
                                    .color(TEXT_PRIMARY()),
                            );
                            let rt_badge = match item.runtime {
                                PluginRuntimeKind::Rhai => "Rhai",
                                PluginRuntimeKind::Wasm => "WASM",
                            };
                            ui.label(RichText::new(rt_badge).size(fs(9.0)).color(CYAN()));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(if item.installed {
                                            "✓ Installed"
                                        } else {
                                            "Available"
                                        })
                                        .size(fs(9.5))
                                        .color(if item.installed {
                                            EMERALD()
                                        } else {
                                            TEXT_MUTED()
                                        }),
                                    );
                                },
                            );
                        });
                        ui.label(
                            RichText::new(&item.description)
                                .size(fs(9.5))
                                .color(TEXT_MUTED()),
                        );
                    });
                ui.add_space(3.0);
            }
        });
}
