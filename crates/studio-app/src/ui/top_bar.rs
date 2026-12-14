use core_types::{builtin_themes, CanvasPreset};
use egui::{CornerRadius, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::{
    fs, hard_ink, is_brutalist, rad, sw, theme_style, tint, KansoApp, UiStyle, AMBER, BG_CARD,
    BG_CONTROL, BORDER_SUBTLE, CYAN, EMERALD, INDIGO, ON_ACCENT, ROSE, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::updater::UpdateStatus;

fn format_duration(total_secs: f64) -> String {
    let secs = total_secs.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn bar_btn(ui: &mut egui::Ui, label: &str, color: egui::Color32, hint: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(fs(11.0)).strong().color(color))
            .min_size(Vec2::new(0.0, 28.0))
            .corner_radius(CornerRadius::same(rad(8))),
    )
    .on_hover_text(hint)
}

pub fn show(app: &mut KansoApp, ui: &mut egui::Ui) {
    let caps = app.controller.capabilities();
    let cfg = app.controller.config();
    let stats = app.controller.recording_stats();
    let s_stats = app.controller.stream_stats();
    let r_stats = app.controller.replay_stats();
    let wide = ui.available_width() > 1340.0;

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;

        // 1. Logo + Brand
        let mut logo_frame = egui::Frame::new()
            .corner_radius(CornerRadius::same(rad(8)))
            .inner_margin(egui::Margin::symmetric(8, 4));
        if is_brutalist() {
            logo_frame = logo_frame
                .fill(CYAN())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .shadow(egui::Shadow {
                    offset: [3, 3],
                    blur: 0,
                    spread: 0,
                    color: hard_ink(),
                });
        } else {
            logo_frame = logo_frame
                .fill(tint(CYAN(), 36))
                .stroke(Stroke::new(sw(1.0), CYAN()));
        }
        logo_frame.show(ui, |ui| {
            let icon_col = if is_brutalist() { ON_ACCENT() } else { CYAN() };
            ui.label(
                RichText::new(ph::SPARKLE)
                    .color(icon_col)
                    .strong()
                    .size(fs(14.0)),
            );
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                RichText::new("KansoCast")
                    .color(TEXT_PRIMARY())
                    .strong()
                    .size(fs(13.0)),
            );
            if wide {
                let gpu = caps
                    .gpu
                    .as_ref()
                    .map(|g| g.name.as_str())
                    .unwrap_or("Software GPU");
                ui.label(
                    RichText::new(format!("{gpu} • {}", cfg.encoder.display_name()))
                        .color(TEXT_MUTED())
                        .size(fs(9.5)),
                );
            }
        });

        ui.separator();

        // 2. Beginner / Pro Mode Switcher
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(8)))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (is_simple, label, tip) in [
                    (true, "Pemula", "Tampilan ringkas & ramah pemula (opsi teknis disembunyikan)"),
                    (false, "Pro", "Tampilkan seluruh pengaturan detail (encoder, bitrate, transisi, visibilitas)"),
                ] {
                    let active = app.simple_mode == is_simple;
                    let col = if active {
                        if is_brutalist() { ON_ACCENT() } else { INDIGO() }
                    } else {
                        TEXT_MUTED()
                    };
                    let b = egui::Button::new(RichText::new(label).size(fs(10.5)).strong().color(col))
                        .min_size(Vec2::new(0.0, 24.0))
                        .fill(if active {
                            if is_brutalist() { INDIGO() } else { tint(INDIGO(), 36) }
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(sw(1.0), if is_brutalist() { BORDER_SUBTLE() } else { INDIGO() })
                        } else {
                            Stroke::NONE
                        });
                    if ui.add(b).on_hover_text(tip).clicked() {
                        app.simple_mode = is_simple;
                    }
                }
            });

        // 3. Canvas Layout Pill
        egui::Frame::new()
            .fill(BG_CARD())
            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
            .corner_radius(CornerRadius::same(rad(8)))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (preset, label, tip) in [
                    (CanvasPreset::Landscape1080p, "16:9", "Layar mendatar (YouTube / Twitch)"),
                    (CanvasPreset::Portrait1080p, "9:16", "Layar tegak (TikTok / Shorts / Reels)"),
                    (CanvasPreset::DualPreview, "Ganda", "Dua layar sekaligus (16:9 + 9:16)"),
                ] {
                    let active = cfg.canvas_mode == preset;
                    let col = if active {
                        if is_brutalist() { ON_ACCENT() } else { CYAN() }
                    } else {
                        TEXT_MUTED()
                    };
                    let btn = egui::Button::new(RichText::new(label).size(fs(10.5)).strong().color(col))
                        .min_size(Vec2::new(0.0, 24.0))
                        .fill(if active {
                            if is_brutalist() { CYAN() } else { tint(CYAN(), 36) }
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(sw(1.0), if is_brutalist() { BORDER_SUBTLE() } else { CYAN() })
                        } else {
                            Stroke::NONE
                        });
                    if ui.add_enabled(!stats.is_recording, btn).on_hover_text(tip).clicked() {
                        if let Err(err) = app.controller.set_canvas_mode(preset) {
                            app.controller.set_last_error(err.to_string());
                        }
                    }
                }
            });

        // Right-aligned toolbar (laid out right -> left so items never overlap)
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            // Main Menu
            ui.menu_button(
                RichText::new(format!("{} Menu", ph::LIST))
                    .size(fs(11.0))
                    .strong()
                    .color(TEXT_PRIMARY()),
                |ui| {
                    ui.set_min_width(250.0);
                    if ui
                        .button(format!("{} Panduan Setup Cepat (3 Langkah)", ph::MAGIC_WAND))
                        .clicked()
                    {
                        app.onboarding_step = 0;
                        app.onboarding_open = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(format!("{} Optimasi Otomatis PC Ini", ph::SPARKLE))
                        .clicked()
                    {
                        app.optimizer_open = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label(RichText::new("Cadangan Pengaturan").size(fs(10.0)).color(TEXT_MUTED()));
                    if ui
                        .button(format!("{} Simpan Cadangan (.kansobackup)", ph::FLOPPY_DISK))
                        .clicked()
                    {
                        match app.controller.export_backup(None) {
                            Ok(path) => {
                                app.backup_restore_path = path.to_string_lossy().into_owned();
                                app.health_toast =
                                    Some((true, format!("Cadangan tersimpan: {:?}", path)));
                            }
                            Err(err) => app.controller.set_last_error(err.to_string()),
                        }
                        ui.close_menu();
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut app.backup_restore_path)
                            .hint_text(r"Lokasi file .kansobackup")
                            .desired_width(230.0),
                    );
                    if ui
                        .button(format!("{} Pulihkan Cadangan", ph::ARROW_U_UP_LEFT))
                        .clicked()
                        && !app.backup_restore_path.trim().is_empty()
                    {
                        let p = std::path::PathBuf::from(app.backup_restore_path.trim());
                        match app.controller.import_backup(&p) {
                            Ok(n) => {
                                app.health_toast =
                                    Some((true, format!("{n} file berhasil dipulihkan.")));
                            }
                            Err(err) => app.controller.set_last_error(err.to_string()),
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(format!("{} Cek Pembaruan", ph::ARROWS_CLOCKWISE)).clicked() {
                        app.controller.check_updates_async();
                        ui.close_menu();
                    }
                    if ui.button(format!("{} Ekspor Laporan Masalah (.zip)", ph::FIRST_AID)).clicked() {
                        match app.controller.export_diagnostics() {
                            Ok(path) => {
                                app.health_toast =
                                    Some((true, format!("Laporan tersimpan: {:?}", path)));
                            }
                            Err(err) => app.controller.set_last_error(err.to_string()),
                        }
                        ui.close_menu();
                    }
                    if ui.button(format!("{} Buka Folder Log Crash", ph::FOLDER_OPEN)).clicked() {
                        app.controller.open_crashes_folder();
                        ui.close_menu();
                    }
                    match app.controller.update_status() {
                        UpdateStatus::Idle => {}
                        UpdateStatus::Checking => {
                            ui.label(RichText::new("Memeriksa...").size(fs(10.0)).color(TEXT_MUTED()));
                        }
                        UpdateStatus::UpToDate(v) => {
                            ui.label(RichText::new(format!("Sudah terbaru (v{v})")).size(fs(10.0)).color(EMERALD()));
                        }
                        UpdateStatus::UpdateAvailable { version, .. } => {
                            ui.label(RichText::new(format!("Versi baru: {version}")).size(fs(10.0)).color(AMBER()));
                        }
                        UpdateStatus::Error(_) => {
                            ui.label(RichText::new("Gagal cek pembaruan").size(fs(10.0)).color(ROSE()));
                        }
                    }
                },
            );

            // Japanese Pastel & Style (Anime <-> Retro) Picker
            let current = app.controller.active_theme();
            let themes = builtin_themes();
            ui.menu_button(
                RichText::new(format!("{} Tampilan", ph::PALETTE))
                    .size(fs(11.0))
                    .strong()
                    .color(TEXT_PRIMARY()),
                |ui| {
                    ui.set_min_width(290.0);
                    ui.label(RichText::new("Gaya Tampilan Cepat").size(fs(10.0)).color(TEXT_MUTED()));
                    ui.horizontal(|ui| {
                        let cur_style = theme_style(&current.name);
                        for (target_style, label) in [
                            (UiStyle::Anime, format!("{} Anime", ph::SPARKLE)),
                            (UiStyle::Retro, format!("{} Retro", ph::GAME_CONTROLLER)),
                            (UiStyle::Brutalist, format!("{} Neo-Brutal", ph::LIGHTNING)),
                        ] {
                            if ui.selectable_label(cur_style == target_style, label).clicked() {
                                if let Some(th) =
                                    themes.iter().find(|t| theme_style(&t.name) == target_style)
                                {
                                    app.controller.set_theme(th.clone());
                                }
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                    ui.label(RichText::new("Skin & Palet Warna").size(fs(10.0)).color(TEXT_MUTED()));
                    for th in &themes {
                        let selected = th.name == current.name;
                        let swatch = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(42.0, 15.0), egui::Sense::hover());
                            let w = rect.width() / 3.0;
                            for (i, col) in [th.bg_root, th.accent_primary, th.accent_secondary]
                                .into_iter()
                                .enumerate()
                            {
                                let r = egui::Rect::from_min_size(
                                    rect.min + Vec2::new(w * i as f32, 0.0),
                                    Vec2::new(w, rect.height()),
                                );
                                ui.painter().rect_filled(r, 2.0, swatch(col));
                            }
                            ui.painter().rect_stroke(
                                rect,
                                2.0,
                                Stroke::new(1.0_f32, BORDER_SUBTLE()),
                                egui::StrokeKind::Inside,
                            );
                            if ui.selectable_label(selected, &th.name).clicked() {
                                app.controller.set_theme(th.clone());
                                ui.close_menu();
                            }
                        });
                    }
                },
            );

            // Panel Dock Toggle
            let panel_txt = if app.hub_open {
                format!("{} Tutup Panel", ph::SIDEBAR_SIMPLE)
            } else {
                format!("{} Buka Panel", ph::SIDEBAR_SIMPLE)
            };
            if bar_btn(
                ui,
                &panel_txt,
                if app.hub_open { CYAN() } else { TEXT_PRIMARY() },
                "Buka / tutup panel samping (Edit Layer, Siaran, Suara, Plugin, Modul)",
            )
            .clicked()
            {
                app.hub_open = !app.hub_open;
            }

            // Unified Status Chip
            let (st_txt, st_col) = if s_stats.is_streaming && stats.is_recording {
                (format!("LIVE+REKAM {}", format_duration(s_stats.elapsed_secs)), ROSE())
            } else if s_stats.is_streaming {
                (format!("LIVE {}", format_duration(s_stats.elapsed_secs)), EMERALD())
            } else if stats.is_recording {
                (format!("REKAM {}", format_duration(stats.elapsed_secs)), ROSE())
            } else if r_stats.is_running {
                (format!("REPLAY {:.0}d", r_stats.buffered_secs), AMBER())
            } else {
                ("SIAP".to_string(), TEXT_MUTED())
            };
            let (chip_fill, chip_stroke, chip_fg) = if is_brutalist() {
                let idle = st_col == TEXT_MUTED();
                (
                    if idle { BG_CONTROL() } else { st_col },
                    BORDER_SUBTLE(),
                    if idle { TEXT_PRIMARY() } else { ON_ACCENT() },
                )
            } else {
                (tint(st_col, 32), st_col, st_col)
            };
            egui::Frame::new()
                .fill(chip_fill)
                .stroke(Stroke::new(sw(1.0), chip_stroke))
                .corner_radius(CornerRadius::same(rad(10)))
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("● {st_txt}"))
                            .color(chip_fg)
                            .strong()
                            .monospace()
                            .size(fs(10.5)),
                    );
                });

            // Privacy Panic Shield
            let shield_on = app.controller.is_privacy_shield_active();
            let shield_lbl = if shield_on {
                format!("{} Privasi AKTIF", ph::SHIELD_WARNING)
            } else {
                format!("{} Privasi", ph::SHIELD_CHECK)
            };
            let shield_btn = egui::Button::new(
                RichText::new(shield_lbl)
                    .size(fs(11.0))
                    .strong()
                    .color(if shield_on { ON_ACCENT() } else { ROSE() }),
            )
            .min_size(Vec2::new(0.0, 28.0))
            .corner_radius(CornerRadius::same(rad(8)))
            .fill(if shield_on { ROSE() } else { tint(ROSE(), 26) })
            .stroke(Stroke::new(sw(1.0), ROSE()));
            if ui
                .add(shield_btn)
                .on_hover_text("Tombol panik: sembunyikan layar & bisukan mic/musik seketika")
                .clicked()
            {
                let _ = app.controller.toggle_privacy_shield();
            }

            // Icon-only Undo / Redo / Snapshot
            if bar_btn(ui, ph::CAMERA, CYAN(), "Ambil foto PNG bersih dari layar siaran").clicked() {
                match app.controller.take_program_snapshot() {
                    Ok(path) => app.health_toast = Some((true, format!("Foto tersimpan: {:?}", path))),
                    Err(e) => app.controller.set_last_error(e.to_string()),
                }
            }
            ui.add_enabled_ui(app.controller.can_redo(), |ui| {
                if bar_btn(ui, ph::ARROW_CLOCKWISE, TEXT_PRIMARY(), "Ulangi perubahan (Ctrl+Y)")
                    .clicked()
                {
                    let _ = app.controller.redo();
                }
            });
            ui.add_enabled_ui(app.controller.can_undo(), |ui| {
                if bar_btn(
                    ui,
                    ph::ARROW_COUNTER_CLOCKWISE,
                    TEXT_PRIMARY(),
                    "Batalkan perubahan terakhir (Ctrl+Z)",
                )
                .clicked()
                {
                    let _ = app.controller.undo();
                }
            });
        });
    });
}
