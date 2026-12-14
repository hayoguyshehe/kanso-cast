use core_types::builtin_themes;
use egui::{Color32, CornerRadius, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::palette::*;
use super::{
    KansoApp, BG_CARD, BG_PANEL, BORDER_SUBTLE, CYAN, EMERALD, INDIGO, ON_ACCENT, TEXT_MUTED,
    TEXT_PRIMARY,
};

pub fn show(app: &mut KansoApp, ctx: &egui::Context) {
    if !app.onboarding_open {
        return;
    }

    let caps = app.controller.capabilities();
    let webcams = app.controller.webcams();
    let active_theme = app.controller.active_theme();
    let themes = builtin_themes();
    let mut open = app.onboarding_open;

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("onboarding_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            let alpha = if is_dark() { 150 } else { 85 };
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(alpha));
        });

    egui::Window::new("Selamat Datang di KansoCast")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .frame(egui::Frame::window(&ctx.style()).fill(BG_PANEL()))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(590.0, 425.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} Pengaturan Awal Cepat (3 Langkah)", ph::SPARKLE))
                        .strong()
                        .size(fs(13.5))
                        .color(CYAN()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Langkah {} / 3", app.onboarding_step + 1))
                            .size(fs(10.5))
                            .color(TEXT_MUTED()),
                    );
                });
            });
            ui.separator();

            match app.onboarding_step {
                0 => {
                    card_frame_styled(ui, Some(CYAN()), |ui| {
                        ui.label(
                            RichText::new("1. Pilih Gaya & Warna Nyaman di Mata")
                                .strong()
                                .size(fs(12.0))
                                .color(CYAN()),
                        );
                        ui.label(
                            RichText::new("Kamu bisa ganti gaya Anime Pastel, Retro Jepang, atau Neo-Brutalism kapan saja:")
                                .size(fs(10.5))
                                .color(TEXT_MUTED()),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for th in &themes {
                                let selected = th.name == active_theme.name;
                                let bg = Color32::from_rgb(th.bg_panel[0], th.bg_panel[1], th.bg_panel[2]);
                                let ac = Color32::from_rgb(
                                    th.accent_primary[0],
                                    th.accent_primary[1],
                                    th.accent_primary[2],
                                );
                                let tx = Color32::from_rgb(
                                    th.text_primary[0],
                                    th.text_primary[1],
                                    th.text_primary[2],
                                );
                                let b = egui::Button::new(
                                    RichText::new(&th.name).size(fs(10.5)).strong().color(tx),
                                )
                                .min_size(Vec2::new(174.0, 32.0))
                                .corner_radius(CornerRadius::same(
                                    if theme_is_brutalist(&th.name) {
                                        0
                                    } else if theme_is_retro(&th.name) {
                                        2
                                    } else {
                                        8
                                    },
                                ))
                                .fill(bg)
                                .stroke(Stroke::new(
                                    if selected { 2.0_f32 } else { 1.0_f32 },
                                    if selected { ac } else { BORDER_SUBTLE() },
                                ));
                                if ui.add(b).clicked() {
                                    app.controller.set_theme(th.clone());
                                }
                            }
                        });

                        ui.add_space(8.0);
                        ui.separator();
                        let enc_names: Vec<&str> = caps
                            .available_encoders
                            .iter()
                            .map(|e| e.display_name())
                            .collect();
                        ui.label(
                            RichText::new(format!(
                                "{} PC Siap: {} • Webcam terdeteksi: {}",
                                ph::CHECK_CIRCLE,
                                enc_names.join(", "),
                                webcams.len()
                            ))
                            .size(fs(10.0))
                            .color(EMERALD()),
                        );
                    });
                }
                1 => {
                    card_frame_styled(ui, Some(INDIGO()), |ui| {
                        ui.label(
                            RichText::new("2. Apa Tujuan Utamamu?")
                                .strong()
                                .size(fs(12.0))
                                .color(INDIGO()),
                        );
                        ui.add_space(6.0);
                        ui.radio_value(
                            &mut app.onboarding_goal,
                            0,
                            "Rekam Video Gameplay / Tutorial (1080p 60fps)",
                        );
                        ui.radio_value(
                            &mut app.onboarding_goal,
                            1,
                            "Live YouTube / Twitch + Track Audio VOD Terpisah",
                        );
                        ui.radio_value(
                            &mut app.onboarding_goal,
                            2,
                            "Live Ganda Sekaligus (16:9 YouTube + 9:16 TikTok/Shorts)",
                        );
                    });
                }
                _ => {
                    card_frame_styled(ui, Some(EMERALD()), |ui| {
                        ui.label(
                            RichText::new("3. Suara Jernih & Mode Pengalaman")
                                .strong()
                                .size(fs(12.0))
                                .color(EMERALD()),
                        );
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut app.onboarding_rnnoise,
                            "Otomatis hilangkan suara kipas/keyboard di mic (RNNoise)",
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Pilih tampilan yang cocok untukmu:")
                                .size(fs(10.5))
                                .color(TEXT_PRIMARY()),
                        );
                        ui.radio_value(
                            &mut app.simple_mode,
                            true,
                            "Mode Pemula — Ringkas, tanpa menu teknis membingungkan (Disarankan)",
                        );
                        ui.radio_value(
                            &mut app.simple_mode,
                            false,
                            "Mode Pro — Semua kontrol encoder, bitrate, & transisi tampil penuh",
                        );
                    });
                }
            }

            ui.add_space(12.0);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    if app.onboarding_step > 0 && ui.button("<- Kembali").clicked() {
                        app.onboarding_step -= 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if app.onboarding_step < 2 {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Berikutnya ->").strong().color(ON_ACCENT()),
                                    )
                                    .fill(INDIGO())
                                    .min_size(Vec2::new(110.0, 28.0)),
                                )
                                .clicked()
                            {
                                app.onboarding_step += 1;
                            }
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Mulai Studio").strong().color(ON_ACCENT()),
                                )
                                .fill(CYAN())
                                .min_size(Vec2::new(130.0, 28.0)),
                            )
                            .clicked()
                        {
                            app.controller.complete_onboarding(
                                app.onboarding_goal,
                                app.onboarding_rnnoise,
                            );
                            app.onboarding_open = false;
                        }
                        if ui.button("Lewati").clicked() {
                            app.controller.complete_onboarding(0, false);
                            app.onboarding_open = false;
                        }
                    });
                });
            });
            let _ = (BG_CARD(), CornerRadius::same(rad(8)));
        });

    if !open {
        app.onboarding_open = false;
    }
}
