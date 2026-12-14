pub mod bottom_deck;
pub mod modules_panel;
pub mod onboarding_modal;
pub mod optimizer_modal;
pub mod palette;
pub mod permission_modal;
pub mod plugin_dock;
pub mod preview_stage;
pub mod top_bar;

use std::collections::HashMap;
use std::sync::Arc;

use core_types::{builtin_themes, AiSeoRequest, LayerTransform, KansoTheme};
use egui::{Pos2, Stroke};
use egui_phosphor::regular as ph;

pub use palette::*;

use crate::controller::StudioController;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DragHandle {
    Move,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone)]
pub struct CanvasDragState {
    pub scene_id: String,
    pub layer_id: String,
    pub is_portrait: bool,
    pub handle: DragHandle,
    pub start_pos: Pos2,
    pub start_transform: LayerTransform,
}

pub fn apply_kanso_theme(ctx: &egui::Context) {
    let default = builtin_themes().into_iter().next().unwrap();
    apply_kanso_theme_from(ctx, &default);
}

pub fn apply_kanso_theme_from(ctx: &egui::Context, theme: &KansoTheme) {
    palette::apply_palette(ctx, theme);
}

pub struct KansoApp {
    pub controller: Arc<StudioController>,
    pub preview_texture: Option<egui::TextureHandle>,
    pub preview_texture_portrait: Option<egui::TextureHandle>,
    pub last_preview_seq: u64,
    pub last_portrait_seq: u64,
    pub show_safe_zone: bool,
    pub hub_open: bool,
    pub optimizer_open: bool,
    pub active_dock_tab: String,
    pub selected_layer_id: Option<String>,
    pub editing_portrait_canvas: bool,
    pub drag_state: Option<CanvasDragState>,
    pub plugin_inputs: HashMap<(String, String), String>,
    pub new_plugin_slug: String,
    pub new_plugin_name: String,
    pub plugin_create_msg: Option<(bool, String)>,
    pub add_image_path: String,
    pub add_text_content: String,
    pub selected_audio_channel_id: String,
    pub last_applied_theme: String,
    pub install_pkg_path: String,
    pub install_pkg_sha256: String,
    pub install_theme_path: String,
    pub discover_msg: Option<(bool, String)>,
    pub onboarding_open: bool,
    pub onboarding_step: u8,
    pub onboarding_goal: u8,
    pub onboarding_rnnoise: bool,
    pub cast_net_url: String,
    pub seo_req: AiSeoRequest,
    pub overlay_ai_prompt: String,
    pub chat_twitch_ch: String,
    pub chat_yt_url: String,
    pub chat_yt_key: String,
    pub chat_tiktok_ws: String,
    pub vrm_model_path_input: String,
    pub live2d_model3_path_input: String,
    pub module_status_msg: Option<(bool, String)>,
    pub backup_restore_path: String,
    pub health_toast: Option<(bool, String)>,
    pub clip_start_secs: f32,
    pub clip_end_secs: f32,
    pub clip_title_input: String,
    pub clip_selected_path: String,
    pub tts_text_input: String,
    pub tts_rate: i32,
    pub switcher_pattern_input: String,
    pub switcher_scene_idx: usize,
    pub switcher_match_process: bool,
    pub browser_url_input: String,
    pub guest_srt_input: String,
    pub marker_label_input: String,
    pub simple_mode: bool,
}

