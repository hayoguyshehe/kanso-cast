use egui::{CornerRadius, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::palette::*;
use super::{KansoApp, BG_CARD, BORDER_SUBTLE, CYAN, EMERALD, INDIGO, ON_ACCENT, TEXT_MUTED, TEXT_PRIMARY};

pub fn show(app: &mut KansoApp, ctx: &egui::Context) {
    let caps = app.controller.capabilities();
    let rec = &caps.recommended_config;
    let mut open = app.optimizer_open;

    egui::Window::new("KansoCast Hardware Auto-Optimizer")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(440.0, 290.0))
        .show(ctx, |ui| {
            // GPU Info Block
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(rad(8)))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let gpu_name = caps
                        .gpu
                        .as_ref()
                        .map(|g| g.name.as_str())
                        .unwrap_or("No discrete GPU detected");
                    ui.label(
                        RichText::new(format!("GPU: {gpu_name}"))
                            .strong()
                            .size(fs(12.5))
                            .color(TEXT_PRIMARY()),
                    );
                    if let Some(ref g) = caps.gpu {
                        ui.label(
                            RichText::new(format!("Backend: {}  •  Driver: {}", g.backend, g.driver))
                                .size(fs(11.0))
                                .color(TEXT_MUTED()),
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for enc in &caps.available_encoders {
                            egui::Frame::new()
                                .fill(tint(EMERALD(), 28))
                                .stroke(Stroke::new(sw(1.0), EMERALD()))
                                .corner_radius(CornerRadius::same(rad(10)))
                                .inner_margin(egui::Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{} {}", ph::CHECK, enc.display_name()))
                                            .size(fs(10.5))
                                            .color(EMERALD()),
                                    );
                                });
                        }
                    });
                });

            ui.add_space(8.0);

            // Recommended Preset Block
            egui::Frame::new()
                .fill(tint(CYAN(), 18))
                .stroke(Stroke::new(sw(1.0), CYAN()))
                .corner_radius(CornerRadius::same(rad(8)))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("Recommended Studio Profile")
                            .strong()
                            .size(fs(12.0))
                            .color(CYAN()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Encoder: {}", rec.encoder.display_name()))
                            .size(fs(11.5))
                            .color(TEXT_PRIMARY()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Canvas: {}×{} @ {} FPS  •  Bitrate: {} kbps  •  Container: {}",
                            rec.width,
                            rec.height,
                            rec.fps,
                            rec.video_bitrate_kbps,
                            rec.container.extension().to_uppercase()
                        ))
                        .size(fs(11.0))
                        .color(TEXT_MUTED()),
                    );
                });

            ui.add_space(12.0);

            ui.horizontal(|ui| {
                if ui.button("Pindai Ulang").clicked() {
                    app.controller.run_auto_optimizer();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let apply_btn = egui::Button::new(
                        RichText::new("Terapkan Pengaturan Terbaik")
                            .strong()
                            .color(ON_ACCENT()),
                    )
                    .fill(INDIGO());
                    if ui.add(apply_btn).clicked() {
                        if let Err(err) = app.controller.apply_recommended_config() {
                            app.controller.set_last_error(err.to_string());
                        }
                        app.optimizer_open = false;
                    }
                    if ui.button("Batal").clicked() {
                        app.optimizer_open = false;
                    }
                });
            });
        });

    if !open {
        app.optimizer_open = false;
    }
}
