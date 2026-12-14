use egui::{CornerRadius, RichText, Stroke, Vec2};

use super::palette::*;
use super::{KansoApp, AMBER, BG_CARD, BORDER_SUBTLE, CYAN, EMERALD, ON_ACCENT, ROSE, TEXT_MUTED, TEXT_PRIMARY};

pub fn show(app: &mut KansoApp, ctx: &egui::Context) {
    let prompts = app.controller.pending_permissions();
    let Some(first) = prompts.first().cloned() else {
        return;
    };

    egui::Window::new("Plugin Permission Request")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(430.0, 210.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(BG_CARD())
                .stroke(Stroke::new(sw(1.0), AMBER()))
                .corner_radius(CornerRadius::same(rad(8)))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("External Network Access Requested")
                            .strong()
                            .size(fs(13.0))
                            .color(AMBER()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Plugin: {} ({})", first.plugin_name, first.plugin_id))
                            .strong()
                            .size(fs(11.5))
                            .color(TEXT_PRIMARY()),
                    );
                    ui.label(
                        RichText::new(format!("Scope: {}", first.permission))
                            .monospace()
                            .size(fs(11.0))
                            .color(CYAN()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "KansoCast isolates plugins by default. Granting this scope allows HTTP/WebSocket traffic only to the host listed above.",
                        )
                        .size(fs(10.0))
                        .color(TEXT_MUTED()),
                    );
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Deny Access").color(ROSE()))
                            .stroke(Stroke::new(sw(1.0), ROSE())),
                    )
                    .clicked()
                {
                    app.controller.respond_permission(
                        &first.plugin_id,
                        &first.permission,
                        false,
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Allow Network Access")
                                    .strong()
                                    .color(ON_ACCENT()),
                            )
                            .fill(EMERALD())
                            .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE())),
                        )
                        .clicked()
                    {
                        app.controller.respond_permission(
                            &first.plugin_id,
                            &first.permission,
                            true,
                        );
                    }
                });
            });
        });
}