impl KansoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, controller: Arc<StudioController>) -> Self {
        Self::new_with_ctx(&cc.egui_ctx, controller, true)
    }

    pub fn new_with_ctx(
        ctx: &egui::Context,
        controller: Arc<StudioController>,
        start_background: bool,
    ) -> Self {
        let active_theme = controller.active_theme();
        apply_kanso_theme_from(ctx, &active_theme);
        if start_background {
            let repaint_ctx = ctx.clone();
            controller.start_background_loop(Arc::new(move || repaint_ctx.request_repaint()));
        }

        let initial_selected = {
            let scenes = controller.scenes();
            let active_id = controller.active_scene_id();
            scenes
                .iter()
                .find(|s| s.id == active_id)
                .and_then(|s| s.layers.last().map(|l| l.id.clone()))
        };
        let is_port = controller.config().canvas_mode.is_portrait();
        let no_onboarding = std::env::args().any(|a| a == "--no-onboarding");
        let onboarding_open = !controller.onboarding_completed() && !no_onboarding;

        Self {
            controller,
            preview_texture: None,
            preview_texture_portrait: None,
            last_preview_seq: 0,
            last_portrait_seq: 0,
            show_safe_zone: true,
            hub_open: true,
            optimizer_open: false,
            active_dock_tab: "plugins".to_string(),
            selected_layer_id: initial_selected,
            editing_portrait_canvas: is_port,
            drag_state: None,
            plugin_inputs: HashMap::new(),
            new_plugin_slug: String::new(),
            new_plugin_name: String::new(),
            plugin_create_msg: None,
            add_image_path: String::new(),
            add_text_content: "KANSOCAST".to_string(),
            selected_audio_channel_id: "mic".to_string(),
            last_applied_theme: active_theme.name,
            install_pkg_path: String::new(),
            install_pkg_sha256: String::new(),
            install_theme_path: String::new(),
            discover_msg: None,
            onboarding_open,
            onboarding_step: 0,
            onboarding_goal: 0,
            onboarding_rnnoise: true,
            cast_net_url: String::new(),
            seo_req: AiSeoRequest {
                topic: "Live Gameplay & Ngobrol Santai".to_string(),
                game_or_category: "Gaming".to_string(),
                language: "Indonesian".to_string(),
                tone: "Hype".to_string(),
                target_platform: "YouTube".to_string(),
            },
            overlay_ai_prompt: "Cyber Neon Stream Banner + Goal Bar".to_string(),
            chat_twitch_ch: String::new(),
            chat_yt_url: String::new(),
            chat_yt_key: String::new(),
            chat_tiktok_ws: "ws://127.0.0.1:21213".to_string(),
            vrm_model_path_input: String::new(),
            live2d_model3_path_input: String::new(),
            module_status_msg: None,
            backup_restore_path: String::new(),
            health_toast: None,
            clip_start_secs: 0.0,
            clip_end_secs: 15.0,
            clip_title_input: "Highlight Clip".to_string(),
            clip_selected_path: String::new(),
            tts_text_input: "Terima kasih sudah menonton live stream hari ini!".to_string(),
            tts_rate: 0,
            switcher_pattern_input: "Valorant".to_string(),
            switcher_scene_idx: 0,
            switcher_match_process: true,
            browser_url_input: "https://example.com".to_string(),
            guest_srt_input: String::new(),
            marker_label_input: "Clutch Moment".to_string(),
            simple_mode: true,
        }
    }

    pub fn render_ui(&mut self, ctx: &egui::Context) {
        let theme = self.controller.active_theme();
        if theme.name != self.last_applied_theme {
            apply_kanso_theme_from(ctx, &theme);
            self.last_applied_theme = theme.name.clone();
        }

        // Global Ctrl+Z / Ctrl+Y undo & redo when not typing in a text field
        if !ctx.wants_keyboard_input() {
            let undo_pressed =
                ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z));
            let redo_pressed = ctx.input(|i| {
                (i.modifiers.command && i.key_pressed(egui::Key::Y))
                    || (i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z))
            });
            if undo_pressed {
                let _ = self.controller.undo();
            } else if redo_pressed {
                let _ = self.controller.redo();
            }
        }

        egui::TopBottomPanel::top("kanso_top_bar")
            .exact_height(56.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL())
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE())),
            )
            .show(ctx, |ui| {
                top_bar::show(self, ui);
            });

        if self.controller.is_safe_mode() {
            egui::TopBottomPanel::top("kanso_safe_mode_banner")
                .exact_height(34.0)
                .frame(
                    egui::Frame::new()
                        .fill(tint(AMBER(), 42))
                        .inner_margin(egui::Margin::symmetric(14, 5))
                        .stroke(Stroke::new(sw(1.0), AMBER())),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} Mode Aman Aktif: Plugin dihentikan sementara setelah crash berulang.",
                                ph::WARNING
                            ))
                            .strong()
                            .size(fs(11.0))
                            .color(AMBER()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Keluar dari Mode Aman").clicked() {
                                self.controller.exit_safe_mode();
                            }
                        });
                    });
                });
        }

        let alerts = self.controller.health_alerts();
        if !alerts.is_empty() {
            let friendly_msg = match alerts[0].kind {
                core_types::HealthAlertKind::MicMutedWhileSpeaking => {
                    "Mic sedang BISU tapi suaramu terdeteksi — klik Buka Mic!".to_string()
                }
                core_types::HealthAlertKind::SourceFrozen => {
                    "Sumber layar tampak berhenti (>4 detik tidak ada frame baru).".to_string()
                }
                core_types::HealthAlertKind::BlackScreen => {
                    "Layar siaran tampak gelap total — cek sumber tangkapanmu.".to_string()
                }
                core_types::HealthAlertKind::AudioClipping => {
                    "Suara utama terlalu keras — turunkan sedikit fader Audio.".to_string()
                }
            };
            egui::TopBottomPanel::top("kanso_health_guard_banner")
                .exact_height(32.0)
                .frame(
                    egui::Frame::new()
                        .fill(tint(ROSE(), 42))
                        .inner_margin(egui::Margin::symmetric(14, 4))
                        .stroke(Stroke::new(sw(1.0), ROSE())),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} {}", ph::SHIELD_WARNING, friendly_msg))
                                .strong()
                                .size(fs(11.0))
                                .color(ROSE()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if alerts[0].kind == core_types::HealthAlertKind::MicMutedWhileSpeaking
                            {
                                if ui.small_button("Buka Mic").clicked() {
                                    let chans = self.controller.audio_channels();
                                    if let Some(m) = chans.iter().find(|c| {
                                        matches!(
                                            c.source_kind,
                                            core_types::AudioSourceKind::Microphone
                                        )
                                    }) {
                                        self.controller.set_audio_channel(&m.id, m.volume, false);
                                    }
                                }
                            } else if alerts[0].kind == core_types::HealthAlertKind::SourceFrozen {
                                if ui.small_button("Muat Ulang").clicked() {
                                    self.controller.refresh_targets();
                                }
                            }
                        });
                    });
                });
        }

        if let Some((ok, msg)) = self.health_toast.clone() {
            let toast_col = if ok { EMERALD() } else { ROSE() };
            egui::TopBottomPanel::top("kanso_toast_banner")
                .exact_height(30.0)
                .frame(
                    egui::Frame::new()
                        .fill(tint(toast_col, 34))
                        .inner_margin(egui::Margin::symmetric(14, 4))
                        .stroke(Stroke::new(sw(1.0), toast_col)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {}",
                                if ok { ph::CHECK_CIRCLE } else { ph::WARNING },
                                msg
                            ))
                            .size(fs(10.5))
                            .color(toast_col),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(ph::X).clicked() {
                                self.health_toast = None;
                            }
                        });
                    });
                });
        }

        if self.hub_open {
            egui::SidePanel::right("kanso_plugin_dock")
                .default_width(340.0)
                .min_width(300.0)
                .max_width(420.0)
                .frame(
                    egui::Frame::new()
                        .fill(BG_PANEL())
                        .inner_margin(egui::Margin::same(10))
                        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE())),
                )
                .show(ctx, |ui| {
                    plugin_dock::show(self, ui);
                });
        }

        egui::TopBottomPanel::bottom("kanso_bottom_deck")
            .exact_height(266.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_ROOT())
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                bottom_deck::show(self, ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_ROOT())
                    .inner_margin(egui::Margin::symmetric(10, 8)),
            )
            .show(ctx, |ui| {
                preview_stage::show(self, ctx, ui);
            });

        if self.optimizer_open {
            optimizer_modal::show(self, ctx);
        }

        if self.onboarding_open {
            onboarding_modal::show(self, ctx);
        }

        if !self.controller.pending_permissions().is_empty() {
            permission_modal::show(self, ctx);
        }
    }
}

impl eframe::App for KansoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render_ui(ctx);
    }

    fn on_exit(&mut self) {
        self.controller.shutdown();
    }
}
