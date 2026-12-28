use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_types::{
    builtin_themes, AudioSourceKind, CanvasPreset, CaptureTargetKind, LayerTransform,
    LayerVisibility, ModuleCategory, ModuleInstallState, OutputContainer, PluginStatus,
    PluginUiItem, RateControlMode, RecordingConfig, SourceKind, StreamCanvasTarget, StreamConfig,
    StreamOutputSize, StreamProtocol, TransitionKind,
};
use gpui::{
    BoxShadow, Context, CursorStyle, Div, FocusHandle, FontWeight, Hsla, ImageSource,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, RenderImage,
    SharedString, Stateful, Window, div, img, prelude::*, px,
};
use smallvec::SmallVec;
use studio_core::controller::{
    MicLoopbackOutcome, PreFlightReport, PreviewFrameBuffer, StudioController,
};

use crate::canvas_overlay::{
    apply_corner_resize, render_canvas_manipulation_overlay, snap_transform,
};
use crate::command_palette::{
    build_commands, execute_action, filter_commands, render_command_palette,
};
use crate::components::{
    badge_chip, cta_button, fit_aspect, led_vu_meter_sized, pill_button, pill_icon_button,
    section_heading, status_led_pill, studio_card, with_tooltip,
};
use crate::i18n::I18nState;
use crate::icons::{self, ph_icon};
use crate::input::{InputStore, render_text_input};
use crate::island_window::open_kanso_island_window;
use crate::layout::{
    PersistedLayout, ResponsiveTier, classify_tier, compute_geometry, load_layout, save_layout,
};
use crate::live_dock::{
    ActiveDrag, ActivityEvent, ArmedAction, ChatPlatformFilter, LayoutPreset, LiveFeedTab,
    MergedDeckTab, WorkspaceMode, render_live_feed_dock,
};
use crate::modals::{
    render_app_audio_popover, render_language_modal, render_menu_popover, render_optimizer_modal,
    render_output_popover, render_permission_modal, render_shortcuts_modal,
    render_source_add_popover,
};
use crate::modules_ui::render_module_panel;
use crate::popouts::open_projector_popout;
use crate::sakuga_vfx::{SakugaFxKind, SakugaVfxState};
use crate::theme::{SkinStyle, ThemeTokens, hsla_rgb, theme_style};

pub struct KansoCastApp {
    pub controller: Arc<StudioController>,
    pub focus_handle: FocusHandle,
    pub inputs: InputStore,
    pub simple_mode: bool,
    pub hub_open: bool,
    pub active_dock_tab: SharedString,
    pub active_module_tab: Option<String>,
    pub active_plugin_tab: Option<String>,
    pub selected_layer_id: Option<String>,
    pub selected_audio_channel_id: String,
    pub show_safe_zone: bool,
    pub theme_menu_open: bool,
    pub menu_open: bool,
    pub optimizer_open: bool,
    pub source_menu_open: bool,
    pub app_audio_menu_open: bool,
    pub cmd_palette_open: bool,
    pub cmd_selected_idx: usize,
    pub focus_mode: bool,
    pub auto_focus_on_air: bool,
    pub workspace_mode: WorkspaceMode,
    pub auto_on_air_mode: bool,
    pub layout_preset: LayoutPreset,
    pub live_feed_tab: LiveFeedTab,
    pub chat_filter: ChatPlatformFilter,
    pub activity_feed: Vec<ActivityEvent>,
    pub right_dock_w: f32,
    pub bottom_deck_h: f32,
    pub active_drag: Option<ActiveDrag>,
    pub scene_rename_open: bool,
    pub output_popover_open: bool,
    pub onboarding_open: bool,
    pub onboarding_step: u8,
    pub onboarding_goal: u8,
    pub onboarding_rnnoise: bool,
    pub preview_image: Option<Arc<RenderImage>>,
    pub last_preview_seq: u64,
    pub portrait_preview_image: Option<Arc<RenderImage>>,
    pub last_portrait_seq: u64,
    pub studio_preview_image: Option<Arc<RenderImage>>,
    pub last_studio_preview_seq: u64,
    pub status_toast: Option<(bool, String)>,
    pub toast_can_undo: bool,
    pub persisted_layout: PersistedLayout,
    pub persist_layout: bool,
    pub merged_deck_tab: MergedDeckTab,
    pub armed_action: Option<(ArmedAction, Instant)>,
    pub shortcuts_open: bool,
    pub show_canvas_handles: bool,
    pub snap_enabled: bool,
    pub active_snap_guides: (Option<f32>, Option<f32>),
    pub overlay_template_category: SharedString,
    pub selected_overlay_widget_idx: usize,
    pub template_gallery_open: bool,
    pub overlay_panel_tab: u8,
    pub selected_overlay_template_id: Option<String>,
    pub overlay_add_widget_open: bool,
    pub overlay_dup_prompt_open: bool,
    pub ai_seo_busy: bool,
    pub ai_overlay_busy: bool,
    pub live2d_sync_busy: bool,
    pub remux_busy: bool,
    pub optimizer_busy: bool,
    pub auto_switcher_target_scene_id: Option<String>,
    pub preflight_open: bool,
    pub preflight_tab: u8,
    pub preflight_busy: bool,
    pub preflight_report: Option<PreFlightReport>,
    pub donation_provider: SharedString,
    pub recap_open: bool,
    pub sakuga_vfx: SakugaVfxState,
    pub i18n: I18nState,
    pub language_modal_open: bool,
}

impl KansoCastApp {
    pub fn new(
        controller: Arc<StudioController>,
        live_refresh: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let _ = icons::register_studio_fonts(cx);

        let initial_selected = {
            let scenes = controller.scenes();
            let active_id = controller.active_scene_id();
            scenes
                .iter()
                .find(|s| s.id == active_id)
                .and_then(|s| s.layers.last().map(|l| l.id.clone()))
        };
        let onboarding_open = !controller.onboarding_completed()
            && !std::env::args().any(|a| a == "--no-onboarding");

        if live_refresh {
            controller.start_background_loop(Arc::new(|| {}));
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    let alive = this.update(cx, |app, cx| {
                        app.refresh_preview_if_needed();
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        let persisted = if live_refresh {
            load_layout()
        } else {
            PersistedLayout::default()
        };
        let initial_preset = match persisted.layout_preset_key.as_str() {
            "laptop" => LayoutPreset::LaptopSingle,
            "vertical" => LayoutPreset::VerticalTikTok,
            _ => LayoutPreset::CreatorStudio,
        };
        let initial_ws = if persisted.workspace_mode_on_air {
            WorkspaceMode::OnAir
        } else {
            WorkspaceMode::Setup
        };

        let mut app = Self {
            controller,
            focus_handle: cx.focus_handle(),
            inputs: InputStore::default(),
            simple_mode: persisted.simple_mode,
            hub_open: true,
            active_dock_tab: SharedString::from("plugins"),
            active_module_tab: None,
            active_plugin_tab: None,
            selected_layer_id: initial_selected,
            selected_audio_channel_id: "mic".to_string(),
            show_safe_zone: persisted.show_safe_zone,
            theme_menu_open: false,
            menu_open: false,
            optimizer_open: false,
            source_menu_open: false,
            app_audio_menu_open: false,
            cmd_palette_open: false,
            cmd_selected_idx: 0,
            focus_mode: false,
            auto_focus_on_air: persisted.auto_focus_on_air,
            workspace_mode: initial_ws,
            auto_on_air_mode: persisted.auto_on_air_mode,
            layout_preset: initial_preset,
            live_feed_tab: LiveFeedTab::Chat,
            chat_filter: ChatPlatformFilter::All,
            activity_feed: Vec::new(),
            right_dock_w: persisted.standard_dock_w,
            bottom_deck_h: persisted.standard_deck_h,
            active_drag: None,
            scene_rename_open: false,
            output_popover_open: false,
            onboarding_open,
            onboarding_step: 0,
            onboarding_goal: 0,
            onboarding_rnnoise: true,
            preview_image: None,
            last_preview_seq: 0,
            portrait_preview_image: None,
            last_portrait_seq: 0,
            studio_preview_image: None,
            last_studio_preview_seq: 0,
            status_toast: None,
            toast_can_undo: false,
            show_canvas_handles: persisted.show_canvas_handles,
            snap_enabled: persisted.snap_enabled,
            sakuga_vfx: SakugaVfxState::new(persisted.sakuga_vfx_enabled),
            i18n: I18nState::new(&persisted.language_code),
            language_modal_open: false,
            persisted_layout: persisted,
            persist_layout: live_refresh,
            merged_deck_tab: MergedDeckTab::Scenes,
            armed_action: None,
            shortcuts_open: false,
            active_snap_guides: (None, None),
            overlay_template_category: SharedString::from("Semua"),
            selected_overlay_widget_idx: 0,
            template_gallery_open: false,
            overlay_panel_tab: 0,
            selected_overlay_template_id: None,
            overlay_add_widget_open: false,
            overlay_dup_prompt_open: false,
            ai_seo_busy: false,
            ai_overlay_busy: false,
            live2d_sync_busy: false,
            remux_busy: false,
            optimizer_busy: false,
            auto_switcher_target_scene_id: None,
            preflight_open: false,
            preflight_tab: 0,
            preflight_busy: false,
            preflight_report: None,
            donation_provider: SharedString::from("Saweria"),
            recap_open: false,
        };
        app.refresh_preview_if_needed();
        app
    }

    #[inline]
    pub(crate) fn rgba_frame_to_render_image(
        frame: &PreviewFrameBuffer,
    ) -> Option<Arc<RenderImage>> {
        let mut bgra = frame.rgba.clone();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(frame.width, frame.height, bgra)
            .map(|buf| {
                let img_frame = image::Frame::new(buf);
                Arc::new(RenderImage::new(SmallVec::from_elem(img_frame, 1)))
            })
    }

    pub fn refresh_preview_if_needed(&mut self) {
        if let Some(frame) = self.controller.latest_preview() {
            if frame.seq != self.last_preview_seq {
                self.last_preview_seq = frame.seq;
                if let Some(img) = Self::rgba_frame_to_render_image(&frame) {
                    self.preview_image = Some(img);
                }
            }
        }
        if let Some(frame) = self.controller.latest_preview_portrait() {
            if frame.seq != self.last_portrait_seq {
                self.last_portrait_seq = frame.seq;
                if let Some(img) = Self::rgba_frame_to_render_image(&frame) {
                    self.portrait_preview_image = Some(img);
                }
            }
        }
        if let Some(frame) = self.controller.latest_studio_preview() {
            if frame.seq != self.last_studio_preview_seq {
                self.last_studio_preview_seq = frame.seq;
                if let Some(img) = Self::rgba_frame_to_render_image(&frame) {
                    self.studio_preview_image = Some(img);
                }
            }
        }
        if self.controller.is_island_active() && !self.controller.island_config().floating_desktop {
            if let Some(msg) = self.controller.island_tick_timer() {
                self.status_toast = Some((true, msg));
            }
            if let Some(nudge) = self.controller.island_check_hydration() {
                self.status_toast = Some((true, nudge));
            }
        }
        self.sakuga_vfx.prune_expired();
    }

    pub fn trigger_sakuga_fx(&mut self, kind: SakugaFxKind) {
        let is_sakuga = theme_style(&self.controller.active_theme().name) == SkinStyle::Sakuga;
        self.sakuga_vfx.spawn(kind, is_sakuga);
    }

    pub fn toggle_sakuga_vfx(&mut self) {
        self.sakuga_vfx.enabled = !self.sakuga_vfx.enabled;
        if self.sakuga_vfx.enabled {
            self.trigger_sakuga_fx(SakugaFxKind::Kira);
        } else {
            self.sakuga_vfx.clear();
        }
        self.save_layout_if_enabled();
        self.status_toast = Some((
            true,
            if self.sakuga_vfx.enabled {
                self.i18n.tr("theme.toast_sakuga_on")
            } else {
                self.i18n.tr("theme.toast_sakuga_off")
            },
        ));
    }

    pub fn start_download_locale_pack(&mut self, code: String, cx: &mut Context<Self>) {
        if self.i18n.downloading_code.is_some() {
            return;
        }
        self.i18n.downloading_code = Some(code.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let dl_code = code.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    kanso_modules::LocalePackManager::open_default().download_pack(&dl_code)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.i18n.downloading_code = None;
                match res {
                    Ok(dl) => {
                        let size_lbl = kanso_modules::format_pack_size(dl.bytes);
                        let name_lbl = app
                            .i18n
                            .list_packs()
                            .into_iter()
                            .find(|p| p.code == code)
                            .map(|p| p.native_name)
                            .unwrap_or_else(|| code.clone());
                        let key = if dl.from_local_fallback {
                            "lang.toast_downloaded_local"
                        } else {
                            "lang.toast_downloaded"
                        };
                        let msg = app
                            .i18n
                            .tr_fmt(key, &[("name", &name_lbl), ("size", &size_lbl)]);
                        app.status_toast = Some((true, msg));
                    }
                    Err(err) => {
                        let err_str = err.to_string();
                        let msg = app.i18n.tr_fmt(
                            "lang.toast_download_failed",
                            &[("code", &code), ("err", &err_str)],
                        );
                        app.status_toast = Some((false, msg));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn is_focus_active(&self) -> bool {
        if self.focus_mode {
            return true;
        }
        if self.auto_focus_on_air {
            let s = self.controller.stream_stats();
            let r = self.controller.recording_stats();
            return s.is_streaming || r.is_recording;
        }
        false
    }

    pub fn push_activity(
        &mut self,
        kind: &'static str,
        accent_tag: &'static str,
        author: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let elapsed = self.controller.stream_stats().elapsed_secs;
        let ts = if elapsed > 0.5 {
            format!("@{}", Self::format_duration(elapsed))
        } else {
            "Baru".to_string()
        };
        let id = Self::unique_layer_id("act");
        self.activity_feed.push(ActivityEvent {
            id,
            kind,
            accent_tag,
            author: author.into(),
            detail: detail.into(),
            timestamp: ts,
        });
        if self.activity_feed.len() > 80 {
            let drain = self.activity_feed.len() - 80;
            self.activity_feed.drain(0..drain);
        }
    }

    pub fn on_live_started(&mut self) {
        self.push_activity("Live", "ok", "Siaran Live Dimulai", "Multistream aktif");
        self.trigger_sakuga_fx(SakugaFxKind::Don);
        if self.auto_on_air_mode {
            self.workspace_mode = WorkspaceMode::OnAir;
            if !self.focus_mode {
                self.hub_open = true;
            }
        }
    }

    pub fn save_layout_if_enabled(&mut self) {
        self.persisted_layout.workspace_mode_on_air = self.workspace_mode == WorkspaceMode::OnAir;
        self.persisted_layout.layout_preset_key = match self.layout_preset {
            LayoutPreset::CreatorStudio => "creator".to_string(),
            LayoutPreset::LaptopSingle => "laptop".to_string(),
            LayoutPreset::VerticalTikTok => "vertical".to_string(),
        };
        self.persisted_layout.simple_mode = self.simple_mode;
        self.persisted_layout.auto_on_air_mode = self.auto_on_air_mode;
        self.persisted_layout.auto_focus_on_air = self.auto_focus_on_air;
        self.persisted_layout.show_safe_zone = self.show_safe_zone;
        self.persisted_layout.show_canvas_handles = self.show_canvas_handles;
        self.persisted_layout.snap_enabled = self.snap_enabled;
        self.persisted_layout.sakuga_vfx_enabled = self.sakuga_vfx.enabled;
        self.persisted_layout.language_code = self.i18n.active_code.clone();
        if self.persist_layout {
            save_layout(&self.persisted_layout);
        }
    }

    pub fn is_armed(&self, target: &ArmedAction) -> bool {
        self.armed_action
            .as_ref()
            .is_some_and(|(a, at)| a == target && at.elapsed() < Duration::from_secs_f32(3.5))
    }

    pub fn arm_or_confirm(&mut self, target: ArmedAction, warn_msg: &str) -> bool {
        if self.is_armed(&target) {
            self.armed_action = None;
            self.toast_can_undo = false;
            true
        } else {
            self.armed_action = Some((target, Instant::now()));
            self.toast_can_undo = false;
            self.status_toast = Some((false, warn_msg.to_string()));
            false
        }
    }

    pub fn set_undoable_toast(&mut self, msg: String) {
        self.toast_can_undo = true;
        self.status_toast = Some((true, msg));
    }

    pub fn apply_recording_config(&mut self, next: RecordingConfig) {
        if let Err(err) = self.controller.update_recording_config(next) {
            self.status_toast = Some((false, err.to_string()));
        }
    }

    pub fn apply_stream_config(&mut self, next: StreamConfig) {
        if let Err(err) = self.controller.update_stream_config(next) {
            self.status_toast = Some((false, err.to_string()));
        }
    }

    pub fn edit_layer_transform(
        &mut self,
        scene_id: &str,
        layer_id: &str,
        is_portrait: bool,
        next: LayerTransform,
    ) {
        self.controller.begin_layer_transform_edit();
        self.controller
            .update_layer_transform(scene_id, layer_id, is_portrait, next);
        self.controller.commit_layer_transform_edit();
    }

    pub fn toggle_kanso_island(&mut self, cx: &mut Context<Self>) {
        let next = !self.controller.is_island_active();
        if let Err(err) = self.controller.set_island_enabled(next) {
            self.status_toast = Some((false, format!("Gagal ubah Kanso Island: {err}")));
            return;
        }
        if next {
            if self.controller.island_config().floating_desktop {
                open_kanso_island_window(self.controller.clone(), cx);
            }
            self.status_toast = Some((true, "Kanso Island AKTIF".to_string()));
        } else {
            self.status_toast = Some((true, "Kanso Island DIMATIKAN".to_string()));
        }
    }

    fn render_in_app_island_notch(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Option<Div> {
        if !self.controller.is_island_active() || self.controller.island_config().floating_desktop {
            return None;
        }
        let snap = self.controller.island_snapshot_context();
        let alerts = self.controller.health_alerts();
        let timer = self.controller.island_timer();
        let dot_col = if !alerts.is_empty() || snap.is_streaming {
            t.danger
        } else if snap.is_recording {
            t.warn
        } else {
            t.ok
        };
        let summary = if let Some(first) = alerts.first() {
            first.message.clone()
        } else if timer.running {
            format!(
                "{} • {:02}:{:02}",
                timer.label,
                timer.remaining_secs / 60,
                timer.remaining_secs % 60
            )
        } else {
            format!(
                "Kanso Island • {} • {} fps",
                snap.active_scene_name, snap.fps
            )
        };

        Some(
            div()
                .w_full()
                .px_3()
                .py_1()
                .flex()
                .justify_center()
                .bg(t.bg_root)
                .border_b(px(1.0))
                .border_color(t.hairline)
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(t.bg_card)
                        .border(t.border_w)
                        .border_color(if alerts.is_empty() { t.accent2 } else { t.danger })
                        .rounded_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot_col))
                        .child(ph_icon(icons::SPARKLE, 12.0, t.accent2))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text)
                                .child(summary),
                        )
                        .child(
                            pill_button("inapp-isl-diag", t, "Diagnosa", false, t.accent)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let reply =
                                        this.controller.island_ask_assistant("diagnosa", false);
                                    this.status_toast = Some((true, reply.reply));
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("inapp-isl-float", t, "Floating", false, t.accent2)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut cfg = this.controller.island_config();
                                    cfg.floating_desktop = true;
                                    this.controller.set_island_config(cfg);
                                    open_kanso_island_window(this.controller.clone(), cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("inapp-isl-panel", t, "Panel Island", false, t.accent)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.hub_open = true;
                                    this.focus_mode = false;
                                    this.active_dock_tab = SharedString::from("discover");
                                    this.active_module_tab = Some("mod.kanso-island".to_string());
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("inapp-isl-off", t, "OFF", true, t.danger)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_kanso_island(cx);
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }

    pub fn trigger_remux_async(&mut self, cx: &mut Context<Self>) {
        if self.remux_busy {
            return;
        }
        self.remux_busy = true;
        self.status_toast = Some((true, "Sedang remux MKV -> MP4 di latar belakang...".into()));
        let ctrl = self.controller.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { ctrl.remux_recording_to_mp4(None) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.remux_busy = false;
                match res {
                    Ok(p) => {
                        app.status_toast = Some((true, format!("Remux selesai: {}", p.display())))
                    }
                    Err(err) => app.status_toast = Some((false, err.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_template_studio(&mut self, open_modal: bool, dock_tab: u8) {
        if !self.controller.is_module_installed("mod.overlay-builder") {
            if let Err(err) = self.controller.install_module("mod.overlay-builder") {
                self.status_toast = Some((false, err.to_string()));
                return;
            }
        }
        self.workspace_mode = WorkspaceMode::Setup;
        self.active_dock_tab = SharedString::from("discover");
        self.active_module_tab = Some("mod.overlay-builder".to_string());
        self.overlay_panel_tab = dock_tab.min(2);
        self.hub_open = true;
        self.focus_mode = false;
        self.template_gallery_open = open_modal;
    }

    pub fn apply_layout_preset(&mut self, preset: LayoutPreset) {
        self.layout_preset = preset;
        match preset {
            LayoutPreset::CreatorStudio => {
                self.right_dock_w = 336.0;
                self.bottom_deck_h = 232.0;
                self.persisted_layout.standard_dock_w = 336.0;
                self.persisted_layout.standard_deck_h = 232.0;
                self.hub_open = true;
                self.focus_mode = false;
                if self.controller.config().canvas_mode == CanvasPreset::Portrait1080p {
                    let _ = self.controller.set_canvas_mode(CanvasPreset::Landscape1080p);
                }
            }
            LayoutPreset::LaptopSingle => {
                self.right_dock_w = 296.0;
                self.bottom_deck_h = 200.0;
                self.persisted_layout.standard_dock_w = 296.0;
                self.persisted_layout.standard_deck_h = 200.0;
                self.hub_open = self.workspace_mode == WorkspaceMode::OnAir;
                self.focus_mode = false;
            }
            LayoutPreset::VerticalTikTok => {
                self.right_dock_w = 368.0;
                self.bottom_deck_h = 216.0;
                self.persisted_layout.standard_dock_w = 368.0;
                self.persisted_layout.standard_deck_h = 216.0;
                self.workspace_mode = WorkspaceMode::OnAir;
                self.hub_open = true;
                self.focus_mode = false;
                let _ = self.controller.set_canvas_mode(CanvasPreset::Portrait1080p);
            }
        }
        self.save_layout_if_enabled();
    }

    pub fn edited_scene_id(&self) -> String {
        if self.controller.is_studio_mode() {
            self.controller.preview_scene_id()
        } else {
            self.controller.active_scene_id()
        }
    }

    pub fn unique_layer_id(prefix: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("gpui-{prefix}-{nanos}")
    }

    pub fn format_duration(total_secs: f64) -> String {
        let s = total_secs.max(0.0) as u64;
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    }

    pub fn format_bytes(bytes: u64) -> String {
        if bytes < 1024 * 1024 {
            format!("{} KB", bytes / 1024)
        } else {
            format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
        }
    }

    pub fn db_to_frac(db: f32) -> f32 {
        ((db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
    }

    fn next_visibility(v: LayerVisibility) -> LayerVisibility {
        match v {
            LayerVisibility::Both => LayerVisibility::StreamOnly,
            LayerVisibility::StreamOnly => LayerVisibility::RecordOnly,
            LayerVisibility::RecordOnly => LayerVisibility::Both,
        }
    }

    fn visibility_label(&self, v: LayerVisibility) -> String {
        match v {
            LayerVisibility::Both => self.i18n.tr("deck.vis_all"),
            LayerVisibility::StreamOnly => self.i18n.tr("deck.vis_stream"),
            LayerVisibility::RecordOnly => self.i18n.tr("deck.vis_rec"),
        }
    }

    fn visibility_meta(v: LayerVisibility, t: &ThemeTokens) -> (&'static str, Hsla) {
        match v {
            LayerVisibility::Both => ("Semua", t.ok),
            LayerVisibility::StreamOnly => ("Live", t.accent),
            LayerVisibility::RecordOnly => ("Rekam", t.warn),
        }
    }

    fn vk_label(vk: Option<u32>) -> &'static str {
        match vk {
            None => "-",
            Some(0x70) => "F1",
            Some(0x71) => "F2",
            Some(0x72) => "F3",
            Some(0x73) => "F4",
            Some(0x74) => "F5",
            Some(0x75) => "F6",
            Some(0x76) => "F7",
            Some(0x77) => "F8",
            Some(0x78) => "F9",
            Some(0x79) => "F10",
            Some(0x7A) => "F11",
            Some(0x7B) => "F12",
            Some(_) => "Key",
        }
    }

    fn next_vk_cycle(cur: Option<u32>, presets: &[Option<u32>]) -> Option<u32> {
        let idx = presets
            .iter()
            .position(|v| *v == cur)
            .map(|i| (i + 1) % presets.len())
            .unwrap_or(0);
        presets[idx]
    }

    fn render_top_bar(&self, t: &ThemeTokens, vp_w: f32, cx: &mut Context<Self>) -> Div {
        let stats = self.controller.recording_stats();
        let s_stats = self.controller.stream_stats();
        let r_stats = self.controller.replay_stats();
        let shield_on = self.controller.is_privacy_shield_active();
        let studio_mode = self.controller.is_studio_mode();
        let narrow = vp_w < 1160.0;
        let very_narrow = vp_w < 900.0;

        let (st_txt, st_col) = if s_stats.is_streaming && stats.is_recording {
            (
                format!("LIVE+REC {}", Self::format_duration(s_stats.elapsed_secs)),
                t.danger,
            )
        } else if s_stats.is_streaming {
            (
                format!("LIVE {}", Self::format_duration(s_stats.elapsed_secs)),
                t.ok,
            )
        } else if stats.is_recording {
            let tag = if stats.is_paused { "JEDA" } else { "REKAM" };
            (
                format!("{tag} {}", Self::format_duration(stats.elapsed_secs)),
                if stats.is_paused { t.warn } else { t.danger },
            )
        } else if r_stats.is_running {
            (format!("REPLAY {:.0}d", r_stats.buffered_secs), t.warn)
        } else {
            (self.i18n.tr("top.ready"), t.muted)
        };

        let logo_box = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .bg(if t.is_brutalist() || t.is_sakuga() {
                t.accent
            } else {
                t.recessed_bg
            })
            .border(t.border_w)
            .border_color(if t.is_brutalist() || t.is_sakuga() {
                t.border
            } else {
                t.accent
            })
            .rounded(px(t.radius_btn))
            .shadow(t.logo_shadow())
            .child(ph_icon(
                icons::SPARKLE,
                14.0,
                if t.is_brutalist() || t.is_sakuga() {
                    t.on_accent
                } else {
                    t.accent
                },
            ));

        let focus_active = self.is_focus_active();
        let led_active = s_stats.is_streaming || stats.is_recording || r_stats.is_running;
        let cmd_lbl = if narrow {
            "Ctrl+K".to_string()
        } else {
            self.i18n.tr("top.search_cmd")
        };

        div()
            .h(px(48.0))
            .flex_none()
            .w_full()
            .px_3()
            .bg(t.bg_panel)
            .border_b(t.border_w)
            .border_color(t.card_border)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(logo_box)
                    .when(!very_narrow, |el| {
                        el.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(13.0))
                                .text_color(t.text)
                                .child("KansoCast"),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_0p5()
                            .p_0p5()
                            .bg(t.bg_card)
                            .border(t.border_w)
                            .border_color(t.card_border)
                            .rounded(px(t.radius_btn))
                            .child(
                                pill_icon_button(
                                    "ws-setup",
                                    t,
                                    icons::SLIDERS,
                                    self.i18n.tr("top.setup"),
                                    self.workspace_mode == WorkspaceMode::Setup,
                                    t.accent,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace_mode = WorkspaceMode::Setup;
                                    this.hub_open = true;
                                    this.focus_mode = false;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    "ws-onair",
                                    t,
                                    icons::CHAT,
                                    self.i18n.tr("top.on_air"),
                                    self.workspace_mode == WorkspaceMode::OnAir,
                                    t.ok,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace_mode = WorkspaceMode::OnAir;
                                    this.hub_open = true;
                                    this.focus_mode = false;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-studio-mode",
                                t,
                                icons::SPLIT_HORIZONTAL,
                                if very_narrow {
                                    String::new()
                                } else {
                                    self.i18n.tr("top.studio")
                                },
                                studio_mode,
                                t.accent,
                            )
                            .px_2()
                            .py_0p5(),
                            self.i18n.tr("top.tt_studio"),
                            Some("F11"),
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.controller.is_studio_mode();
                            this.controller.set_studio_mode(next);
                            cx.notify();
                        })),
                    ),
            )
            .child(
                with_tooltip(
                    pill_icon_button(
                        "top-cmd-palette",
                        t,
                        icons::COMMAND,
                        cmd_lbl,
                        self.cmd_palette_open,
                        t.accent,
                    )
                    .px_2p5()
                    .py_1(),
                    self.i18n.tr("top.tt_cmd"),
                    Some("Ctrl+K"),
                    t,
                )
                .on_click(cx.listener(|this, _, window: &mut Window, cx| {
                    this.cmd_palette_open = !this.cmd_palette_open;
                    if this.cmd_palette_open {
                        this.cmd_selected_idx = 0;
                        this.inputs.set("cmd.query", "");
                        this.inputs.focus("cmd.query", "");
                        window.focus(&this.focus_handle, cx);
                        this.trigger_sakuga_fx(SakugaFxKind::Bashi);
                    } else {
                        this.inputs.blur();
                    }
                    cx.stop_propagation();
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-privacy",
                                t,
                                if shield_on {
                                    icons::SHIELD_WARNING
                                } else {
                                    icons::SHIELD_CHECK
                                },
                                if shield_on {
                                    self.i18n.tr("top.privacy_on")
                                } else if very_narrow {
                                    String::new()
                                } else {
                                    self.i18n.tr("top.privacy")
                                },
                                shield_on,
                                t.danger,
                            )
                            .px_2()
                            .py_1(),
                            self.i18n.tr("top.tt_privacy"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = this.controller.toggle_privacy_shield();
                            cx.notify();
                        })),
                    )
                    .child({
                        let island_on = self.controller.is_island_active();
                        with_tooltip(
                            pill_icon_button(
                                "top-island-toggle",
                                t,
                                icons::SPARKLE,
                                if narrow {
                                    String::new()
                                } else if island_on {
                                    self.i18n.tr("top.island_on")
                                } else {
                                    self.i18n.tr("top.island")
                                },
                                island_on,
                                t.accent2,
                            ),
                            self.i18n.tr("top.tt_island"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_kanso_island(cx);
                            cx.notify();
                        }))
                    })
                    .child(status_led_pill(st_txt, st_col, led_active, t))
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-dock-toggle",
                                t,
                                icons::SIDEBAR_SIMPLE,
                                if narrow {
                                    String::new()
                                } else {
                                    self.i18n.tr("top.panel")
                                },
                                self.hub_open && !focus_active,
                                t.accent,
                            )
                            .px_2()
                            .py_1(),
                            self.i18n.tr("top.tt_panel"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.is_focus_active() {
                                this.focus_mode = false;
                                this.hub_open = true;
                            } else {
                                this.hub_open = !this.hub_open;
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-theme-btn",
                                t,
                                icons::PALETTE,
                                if narrow {
                                    String::new()
                                } else {
                                    self.i18n.tr("top.theme")
                                },
                                self.theme_menu_open,
                                t.accent,
                            )
                            .px_2()
                            .py_1(),
                            self.i18n.tr("top.tt_theme"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.theme_menu_open = !this.theme_menu_open;
                            this.menu_open = false;
                            this.output_popover_open = false;
                            this.language_modal_open = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-lang-btn",
                                t,
                                icons::GLOBE,
                                if very_narrow {
                                    String::new()
                                } else {
                                    self.i18n.short_badge()
                                },
                                self.language_modal_open,
                                t.accent2,
                            )
                            .px_1p5()
                            .py_1(),
                            self.i18n.tr("top.tt_language"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.language_modal_open = !this.language_modal_open;
                            this.menu_open = false;
                            this.theme_menu_open = false;
                            this.output_popover_open = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-shortcuts-btn",
                                t,
                                icons::QUESTION,
                                "",
                                self.shortcuts_open,
                                t.accent2,
                            )
                            .px_1p5()
                            .py_1(),
                            self.i18n.tr("top.tt_shortcuts"),
                            Some("? / F1"),
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.shortcuts_open = !this.shortcuts_open;
                            this.menu_open = false;
                            this.theme_menu_open = false;
                            this.output_popover_open = false;
                            this.language_modal_open = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "top-menu-btn",
                                t,
                                icons::LIST,
                                if very_narrow {
                                    String::new()
                                } else {
                                    self.i18n.tr("top.menu")
                                },
                                self.menu_open,
                                t.accent,
                            )
                            .px_2()
                            .py_1(),
                            self.i18n.tr("top.tt_menu"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.menu_open = !this.menu_open;
                            this.theme_menu_open = false;
                            this.output_popover_open = false;
                            this.language_modal_open = false;
                            cx.notify();
                        })),
                    ),
            )
    }

    fn render_stage_monitor(
        &self,
        t: &ThemeTokens,
        mon_w: f32,
        mon_h: f32,
        badge: Option<&str>,
        badge_col: Hsla,
        image: Option<Arc<RenderImage>>,
        empty_msg: &str,
        safe_zone: bool,
        canvas_overlay: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) -> Div {
        let stage_shadow = if t.is_brutalist() {
            vec![BoxShadow::new(px(5.0), px(5.0), t.hard_ink)]
        } else {
            t.card_shadow()
        };

        div()
            .relative()
            .w(px(mon_w))
            .h(px(mon_h))
            .flex_none()
            .bg(if image.is_some() {
                hsla_rgb([16, 15, 22])
            } else {
                t.bg_panel
            })
            .border(if t.is_brutalist() || t.is_sakuga() {
                px(2.5)
            } else {
                t.border_w
            })
            .border_color(if t.is_brutalist() || t.is_sakuga() {
                t.border
            } else {
                badge_col
            })
            .rounded(px(t.radius_card))
            .shadow(stage_shadow)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .when_some(image, |el, img_handle| {
                el.child(
                    img(ImageSource::Render(img_handle))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
            })
            .when_some(None::<Arc<RenderImage>>, |el, _| el)
            .when(safe_zone, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_1_3()
                        .right_1_3()
                        .border_l(t.border_w)
                        .border_r(t.border_w)
                        .border_color(ThemeTokens::tint(t.accent, 0.55))
                        .p_1p5()
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.accent)
                                .child("9:16 Safe Zone"),
                        ),
                )
            })
            .when(self.show_canvas_handles, |el| {
                el.when_some(canvas_overlay, |el, (sid, is_port)| {
                    el.child(render_canvas_manipulation_overlay(
                        self, t, mon_w, mon_h, &sid, is_port, cx,
                    ))
                })
            })
            .when_some(badge, |el, lbl| {
                el.child(
                    div()
                        .absolute()
                        .top_2()
                        .left_2()
                        .px_2()
                        .py_0p5()
                        .bg(badge_col)
                        .border(t.border_w)
                        .border_color(t.border)
                        .rounded(px(t.radius_btn))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.on_accent)
                        .child(lbl.to_string()),
                )
            })
            .when(!empty_msg.is_empty(), |el| {
                el.child(
                    div()
                        .px_3()
                        .text_center()
                        .text_size(px(if mon_w < 300.0 { 11.0 } else { 12.5 }))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.muted)
                        .child(empty_msg.to_string()),
                )
            })
    }

    fn render_preview_stage(
        &self,
        t: &ThemeTokens,
        stage_box_w: f32,
        stage_box_h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let cfg = self.controller.config();
        let selected = self.controller.selected_target();
        let studio_mode = self.controller.is_studio_mode();
        let scenes = self.controller.scenes();
        let active_id = self.controller.active_scene_id();
        let preview_id = self.controller.preview_scene_id();
        let trans = self.controller.transition_config();
        let focus_active = self.is_focus_active();
        let tight = stage_box_w < 820.0;

        let scene_title = |id: &str| {
            scenes
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| id.to_string())
        };

        let target_label = match selected {
            Some(CaptureTargetKind::Monitor {
                ref name,
                width,
                height,
                is_primary,
                ..
            }) => {
                let star = if is_primary { " [Utama]" } else { "" };
                format!("[Display] {name} ({width}×{height}){star}")
            }
            Some(CaptureTargetKind::Window { ref title, .. }) => format!("[Window] {title}"),
            None => "Pilih layar / jendela...".to_string(),
        };

        let (cw, ch) = cfg.canvas_mode.dimensions();
        let res_txt = format!("{cw}×{ch} • {}p", cfg.fps);
        let stage_w = (stage_box_w - 20.0).max(200.0);
        let stage_h = (stage_box_h - 54.0).max(160.0);

        let stage_content = if studio_mode {
            let prv_lbl = format!("PREVIEW • {}", scene_title(&preview_id));
            let pgm_lbl = format!("PROGRAM • {}", scene_title(&active_id));
            let prv_img = self
                .studio_preview_image
                .clone()
                .or_else(|| self.preview_image.clone());
            let each_w = ((stage_w - 116.0) / 2.0).max(140.0);
            let (mw, mh) = fit_aspect(each_w, stage_h, 16.0 / 9.0);
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .p_2()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_2()
                .child(self.render_stage_monitor(
                    t,
                    mw,
                    mh,
                    Some(&prv_lbl),
                    t.accent2,
                    prv_img.clone(),
                    if prv_img.is_none() {
                        "Preview Studio Mode"
                    } else {
                        ""
                    },
                    false,
                    Some((preview_id.clone(), cfg.canvas_mode.is_portrait())),
                    cx,
                ))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1p5()
                        .child(badge_chip(t, "OBS STUDIO", t.accent2, true))
                        .child(
                            cta_button(
                                "studio-transition-go",
                                t,
                                icons::ARROW_RIGHT,
                                "Transisi",
                                t.accent,
                            )
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.transition_preview_to_program();
                                this.trigger_sakuga_fx(SakugaFxKind::Shun);
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.muted)
                                .child(format!("{:?} {}ms", trans.kind, trans.duration_ms)),
                        ),
                )
                .child(self.render_stage_monitor(
                    t,
                    mw,
                    mh,
                    Some(&pgm_lbl),
                    t.danger,
                    self.preview_image.clone(),
                    if self.preview_image.is_none() {
                        "Program Output"
                    } else {
                        ""
                    },
                    false,
                    None,
                    cx,
                ))
        } else if cfg.canvas_mode == CanvasPreset::DualPreview {
            let (w16, h16) = fit_aspect((stage_w - 12.0) * 0.68, stage_h, 16.0 / 9.0);
            let (w9, h9) = fit_aspect((stage_w - 12.0) * 0.32, stage_h, 9.0 / 16.0);
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .p_2()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_2()
                .child(self.render_stage_monitor(
                    t,
                    w16,
                    h16,
                    Some("16:9 LANDSCAPE"),
                    t.accent,
                    self.preview_image.clone(),
                    if self.preview_image.is_none() {
                        "Kanvas 16:9"
                    } else {
                        ""
                    },
                    self.show_safe_zone,
                    Some((active_id.clone(), false)),
                    cx,
                ))
                .child(self.render_stage_monitor(
                    t,
                    w9,
                    h9,
                    Some("9:16 VERTIKAL"),
                    t.accent2,
                    self.portrait_preview_image
                        .clone()
                        .or_else(|| self.preview_image.clone()),
                    if self.portrait_preview_image.is_none() && self.preview_image.is_none() {
                        "Kanvas 9:16"
                    } else {
                        ""
                    },
                    false,
                    None,
                    cx,
                ))
        } else if cfg.canvas_mode == CanvasPreset::Portrait1080p {
            let (mw, mh) = fit_aspect(stage_w, stage_h, 9.0 / 16.0);
            let msg = if self.portrait_preview_image.is_none() && self.preview_image.is_none() {
                "Kanvas 9:16 Vertikal (TikTok / Shorts)"
            } else {
                ""
            };
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .p_2()
                .flex()
                .items_center()
                .justify_center()
                .child(self.render_stage_monitor(
                    t,
                    mw,
                    mh,
                    Some("9:16 LIVE VERTIKAL"),
                    t.accent2,
                    self.portrait_preview_image
                        .clone()
                        .or_else(|| self.preview_image.clone()),
                    msg,
                    false,
                    Some((active_id.clone(), true)),
                    cx,
                ))
        } else {
            let (mw, mh) = fit_aspect(stage_w, stage_h, 16.0 / 9.0);
            let single_badge = if t.is_brutalist() {
                Some("STAGE • GPUI D3D11")
            } else {
                None
            };
            let msg = if self.preview_image.is_none() {
                self.i18n.tr("stage.waiting_preview")
            } else {
                String::new()
            };
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .p_2()
                .flex()
                .items_center()
                .justify_center()
                .child(self.render_stage_monitor(
                    t,
                    mw,
                    mh,
                    single_badge,
                    t.accent,
                    self.preview_image.clone(),
                    &msg,
                    self.show_safe_zone,
                    Some((active_id.clone(), false)),
                    cx,
                ))
        };

        studio_card(t, Some(t.accent))
            .flex_1()
            .min_h_0()
            .p_0()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .px_2p5()
                    .py_1()
                    .bg(t.bg_panel)
                    .border_b(t.border_w)
                    .border_color(t.card_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(
                                pill_icon_button(
                                    "cycle-capture-target",
                                    t,
                                    icons::MONITOR,
                                    target_label,
                                    selected.is_some(),
                                    t.accent,
                                )
                                .max_w(px(if tight { 165.0 } else { 225.0 }))
                                .truncate()
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let all = this.controller.capture_targets();
                                    if !all.is_empty() {
                                        let cur = this.controller.selected_target();
                                        let next_idx = cur
                                            .as_ref()
                                            .and_then(|c| all.iter().position(|x| x == c))
                                            .map(|i| (i + 1) % all.len())
                                            .unwrap_or(0);
                                        let _ = this.controller.select_target(all[next_idx].clone());
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "refresh-capture-targets",
                                        t,
                                        icons::ARROWS_CLOCKWISE,
                                        "",
                                        false,
                                        t.accent,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    "Muat Ulang Target Layar / Jendela",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.controller.refresh_targets();
                                    cx.notify();
                                })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_0p5()
                                    .p_0p5()
                                    .bg(t.bg_card)
                                    .border(px(1.0))
                                    .border_color(t.card_border)
                                    .rounded(px(t.radius_btn))
                                    .child(
                                        pill_button(
                                            "canvas-16-9",
                                            t,
                                            "16:9",
                                            cfg.canvas_mode == CanvasPreset::Landscape1080p,
                                            t.accent,
                                        )
                                        .px_1p5()
                                        .py_0p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Err(err) = this
                                                .controller
                                                .set_canvas_mode(CanvasPreset::Landscape1080p)
                                            {
                                                this.status_toast = Some((false, err.to_string()));
                                            }
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        pill_button(
                                            "canvas-9-16",
                                            t,
                                            "9:16",
                                            cfg.canvas_mode == CanvasPreset::Portrait1080p,
                                            t.accent2,
                                        )
                                        .px_1p5()
                                        .py_0p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Err(err) = this
                                                .controller
                                                .set_canvas_mode(CanvasPreset::Portrait1080p)
                                            {
                                                this.status_toast = Some((false, err.to_string()));
                                            }
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        pill_button(
                                            "canvas-dual",
                                            t,
                                            self.i18n.tr("stage.dual"),
                                            cfg.canvas_mode == CanvasPreset::DualPreview,
                                            t.accent,
                                        )
                                        .px_1p5()
                                        .py_0p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Err(err) = this
                                                .controller
                                                .set_canvas_mode(CanvasPreset::DualPreview)
                                            {
                                                this.status_toast = Some((false, err.to_string()));
                                            }
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .when(self.workspace_mode == WorkspaceMode::Setup, |el| {
                                el.child(
                                    with_tooltip(
                                        pill_icon_button(
                                            "stage-undo",
                                            t,
                                            icons::ARROW_COUNTER_CLOCKWISE,
                                            "",
                                            false,
                                            t.accent,
                                        )
                                        .px_1p5()
                                        .py_0p5(),
                                        "Urungkan Aksi Terakhir",
                                        Some("Ctrl+Z"),
                                        t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = this.controller.undo();
                                        this.trigger_sakuga_fx(SakugaFxKind::Kachi);
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    with_tooltip(
                                        pill_icon_button(
                                            "stage-redo",
                                            t,
                                            icons::ARROW_CLOCKWISE,
                                            "",
                                            false,
                                            t.accent,
                                        )
                                        .px_1p5()
                                        .py_0p5(),
                                        "Ulangi Aksi",
                                        Some("Ctrl+Y"),
                                        t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = this.controller.redo();
                                        this.trigger_sakuga_fx(SakugaFxKind::Kachi);
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    with_tooltip(
                                        pill_icon_button(
                                            "stage-snap",
                                            t,
                                            icons::CAMERA,
                                            "",
                                            false,
                                            t.accent,
                                        )
                                        .px_1p5()
                                        .py_0p5(),
                                        "Ambil Snapshot Gambar Program",
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        match this.controller.take_program_snapshot() {
                                            Ok(p) => {
                                                this.status_toast = Some((
                                                    true,
                                                    format!("Snapshot: {}", p.display()),
                                                ));
                                            }
                                            Err(err) => {
                                                this.status_toast = Some((false, err.to_string()))
                                            }
                                        }
                                        cx.notify();
                                    })),
                                )
                            })
                            .child(
                                with_tooltip(
                                    pill_button(
                                        "toggle-safe-zone",
                                        t,
                                        if tight {
                                            self.i18n.tr("stage.safe_zone_short")
                                        } else {
                                            self.i18n.tr("stage.safe_zone")
                                        },
                                        self.show_safe_zone,
                                        t.accent,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    self.i18n.tr("stage.tt_safe_zone"),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_safe_zone = !this.show_safe_zone;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            )
                            .when(!tight, |el| el.child(badge_chip(t, res_txt, t.accent2, false)))
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "stage-canvas-edit",
                                        t,
                                        icons::ARROWS_OUT_CARDINAL,
                                        if tight {
                                            String::new()
                                        } else {
                                            self.i18n.tr("stage.canvas_edit")
                                        },
                                        self.show_canvas_handles,
                                        t.accent,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    self.i18n.tr("stage.tt_canvas_edit"),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_canvas_handles = !this.show_canvas_handles;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "stage-snap-guides",
                                        t,
                                        icons::MAGNET,
                                        "",
                                        self.snap_enabled,
                                        t.warn,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    self.i18n.tr("stage.tt_snap"),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.snap_enabled = !this.snap_enabled;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "stage-projector",
                                        t,
                                        icons::ARROW_SQUARE_OUT,
                                        "",
                                        false,
                                        t.accent2,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    self.i18n.tr("stage.tt_projector"),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    open_projector_popout(this.controller.clone(), cx);
                                    this.status_toast = Some((
                                        true,
                                        "Jendela Program Projector dibuka".to_string(),
                                    ));
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "stage-focus-mode",
                                        t,
                                        icons::CORNERS_OUT,
                                        "",
                                        focus_active,
                                        t.accent,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    "Live Focus Mode (Perluas Stage)",
                                    Some("Ctrl+Shift+F"),
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.focus_mode = !this.focus_mode;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(stage_content)
    }

    fn render_bottom_deck(
        &self,
        t: &ThemeTokens,
        tier: ResponsiveTier,
        left_col_w: f32,
        deck_h: f32,
        merge_scenes_layers: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let focus = self.is_focus_active();
        if tier == ResponsiveTier::Ultrawide {
            let output_w = 248.0;
            let audio_track_w = (left_col_w - output_w - 48.0).max(200.0);
            return div()
                .h(px(deck_h))
                .flex_none()
                .w_full()
                .flex()
                .flex_row()
                .gap_2()
                .child(self.render_audio_col(t, audio_track_w, cx))
                .child(self.render_output_col(t, output_w, cx));
        }

        if merge_scenes_layers {
            let compact = left_col_w < 780.0;
            let merged_w = if compact { 184.0 } else { 216.0 };
            let output_w = if compact { 196.0 } else { 218.0 };
            let audio_track_w = (left_col_w - merged_w - output_w - 56.0).max(150.0);
            return div()
                .h(px(deck_h))
                .flex_none()
                .w_full()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    self.render_merged_scenes_layers_col(t, merged_w, cx)
                        .when(focus && self.merged_deck_tab == MergedDeckTab::Layers, |el| {
                            el.opacity(0.65)
                        }),
                )
                .child(self.render_audio_col(t, audio_track_w, cx))
                .child(self.render_output_col(t, output_w, cx));
        }

        let compact = left_col_w < 920.0;
        let scenes_w = if compact { 164.0 } else { 198.0 };
        let layers_w = if compact { 186.0 } else { 232.0 };
        let output_w = if compact { 208.0 } else { 232.0 };
        let audio_track_w = (left_col_w - scenes_w - layers_w - output_w - 64.0).max(160.0);

        div()
            .h(px(deck_h))
            .flex_none()
            .w_full()
            .flex()
            .flex_row()
            .gap_2()
            .child(self.render_scenes_col(t, Some(scenes_w), cx))
            .child(
                self.render_layers_col(t, Some(layers_w), cx)
                    .when(focus, |el| el.opacity(0.60)),
            )
            .child(self.render_audio_col(t, audio_track_w, cx))
            .child(self.render_output_col(t, output_w, cx))
    }

    fn render_ultrawide_left_sidebar(
        &self,
        t: &ThemeTokens,
        col_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .w(px(col_w))
            .h_full()
            .flex_none()
            .p_2()
            .bg(t.bg_panel)
            .border_r(t.border_w)
            .border_color(t.card_border)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_scenes_col(t, None, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_layers_col(t, None, cx)),
            )
    }

    fn render_merged_scenes_layers_col(
        &self,
        t: &ThemeTokens,
        col_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let on_scenes = self.merged_deck_tab == MergedDeckTab::Scenes;
        let scene_count = self.controller.scenes().len();
        let right_action = if on_scenes {
            badge_chip(t, format!("{scene_count}"), t.accent, false)
        } else {
            div().child(
                with_tooltip(
                    pill_icon_button(
                        "merged-add-source",
                        t,
                        icons::PLUS_CIRCLE,
                        "Sumber",
                        self.source_menu_open,
                        t.accent,
                    )
                    .px_1p5()
                    .py_0p5(),
                    "Tambah Sumber ke Adegan Aktif",
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.source_menu_open = !this.source_menu_open;
                    this.app_audio_menu_open = false;
                    this.output_popover_open = false;
                    cx.notify();
                })),
            )
        };

        let body = if on_scenes {
            self.render_scenes_body(t, cx).0
        } else {
            self.render_layers_body(t, cx)
        };

        studio_card(t, Some(if on_scenes { t.accent } else { t.accent2 }))
            .w(px(col_w))
            .h_full()
            .flex_none()
            .p_2()
            .gap_1p5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_0p5()
                            .p_0p5()
                            .bg(t.bg_panel)
                            .border(px(1.0))
                            .border_color(t.card_border)
                            .rounded(px(t.radius_btn))
                            .child(
                                pill_button(
                                    "merged-tab-scenes",
                                    t,
                                    self.i18n.tr("deck.scenes"),
                                    on_scenes,
                                    t.accent,
                                )
                                    .px_1p5()
                                    .py_0p5()
                                    .text_size(px(10.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.merged_deck_tab = MergedDeckTab::Scenes;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button(
                                    "merged-tab-layers",
                                    t,
                                    self.i18n.tr("deck.layers_short"),
                                    !on_scenes,
                                    t.accent2,
                                )
                                .px_1p5()
                                .py_0p5()
                                .text_size(px(10.5))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.merged_deck_tab = MergedDeckTab::Layers;
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(right_action),
            )
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(body)
    }

    fn render_scenes_body(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> (Div, usize) {
        let scenes = self.controller.scenes();
        let scene_count = scenes.len();
        let active_id = self.controller.active_scene_id();
        let preview_id = self.controller.preview_scene_id();
        let studio_mode = self.controller.is_studio_mode();
        let edited_id = self.edited_scene_id();
        let trans = self.controller.transition_config();
        let edited_name = scenes
            .iter()
            .find(|s| s.id == edited_id)
            .map(|s| s.name.clone())
            .unwrap_or_default();

        let mut list = div()
            .id("gpui-scenes-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();

        for (idx, scene) in scenes.iter().enumerate() {
            let is_live = scene.id == active_id;
            let is_prv = studio_mode && scene.id == preview_id;
            let scene_id = scene.id.clone();
            let last_layer = scene.layers.last().map(|l| l.id.clone());
            let label = if studio_mode && is_live && is_prv {
                format!("LIVE+PRV • {}", scene.name)
            } else if studio_mode && is_prv {
                format!("PRV • {}", scene.name)
            } else if studio_mode && is_live {
                format!("LIVE • {}", scene.name)
            } else {
                scene.name.clone()
            };

            list = list.child(
                pill_button(
                    SharedString::from(format!("scene-btn-{idx}")),
                    t,
                    label,
                    is_live || is_prv,
                    if is_prv && !is_live { t.accent2 } else { t.accent },
                )
                .w_full()
                .justify_start()
                .px_2()
                .py_1()
                .text_size(px(11.0))
                .truncate()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.controller.is_studio_mode() {
                        this.controller.set_preview_scene(&scene_id);
                    } else {
                        this.controller.set_active_scene(&scene_id);
                    }
                    this.selected_layer_id = last_layer.clone();
                    this.trigger_sakuga_fx(SakugaFxKind::Shun);
                    cx.notify();
                })),
            );
        }

        let ed_for_dup = edited_id.clone();
        let ed_for_del = edited_id.clone();
        let ed_name_del = edited_name.clone();
        let ed_for_ren = edited_id.clone();
        let ren_key = format!("scene.rename.{edited_id}");
        let ren_key_click = ren_key.clone();
        let del_armed = self.is_armed(&ArmedAction::DeleteScene(edited_id.clone()));
        let t_lbl = match trans.kind {
            TransitionKind::Cut => "Cut",
            TransitionKind::Fade => "Fade",
            TransitionKind::SlideLeft => "Slide",
            TransitionKind::MoveMorph => "Morph",
        };

        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(list)
            .when(self.scene_rename_open, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(render_text_input(
                            "sc-rename-inp",
                            &ren_key,
                            "Nama baru...",
                            &edited_name,
                            false,
                            self,
                            t,
                            cx,
                        )))
                        .child(
                            with_tooltip(
                                pill_icon_button("sc-rename-apply", t, icons::CHECK, "", true, t.ok)
                                    .px_1()
                                    .py_0p5(),
                                "Simpan nama adegan",
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let nxt = this.inputs.value(&ren_key_click, "");
                                if !nxt.trim().is_empty() {
                                    this.controller.rename_scene(&ed_for_ren, nxt.trim());
                                }
                                this.scene_rename_open = false;
                                cx.notify();
                            })),
                        ),
                )
            })
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_0p5()
                            .child(
                                with_tooltip(
                                    pill_icon_button("sc-add", t, icons::PLUS, "", false, t.ok)
                                        .px_1()
                                        .py_0p5(),
                                    "Tambah Adegan Baru",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let count = this.controller.scenes().len() + 1;
                                    let created =
                                        this.controller.add_scene(&format!("Adegan {count}"));
                                    if this.controller.is_studio_mode() {
                                        this.controller.set_preview_scene(&created.id);
                                    } else {
                                        this.controller.set_active_scene(&created.id);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "sc-dup",
                                        t,
                                        icons::COPY,
                                        "",
                                        false,
                                        t.accent2,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Duplikat Adegan Aktif",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.duplicate_scene(&ed_for_dup) {
                                        Ok(sc) => {
                                            if this.controller.is_studio_mode() {
                                                this.controller.set_preview_scene(&sc.id);
                                            } else {
                                                this.controller.set_active_scene(&sc.id);
                                            }
                                        }
                                        Err(err) => {
                                            this.status_toast = Some((false, err.to_string()))
                                        }
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "sc-ren-tog",
                                        t,
                                        icons::PENCIL_SIMPLE,
                                        "",
                                        self.scene_rename_open,
                                        t.accent,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Ganti Nama Adegan",
                                    Some("F2"),
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.scene_rename_open = !this.scene_rename_open;
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "sc-del",
                                        t,
                                        icons::TRASH,
                                        if del_armed { "Yakin?" } else { "" },
                                        del_armed,
                                        t.danger,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Hapus Adegan (Klik 2x untuk Konfirmasi)",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let target = ArmedAction::DeleteScene(ed_for_del.clone());
                                    if !this.arm_or_confirm(
                                        target,
                                        &format!(
                                            "Klik Hapus lagi dalam 3.5d untuk menghapus '{}'!",
                                            ed_name_del
                                        ),
                                    ) {
                                        cx.notify();
                                        return;
                                    }
                                    match this.controller.remove_scene(&ed_for_del) {
                                        Ok(()) => this.set_undoable_toast(format!(
                                            "Adegan '{}' dihapus.",
                                            ed_name_del
                                        )),
                                        Err(err) => {
                                            this.status_toast = Some((false, err.to_string()))
                                        }
                                    }
                                    cx.notify();
                                })),
                            ),
                    )
                    .when(!self.simple_mode, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    pill_button("cycle-trans-kind", t, t_lbl, true, t.accent2)
                                        .px_1p5()
                                        .py_0p5()
                                        .text_size(px(10.0))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let mut cfg = this.controller.transition_config();
                                            cfg.kind = match cfg.kind {
                                                TransitionKind::Cut => TransitionKind::Fade,
                                                TransitionKind::Fade => TransitionKind::SlideLeft,
                                                TransitionKind::SlideLeft => TransitionKind::MoveMorph,
                                                TransitionKind::MoveMorph => TransitionKind::Cut,
                                            };
                                            this.controller.set_transition_config(cfg);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    pill_button(
                                        "trans-300",
                                        t,
                                        match trans.duration_ms {
                                            150 => ".15s",
                                            300 => ".3s",
                                            600 => ".6s",
                                            other => if other >= 1000 { "1s" } else { ".3s" },
                                        },
                                        false,
                                        t.accent,
                                    )
                                    .px_1()
                                    .py_0p5()
                                    .text_size(px(9.5))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut cfg = this.controller.transition_config();
                                        cfg.duration_ms = match cfg.duration_ms {
                                            150 => 300,
                                            300 => 600,
                                            _ => 150,
                                        };
                                        this.controller.set_transition_config(cfg);
                                        cx.notify();
                                    })),
                                ),
                        )
                    }),
            );
        (body, scene_count)
    }

    fn render_scenes_col(
        &self,
        t: &ThemeTokens,
        col_w: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Div {
        let (body, scene_count) = self.render_scenes_body(t, cx);
        let card = studio_card(t, Some(t.accent)).p_2().gap_1p5();
        let sized = match col_w {
            Some(w) => card.w(px(w)).h_full().flex_none(),
            None => card.w_full().flex_1().min_h_0(),
        };
        sized
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(section_heading(t, icons::FILM_SLATE, self.i18n.tr("deck.scenes"), t.accent))
                    .child(badge_chip(t, format!("{scene_count}"), t.accent, false)),
            )
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(body)
    }

    fn render_layers_body(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let scenes = self.controller.scenes();
        let active_id = self.edited_scene_id();
        let is_port = self.controller.config().canvas_mode.is_portrait();
        let active_scene = scenes
            .iter()
            .find(|s| s.id == active_id)
            .or_else(|| scenes.first());

        let selected_layer = active_scene.and_then(|s| {
            self.selected_layer_id
                .as_deref()
                .and_then(|id| s.layers.iter().find(|l| l.id == id))
                .or_else(|| s.layers.last())
        });
        let sel_sid = active_scene.map(|s| s.id.clone()).unwrap_or_default();
        let sel_lid = selected_layer.map(|l| l.id.clone());
        let sel_locked = selected_layer
            .map(|l| l.transform_for(is_port).locked)
            .unwrap_or(false);
        let sel_tr = selected_layer.map(|l| l.transform_for(is_port).clone());

        let mut scroll = div()
            .id("gpui-layers-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();

        if let Some(scene) = active_scene {
            let sid = scene.id.clone();
            for (idx, layer) in scene.layers.iter().rev().enumerate() {
                let is_sel = sel_lid.as_deref() == Some(&layer.id);
                let lid = layer.id.clone();
                let locked = layer.transform_for(is_port).locked;
                let (_, v_col) = Self::visibility_meta(layer.visibility, t);
                let v_lbl = self.visibility_label(layer.visibility);

                let lid_eye = lid.clone();
                let sid_eye = sid.clone();
                let lid_sel = lid.clone();
                let lid_vis = lid.clone();
                let sid_vis = sid.clone();
                let cur_vis = layer.visibility;

                let row_bg = if is_sel {
                    if t.is_brutalist() || t.is_sakuga() {
                        t.accent
                    } else {
                        ThemeTokens::tint(t.accent, 0.14)
                    }
                } else {
                    t.bg_control
                };
                let row_border = if t.is_brutalist() || t.is_sakuga() {
                    t.border
                } else if is_sel {
                    t.accent
                } else {
                    t.card_border
                };
                let txt_col = if is_sel && (t.is_brutalist() || t.is_sakuga()) {
                    t.on_accent
                } else if layer.enabled {
                    t.text
                } else {
                    t.muted
                };

                scroll = scroll.child(
                    div()
                        .id(SharedString::from(format!("layer-row-{idx}")))
                        .w_full()
                        .px_1p5()
                        .py_1()
                        .cursor_pointer()
                        .bg(row_bg)
                        .border(t.border_w)
                        .border_color(row_border)
                        .rounded(px(t.radius_btn))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_layer_id = Some(lid_sel.clone());
                            cx.notify();
                        }))
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    SharedString::from(format!("layer-eye-{idx}")),
                                    t,
                                    if layer.enabled {
                                        icons::EYE
                                    } else {
                                        icons::EYE_SLASH
                                    },
                                    "",
                                    layer.enabled,
                                    t.accent,
                                )
                                .px_1()
                                .py_0p5(),
                                if layer.enabled {
                                    "Sembunyikan layer ini"
                                } else {
                                    "Tampilkan layer ini"
                                },
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.toggle_layer_enabled(&sid_eye, &lid_eye);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                        )
                        .when(locked, |el| el.child(ph_icon(icons::LOCK, 10.5, t.warn)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.0))
                                .font_weight(if is_sel {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(txt_col)
                                .child(layer.name.clone()),
                        )
                        .when(!self.simple_mode, |el| {
                            el.child(
                                pill_button(
                                    SharedString::from(format!("layer-vis-{idx}")),
                                    t,
                                    v_lbl,
                                    true,
                                    v_col,
                                )
                                .px_1()
                                .py_0p5()
                                .text_size(px(9.5))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller.set_layer_visibility(
                                        &sid_vis,
                                        &lid_vis,
                                        Self::next_visibility(cur_vis),
                                    );
                                    cx.stop_propagation();
                                    cx.notify();
                                })),
                            )
                        }),
                );
            }
        }

        let sid_up = sel_sid.clone();
        let lid_up = sel_lid.clone();
        let sid_dn = sel_sid.clone();
        let lid_dn = sel_lid.clone();
        let lid_ed = sel_lid.clone();
        let sid_lk = sel_sid.clone();
        let lid_lk = sel_lid.clone();
        let sid_rm = sel_sid.clone();
        let lid_rm = sel_lid.clone();
        let del_armed = sel_lid
            .as_ref()
            .is_some_and(|lid| self.is_armed(&ArmedAction::DeleteLayer(sel_sid.clone(), lid.clone())));

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(scroll)
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_0p5()
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "lay-foot-up",
                                        t,
                                        icons::CARET_UP,
                                        "",
                                        false,
                                        t.accent,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Naikkan Urutan Layer",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ref lid) = lid_up {
                                        this.controller.move_layer(&sid_up, lid, 1);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "lay-foot-dn",
                                        t,
                                        icons::CARET_DOWN,
                                        "",
                                        false,
                                        t.accent,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Turunkan Urutan Layer",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ref lid) = lid_dn {
                                        this.controller.move_layer(&sid_dn, lid, -1);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "lay-foot-lock",
                                        t,
                                        if sel_locked { icons::LOCK } else { icons::LOCK_OPEN },
                                        "",
                                        sel_locked,
                                        t.warn,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Kunci / Buka Kunci Posisi Layer",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let (Some(lid), Some(mut tr)) = (lid_lk.clone(), sel_tr.clone())
                                    {
                                        tr.locked = !tr.locked;
                                        this.controller
                                            .update_layer_transform(&sid_lk, &lid, is_port, tr);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "lay-foot-del",
                                        t,
                                        icons::TRASH,
                                        if del_armed { "Yakin?" } else { "" },
                                        del_armed,
                                        t.danger,
                                    )
                                    .px_1()
                                    .py_0p5(),
                                    "Hapus Layer Terpilih (Klik 2x Konfirmasi)",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(ref lid) = lid_rm {
                                        let target =
                                            ArmedAction::DeleteLayer(sid_rm.clone(), lid.clone());
                                        if !this.arm_or_confirm(
                                            target,
                                            "Klik Hapus Layer sekali lagi dalam 3.5d untuk menghapus!",
                                        ) {
                                            cx.notify();
                                            return;
                                        }
                                        this.controller.remove_layer(&sid_rm, lid);
                                        this.selected_layer_id = None;
                                        this.set_undoable_toast(
                                            "Layer dihapus dari adegan.".to_string(),
                                        );
                                    }
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        pill_icon_button(
                            "lay-foot-edit",
                            t,
                            icons::SLIDERS,
                            self.i18n.tr("deck.edit"),
                            false,
                            t.accent2,
                        )
                        .px_2()
                        .py_0p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ref lid) = lid_ed {
                                this.selected_layer_id = Some(lid.clone());
                            }
                            this.workspace_mode = WorkspaceMode::Setup;
                            this.active_dock_tab = SharedString::from("inspector");
                            this.hub_open = true;
                            this.focus_mode = false;
                            cx.notify();
                        })),
                    ),
            )
    }

    fn render_layers_col(
        &self,
        t: &ThemeTokens,
        col_w: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Div {
        let body = self.render_layers_body(t, cx);
        let card = studio_card(t, Some(t.accent2)).p_2().gap_1p5();
        let sized = match col_w {
            Some(w) => card.w(px(w)).h_full().flex_none(),
            None => card.w_full().flex_1().min_h_0(),
        };
        sized
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(section_heading(t, icons::STACK, self.i18n.tr("deck.layers"), t.accent2))
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "open-add-source-pop",
                                t,
                                icons::PLUS_CIRCLE,
                                self.i18n.tr("deck.add_source"),
                                self.source_menu_open,
                                t.accent,
                            )
                            .px_1p5()
                            .py_0p5(),
                            self.i18n.tr("deck.tt_add_source"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.source_menu_open = !this.source_menu_open;
                            this.app_audio_menu_open = false;
                            this.output_popover_open = false;
                            cx.notify();
                        })),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(body)
    }

    fn render_audio_col(
        &self,
        t: &ThemeTokens,
        fader_track_w: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let channels = self.controller.audio_channels();
        let lufs = self.controller.master_lufs();
        let (lufs_txt, lufs_col) = if self.simple_mode {
            if lufs > -6.0 {
                ("Terlalu Keras".to_string(), t.danger)
            } else if lufs >= -24.0 {
                ("Aman".to_string(), t.ok)
            } else {
                ("Hening".to_string(), t.muted)
            }
        } else {
            let col = if lufs > -6.0 {
                t.danger
            } else if lufs >= -18.0 {
                t.ok
            } else {
                t.muted
            };
            (format!("{lufs:.1} LUFS"), col)
        };

        let mut scroll = div()
            .id("gpui-audio-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();

        for (idx, ch) in channels.iter().enumerate() {
            let is_mic = matches!(ch.source_kind, AudioSourceKind::Microphone);
            let is_app = matches!(ch.source_kind, AudioSourceKind::ProcessLoopback { .. });
            let ch_id_mute = ch.id.clone();
            let ch_id_dsp = ch.id.clone();
            let ch_id_del = ch.id.clone();
            let ch_vol = ch.volume;
            let ch_muted = ch.muted;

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
            let ch_name = if self.simple_mode || badges.is_empty() {
                ch.label.clone()
            } else {
                format!("{} ({})", ch.label, badges.join(" "))
            };

            let pct_txt = format!("{:.0}%", (ch.volume * 100.0).round());
            let db_txt = if ch.muted {
                "BISU".to_string()
            } else {
                format!("{:.0}dB", ch.peak_db)
            };

            let active_seg = ((ch.volume.clamp(0.0, 1.5) / 1.5) * 24.0).round() as usize;
            let mut fader_row = div()
                .w_full()
                .h(px(14.0))
                .px_0p5()
                .py(px(2.0))
                .bg(t.recessed_bg)
                .border(px(1.0))
                .border_color(t.card_border)
                .rounded(px(t.radius_btn.min(4.0)))
                .cursor(CursorStyle::PointingHand)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(1.0));

            for seg_i in 0..=24 {
                let seg_vol = if seg_i == 0 {
                    0.0
                } else {
                    (seg_i as f32 / 24.0) * 1.5
                };
                let is_thumb = seg_i == active_seg;
                let is_filled = seg_i < active_seg;
                let is_unity = seg_i == 16;
                let ch_id_seg = ch.id.clone();

                let seg_bg = if is_thumb {
                    if t.is_brutalist() || !t.dark {
                        t.text
                    } else {
                        hsla_rgb([248, 250, 252])
                    }
                } else if is_filled {
                    if ch_muted {
                        ThemeTokens::tint(t.muted, 0.45)
                    } else if seg_i > 16 {
                        t.warn
                    } else {
                        t.accent
                    }
                } else if is_unity {
                    ThemeTokens::tint(t.muted, 0.45)
                } else {
                    ThemeTokens::tint(t.border, 0.25)
                };

                let dragging_this = matches!(
                    &self.active_drag,
                    Some(ActiveDrag::AudioFader { channel_id, .. }) if channel_id == &ch_id_seg
                );
                fader_row = fader_row.child(
                    div()
                        .id(SharedString::from(format!("aud-fdr-{idx}-{seg_i}")))
                        .flex_1()
                        .h(px(if is_thumb { 10.0 } else if is_unity { 8.0 } else { 5.0 }))
                        .bg(seg_bg)
                        .rounded(px(if t.is_brutalist() { 0.0 } else { 2.0 }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                if ev.click_count >= 2 {
                                    this.controller.set_audio_channel(&ch_id_seg, 1.0, ch_muted);
                                    this.active_drag = None;
                                    this.toast_can_undo = false;
                                    this.status_toast = Some((
                                        true,
                                        "Gain audio di-reset ke 100% (Unity)".to_string(),
                                    ));
                                    cx.stop_propagation();
                                    cx.notify();
                                    return;
                                }
                                this.controller.set_audio_channel(&ch_id_seg, seg_vol, ch_muted);
                                this.active_drag = Some(ActiveDrag::AudioFader {
                                    channel_id: ch_id_seg.clone(),
                                    start_x: ev.position.x.as_f32(),
                                    start_vol: seg_vol,
                                    track_w: fader_track_w.max(120.0),
                                });
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
                let _ = dragging_this;
            }
            let fader_active = matches!(
                &self.active_drag,
                Some(ActiveDrag::AudioFader { channel_id, .. }) if channel_id == &ch.id
            );

            scroll = scroll.child(
                div()
                    .w_full()
                    .px_2()
                    .py_1()
                    .bg(t.bg_control)
                    .border(t.border_w)
                    .border_color(if fader_active { t.accent } else { t.card_border })
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        with_tooltip(
                                            pill_icon_button(
                                                SharedString::from(format!("aud-mute-{idx}")),
                                                t,
                                                if ch.muted {
                                                    icons::SPEAKER_SLASH
                                                } else if is_mic {
                                                    icons::MICROPHONE
                                                } else {
                                                    icons::SPEAKER_HIGH
                                                },
                                                "",
                                                ch.muted,
                                                if ch.muted { t.danger } else { t.ok },
                                            )
                                            .px_1()
                                            .py_0p5(),
                                            "Bisukan / Nyalakan Channel Audio",
                                            None,
                                            t,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.controller.set_audio_channel(
                                                &ch_id_mute,
                                                ch_vol,
                                                !ch_muted,
                                            );
                                            cx.notify();
                                        })),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.0))
                                            .text_color(if ch.muted { t.muted } else { t.text })
                                            .child(ch_name),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .font_family(t.mono_family.clone())
                                            .text_size(px(9.5))
                                            .font_weight(if fader_active {
                                                FontWeight::BOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if ch.peak_db > -6.0 && !ch.muted {
                                                t.danger
                                            } else if fader_active {
                                                t.accent
                                            } else {
                                                t.muted
                                            })
                                            .child(format!("{pct_txt} • {db_txt}")),
                                    )
                                    .child(
                                        with_tooltip(
                                            pill_icon_button(
                                                SharedString::from(format!("aud-dsp-{idx}")),
                                                t,
                                                icons::SLIDERS,
                                                "",
                                                self.selected_audio_channel_id == ch.id
                                                    && self.workspace_mode == WorkspaceMode::Setup
                                                    && self.active_dock_tab.as_ref() == "audio",
                                                t.accent,
                                            )
                                            .px_1()
                                            .py_0p5(),
                                            "Buka Filter Suara PRO, VST & Track VOD",
                                            None,
                                            t,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.selected_audio_channel_id = ch_id_dsp.clone();
                                            this.workspace_mode = WorkspaceMode::Setup;
                                            this.active_dock_tab = SharedString::from("audio");
                                            this.hub_open = true;
                                            this.focus_mode = false;
                                            cx.notify();
                                        })),
                                    )
                                    .when(is_app, |el| {
                                        el.child(
                                            with_tooltip(
                                                pill_icon_button(
                                                    SharedString::from(format!("aud-rm-{idx}")),
                                                    t,
                                                    icons::TRASH,
                                                    "",
                                                    false,
                                                    t.danger,
                                                )
                                                .px_1()
                                                .py_0p5(),
                                                "Hapus Capture Audio Aplikasi",
                                                None,
                                                t,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.controller
                                                    .remove_app_audio_channel(&ch_id_del);
                                                cx.notify();
                                            })),
                                        )
                                    }),
                            ),
                    )
                    .child(fader_row)
                    .child(led_vu_meter_sized(
                        ch.rms_db,
                        ch.peak_db,
                        ch.muted,
                        18,
                        7.0,
                        t,
                    )),
            );
        }

        studio_card(t, Some(t.ok))
            .flex_1()
            .min_w(px(190.0))
            .h_full()
            .p_2()
            .gap_1p5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(section_heading(t, icons::MICROPHONE, self.i18n.tr("deck.audio"), t.ok))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(10.0))
                                    .text_color(lufs_col)
                                    .child(lufs_txt),
                            ),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "aud-add-app-btn",
                                t,
                                icons::PLUS,
                                self.i18n.tr("deck.add_app"),
                                self.app_audio_menu_open,
                                t.ok,
                            )
                            .px_1p5()
                            .py_0p5(),
                            self.i18n.tr("deck.tt_add_app"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.app_audio_menu_open {
                                this.controller.refresh_audio_processes();
                            }
                            this.app_audio_menu_open = !this.app_audio_menu_open;
                            this.source_menu_open = false;
                            this.output_popover_open = false;
                            cx.notify();
                        })),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(scroll)
    }

    fn render_output_col(&self, t: &ThemeTokens, col_w: f32, cx: &mut Context<Self>) -> Div {
        let cfg = self.controller.config();
        let stats = self.controller.recording_stats();
        let s_stats = self.controller.stream_stats();
        let r_stats = self.controller.replay_stats();
        let has_mkv = stats
            .output_path
            .as_deref()
            .is_some_and(|p| p.to_ascii_lowercase().ends_with(".mkv"));

        let status_line = if stats.is_recording {
            format!(
                "{} • {}",
                if stats.is_paused { "Jeda" } else { "Rekam" },
                Self::format_bytes(stats.output_bytes)
            )
        } else if s_stats.is_streaming {
            format!("Live • {} kbps", s_stats.active_bitrate_kbps)
        } else {
            format!("{} • {}p", cfg.encoder.display_name(), cfg.fps)
        };

        studio_card(t, Some(t.accent))
            .w(px(col_w))
            .flex_none()
            .h_full()
            .p_2()
            .gap_1p5()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(section_heading(t, icons::BROADCAST, self.i18n.tr("deck.broadcast"), t.accent))
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "out-pop-toggle",
                                t,
                                icons::GEAR,
                                self.i18n.tr("deck.output"),
                                self.output_popover_open,
                                t.accent2,
                            )
                            .px_1p5()
                            .py_0p5(),
                            self.i18n.tr("deck.tt_output"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.output_popover_open = !this.output_popover_open;
                            this.source_menu_open = false;
                            this.app_audio_menu_open = false;
                            cx.notify();
                        })),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(t.card_border))
            .child(if s_stats.is_streaming {
                let stop_armed = self.is_armed(&ArmedAction::StopLive);
                with_tooltip(
                    cta_button(
                        "btn-stop-live",
                        t,
                        icons::STOP,
                        if stop_armed {
                            self.i18n.tr("deck.stop_live_confirm")
                        } else {
                            self.i18n.tr("deck.stop_live")
                        },
                        t.danger,
                    )
                    .w_full(),
                    "Akhiri Siaran Live (Klik 2x Pengaman)",
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.arm_or_confirm(
                        ArmedAction::StopLive,
                        "Klik 'Yakin Stop Live?' sekali lagi dalam 3.5d untuk menghentikan siaran!",
                    ) {
                        cx.notify();
                        return;
                    }
                    if let Err(err) = this.controller.stop_streaming() {
                        this.status_toast = Some((false, err.to_string()));
                    } else {
                        this.push_activity("Live", "accent", "Siaran Berhenti", "Stream offline");
                        if this.controller.last_session_recap().is_some() {
                            this.recap_open = true;
                        }
                    }
                    cx.notify();
                }))
            } else {
                div()
                    .id("live-ctrl-row")
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        cta_button(
                            "btn-start-live",
                            t,
                            icons::BROADCAST,
                            self.i18n.tr("deck.start_live"),
                            t.ok,
                        )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                match this.controller.start_streaming() {
                                    Ok(()) => this.on_live_started(),
                                    Err(err) => {
                                        this.status_toast = Some((false, err.to_string()));
                                        this.workspace_mode = WorkspaceMode::Setup;
                                        this.active_dock_tab = SharedString::from("stream");
                                        this.hub_open = true;
                                    }
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "btn-preflight-15s",
                                t,
                                icons::CHECK_CIRCLE,
                                self.i18n.tr("deck.preflight_short"),
                                false,
                                t.accent2,
                            ),
                            self.i18n.tr("deck.tt_preflight"),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.preflight_open = true;
                            this.preflight_tab = 0;
                            this.preflight_report = Some(this.controller.run_preflight_check(false));
                            cx.notify();
                        })),
                    )
            })
            .child(if stats.is_recording {
                cta_button("btn-stop-rec", t, icons::STOP, self.i18n.tr("deck.stop_rec"), t.danger)
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Err(err) = this.controller.stop_recording() {
                            this.status_toast = Some((false, err.to_string()));
                        } else if this.controller.last_session_recap().is_some() {
                            this.recap_open = true;
                        }
                        cx.notify();
                    }))
            } else {
                cta_button("btn-start-rec", t, icons::RECORD, self.i18n.tr("deck.start_rec"), t.accent)
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Err(err) = this.controller.start_recording() {
                            this.status_toast = Some((false, err.to_string()));
                        } else {
                            this.trigger_sakuga_fx(SakugaFxKind::Don);
                        }
                        cx.notify();
                    }))
            })
            .when(stats.is_recording, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "btn-pause-rec",
                                t,
                                if stats.is_paused { icons::PLAY } else { icons::PAUSE },
                                if stats.is_paused {
                                    self.i18n.tr("deck.resume")
                                } else {
                                    self.i18n.tr("deck.pause")
                                },
                                stats.is_paused,
                                t.warn,
                            )
                            .flex_1()
                            .px_1p5()
                            .py_0p5()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let res = if stats.is_paused {
                                    this.controller.resume_recording()
                                } else {
                                    this.controller.pause_recording()
                                };
                                if let Err(err) = res {
                                    this.status_toast = Some((false, err.to_string()));
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "btn-marker-rec",
                                t,
                                icons::BOOKMARK,
                                self.i18n.tr("deck.marker"),
                                false,
                                t.accent2,
                            )
                            .flex_1()
                            .px_1p5()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let m = this.controller.drop_highlight_marker("Highlight");
                                this.push_activity(
                                    "Highlight",
                                    "accent2",
                                    "Marker Rekaman",
                                    format!("Ditandai @ {}s", m.timestamp_secs),
                                );
                                this.status_toast =
                                    Some((true, format!("Marker @ {}s", m.timestamp_secs)));
                                cx.notify();
                            })),
                        ),
                )
            })
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(if r_stats.is_running {
                        cta_button(
                            "btn-save-replay",
                            t,
                            icons::FILM_STRIP,
                            self.i18n.tr("deck.save_clip"),
                            t.warn,
                        )
                        .flex_1()
                        .px_2()
                        .py_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Err(err) = this.controller.save_replay_clip() {
                                this.status_toast = Some((false, err.to_string()));
                            } else {
                                this.trigger_sakuga_fx(SakugaFxKind::Don);
                            }
                            cx.notify();
                        }))
                    } else {
                        pill_icon_button(
                            "btn-start-replay",
                            t,
                            icons::FILM_STRIP,
                            self.i18n.tr("deck.clip"),
                            false,
                            t.warn,
                        )
                        .flex_1()
                        .px_1p5()
                        .py_0p5()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Err(err) = this.controller.start_replay_buffer() {
                                this.status_toast = Some((false, err.to_string()));
                            }
                            cx.notify();
                        }))
                    })
                    .when(has_mkv && !stats.is_recording, |el| {
                        el.child(
                            pill_icon_button(
                                "btn-quick-remux",
                                t,
                                icons::VIDEO,
                                if self.remux_busy { "..." } else { "MP4" },
                                self.remux_busy,
                                t.ok,
                            )
                            .px_1p5()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.trigger_remux_async(cx);
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "btn-open-folder",
                                t,
                                icons::FOLDER_OPEN,
                                "",
                                false,
                                t.accent2,
                            )
                            .px_1p5()
                            .py_0p5(),
                            "Buka Folder Output Rekaman",
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, _| {
                            this.controller.open_output_folder();
                        })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .px_2()
                    .py_1()
                    .bg(t.recessed_bg)
                    .border(px(1.0))
                    .border_color(t.card_border)
                    .rounded(px(t.radius_btn))
                    .font_family(t.mono_family.clone())
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .truncate()
                    .child(status_line),
            )
    }

    fn render_status_bar(
        &self,
        t: &ThemeTokens,
        vp_w: f32,
        tier: ResponsiveTier,
        cx: &mut Context<Self>,
    ) -> Div {
        let caps = self.controller.capabilities();
        let cfg = self.controller.config();
        let stats = self.controller.recording_stats();
        let s_stats = self.controller.stream_stats();
        let alerts = self.controller.health_alerts();

        let total_frames = stats.frames_encoded + stats.frames_dropped;
        let drop_pct = if total_frames > 0 {
            (stats.frames_dropped as f32 / total_frames as f32) * 100.0
        } else {
            0.0
        };
        let health_col = if !alerts.is_empty() || drop_pct > 2.0 {
            t.danger
        } else if drop_pct > 0.5 {
            t.warn
        } else if s_stats.is_streaming || stats.is_recording {
            t.ok
        } else {
            t.muted
        };

        let gpu_short = caps
            .gpu
            .as_ref()
            .map(|g| g.name.as_str())
            .unwrap_or("Software GPU");
        let cont_lbl = match cfg.container {
            OutputContainer::Mkv => "MKV",
            OutputContainer::Mp4 => "MP4",
        };
        let (cw, ch) = cfg.canvas_mode.dimensions();
        let out_summary = format!(
            "{} • {} • {}p • {}×{} • {}",
            cfg.encoder.display_name(),
            cfg.rate_control.display_name(),
            cfg.fps,
            cw,
            ch,
            cont_lbl
        );

        div()
            .h(px(24.0))
            .flex_none()
            .w_full()
            .px_3()
            .bg(t.bg_panel)
            .border_t(t.border_w)
            .border_color(t.card_border)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .font_family(t.mono_family.clone())
            .text_size(px(10.0))
            .text_color(t.muted)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(7.0))
                            .rounded(px(if t.is_brutalist() { 0.0 } else { 99.0 }))
                            .bg(health_col),
                    )
                    .child(
                        div()
                            .text_color(if s_stats.is_streaming { t.ok } else { t.muted })
                            .font_weight(FontWeight::BOLD)
                            .child(format!("LIVE {}", Self::format_duration(s_stats.elapsed_secs))),
                    )
                    .child(
                        div()
                            .text_color(if stats.is_recording { t.danger } else { t.muted })
                            .child(format!("REC {}", Self::format_duration(stats.elapsed_secs))),
                    )
                    .when(vp_w >= 880.0, |el| {
                        el.child(format!("Drop {} ({:.1}%)", stats.frames_dropped, drop_pct))
                    }),
            )
            .child(
                with_tooltip(
                    div()
                        .id("status-out-btn")
                        .cursor_pointer()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(t.radius_btn.min(4.0)))
                        .hover(|s| s.bg(ThemeTokens::tint(t.accent, 0.12)))
                        .text_color(t.text)
                        .truncate()
                        .child(out_summary),
                    "Klik untuk Pengaturan Encoder, Rate Control & Output",
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.output_popover_open = !this.output_popover_open;
                    this.menu_open = false;
                    this.theme_menu_open = false;
                    cx.notify();
                })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .when(vp_w >= 1220.0, |el| {
                        el.child(
                            div()
                                .max_w(px(150.0))
                                .truncate()
                                .child(gpu_short.to_string()),
                        )
                    })
                    .when(vp_w >= 960.0, |el| {
                        el.child(badge_chip(t, tier.label(), t.accent2, false))
                    })
                    .child(
                        with_tooltip(
                            div()
                                .id("status-layout-cycle")
                                .cursor_pointer()
                                .px_1p5()
                                .py_0p5()
                                .bg(t.bg_control)
                                .border(px(1.0))
                                .border_color(t.card_border)
                                .rounded(px(t.radius_btn.min(4.0)))
                                .text_color(t.accent)
                                .font_weight(FontWeight::BOLD)
                                .child(format!("Layout: {}", self.layout_preset.label())),
                            "Ganti Preset Tata Letak (Creator / Laptop / Vertikal)",
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let nxt = this.layout_preset.next();
                            this.apply_layout_preset(nxt);
                            this.status_toast =
                                Some((true, format!("Preset layout: {}", nxt.label())));
                            cx.notify();
                        })),
                    ),
            )
    }

    fn render_studio_dock(
        &self,
        t: &ThemeTokens,
        dock_w_opt: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Div {
        let tabs: [(&str, &'static str, String, Hsla); 5] = [
            ("inspector", icons::SLIDERS, self.i18n.tr("dock.tab_edit"), t.accent),
            ("stream", icons::BROADCAST, self.i18n.tr("dock.tab_stream"), t.accent2),
            ("audio", icons::WAVEFORM, self.i18n.tr("dock.tab_audio"), t.ok),
            ("plugins", icons::PUZZLE_PIECE, self.i18n.tr("dock.tab_plugin"), t.accent),
            ("discover", icons::SQUARES_FOUR, self.i18n.tr("dock.tab_modules"), t.ok),
        ];

        let mut tab_bar = div()
            .w_full()
            .p_1()
            .bg(t.bg_card)
            .border(t.border_w)
            .border_color(t.border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_row()
            .gap_1();

        for (key, ic, lbl, col) in tabs {
            let active = self.active_dock_tab.as_ref() == key;
            let fg = if active {
                if t.is_brutalist() || t.is_sakuga() {
                    t.on_accent
                } else {
                    col
                }
            } else {
                t.muted
            };
            let bg = if active {
                if t.is_brutalist() || t.is_sakuga() {
                    col
                } else {
                    ThemeTokens::tint(col, 0.16)
                }
            } else {
                t.bg_card
            };
            let b_col = if active {
                if t.is_brutalist() || t.is_sakuga() {
                    t.border
                } else {
                    col
                }
            } else {
                t.bg_card
            };

            tab_bar = tab_bar.child(
                div()
                    .id(SharedString::from(format!("dock-tab-{key}")))
                    .flex_1()
                    .py_1p5()
                    .cursor_pointer()
                    .bg(bg)
                    .border(t.border_w)
                    .border_color(b_col)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_0p5()
                    .child(ph_icon(ic, 13.0, fg))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(fg)
                            .child(lbl),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_dock_tab = SharedString::from(key);
                        cx.notify();
                    })),
            );
        }

        let body = match self.active_dock_tab.as_ref() {
            "inspector" => self.render_dock_edit(t, cx),
            "stream" => self.render_dock_stream(t, cx),
            "audio" => self.render_dock_audio(t, cx),
            "discover" => self.render_dock_modules(t, cx),
            _ => self.render_dock_plugins(t, cx),
        };

        let mut base = div();
        if let Some(dock_w) = dock_w_opt {
            base = base
                .w(px(dock_w))
                .h_full()
                .flex_none()
                .border_l(t.border_w);
        } else {
            base = base
                .w_full()
                .flex_1()
                .min_h_0()
                .border_t(t.border_w);
        }

        let tight_dock = dock_w_opt.is_some_and(|w| w < 312.0);
        let tpl_active = self.template_gallery_open
            || (self.active_dock_tab.as_ref() == "discover"
                && self.active_module_tab.as_deref() == Some("mod.overlay-builder"));

        base
            .p_2()
            .bg(t.bg_panel)
            .border_color(t.card_border)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(section_heading(
                        t,
                        icons::SIDEBAR_SIMPLE,
                        if tight_dock {
                            self.i18n.tr("dock.setup_short")
                        } else {
                            self.i18n.tr("dock.setup_studio")
                        },
                        t.accent,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "setup-open-templates",
                                        t,
                                        icons::SPARKLE,
                                        self.i18n.tr("dock.templates"),
                                        tpl_active,
                                        t.accent2,
                                    )
                                    .px_2()
                                    .py_0p5(),
                                    self.i18n.tr("dock.tt_templates"),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_template_studio(true, 0);
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    "setup-switch-onair",
                                    t,
                                    icons::CHAT,
                                    self.i18n.tr("dock.on_air"),
                                    false,
                                    t.ok,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.workspace_mode = WorkspaceMode::OnAir;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(tab_bar)
            .child(
                div()
                    .id("gpui-dock-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(body),
            )
    }

    fn render_dock_edit(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let scenes = self.controller.scenes();
        let sid = self.edited_scene_id();
        let scene = scenes.iter().find(|s| s.id == sid);
        let layer = scene.and_then(|s| {
            self.selected_layer_id
                .as_deref()
                .and_then(|id| s.layers.iter().find(|l| l.id == id))
                .or_else(|| s.layers.last())
        });

        let mut wrap = div().w_full().flex().flex_col().gap_2();
        let Some(layer) = layer else {
            return wrap.child(studio_card(t, None).child(
                div()
                    .text_size(px(12.0))
                    .text_color(t.muted)
                    .child("Pilih layer di 'Isi Layar' untuk mengatur ukuran, orientasi & filter GPU."),
            ));
        };

        let is_port = self.controller.config().canvas_mode.is_portrait();
        let tr = layer.transform_for(is_port).clone();
        let flt = layer.filter.clone();
        let lid = layer.id.clone();
        let vis = layer.visibility;

        let stepper = |id_base: &str,
                       lbl: String,
                       on_dn: Box<dyn Fn(&mut LayerTransform)>,
                       on_up: Box<dyn Fn(&mut LayerTransform)>,
                       cx: &mut Context<Self>| {
            let sid_a = sid.clone();
            let lid_a = lid.clone();
            let tr_a = tr.clone();
            let sid_b = sid.clone();
            let lid_b = lid.clone();
            let tr_b = tr.clone();
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .child(div().text_size(px(10.5)).text_color(t.muted).child(lbl))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button(
                                SharedString::from(format!("{id_base}-dn")),
                                t,
                                "-",
                                false,
                                t.accent,
                            )
                            .px_2()
                            .py_0p5()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut nxt = tr_a.clone();
                                on_dn(&mut nxt);
                                this.edit_layer_transform(&sid_a, &lid_a, is_port, nxt);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                SharedString::from(format!("{id_base}-up")),
                                t,
                                "+",
                                false,
                                t.accent,
                            )
                            .px_2()
                            .py_0p5()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut nxt = tr_b.clone();
                                on_up(&mut nxt);
                                this.edit_layer_transform(&sid_b, &lid_b, is_port, nxt);
                                cx.notify();
                            })),
                        ),
                )
        };

        let sid_fh = sid.clone();
        let lid_fh = lid.clone();
        let tr_fh = tr.clone();
        let sid_fv = sid.clone();
        let lid_fv = lid.clone();
        let tr_fv = tr.clone();
        let sid_rot = sid.clone();
        let lid_rot = lid.clone();
        let tr_rot = tr.clone();
        let sid_full = sid.clone();
        let lid_full = lid.clone();
        let sid_pip = sid.clone();
        let lid_pip = lid.clone();
        let sid_lock = sid.clone();
        let lid_lock = lid.clone();
        let tr_lock = tr.clone();
        let sid_vis = sid.clone();
        let lid_vis = lid.clone();

        wrap = wrap.child(
            studio_card(t, Some(t.accent))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.0))
                        .text_color(t.text)
                        .child(self.i18n.tr_fmt("dock.transform", &[("name", &layer.name)])),
                )
                .child(stepper(
                    "tr-w",
                    format!("Lebar: {:.0}%  (X {:.0}%)", tr.w * 100.0, tr.x * 100.0),
                    Box::new(|x| x.w = (x.w - 0.05).clamp(0.1, 1.0)),
                    Box::new(|x| x.w = (x.w + 0.05).clamp(0.1, 1.0)),
                    cx,
                ))
                .child(stepper(
                    "tr-h",
                    format!("Tinggi: {:.0}% (Y {:.0}%)", tr.h * 100.0, tr.y * 100.0),
                    Box::new(|x| x.h = (x.h - 0.05).clamp(0.1, 1.0)),
                    Box::new(|x| x.h = (x.h + 0.05).clamp(0.1, 1.0)),
                    cx,
                ))
                .child(stepper(
                    "tr-crop",
                    format!("Crop L/R: {:.0}%", tr.crop_left * 100.0),
                    Box::new(|x| {
                        x.crop_left = (x.crop_left - 0.04).clamp(0.0, 0.45);
                        x.crop_right = x.crop_left;
                    }),
                    Box::new(|x| {
                        x.crop_left = (x.crop_left + 0.04).clamp(0.0, 0.45);
                        x.crop_right = x.crop_left;
                    }),
                    cx,
                ))
                .child(stepper(
                    "tr-op",
                    format!("Opasitas: {:.0}% • Sudut {:.0}px", tr.opacity * 100.0, tr.corner_radius),
                    Box::new(|x| x.opacity = (x.opacity - 0.1).clamp(0.1, 1.0)),
                    Box::new(|x| x.opacity = (x.opacity + 0.1).clamp(0.1, 1.0)),
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "edit-flip-h",
                                t,
                                icons::FLIP_HORIZONTAL,
                                "Flip H",
                                tr.flip_h,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut nxt = tr_fh.clone();
                                nxt.flip_h = !nxt.flip_h;
                                this.edit_layer_transform(&sid_fh, &lid_fh, is_port, nxt);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "edit-flip-v",
                                t,
                                icons::FLIP_VERTICAL,
                                "Flip V",
                                tr.flip_v,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut nxt = tr_fv.clone();
                                nxt.flip_v = !nxt.flip_v;
                                this.edit_layer_transform(&sid_fv, &lid_fv, is_port, nxt);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "edit-rot90",
                                t,
                                icons::ARROWS_COUNTER_CLOCKWISE,
                                format!("{:.0}°", tr.rotation_deg),
                                tr.rotation_deg.abs() > 0.1,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut nxt = tr_rot.clone();
                                nxt.rotation_deg = (nxt.rotation_deg + 90.0) % 360.0;
                                this.edit_layer_transform(&sid_rot, &lid_rot, is_port, nxt);
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button("edit-preset-full", t, "Full Layar", false, t.accent2)
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.edit_layer_transform(
                                        &sid_full,
                                        &lid_full,
                                        is_port,
                                        LayerTransform::full_canvas(),
                                    );
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("edit-preset-pip", t, "Sudut PiP", false, t.accent2)
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.edit_layer_transform(
                                        &sid_pip,
                                        &lid_pip,
                                        is_port,
                                        LayerTransform::pip_bottom_right(),
                                    );
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "edit-lock",
                                t,
                                icons::LOCK,
                                if tr.locked { "Terkunci" } else { "Kunci" },
                                tr.locked,
                                t.warn,
                            )
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = tr_lock.clone();
                                next.locked = !next.locked;
                                this.edit_layer_transform(&sid_lock, &lid_lock, is_port, next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "edit-vis-cycle",
                                t,
                                Self::visibility_meta(vis, t).0,
                                true,
                                Self::visibility_meta(vis, t).1,
                            )
                            .flex_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.set_layer_visibility(
                                    &sid_vis,
                                    &lid_vis,
                                    Self::next_visibility(vis),
                                );
                                cx.notify();
                            })),
                        ),
                ),
        );

        // Source-specific properties editor (Text, Image, MediaVideo, Webcam)
        let sid_s = sid.clone();
        let lid_s = lid.clone();
        match &layer.source_kind {
            SourceKind::Text {
                content,
                font_size,
                color,
                bg_color,
            } => {
                let k = format!("src.txt.{lid}");
                let k2 = k.clone();
                let fs_val = *font_size;
                let col_val = *color;
                let bg_val = *bg_color;
                wrap = wrap.child(
                    studio_card(t, Some(t.accent2))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.accent2).child("Sumber Teks"))
                        .child(render_text_input("edit-src-txt", &k, "Isi teks...", content, false, self, t, cx))
                        .child(
                            pill_button("edit-src-txt-save", t, "Terapkan Teks", true, t.accent2).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let txt = this.inputs.value(&k2, "");
                                    this.controller.update_layer_source(
                                        &sid_s,
                                        &lid_s,
                                        SourceKind::Text {
                                            content: txt,
                                            font_size: fs_val,
                                            color: col_val,
                                            bg_color: bg_val,
                                        },
                                        None,
                                    );
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            }
            SourceKind::Image { path } => {
                let k = format!("src.img.{lid}");
                let k2 = k.clone();
                wrap = wrap.child(
                    studio_card(t, Some(t.accent2))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.accent2).child("File Gambar"))
                        .child(render_text_input("edit-src-img", &k, "Path .png / .jpg...", path, false, self, t, cx))
                        .child(
                            pill_button("edit-src-img-save", t, "Muat Gambar", true, t.accent2).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    let p = this.inputs.value(&k2, "");
                                    this.controller.update_layer_source(&sid_s, &lid_s, SourceKind::Image { path: p }, None);
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            }
            SourceKind::MediaVideo {
                path,
                looping,
                playing,
            } => {
                let k = format!("src.vid.{lid}");
                let k2 = k.clone();
                let cur_loop = *looping;
                let cur_play = *playing;
                let p_clone = path.clone();
                let sid_l = sid.clone();
                let lid_l = lid.clone();
                wrap = wrap.child(
                    studio_card(t, Some(t.accent2))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.accent2).child("Sumber Video / Media"))
                        .child(render_text_input("edit-src-vid", &k, "Path .mp4 / .mkv / .webm...", path, false, self, t, cx))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_1()
                                .child(
                                    pill_button("edit-vid-save", t, "Putar", true, t.accent2)
                                        .flex_1()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let p = this.inputs.value(&k2, "");
                                            this.controller.update_layer_source(
                                                &sid_s,
                                                &lid_s,
                                                SourceKind::MediaVideo {
                                                    path: p,
                                                    looping: cur_loop,
                                                    playing: true,
                                                },
                                                None,
                                            );
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    pill_button("edit-vid-loop", t, if cur_loop { "Loop ON" } else { "Loop OFF" }, cur_loop, t.ok)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.controller.update_layer_source(
                                                &sid_l,
                                                &lid_l,
                                                SourceKind::MediaVideo {
                                                    path: p_clone.clone(),
                                                    looping: !cur_loop,
                                                    playing: cur_play,
                                                },
                                                None,
                                            );
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
            }
            SourceKind::Webcam {
                device_index,
                device_name,
            } => {
                let webcams = self.controller.webcams();
                let cur_idx = *device_index;
                let cur_name = device_name.clone();
                wrap = wrap.child(
                    studio_card(t, Some(t.accent2))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.accent2).child(format!("Kamera: {cur_name}")))
                        .child(
                            pill_button("edit-cam-cyc", t, "Ganti Perangkat Webcam", false, t.accent2).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    if !webcams.is_empty() {
                                        let next_i = webcams
                                            .iter()
                                            .position(|w| w.index == cur_idx)
                                            .map(|i| (i + 1) % webcams.len())
                                            .unwrap_or(0);
                                        let cam = &webcams[next_i];
                                        this.controller.update_layer_source(
                                            &sid_s,
                                            &lid_s,
                                            SourceKind::Webcam {
                                                device_index: cam.index,
                                                device_name: cam.name.clone(),
                                            },
                                            None,
                                        );
                                    }
                                    cx.notify();
                                }),
                            ),
                        ),
                );
            }
            _ => {}
        }

        // GPU Shader Filters, Chroma Key, Webcam Enhance & Privacy Blur
        let f_ck = flt.chroma_key_enabled;
        let f_enh = flt.enhance.enabled;
        let f_priv = flt.privacy_blur.enabled;
        let lut_lbl = match flt.enhance.lut_preset {
            1 => "Cinematic",
            2 => "Anime Pastel",
            3 => "Warm Vlogger",
            4 => "Crisp Cool",
            _ => "Netral",
        };
        let sid_f1 = sid.clone();
        let lid_f1 = lid.clone();
        let flt1 = flt.clone();
        let sid_f2 = sid.clone();
        let lid_f2 = lid.clone();
        let flt2 = flt.clone();
        let sid_f3 = sid.clone();
        let lid_f3 = lid.clone();
        let flt3 = flt.clone();
        let sid_f4 = sid.clone();
        let lid_f4 = lid.clone();
        let flt4 = flt.clone();
        let sid_f5 = sid.clone();
        let lid_f5 = lid.clone();
        let flt5 = flt.clone();

        wrap = wrap.child(
            studio_card(t, Some(t.ok))
                .child(div().text_size(px(11.5)).font_weight(FontWeight::BOLD).text_color(t.ok).child(self.i18n.tr("dock.gpu_filters")))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button("flt-chroma", t, if f_ck { "Green Screen ON" } else { "Chroma Key" }, f_ck, t.ok)
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut nxt = flt1.clone();
                                    nxt.chroma_key_enabled = !nxt.chroma_key_enabled;
                                    this.controller.update_layer_filter(&sid_f1, &lid_f1, nxt);
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("flt-priv", t, if f_priv { "Blur Sensor ON" } else { "Sensor Area" }, f_priv, t.warn)
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut nxt = flt2.clone();
                                    nxt.privacy_blur.enabled = !nxt.privacy_blur.enabled;
                                    this.controller.update_layer_filter(&sid_f2, &lid_f2, nxt);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button("flt-enh", t, if f_enh { "Beautify ON" } else { "Enhance Cam" }, f_enh, t.accent2)
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut nxt = flt3.clone();
                                    nxt.enhance.enabled = !nxt.enhance.enabled;
                                    if nxt.enhance.enabled && nxt.enhance.skin_smooth < 0.01 {
                                        nxt.enhance.skin_smooth = 0.35;
                                        nxt.enhance.sharpen = 0.25;
                                    }
                                    this.controller.update_layer_filter(&sid_f3, &lid_f3, nxt);
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("flt-lut", t, format!("LUT: {lut_lbl}"), flt.enhance.lut_preset > 0, t.accent)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut nxt = flt4.clone();
                                    nxt.enhance.enabled = true;
                                    nxt.enhance.lut_preset = (nxt.enhance.lut_preset + 1) % 5;
                                    this.controller.update_layer_filter(&sid_f4, &lid_f4, nxt);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    pill_button("flt-bokeh", t, if flt.enhance.bg_blur_strength > 0.05 { "Bokeh Portrait ON" } else { "Bokeh Latar" }, flt.enhance.bg_blur_strength > 0.05, t.accent2)
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut nxt = flt5.clone();
                            nxt.enhance.enabled = true;
                            nxt.enhance.bg_blur_strength = if nxt.enhance.bg_blur_strength > 0.05 { 0.0 } else { 0.6 };
                            this.controller.update_layer_filter(&sid_f5, &lid_f5, nxt);
                            cx.notify();
                        })),
                ),
        );

        wrap
    }

    fn render_dock_stream(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let caps = self.controller.capabilities();
        let cfg = self.controller.config();
        let scfg = self.controller.stream_config();
        let rcfg = self.controller.replay_config();
        let can_rm = scfg.targets.len() > 1;
        let encoders = caps.available_encoders.clone();

        let out_card = studio_card(t, Some(t.accent))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(12.0))
                    .text_color(t.accent)
                    .child("Output & Encoder"),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("dock-enc", t, cfg.encoder.display_name(), true, t.accent)
                            .flex_1()
                            .truncate()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !encoders.is_empty() {
                                    let mut next_cfg = this.controller.config();
                                    let idx = encoders
                                        .iter()
                                        .position(|e| *e == next_cfg.encoder)
                                        .map(|i| (i + 1) % encoders.len())
                                        .unwrap_or(0);
                                    next_cfg.encoder = encoders[idx];
                                    this.apply_recording_config(next_cfg);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("dock-rc", t, cfg.rate_control.display_name(), true, t.accent2)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.rate_control = match next.rate_control {
                                    RateControlMode::Vbr => RateControlMode::Cbr,
                                    RateControlMode::Cbr => RateControlMode::Cqp,
                                    RateControlMode::Cqp => RateControlMode::Vbr,
                                };
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("dock-fps30", t, "30 FPS", cfg.fps == 30, t.accent)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.fps = 30;
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("dock-fps60", t, "60 FPS", cfg.fps == 60, t.accent)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.fps = 60;
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button(
                            "dock-cont",
                            t,
                            if cfg.container == OutputContainer::Mkv { "MKV" } else { "MP4" },
                            true,
                            t.accent2,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut next = this.controller.config();
                            next.container = match next.container {
                                OutputContainer::Mkv => OutputContainer::Mp4,
                                OutputContainer::Mp4 => OutputContainer::Mkv,
                            };
                            this.apply_recording_config(next);
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button("dock-automp4", t, "AutoMP4", cfg.auto_remux_mkv, t.ok)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.auto_remux_mkv = !next.auto_remux_mkv;
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                    ),
            );

        let mut list = div().w_full().flex().flex_col().gap_2().child(out_card);
        let mut tgt_card = studio_card(t, Some(t.accent2))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(12.0))
                            .text_color(t.accent2)
                            .child("Free Native Multistream"),
                    )
                    .child(
                        pill_icon_button("stream-add-tgt", t, icons::PLUS, "Target", false, t.ok)
                            .px_2()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let idx = this.controller.stream_config().targets.len() + 1;
                                if let Err(err) = this.controller.add_stream_target(
                                    format!("Custom RTMP {idx}"),
                                    "Custom".to_string(),
                                    StreamProtocol::Rtmp,
                                    "rtmp://live.example.com/app".to_string(),
                                    StreamCanvasTarget::Primary16x9,
                                ) {
                                    this.status_toast = Some((false, err.to_string()));
                                }
                                cx.notify();
                            })),
                    ),
            );

        for (idx, tgt) in scfg.targets.iter().enumerate() {
            let tid_tog = tgt.id.clone();
            let tid_pro = tgt.id.clone();
            let tid_can = tgt.id.clone();
            let tid_sav = tgt.id.clone();
            let tid_del = tgt.id.clone();
            let url_key = format!("tgt.url.{}", tgt.id);
            let key_key = format!("tgt.key.{}", tgt.id);
            let url_key_s = url_key.clone();
            let key_key_s = key_key.clone();
            let orig_url = tgt.ingest_url.clone();
            let orig_key = tgt.stream_key.clone();

            tgt_card = tgt_card.child(
                div()
                    .w_full()
                    .p_2()
                    .bg(t.bg_panel)
                    .border(t.border_w)
                    .border_color(t.border)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(11.5))
                                    .text_color(t.text)
                                    .child(tgt.name.clone()),
                            )
                            .when(can_rm, |el| {
                                let rm_armed = self
                                    .is_armed(&ArmedAction::DeleteStreamTarget(tgt.id.clone()));
                                el.child(
                                    with_tooltip(
                                        pill_icon_button(
                                            SharedString::from(format!("stream-rm-{idx}")),
                                            t,
                                            icons::TRASH,
                                            if rm_armed { "Yakin?" } else { "" },
                                            rm_armed,
                                            t.danger,
                                        )
                                        .px_1()
                                        .py_0p5(),
                                        "Hapus target stream ini",
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.arm_or_confirm(
                                            ArmedAction::DeleteStreamTarget(tid_del.clone()),
                                            "Klik hapus sekali lagi dalam 3.5d untuk menghapus target stream ini",
                                        ) {
                                            match this.controller.remove_stream_target(&tid_del) {
                                                Ok(()) => {
                                                    this.status_toast =
                                                        Some((true, "Target stream dihapus".into()));
                                                }
                                                Err(err) => {
                                                    this.status_toast =
                                                        Some((false, err.to_string()));
                                                }
                                            }
                                        }
                                        cx.notify();
                                    })),
                                )
                            })
                            .child(
                                pill_button(
                                    SharedString::from(format!("stream-tgt-{idx}")),
                                    t,
                                    if tgt.enabled { "Aktif" } else { "Mati" },
                                    tgt.enabled,
                                    t.ok,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = this.controller.stream_config();
                                    if let Some(item) =
                                        next.targets.iter_mut().find(|x| x.id == tid_tog)
                                    {
                                        item.enabled = !item.enabled;
                                    }
                                    this.apply_stream_config(next);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(render_text_input(
                        SharedString::from(format!("tgt-url-inp-{idx}")),
                        &url_key,
                        "Ingest URL...",
                        &tgt.ingest_url,
                        false,
                        self,
                        t,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(div().flex_1().min_w_0().child(render_text_input(
                                SharedString::from(format!("tgt-key-inp-{idx}")),
                                &key_key,
                                "Stream Key (rahasia)...",
                                &tgt.stream_key,
                                true,
                                self,
                                t,
                                cx,
                            )))
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        SharedString::from(format!("tgt-save-{idx}")),
                                        t,
                                        icons::CHECK,
                                        "",
                                        true,
                                        t.ok,
                                    )
                                    .px_1p5(),
                                    "Simpan URL & Stream Key target ini",
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let u = this.inputs.value(&url_key_s, &orig_url);
                                    let k = this.inputs.value(&key_key_s, &orig_key);
                                    let mut next = this.controller.stream_config();
                                    if let Some(item) =
                                        next.targets.iter_mut().find(|x| x.id == tid_sav)
                                    {
                                        item.ingest_url = u;
                                        item.stream_key = k;
                                    }
                                    if let Err(err) = this.controller.update_stream_config(next) {
                                        this.status_toast = Some((false, err.to_string()));
                                    } else {
                                        this.status_toast =
                                            Some((true, "Target stream disimpan".to_string()));
                                    }
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button(
                                    SharedString::from(format!("tgt-proto-{idx}")),
                                    t,
                                    tgt.protocol.display_name(),
                                    false,
                                    t.accent2,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = this.controller.stream_config();
                                    if let Some(item) =
                                        next.targets.iter_mut().find(|x| x.id == tid_pro)
                                    {
                                        item.protocol = match item.protocol {
                                            StreamProtocol::Rtmp => StreamProtocol::Rtmps,
                                            StreamProtocol::Rtmps => StreamProtocol::Srt,
                                            StreamProtocol::Srt => StreamProtocol::Whip,
                                            StreamProtocol::Whip => StreamProtocol::Rtmp,
                                        };
                                    }
                                    this.apply_stream_config(next);
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_button(
                                    SharedString::from(format!("tgt-canv-{idx}")),
                                    t,
                                    match tgt.canvas_target {
                                        StreamCanvasTarget::Primary16x9 => "16:9",
                                        StreamCanvasTarget::Portrait9x16 => "9:16",
                                    },
                                    true,
                                    t.accent,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = this.controller.stream_config();
                                    if let Some(item) =
                                        next.targets.iter_mut().find(|x| x.id == tid_can)
                                    {
                                        item.canvas_target = match item.canvas_target {
                                            StreamCanvasTarget::Primary16x9 => {
                                                StreamCanvasTarget::Portrait9x16
                                            }
                                            StreamCanvasTarget::Portrait9x16 => {
                                                StreamCanvasTarget::Primary16x9
                                            }
                                        };
                                    }
                                    this.apply_stream_config(next);
                                    cx.notify();
                                })),
                            ),
                    ),
            );
        }

        let mut delay_row = div().flex().flex_row().items_center().gap_1().child(
            div()
                .text_size(px(10.5))
                .text_color(t.muted)
                .child("Delay:"),
        );
        for d in [0u32, 15, 30, 60] {
            delay_row = delay_row.child(
                pill_button(
                    SharedString::from(format!("stream-dly-{d}")),
                    t,
                    format!("{d}s"),
                    scfg.stream_delay_secs == d,
                    t.warn,
                )
                .flex_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut next = this.controller.stream_config();
                    next.stream_delay_secs = d;
                    this.apply_stream_config(next);
                    cx.notify();
                })),
            );
        }

        let st_stats = self.controller.stream_stats();
        let max_br_label = if scfg.max_bitrate_kbps == 0 {
            "Max: Auto".to_string()
        } else {
            format!("Max: {}k", scfg.max_bitrate_kbps)
        };
        let min_br_label = format!("Min: {}k", scfg.min_bitrate_kbps);
        let size_label = format!("Size: {}", scfg.stream_output_size.label());
        let active_out_label = if st_stats.active_output_width > 0 && st_stats.active_output_height > 0 {
            format!(
                "Aktif: {} kbps • {}x{}{}",
                st_stats.active_bitrate_kbps,
                st_stats.active_output_width,
                st_stats.active_output_height,
                if st_stats.auto_scaled_down { " (Auto-Skala)" } else { "" }
            )
        } else if !scfg.dynamic_bitrate && !scfg.auto_stream_size {
            "Mode Manual (Auto Bitrate & Auto Size OFF)".to_string()
        } else {
            format!(
                "Target: {} • Min {}k",
                scfg.stream_output_size.label(),
                scfg.min_bitrate_kbps
            )
        };

        tgt_card = tgt_card
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button(
                            "stream-dynbit",
                            t,
                            if scfg.dynamic_bitrate { "Auto Bitrate: ON" } else { "Auto Bitrate: OFF" },
                            scfg.dynamic_bitrate,
                            t.accent,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut next = this.controller.stream_config();
                            next.dynamic_bitrate = !next.dynamic_bitrate;
                            let state = if next.dynamic_bitrate { "ON" } else { "OFF (Manual)" };
                            this.apply_stream_config(next);
                            this.status_toast = Some((true, format!("Auto Bitrate: {state}")));
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button(
                            "stream-autosize",
                            t,
                            if scfg.auto_stream_size { "Auto Size: ON" } else { "Auto Size: OFF" },
                            scfg.auto_stream_size,
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut next = this.controller.stream_config();
                            next.auto_stream_size = !next.auto_stream_size;
                            let state = if next.auto_stream_size { "ON" } else { "OFF (Manual)" };
                            this.apply_stream_config(next);
                            this.status_toast = Some((true, format!("Auto Size Stream: {state}")));
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("stream-out-size", t, size_label, scfg.stream_output_size != StreamOutputSize::MatchCanvas, t.accent)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.stream_output_size = next.stream_output_size.cycle();
                                let lbl = next.stream_output_size.label();
                                this.apply_stream_config(next);
                                this.status_toast = Some((true, format!("Resolusi Stream: {lbl}")));
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("stream-autorecon", t, "Auto-Reconnect", scfg.auto_reconnect, t.ok)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.auto_reconnect = !next.auto_reconnect;
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("stream-max-br", t, max_br_label, scfg.max_bitrate_kbps > 0, t.accent2)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.max_bitrate_kbps = match next.max_bitrate_kbps {
                                    0 => 2500,
                                    2500 => 4500,
                                    4500 => 6000,
                                    6000 => 8000,
                                    _ => 0,
                                };
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("stream-min-br", t, min_br_label, false, t.muted)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.min_bitrate_kbps = match next.min_bitrate_kbps {
                                    1000 => 1500,
                                    1500 => 2500,
                                    _ => 1000,
                                };
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(10.0))
                    .text_color(if st_stats.auto_scaled_down { t.warn } else { t.muted })
                    .child(active_out_label),
            )
            .child(delay_row);

        let mut dur_row = div().flex().flex_row().gap_1();
        for secs in [15u32, 30, 60, 120] {
            dur_row = dur_row.child(
                pill_button(
                    SharedString::from(format!("replay-dur-{secs}")),
                    t,
                    format!("{secs}s"),
                    rcfg.duration_secs == secs,
                    t.warn,
                )
                .flex_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut next = this.controller.replay_config();
                    next.duration_secs = secs;
                    this.controller.update_replay_config(next);
                    cx.notify();
                })),
            );
        }

        list = list.child(tgt_card).child(
            studio_card(t, Some(t.warn))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.5))
                        .text_color(t.warn)
                        .child("RAM Replay Buffer (Klip Cepat)"),
                )
                .child(dur_row),
        );
        list
    }

    fn render_dock_audio(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let channels = self.controller.audio_channels();
        let master = self.controller.master_bus();
        let hk = self.controller.hotkeys();
        let cfg = self.controller.config();
        let cur = channels
            .iter()
            .find(|c| c.id == self.selected_audio_channel_id)
            .or_else(|| channels.first());

        let mut list = div().w_full().flex().flex_col().gap_2();
        let echo_risk = self.controller.has_echo_risk();
        let (lb_rec, lb_play, lb_prog, lb_peak) = self.controller.mic_loopback_status();
        let lb_label = format_dock_mic_label(
            lb_rec,
            lb_play,
            lb_prog,
            lb_peak,
            self.controller.mic_loopback_outcome(),
        );
        list = list.child(
            studio_card(t, Some(if echo_risk { t.warn } else { t.accent2 }))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    "audio-auto-balance",
                                    t,
                                    icons::SLIDERS,
                                    "Auto-Balance",
                                    true,
                                    t.ok,
                                )
                                .flex_1(),
                                "Atur suara seimbang otomatis: RNNoise + Comp + Auto-Ducking + Monitor OFF",
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let msg = this.controller.apply_beginner_audio_balance();
                                this.trigger_sakuga_fx(SakugaFxKind::Zubaan);
                                this.status_toast = Some((true, msg));
                                cx.notify();
                            })),
                        )
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    "audio-mic-loopback",
                                    t,
                                    icons::WAVEFORM,
                                    lb_label,
                                    lb_rec || lb_play,
                                    t.accent2,
                                )
                                .flex_1(),
                                "Rekam mic 4 detik lalu putar balik lokal (aman dari bocor ke stream)",
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let (r, p, _, _) = this.controller.mic_loopback_status();
                                if r || p {
                                    this.controller.stop_mic_loopback_test();
                                    this.status_toast =
                                        Some((true, "Tes mic lokal dihentikan.".to_string()));
                                } else {
                                    this.controller.start_mic_loopback_test(4);
                                    this.status_toast = Some((
                                        true,
                                        "Merekam mic 4 detik — silakan bicara lalu dengarkan putar balik lokal...".to_string(),
                                    ));
                                }
                                cx.notify();
                            })),
                        ),
                )
                .when(echo_risk, |el| {
                    el.child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1()
                            .bg(ThemeTokens::tint(t.warn, 0.14))
                            .border(px(1.0))
                            .border_color(t.warn)
                            .rounded(px(t.radius_btn))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(ph_icon(icons::WARNING, 12.5, t.warn))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.warn)
                                    .child("Risiko Gema: Monitor Mic aktif ke speaker — klik Auto-Balance."),
                            ),
                    )
                }),
        );
        let mut ch_row = div().flex().flex_row().flex_wrap().gap_1();
        for (idx, c) in channels.iter().enumerate() {
            let cid = c.id.clone();
            ch_row = ch_row.child(
                pill_button(
                    SharedString::from(format!("dock-aud-sel-{idx}")),
                    t,
                    c.label.clone(),
                    self.selected_audio_channel_id == c.id,
                    t.ok,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_audio_channel_id = cid.clone();
                    cx.notify();
                })),
            );
        }

        if let Some(ch) = cur {
            let dsp = ch.dsp.clone();
            let cid1 = ch.id.clone();
            let cid2 = ch.id.clone();
            let cid3 = ch.id.clone();
            let cid4 = ch.id.clone();
            let cid5 = ch.id.clone();
            let cid6 = ch.id.clone();
            let cid7 = ch.id.clone();
            let cid8 = ch.id.clone();
            let cid9 = ch.id.clone();
            let cid10 = ch.id.clone();
            let cid_trk = ch.id.clone();
            let d1 = dsp.clone();
            let d2 = dsp.clone();
            let d3 = dsp.clone();
            let d4 = dsp.clone();
            let d5 = dsp.clone();
            let d6 = dsp.clone();
            let d7 = dsp.clone();
            let d8 = dsp.clone();
            let d9 = dsp.clone();
            let d10 = dsp.clone();
            let d_trk = dsp.clone();

            let mut vod_row = div().flex().flex_row().gap_1();
            for ti in 0..6 {
                let on = dsp.tracks[ti];
                let d_t = d_trk.clone();
                let cid_t = cid_trk.clone();
                vod_row = vod_row.child(
                    pill_button(
                        SharedString::from(format!("aud-trk-{ti}")),
                        t,
                        format!("T{}", ti + 1),
                        on,
                        t.accent2,
                    )
                    .flex_1()
                    .px_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = d_t.clone();
                        next.tracks[ti] = !next.tracks[ti];
                        this.controller.set_channel_dsp(&cid_t, next);
                        cx.notify();
                    })),
                );
            }

            let mut rec_trk_row = div().flex().flex_row().gap_1().child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child("Rekam:"),
            );
            for ti in 0..6 {
                let active = cfg.audio_tracks.contains(&ti);
                rec_trk_row = rec_trk_row.child(
                    pill_button(
                        SharedString::from(format!("rec-trk-{ti}")),
                        t,
                        format!("T{}", ti + 1),
                        active,
                        t.ok,
                    )
                    .flex_1()
                    .px_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = this.controller.config();
                        if let Some(pos) = next.audio_tracks.iter().position(|x| *x == ti) {
                            if next.audio_tracks.len() > 1 {
                                next.audio_tracks.remove(pos);
                            }
                        } else {
                            next.audio_tracks.push(ti);
                            next.audio_tracks.sort_unstable();
                        }
                        this.apply_recording_config(next);
                        cx.notify();
                    })),
                );
            }

            list = list.child(
                studio_card(t, Some(t.ok))
                    .child(ch_row)
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(format!("Broadcast DSP — {}", ch.label)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button("dsp-rnnoise", t, "RNNoise", dsp.noise_suppression, t.ok)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d1.clone();
                                        next.noise_suppression = !next.noise_suppression;
                                        this.controller.set_channel_dsp(&cid1, next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button("dsp-gate", t, "Gate", dsp.noise_gate_enabled, t.accent)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d2.clone();
                                        next.noise_gate_enabled = !next.noise_gate_enabled;
                                        this.controller.set_channel_dsp(&cid2, next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button("dsp-comp", t, "Comp", dsp.compressor_enabled, t.accent2)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d3.clone();
                                        next.compressor_enabled = !next.compressor_enabled;
                                        this.controller.set_channel_dsp(&cid3, next);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button("dsp-mon", t, "Monitor", dsp.monitor_enabled, t.warn)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d4.clone();
                                        next.monitor_enabled = !next.monitor_enabled;
                                        this.controller.set_channel_dsp(&cid4, next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button(
                                    "dsp-sync",
                                    t,
                                    format!("Sync {}ms", dsp.sync_offset_ms),
                                    dsp.sync_offset_ms != 0,
                                    t.accent,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = d5.clone();
                                    next.sync_offset_ms = match next.sync_offset_ms {
                                        0 => 50,
                                        50 => 100,
                                        100 => -50,
                                        _ => 0,
                                    };
                                    this.controller.set_channel_dsp(&cid5, next);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button(
                                    "dsp-eq-warm",
                                    t,
                                    format!("EQ Warm ({:+.0}dB)", dsp.eq_low_db),
                                    dsp.eq_low_db > 0.5,
                                    t.accent2,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = d6.clone();
                                    if next.eq_low_db > 0.5 {
                                        next.eq_low_db = 0.0;
                                        next.eq_high_db = 0.0;
                                    } else {
                                        next.eq_low_db = 3.0;
                                        next.eq_high_db = 2.0;
                                    }
                                    this.controller.set_channel_dsp(&cid6, next);
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_button(
                                    "dsp-enh-pres",
                                    t,
                                    format!("Preset: {}", dsp.enhance.preset),
                                    dsp.enhance.preset != "Neutral",
                                    t.ok,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = d7.clone();
                                    next.enhance.preset = match next.enhance.preset.as_str() {
                                        "Neutral" => "Podcast".to_string(),
                                        "Podcast" => "Broadcast".to_string(),
                                        "Broadcast" => "Crisp Commentary".to_string(),
                                        "Crisp Commentary" => "Warm Radio".to_string(),
                                        _ => "Neutral".to_string(),
                                    };
                                    this.controller.set_channel_dsp(&cid7, next);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button("dsp-deess", t, "De-Esser", dsp.enhance.deesser_enabled, t.accent)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d8.clone();
                                        next.enhance.deesser_enabled = !next.enhance.deesser_enabled;
                                        this.controller.set_channel_dsp(&cid8, next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button("dsp-duck", t, "Auto-Duck", dsp.enhance.auto_duck_enabled, t.warn)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut next = d9.clone();
                                        next.enhance.auto_duck_enabled = !next.enhance.auto_duck_enabled;
                                        this.controller.set_channel_dsp(&cid9, next);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button(
                                    "dsp-pitch",
                                    t,
                                    format!("Pitch {:+.0}", dsp.enhance.pitch_semitones),
                                    dsp.enhance.pitch_semitones.abs() > 0.1,
                                    t.accent2,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut next = d10.clone();
                                    next.enhance.pitch_semitones = match next.enhance.pitch_semitones as i32 {
                                        0 => 3,
                                        3 => -3,
                                        _ => 0,
                                    } as f32;
                                    this.controller.set_channel_dsp(&cid10, next);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(div().h(px(1.0)).w_full().bg(t.border))
                    .child(div().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(t.accent2).child("6-Track VOD Routing Matrix (OBS Tracks)"))
                    .child(vod_row)
                    .child(rec_trk_row),
            );
        }

        let hk_presets = [None, Some(0x70), Some(0x71), Some(0x72), Some(0x73), Some(0x78), Some(0x79)];
        let hk1 = hk.clone();
        let hk2 = hk.clone();
        let hk3 = hk.clone();
        let hk4 = hk.clone();

        list = list
            .child(
                studio_card(t, Some(t.accent2))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.5))
                            .text_color(t.accent2)
                            .child("Master Bus Protection"),
                    )
                    .child(
                        pill_button(
                            "master-lim-toggle",
                            t,
                            format!(
                                "Ceiling Limiter ({:.1} dB) • Target {:.0} LUFS",
                                master.ceiling_db, master.target_lufs
                            ),
                            master.limiter_enabled,
                            t.ok,
                        )
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut next = this.controller.master_bus();
                            next.limiter_enabled = !next.limiter_enabled;
                            this.controller.set_master_bus(next);
                            cx.notify();
                        })),
                    ),
            )
            .child(
                studio_card(t, Some(t.accent))
                    .child(div().font_weight(FontWeight::BOLD).text_size(px(11.5)).text_color(t.accent).child("Global Hotkeys (Klik untuk Ganti)"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button(
                                    "hk-rec",
                                    t,
                                    format!("Rekam: {}", Self::vk_label(hk.toggle_record_vk)),
                                    hk.toggle_record_vk.is_some(),
                                    t.accent,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut n = hk1.clone();
                                    n.toggle_record_vk = Self::next_vk_cycle(n.toggle_record_vk, &hk_presets);
                                    this.controller.update_hotkeys(n);
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_button(
                                    "hk-stream",
                                    t,
                                    format!("Live: {}", Self::vk_label(hk.toggle_stream_vk)),
                                    hk.toggle_stream_vk.is_some(),
                                    t.ok,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut n = hk2.clone();
                                    n.toggle_stream_vk = Self::next_vk_cycle(n.toggle_stream_vk, &hk_presets);
                                    this.controller.update_hotkeys(n);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button(
                                    "hk-priv",
                                    t,
                                    format!("Privasi: {}", Self::vk_label(hk.privacy_shield_vk)),
                                    hk.privacy_shield_vk.is_some(),
                                    t.danger,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut n = hk3.clone();
                                    n.privacy_shield_vk = Self::next_vk_cycle(n.privacy_shield_vk, &hk_presets);
                                    this.controller.update_hotkeys(n);
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_button(
                                    "hk-studio",
                                    t,
                                    format!("Transisi: {}", Self::vk_label(hk.studio_transition_vk)),
                                    hk.studio_transition_vk.is_some(),
                                    t.accent2,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut n = hk4.clone();
                                    n.studio_transition_vk = Self::next_vk_cycle(n.studio_transition_vk, &hk_presets);
                                    this.controller.update_hotkeys(n);
                                    cx.notify();
                                })),
                            ),
                    ),
            );
        list
    }

    fn render_dock_plugins(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        let plugins = self.controller.plugins();
        let catalog = self.controller.plugin_catalog();

        if let Some(ref pid) = self.active_plugin_tab {
            let items = self.controller.render_plugin_ui(pid);
            let pid_own = pid.clone();
            let panel = div()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    pill_button("plug-back", t, "<- Daftar Plugin", false, t.accent).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.active_plugin_tab = None;
                            cx.notify();
                        }),
                    ),
                );
            let mut ui_card = studio_card(t, Some(t.accent));
            for (idx, item) in items.into_iter().enumerate() {
                match item {
                    PluginUiItem::Heading(h) => {
                        ui_card = ui_card.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(12.5))
                                .text_color(t.accent)
                                .child(h),
                        );
                    }
                    PluginUiItem::Label(l) => {
                        ui_card = ui_card.child(div().text_size(px(11.0)).text_color(t.text).child(l));
                    }
                    PluginUiItem::KeyValue { key, value } => {
                        ui_card = ui_card.child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .child(div().text_size(px(10.5)).text_color(t.muted).child(key))
                                .child(div().text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(t.text).child(value)),
                        );
                    }
                    PluginUiItem::Button { action_id, label } => {
                        let p_c = pid_own.clone();
                        ui_card = ui_card.child(
                            pill_button(
                                SharedString::from(format!("pui-btn-{idx}")),
                                t,
                                label,
                                false,
                                t.accent2,
                            )
                            .w_full()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.dispatch_plugin_action(&p_c, &action_id, "");
                                cx.notify();
                            })),
                        );
                    }
                    PluginUiItem::Toggle { key, label, value } => {
                        let p_c = pid_own.clone();
                        ui_card = ui_card.child(
                            pill_button(
                                SharedString::from(format!("pui-tog-{idx}")),
                                t,
                                label,
                                value,
                                t.ok,
                            )
                            .w_full()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.dispatch_plugin_toggle(&p_c, &key, !value);
                                cx.notify();
                            })),
                        );
                    }
                    PluginUiItem::TextInputAction {
                        action_id,
                        placeholder,
                        button_label,
                    } => {
                        let p_c = pid_own.clone();
                        let ikey = format!("pui.{}.{idx}", pid_own);
                        let ikey2 = ikey.clone();
                        ui_card = ui_card.child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_1()
                                .child(div().flex_1().min_w_0().child(render_text_input(
                                    SharedString::from(format!("pui-inp-{idx}")),
                                    &ikey,
                                    &placeholder,
                                    "",
                                    false,
                                    self,
                                    t,
                                    cx,
                                )))
                                .child(
                                    pill_button(
                                        SharedString::from(format!("pui-act-{idx}")),
                                        t,
                                        button_label,
                                        true,
                                        t.accent,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let payload = this.inputs.value(&ikey2, "");
                                        this.controller
                                            .dispatch_plugin_action(&p_c, &action_id, &payload);
                                        cx.notify();
                                    })),
                                ),
                        );
                    }
                    PluginUiItem::Separator => {
                        ui_card = ui_card.child(div().h(px(1.0)).w_full().bg(t.border));
                    }
                }
            }
            return panel.child(ui_card);
        }

        let mut wrap = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1p5()
                    .child(
                        pill_icon_button(
                            "plug-reload-all",
                            t,
                            icons::ARROWS_CLOCKWISE,
                            "Reload",
                            false,
                            t.accent,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.reload_plugins();
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            "plug-open-dir",
                            t,
                            icons::FOLDER_OPEN,
                            "Folder",
                            false,
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, _| {
                            this.controller.open_plugins_folder();
                        })),
                    ),
            )
            .child(
                studio_card(t, Some(t.accent2))
                    .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(t.accent2).child("+ Buat Plugin Rhai Sendiri"))
                    .child(render_text_input(
                        "plug-create-name",
                        "plug.new_name",
                        "Nama Plugin (mis: Alert Kustom)",
                        "Plugin Saya",
                        false,
                        self,
                        t,
                        cx,
                    ))
                    .child(
                        cta_button("plug-create-go", t, icons::PLUS, "Buat Script Rhai", t.accent2)
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let name = this.inputs.value("plug.new_name", "Plugin Saya");
                                let slug: String = name
                                    .to_lowercase()
                                    .chars()
                                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                    .collect();
                                match this.controller.create_user_plugin(&slug, &name) {
                                    Ok(p) => {
                                        this.status_toast =
                                            Some((true, format!("Plugin dibuat: {}", p.display())));
                                    }
                                    Err(err) => this.status_toast = Some((false, err.to_string())),
                                }
                                cx.notify();
                            })),
                    ),
            );

        for (idx, p) in plugins.iter().enumerate() {
            let pid_t = p.manifest.id.clone();
            let pid_v = p.manifest.id.clone();
            let pid_ui = p.manifest.id.clone();
            let next_en = !p.enabled;
            let cur_vis = p.visibility;
            let (v_lbl, v_col) = Self::visibility_meta(cur_vis, t);

            wrap = wrap.child(
                studio_card(t, Some(t.accent))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(11.5))
                                    .text_color(t.text)
                                    .child(p.manifest.name.clone()),
                            )
                            .child(
                                pill_button(
                                    SharedString::from(format!("plug-tog-{idx}")),
                                    t,
                                    if p.enabled { "Aktif" } else { "Mati" },
                                    p.enabled && p.status == PluginStatus::Active,
                                    t.ok,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller.set_plugin_enabled(&pid_t, next_en);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.muted)
                            .child(p.manifest.description.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                pill_button(
                                    SharedString::from(format!("plug-vis-{idx}")),
                                    t,
                                    v_lbl,
                                    true,
                                    v_col,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller
                                        .set_plugin_visibility(&pid_v, Self::next_visibility(cur_vis));
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    SharedString::from(format!("plug-ui-{idx}")),
                                    t,
                                    icons::SLIDERS,
                                    "Kontrol UI",
                                    false,
                                    t.accent,
                                )
                                .flex_1()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.active_plugin_tab = Some(pid_ui.clone());
                                    cx.notify();
                                })),
                            ),
                    ),
            );
        }

        if !catalog.is_empty() {
            wrap = wrap.child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.muted)
                    .child(format!("Katalog Plugin ({})", catalog.len())),
            );
            for c in catalog.into_iter().take(4) {
                wrap = wrap.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text)
                        .child(format!("• {} ({}) [{}]", c.name, c.category, if c.installed { "Terpasang" } else { "Katalog" })),
                );
            }
        }
        wrap
    }

    fn render_dock_modules(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Div {
        if let Some(ref mid) = self.active_module_tab {
            return render_module_panel(self, mid, t, cx);
        }

        let modules = self.controller.module_catalog();
        let active_theme = self.controller.active_theme();
        let builtins = builtin_themes();

        let mut list = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(11.5))
                    .text_color(t.accent)
                    .child(format!(
                        "On-Demand Feature Modules (Zero-Bloat • {})",
                        modules.len()
                    )),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child("Modul yang tidak diinstall memakan 0 MB RAM, 0% CPU, dan 0 koneksi jaringan."),
            );

        for (idx, m) in modules.iter().enumerate() {
            let installed = m.install_state != ModuleInstallState::NotInstalled;
            let mid_inst = m.id.clone();
            let mid_open = m.id.clone();
            let cat_lbl = match m.category {
                ModuleCategory::Remote => "Remote & Control",
                ModuleCategory::CreatorAi => "Creator & AI",
                ModuleCategory::MediaAudio => "Media & Audio",
                ModuleCategory::Vtuber => "VTuber Studio",
            };
            list = list.child(
                studio_card(t, Some(t.accent2))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(11.5))
                                    .text_color(t.text)
                                    .truncate()
                                    .child(m.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_1()
                                    .when(installed, |el| {
                                        el.child(
                                            cta_button(
                                                SharedString::from(format!("mod-open-{idx}")),
                                                t,
                                                icons::GEAR,
                                                "Buka",
                                                t.ok,
                                            )
                                            .px_2()
                                            .py_0p5()
                                            .text_size(px(10.5))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.active_module_tab = Some(mid_open.clone());
                                                cx.notify();
                                            })),
                                        )
                                    })
                                    .child(
                                        cta_button(
                                            SharedString::from(format!("mod-inst-{idx}")),
                                            t,
                                            if installed { icons::X } else { icons::PLUS },
                                            if installed { "Hapus" } else { "Install" },
                                            if installed { t.danger } else { t.accent2 },
                                        )
                                        .px_2()
                                        .py_0p5()
                                        .text_size(px(10.5))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let res = if installed {
                                                if this.active_module_tab.as_deref() == Some(&mid_inst)
                                                {
                                                    this.active_module_tab = None;
                                                }
                                                this.controller.uninstall_module(&mid_inst)
                                            } else {
                                                this.controller.install_module(&mid_inst)
                                            };
                                            if let Err(err) = res {
                                                this.status_toast = Some((false, err.to_string()));
                                            }
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent2)
                            .child(cat_lbl),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.muted)
                            .child(m.summary.clone()),
                    ),
            );
        }

        let mut theme_card = studio_card(t, Some(t.accent)).child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.5))
                .text_color(t.accent)
                .child("Skin & Palet Warna (.kansotheme)"),
        );
        for (idx, th) in builtins.into_iter().enumerate() {
            let selected = th.name == active_theme.name;
            let th_clone = th.clone();
            theme_card = theme_card.child(
                pill_button(
                    SharedString::from(format!("dock-th-{idx}")),
                    t,
                    th.name,
                    selected,
                    t.accent,
                )
                .w_full()
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.controller.set_theme(th_clone.clone());
                    cx.notify();
                })),
            );
        }

        list.child(theme_card)
    }

    fn render_theme_popover(&self, t: &ThemeTokens, vp_h: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let current = self.controller.active_theme();
        let cur_style = theme_style(&current.name);
        let themes = builtin_themes();

        let mut list = div()
            .id("pop-th-scroll")
            .max_h(px((vp_h - 245.0).clamp(140.0, 340.0)))
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();
        for (idx, th) in themes.iter().enumerate() {
            let selected = th.name == current.name;
            let th_clone = th.clone();
            let th_tok = ThemeTokens::from_theme(th);
            list = list.child(
                div()
                    .id(SharedString::from(format!("pop-th-{idx}")))
                    .w_full()
                    .p_1p5()
                    .cursor_pointer()
                    .bg(if selected {
                        if t.is_brutalist() || t.is_sakuga() {
                            t.accent
                        } else {
                            ThemeTokens::tint(t.accent, 0.16)
                        }
                    } else {
                        t.bg_card
                    })
                    .border(t.border_w)
                    .border_color(if selected && !t.is_brutalist() && !t.is_sakuga() {
                        t.accent
                    } else {
                        t.card_border
                    })
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        // Proportional 60:30:10 swatch bar (60% root/panel, 30% card/control, 10% accent)
                        div()
                            .w(px(50.0))
                            .h(px(14.0))
                            .border(px(1.0))
                            .border_color(t.border)
                            .flex()
                            .flex_row()
                            .child(div().w(px(30.0)).h_full().bg(hsla_rgb(th.bg_root)))
                            .child(div().w(px(14.0)).h_full().bg(hsla_rgb(th.bg_control)))
                            .child(div().w(px(6.0)).h_full().bg(hsla_rgb(th.accent_primary))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if selected && (t.is_brutalist() || t.is_sakuga()) {
                                t.on_accent
                            } else {
                                t.text
                            })
                            .child(th.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(if selected && (t.is_brutalist() || t.is_sakuga()) {
                                t.on_accent
                            } else {
                                t.muted
                            })
                            .child(th_tok.style_label()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.controller.set_theme(th_clone.clone());
                        this.trigger_sakuga_fx(SakugaFxKind::Kira);
                        this.theme_menu_open = false;
                        cx.notify();
                    })),
            );
        }

        div()
            .id("theme-popover-backdrop")
            .absolute()
            .inset_0()
            .on_click(cx.listener(|this, _, _, cx| {
                this.theme_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("theme-popover-card")
                    .absolute()
                    .top(px(54.0))
                    .right(px(64.0))
                    .w(px(346.0))
                    .p_3()
                    .bg(t.bg_panel)
                    .border(t.border_w)
                    .border_color(t.card_border)
                    .rounded(px(t.radius_card))
                    .shadow(t.modal_shadow())
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.muted)
                                    .child(self.i18n.tr("theme.header")),
                            )
                            .child(badge_chip(t, "60:30:10", t.accent, false)),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                pill_button("quick-craft", t, "Craft", cur_style == SkinStyle::Craft, t.accent)
                                    .px_2()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(th) = builtin_themes()
                                            .into_iter()
                                            .find(|x| theme_style(&x.name) == SkinStyle::Craft)
                                        {
                                            this.controller.set_theme(th);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_button("quick-console", t, "Console", cur_style == SkinStyle::Console, t.accent)
                                    .px_2()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(th) = builtin_themes()
                                            .into_iter()
                                            .find(|x| theme_style(&x.name) == SkinStyle::Console)
                                        {
                                            this.controller.set_theme(th);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                pill_icon_button(
                                    "quick-anime",
                                    t,
                                    icons::SPARKLE,
                                    "Anime",
                                    cur_style == SkinStyle::Anime,
                                    t.accent,
                                )
                                .px_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(th) = builtin_themes()
                                        .into_iter()
                                        .find(|x| theme_style(&x.name) == SkinStyle::Anime)
                                    {
                                        this.controller.set_theme(th);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    "quick-retro",
                                    t,
                                    icons::GAME_CONTROLLER,
                                    "Retro",
                                    cur_style == SkinStyle::Retro,
                                    t.accent,
                                )
                                .px_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(th) = builtin_themes()
                                        .into_iter()
                                        .find(|x| theme_style(&x.name) == SkinStyle::Retro)
                                    {
                                        this.controller.set_theme(th);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    "quick-brutal",
                                    t,
                                    icons::LIGHTNING,
                                    "Neo-Brutal",
                                    cur_style == SkinStyle::Brutalist,
                                    t.accent,
                                )
                                .px_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(th) = builtin_themes()
                                        .into_iter()
                                        .find(|x| theme_style(&x.name) == SkinStyle::Brutalist)
                                    {
                                        this.controller.set_theme(th);
                                        this.trigger_sakuga_fx(SakugaFxKind::Kira);
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    "quick-sakuga",
                                    t,
                                    icons::SPARKLE,
                                    "Sakuga",
                                    cur_style == SkinStyle::Sakuga,
                                    t.accent,
                                )
                                .px_2()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(th) = builtin_themes()
                                        .into_iter()
                                        .find(|x| theme_style(&x.name) == SkinStyle::Sakuga)
                                    {
                                        this.controller.set_theme(th);
                                        this.trigger_sakuga_fx(SakugaFxKind::Kira);
                                    }
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        pill_icon_button(
                            "pop-sakuga-vfx-toggle",
                            t,
                            icons::LIGHTNING,
                            if self.sakuga_vfx.enabled {
                                self.i18n.tr("theme.sakuga_stamp_on")
                            } else {
                                self.i18n.tr("theme.sakuga_stamp_off")
                            },
                            self.sakuga_vfx.enabled,
                            t.accent2,
                        )
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_sakuga_vfx();
                            cx.notify();
                        })),
                    )
                    .child(div().h(px(1.0)).w_full().bg(t.card_border))
                    .child(list),
            )
    }

    fn render_onboarding_modal(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let caps = self.controller.capabilities();
        let webcams = self.controller.webcams();
        let active_theme = self.controller.active_theme();
        let themes = builtin_themes();

        let body_card = match self.onboarding_step {
            0 => {
                let mut grid = div().w_full().flex().flex_col().gap_1p5();
                for (row_idx, chunk) in themes.chunks(3).enumerate() {
                    let mut row = div().w_full().flex().flex_row().gap_1p5();
                    for (col_idx, th) in chunk.iter().enumerate() {
                        let selected = th.name == active_theme.name;
                        let st = theme_style(&th.name);
                        let radius = match st {
                            SkinStyle::Brutalist => 0.0,
                            SkinStyle::Retro => 2.0,
                            SkinStyle::Console => 4.0,
                            SkinStyle::Sakuga => 11.0,
                            SkinStyle::Craft | SkinStyle::Anime => 8.0,
                        };
                        let th_clone = th.clone();
                        row = row.child(
                            div()
                                .id(SharedString::from(format!("onb-th-{row_idx}-{col_idx}")))
                                .flex_1()
                                .min_w_0()
                                .py_1p5()
                                .px_2()
                                .cursor_pointer()
                                .bg(hsla_rgb(th.bg_panel))
                                .border(if selected || st == SkinStyle::Brutalist {
                                    px(2.0)
                                } else {
                                    px(1.0)
                                })
                                .border_color(if selected {
                                    hsla_rgb(th.accent_primary)
                                } else {
                                    hsla_rgb(th.border)
                                })
                                .rounded(px(radius))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hsla_rgb(th.text_primary))
                                .truncate()
                                .child(th.name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller.set_theme(th_clone.clone());
                                    this.trigger_sakuga_fx(SakugaFxKind::Kira);
                                    cx.notify();
                                })),
                        );
                    }
                    for _ in chunk.len()..3 {
                        row = row.child(div().flex_1().min_w_0());
                    }
                    grid = grid.child(row);
                }

                let enc_names: Vec<&str> = caps
                    .available_encoders
                    .iter()
                    .map(|e| e.display_name())
                    .collect();

                studio_card(t, Some(t.accent))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.0))
                            .text_color(t.accent)
                            .child("1. Pilih Gaya & Warna Nyaman di Mata"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.muted)
                            .child("Kamu bisa ganti gaya Anime Pastel, Retro Jepang, atau Neo-Brutalism kapan saja:"),
                    )
                    .child(grid)
                    .child(div().h(px(1.0)).w_full().bg(t.border))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(ph_icon(icons::CHECK_CIRCLE, 14.0, t.ok))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.0))
                                    .text_color(t.ok)
                                    .child(format!(
                                        "PC Siap: {} • Webcam terdeteksi: {}",
                                        enc_names.join(", "),
                                        webcams.len()
                                    )),
                            ),
                    )
            }
            1 => studio_card(t, Some(t.accent2))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.0))
                        .text_color(t.accent2)
                        .child("2. Apa Tujuan Utamamu?"),
                )
                .child(
                    pill_button(
                        "goal-0",
                        t,
                        "Rekam Video Gameplay / Tutorial (1080p 60fps)",
                        self.onboarding_goal == 0,
                        t.accent2,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.onboarding_goal = 0;
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "goal-1",
                        t,
                        "Live YouTube / Twitch + Track Audio VOD Terpisah",
                        self.onboarding_goal == 1,
                        t.accent2,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.onboarding_goal = 1;
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "goal-2",
                        t,
                        "Live Ganda Sekaligus (16:9 YouTube + 9:16 TikTok/Shorts)",
                        self.onboarding_goal == 2,
                        t.accent2,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.onboarding_goal = 2;
                        cx.notify();
                    })),
                ),
            _ => studio_card(t, Some(t.ok))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.0))
                        .text_color(t.ok)
                        .child("3. Suara Jernih & Mode Pengalaman"),
                )
                .child(
                    pill_button(
                        "onb-rnnoise",
                        t,
                        "Otomatis hilangkan suara kipas/keyboard di mic (RNNoise)",
                        self.onboarding_rnnoise,
                        t.ok,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.onboarding_rnnoise = !this.onboarding_rnnoise;
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "onb-simple-yes",
                        t,
                        "Mode Pemula — Ringkas, tanpa menu teknis membingungkan",
                        self.simple_mode,
                        t.accent,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.simple_mode = true;
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "onb-simple-no",
                        t,
                        "Mode Pro — Semua kontrol encoder, bitrate, & transisi tampil penuh",
                        !self.simple_mode,
                        t.accent2,
                    )
                    .w_full()
                    .justify_start()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.simple_mode = false;
                        cx.notify();
                    })),
                ),
        };

        let scrim = if t.dark {
            ThemeTokens::tint(hsla_rgb([0, 0, 0]), 0.62)
        } else {
            ThemeTokens::tint(hsla_rgb([0, 0, 0]), 0.36)
        };

        div()
            .id("onboarding-scrim")
            .absolute()
            .inset_0()
            .bg(scrim)
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.controller.dismiss_onboarding();
                this.onboarding_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("onboarding-modal-card")
                    .w(px(620.0))
                    .p_4()
                    .bg(t.bg_panel)
                    .border(t.border_w)
                    .border_color(t.border)
                    .rounded(px(t.radius_card))
                    .shadow(t.modal_shadow())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(15.0))
                                    .text_color(t.text)
                                    .child("Selamat Datang di KansoCast v2.3 (GPUI)"),
                            )
                            .child(
                                div()
                                    .id("onb-close-x")
                                    .cursor_pointer()
                                    .p_1()
                                    .child(ph_icon(icons::X, 15.0, t.text))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.controller.dismiss_onboarding();
                                        this.onboarding_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(ph_icon(icons::SPARKLE, 15.0, t.accent))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(t.accent)
                                            .child("Pengaturan Awal Cepat (3 Langkah)"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.muted)
                                    .child(format!("Langkah {} / 3", self.onboarding_step + 1)),
                            ),
                    )
                    .child(body_card)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div().when(self.onboarding_step > 0, |el| {
                                    el.child(
                                        pill_button("onb-back", t, "<- Kembali", false, t.accent2)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.onboarding_step =
                                                    this.onboarding_step.saturating_sub(1);
                                                cx.notify();
                                            })),
                                    )
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        pill_button("onb-skip", t, "Lewati", false, t.muted)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.controller.dismiss_onboarding();
                                                this.onboarding_open = false;
                                                cx.notify();
                                            })),
                                    )
                                    .child(if self.onboarding_step < 2 {
                                        cta_button(
                                            "onb-next",
                                            t,
                                            icons::ARROW_RIGHT,
                                            "Berikutnya",
                                            t.accent2,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.onboarding_step =
                                                (this.onboarding_step + 1).min(2);
                                            cx.notify();
                                        }))
                                    } else {
                                        cta_button(
                                            "onb-finish",
                                            t,
                                            icons::CHECK_CIRCLE,
                                            "Mulai Studio",
                                            t.accent,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.controller.complete_onboarding(
                                                this.onboarding_goal,
                                                this.onboarding_rnnoise,
                                            );
                                            this.save_layout_if_enabled();
                                            this.onboarding_open = false;
                                            cx.notify();
                                        }))
                                    }),
                            ),
                    ),
            )
    }
}

impl gpui::Render for KansoCastApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_theme = self.controller.active_theme();
        let base_t = ThemeTokens::from_theme(&active_theme);
        let locale_font = self.i18n.ui_font(&base_t.font_family);
        let t = base_t.with_locale_font(locale_font);

        let safe_mode = self.controller.is_safe_mode();
        let alerts = self.controller.health_alerts();
        let perm_modal = render_permission_modal(self, &t, cx);

        let focus_active = self.is_focus_active();
        let dock_visible = self.hub_open && !focus_active;
        let mut banner_h = 0.0_f32;
        if safe_mode {
            banner_h += 34.0;
        }
        if !alerts.is_empty() {
            banner_h += (alerts.len().min(3) as f32) * 34.0;
        }
        if self.status_toast.is_some() {
            banner_h += 32.0;
        }
        let vp = window.viewport_size();
        let vp_w = vp.width.as_f32().max(760.0);
        let vp_h = vp.height.as_f32().max(580.0);
        let geom = compute_geometry(vp_w, vp_h, dock_visible, banner_h, &self.persisted_layout);

        let dragging_right = matches!(self.active_drag, Some(ActiveDrag::RightDock { .. }));
        let dragging_left = matches!(self.active_drag, Some(ActiveDrag::LeftSidebar { .. }));
        let dragging_bottom = matches!(self.active_drag, Some(ActiveDrag::BottomDeck { .. }));
        let dragging_portrait = matches!(self.active_drag, Some(ActiveDrag::PortraitChat { .. }));

        div()
            .id("kanso-gpui-root")
            .track_focus(&self.focus_handle)
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let Some(drag) = this.active_drag.clone() else {
                    return;
                };
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.active_drag = None;
                    this.active_snap_guides = (None, None);
                    cx.notify();
                    return;
                }
                let cur_vp = window.viewport_size();
                let cur_w = cur_vp.width.as_f32().max(760.0);
                let cur_h = cur_vp.height.as_f32().max(580.0);
                let cur_tier = classify_tier(cur_w, cur_h);
                match drag {
                    ActiveDrag::RightDock { start_x, start_w } => {
                        let dx = start_x - ev.position.x.as_f32();
                        let max_dock = (cur_w * 0.45).max(340.0);
                        let next_w = (start_w + dx).clamp(264.0, max_dock);
                        this.right_dock_w = next_w;
                        if cur_tier == ResponsiveTier::Ultrawide {
                            this.persisted_layout.ultrawide_dock_w = next_w;
                        } else {
                            this.persisted_layout.standard_dock_w = next_w;
                        }
                    }
                    ActiveDrag::LeftSidebar { start_x, start_w } => {
                        let dx = ev.position.x.as_f32() - start_x;
                        this.persisted_layout.ultrawide_left_w = (start_w + dx).clamp(224.0, 340.0);
                    }
                    ActiveDrag::BottomDeck { start_y, start_h } => {
                        let dy = start_y - ev.position.y.as_f32();
                        let max_deck = (cur_h * 0.48).max(240.0);
                        let next_h = (start_h + dy).clamp(150.0, max_deck);
                        this.bottom_deck_h = next_h;
                        if cur_tier == ResponsiveTier::Ultrawide {
                            this.persisted_layout.ultrawide_deck_h = next_h;
                        } else {
                            this.persisted_layout.standard_deck_h = next_h;
                        }
                    }
                    ActiveDrag::PortraitChat { start_y, start_h } => {
                        let dy = start_y - ev.position.y.as_f32();
                        this.persisted_layout.portrait_chat_h =
                            (start_h + dy).clamp(220.0, (cur_h * 0.42).max(260.0));
                    }
                    ActiveDrag::AudioFader {
                        channel_id,
                        start_x,
                        start_vol,
                        track_w,
                    } => {
                        let dx = ev.position.x.as_f32() - start_x;
                        let next_vol = (start_vol + (dx / track_w) * 1.5).clamp(0.0, 1.5);
                        let muted = this
                            .controller
                            .audio_channels()
                            .into_iter()
                            .find(|c| c.id == channel_id)
                            .map(|c| c.muted)
                            .unwrap_or(false);
                        this.controller.set_audio_channel(&channel_id, next_vol, muted);
                    }
                    ActiveDrag::CanvasLayerMove {
                        scene_id,
                        layer_id,
                        is_portrait,
                        start_x,
                        start_y,
                        orig,
                        mon_w,
                        mon_h,
                    } => {
                        let dx = (ev.position.x.as_f32() - start_x) / mon_w.max(1.0);
                        let dy = (ev.position.y.as_f32() - start_y) / mon_h.max(1.0);
                        let mut moved = orig;
                        moved.x += dx;
                        moved.y += dy;
                        let res = snap_transform(moved, is_portrait, this.snap_enabled);
                        this.active_snap_guides = (res.snap_x, res.snap_y);
                        this.controller.update_layer_transform(
                            &scene_id,
                            &layer_id,
                            is_portrait,
                            res.transform,
                        );
                    }
                    ActiveDrag::CanvasLayerResize {
                        scene_id,
                        layer_id,
                        is_portrait,
                        corner,
                        start_x,
                        start_y,
                        orig,
                        mon_w,
                        mon_h,
                    } => {
                        let dx = (ev.position.x.as_f32() - start_x) / mon_w.max(1.0);
                        let dy = (ev.position.y.as_f32() - start_y) / mon_h.max(1.0);
                        let res = apply_corner_resize(
                            &orig,
                            corner,
                            dx,
                            dy,
                            is_portrait,
                            this.snap_enabled,
                        );
                        this.active_snap_guides = (res.snap_x, res.snap_y);
                        this.controller.update_layer_transform(
                            &scene_id,
                            &layer_id,
                            is_portrait,
                            res.transform,
                        );
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.active_snap_guides = (None, None);
                    if let Some(drag) = this.active_drag.take() {
                        match drag {
                            ActiveDrag::RightDock { .. }
                            | ActiveDrag::LeftSidebar { .. }
                            | ActiveDrag::BottomDeck { .. }
                            | ActiveDrag::PortraitChat { .. } => {
                                this.save_layout_if_enabled();
                            }
                            ActiveDrag::CanvasLayerMove { .. }
                            | ActiveDrag::CanvasLayerResize { .. } => {
                                this.controller.commit_layer_transform_edit();
                            }
                            ActiveDrag::AudioFader { .. } => {}
                        }
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window: &mut Window, cx| {
                let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
                let shift = ev.keystroke.modifiers.shift;
                let key_low = ev.keystroke.key.to_ascii_lowercase();

                if ctrl && key_low == "k" {
                    this.cmd_palette_open = !this.cmd_palette_open;
                    if this.cmd_palette_open {
                        this.cmd_selected_idx = 0;
                        this.inputs.set("cmd.query", "");
                        this.inputs.focus("cmd.query", "");
                        window.focus(&this.focus_handle, cx);
                        this.trigger_sakuga_fx(SakugaFxKind::Bashi);
                    } else {
                        this.inputs.blur();
                    }
                    cx.notify();
                    return;
                }
                if ctrl && shift && key_low == "f" {
                    this.focus_mode = !this.focus_mode;
                    cx.notify();
                    return;
                }

                if this.cmd_palette_open {
                    let query = this.inputs.value("cmd.query", "");
                    let matches = filter_commands(build_commands(this), &query);
                    let visible_len = matches.len().min(12);
                    match key_low.as_str() {
                        "escape" => {
                            this.cmd_palette_open = false;
                            this.inputs.blur();
                            cx.notify();
                            return;
                        }
                        "down" => {
                            if visible_len > 0 {
                                this.cmd_selected_idx = (this.cmd_selected_idx + 1) % visible_len;
                            }
                            cx.notify();
                            return;
                        }
                        "up" => {
                            if visible_len > 0 {
                                this.cmd_selected_idx = this
                                    .cmd_selected_idx
                                    .checked_sub(1)
                                    .unwrap_or(visible_len - 1);
                            }
                            cx.notify();
                            return;
                        }
                        "enter" => {
                            if !matches.is_empty() {
                                let idx = this.cmd_selected_idx.min(matches.len() - 1);
                                let act = matches[idx].action.clone();
                                execute_action(this, act, cx);
                            }
                            this.cmd_palette_open = false;
                            this.inputs.blur();
                            cx.notify();
                            return;
                        }
                        _ => {
                            if this.inputs.handle_key_down(ev, cx) {
                                this.cmd_selected_idx = 0;
                                cx.notify();
                            }
                            return;
                        }
                    }
                }

                if key_low == "escape" {
                    let had_overlay = this.output_popover_open
                        || this.scene_rename_open
                        || this.menu_open
                        || this.theme_menu_open
                        || this.source_menu_open
                        || this.app_audio_menu_open
                        || this.shortcuts_open
                        || this.template_gallery_open
                        || this.overlay_dup_prompt_open
                        || this.optimizer_open
                        || this.onboarding_open
                        || this.preflight_open
                        || this.recap_open
                        || this.language_modal_open
                        || this.armed_action.is_some();
                    if this.onboarding_open {
                        this.controller.dismiss_onboarding();
                    }
                    this.output_popover_open = false;
                    this.preflight_open = false;
                    this.recap_open = false;
                    this.scene_rename_open = false;
                    this.menu_open = false;
                    this.theme_menu_open = false;
                    this.language_modal_open = false;
                    this.source_menu_open = false;
                    this.app_audio_menu_open = false;
                    this.shortcuts_open = false;
                    this.template_gallery_open = false;
                    this.overlay_dup_prompt_open = false;
                    this.optimizer_open = false;
                    this.onboarding_open = false;
                    this.armed_action = None;
                    if !had_overlay && this.inputs.focused_key.is_none() && this.focus_mode {
                        this.focus_mode = false;
                    }
                    this.inputs.blur();
                    cx.notify();
                    return;
                }

                if this.inputs.handle_key_down(ev, cx) {
                    cx.notify();
                    return;
                }

                if key_low == "f1" || key_low == "?" || (key_low == "/" && shift) {
                    this.shortcuts_open = !this.shortcuts_open;
                    this.menu_open = false;
                    this.theme_menu_open = false;
                    this.output_popover_open = false;
                    cx.notify();
                    return;
                }

                if key_low == "f11" {
                    let next = !this.controller.is_studio_mode();
                    this.controller.set_studio_mode(next);
                    cx.notify();
                    return;
                }

                if key_low == "f12" {
                    this.focus_mode = !this.focus_mode;
                    cx.notify();
                    return;
                }

                if key_low == "f2" {
                    this.scene_rename_open = !this.scene_rename_open;
                    cx.notify();
                    return;
                }

                if ctrl {
                    match key_low.as_str() {
                        "z" => {
                            let _ = this.controller.undo();
                            this.trigger_sakuga_fx(SakugaFxKind::Kachi);
                            cx.notify();
                        }
                        "y" => {
                            let _ = this.controller.redo();
                            this.trigger_sakuga_fx(SakugaFxKind::Kachi);
                            cx.notify();
                        }
                        _ => {}
                    }
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.inputs.focused_key.is_some() {
                    this.inputs.blur();
                    cx.notify();
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(t.bg_root)
            .text_color(t.text)
            .font_family(t.font_family.clone())
            .font_weight(t.base_weight)
            .child(self.render_top_bar(&t, vp_w, cx))
            .when_some(self.render_in_app_island_notch(&t, cx), |el, bar| el.child(bar))
            .when(safe_mode, |el| {
                el.child(
                    div()
                        .w_full()
                        .px_3()
                        .py_1()
                        .bg(ThemeTokens::tint(t.warn, 0.20))
                        .border_b(t.border_w)
                        .border_color(t.warn)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(ph_icon(icons::WARNING, 13.0, t.warn))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.warn)
                                        .child("Mode Aman Aktif: Plugin dihentikan sementara setelah crash berulang."),
                                ),
                        )
                        .child(
                            pill_button("safe-mode-exit", &t, "Keluar Mode Aman", false, t.warn)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.controller.exit_safe_mode();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(!alerts.is_empty(), |el| {
                let total_alerts = alerts.len();
                let mut stack = div().w_full().flex().flex_col();
                for (ai, alert) in alerts.into_iter().take(3).enumerate() {
                    let alert_kind = alert.kind;
                    stack = stack.child(
                        div()
                            .w_full()
                            .px_3()
                            .py_1()
                            .bg(ThemeTokens::tint(t.danger, 0.18))
                            .border_b(t.border_w)
                            .border_color(t.danger)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(ph_icon(icons::SHIELD_WARNING, 13.0, t.danger))
                                    .when(ai == 0 && total_alerts > 1, |row| {
                                        row.child(badge_chip(
                                            &t,
                                            format!("{total_alerts} Peringatan"),
                                            t.danger,
                                            true,
                                        ))
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.danger)
                                            .child(alert.message),
                                    ),
                            )
                            .child(
                                pill_button(
                                    SharedString::from(format!("alert-quick-fix-{ai}")),
                                    &t,
                                    "Perbaiki",
                                    true,
                                    t.danger,
                                )
                                .px_2()
                                .py_0p5()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.quick_fix_health_alert(alert_kind) {
                                        Ok(msg) => this.status_toast = Some((true, msg)),
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    cx.notify();
                                })),
                            ),
                    );
                }
                el.child(stack)
            })
            .when_some(self.status_toast.clone(), |el, (ok, msg)| {
                let col = if ok { t.ok } else { t.danger };
                let can_undo = self.toast_can_undo;
                el.child(
                    div()
                        .w_full()
                        .px_3()
                        .py_1()
                        .bg(ThemeTokens::tint(col, 0.16))
                        .border_b(t.border_w)
                        .border_color(col)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(col)
                                .child(msg),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .when(can_undo, |row| {
                                    row.child(
                                        pill_button(
                                            "toast-undo-btn",
                                            &t,
                                            "Urungkan (Ctrl+Z)",
                                            true,
                                            t.accent,
                                        )
                                        .px_2()
                                        .py_0p5()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let _ = this.controller.undo();
                                            this.toast_can_undo = false;
                                            this.trigger_sakuga_fx(SakugaFxKind::Kachi);
                                            this.status_toast =
                                                Some((true, "Perubahan diurungkan.".to_string()));
                                            cx.notify();
                                        })),
                                    )
                                })
                                .child(
                                    div()
                                        .id("toast-close")
                                        .cursor_pointer()
                                        .child(ph_icon(icons::X, 12.0, col))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.status_toast = None;
                                            this.toast_can_undo = false;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            })
            .child({
                let split_bottom = div()
                    .id("split-bottom-deck")
                    .w_full()
                    .h(px(6.0))
                    .flex_none()
                    .cursor(CursorStyle::ResizeRow)
                    .hover(|s| s.bg(ThemeTokens::tint(t.accent, 0.18)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            this.active_drag = Some(ActiveDrag::BottomDeck {
                                start_y: ev.position.y.as_f32(),
                                start_h: geom.deck_h,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(48.0))
                            .h(px(3.0))
                            .rounded(px(99.0))
                            .bg(if dragging_bottom { t.accent } else { t.card_border }),
                    );

                if geom.tier == ResponsiveTier::Portrait {
                    let mut col = div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .p_2()
                                .flex()
                                .flex_col()
                                .gap_0()
                                .child(self.render_preview_stage(
                                    &t,
                                    geom.stage_box_w,
                                    geom.stage_box_h,
                                    cx,
                                ))
                                .child(split_bottom)
                                .child(self.render_bottom_deck(
                                    &t,
                                    geom.tier,
                                    geom.center_col_w,
                                    geom.deck_h,
                                    geom.merge_scenes_layers,
                                    cx,
                                )),
                        );

                    if dock_visible {
                        let start_port_h = geom.portrait_dock_h;
                        let split_port = div()
                            .id("split-portrait-chat")
                            .w_full()
                            .h(px(6.0))
                            .flex_none()
                            .cursor(CursorStyle::ResizeRow)
                            .hover(|s| s.bg(ThemeTokens::tint(t.accent, 0.18)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                    this.active_drag = Some(ActiveDrag::PortraitChat {
                                        start_y: ev.position.y.as_f32(),
                                        start_h: start_port_h,
                                    });
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(48.0))
                                    .h(px(3.0))
                                    .rounded(px(99.0))
                                    .bg(if dragging_portrait {
                                        t.accent
                                    } else {
                                        t.card_border
                                    }),
                            );
                        let port_dock = match self.workspace_mode {
                            WorkspaceMode::Setup => self.render_studio_dock(&t, None, cx),
                            WorkspaceMode::OnAir => render_live_feed_dock(self, &t, None, cx),
                        };
                        col = col.child(split_port).child(
                            div()
                                .w_full()
                                .h(px(geom.portrait_dock_h))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .child(port_dock),
                        );
                    }
                    col
                } else {
                    let mut row = div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .relative()
                        .flex()
                        .flex_row();

                    if geom.tier == ResponsiveTier::Ultrawide {
                        let start_lw = geom.left_sidebar_w;
                        row = row
                            .child(self.render_ultrawide_left_sidebar(&t, geom.left_sidebar_w, cx))
                            .child(
                                div()
                                    .id("split-left-sidebar")
                                    .w(px(6.0))
                                    .h_full()
                                    .flex_none()
                                    .cursor(CursorStyle::ResizeColumn)
                                    .hover(|s| s.bg(ThemeTokens::tint(t.accent, 0.18)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                            this.active_drag = Some(ActiveDrag::LeftSidebar {
                                                start_x: ev.position.x.as_f32(),
                                                start_w: start_lw,
                                            });
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(px(3.0))
                                            .h(px(44.0))
                                            .rounded(px(99.0))
                                            .bg(if dragging_left {
                                                t.accent
                                            } else {
                                                t.card_border
                                            }),
                                    ),
                            );
                    }

                    row = row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .p_2()
                            .flex()
                            .flex_col()
                            .gap_0()
                            .child(self.render_preview_stage(
                                &t,
                                geom.stage_box_w,
                                geom.stage_box_h,
                                cx,
                            ))
                            .child(split_bottom)
                            .child(self.render_bottom_deck(
                                &t,
                                geom.tier,
                                geom.center_col_w,
                                geom.deck_h,
                                geom.merge_scenes_layers,
                                cx,
                            )),
                    );

                    if dock_visible && !geom.dock_as_drawer {
                        let start_rw = geom.right_dock_w;
                        row = row.child(
                            div()
                                .id("split-right-dock")
                                .w(px(6.0))
                                .h_full()
                                .flex_none()
                                .cursor(CursorStyle::ResizeColumn)
                                .hover(|s| s.bg(ThemeTokens::tint(t.accent, 0.18)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                        this.active_drag = Some(ActiveDrag::RightDock {
                                            start_x: ev.position.x.as_f32(),
                                            start_w: start_rw,
                                        });
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .w(px(3.0))
                                        .h(px(44.0))
                                        .rounded(px(99.0))
                                        .bg(if dragging_right {
                                            t.accent
                                        } else {
                                            t.card_border
                                        }),
                                ),
                        );
                        if geom.dual_right_dock {
                            row = row.child(
                                div()
                                    .h_full()
                                    .flex_none()
                                    .flex()
                                    .flex_row()
                                    .child(self.render_studio_dock(&t, Some(316.0), cx))
                                    .child(render_live_feed_dock(self, &t, Some(340.0), cx)),
                            );
                        } else {
                            let dock_node = match self.workspace_mode {
                                WorkspaceMode::Setup => {
                                    self.render_studio_dock(&t, Some(geom.right_dock_w), cx)
                                }
                                WorkspaceMode::OnAir => {
                                    render_live_feed_dock(self, &t, Some(geom.right_dock_w), cx)
                                }
                            };
                            row = row.child(dock_node);
                        }
                    } else if dock_visible && geom.dock_as_drawer {
                        let scrim_col = ThemeTokens::tint(
                            hsla_rgb([0, 0, 0]),
                            if t.dark { 0.45 } else { 0.24 },
                        );
                        let drawer_dock = match self.workspace_mode {
                            WorkspaceMode::Setup => {
                                self.render_studio_dock(&t, Some(geom.right_dock_w), cx)
                            }
                            WorkspaceMode::OnAir => {
                                render_live_feed_dock(self, &t, Some(geom.right_dock_w), cx)
                            }
                        };
                        row = row
                            .child(
                                div()
                                    .id("halfscreen-drawer-scrim")
                                    .absolute()
                                    .inset_0()
                                    .bg(scrim_col)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.hub_open = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("halfscreen-drawer-panel")
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .right_0()
                                    .h_full()
                                    .shadow(t.modal_shadow())
                                    .on_click(|_, _, cx| cx.stop_propagation())
                                    .child(drawer_dock),
                            );
                    }
                    row
                }
            })
            .child(self.render_status_bar(&t, vp_w, geom.tier, cx))
            .when(self.source_menu_open, |el| {
                el.child(render_source_add_popover(self, &t, &geom, vp_w, cx))
            })
            .when(self.app_audio_menu_open, |el| {
                el.child(render_app_audio_popover(self, &t, &geom, vp_w, cx))
            })
            .when(self.output_popover_open, |el| {
                el.child(render_output_popover(self, &t, &geom, vp_w, cx))
            })
            .when(self.theme_menu_open, |el| {
                el.child(self.render_theme_popover(&t, vp_h, cx))
            })
            .when(self.menu_open, |el| el.child(render_menu_popover(self, &t, vp_h, cx)))
            .when(self.optimizer_open, |el| el.child(render_optimizer_modal(self, &t, cx)))
            .when(self.onboarding_open, |el| el.child(self.render_onboarding_modal(&t, cx)))
            .when(self.preflight_open, |el| {
                el.child(crate::beginner_tools::render_preflight_modal(
                    self, &t, vp_w, vp_h, cx,
                ))
            })
            .when(self.recap_open, |el| {
                el.child(crate::beginner_tools::render_session_recap_modal(
                    self, &t, vp_w, vp_h, cx,
                ))
            })
            .when(self.shortcuts_open, |el| {
                el.child(render_shortcuts_modal(self, &t, cx))
            })
            .when(self.template_gallery_open, |el| {
                el.child(crate::template_studio::render_template_gallery_modal(
                    self, &t, vp_w, vp_h, cx,
                ))
            })
            .when(self.cmd_palette_open, |el| {
                el.child(render_command_palette(self, &t, vp_h, cx))
            })
            .when(self.language_modal_open, |el| {
                el.child(render_language_modal(self, &t, vp_w, vp_h, cx))
            })
            .when_some(perm_modal, |el, modal| el.child(modal))
            .when_some(
                crate::sakuga_vfx::render_sakuga_vfx_layer(
                    &self.sakuga_vfx,
                    &self.i18n,
                    &t,
                    vp_w,
                    vp_h,
                ),
                |el, fx| el.child(fx),
            )
    }
}

/// Formats the compact Suara-dock microphone loopback button label without overflowing 1 row.
pub(crate) fn format_dock_mic_label(
    rec: bool,
    play: bool,
    prog: f32,
    peak_db: f32,
    outcome: MicLoopbackOutcome,
) -> String {
    if rec {
        format!("Rekam {:.0}%", prog * 100.0)
    } else if play {
        format!("Putar {:.0}%", prog * 100.0)
    } else {
        match outcome {
            MicLoopbackOutcome::CompletedAudible => format!("Mic {:.1} dB", peak_db),
            MicLoopbackOutcome::CompletedSilent => "Mic Hening".to_string(),
            MicLoopbackOutcome::NoMicDetected => "No Mic".to_string(),
            MicLoopbackOutcome::Idle => "Tes Mic 4d".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpui_top_level_helpers_and_theme_tokens() {
        assert_eq!(KansoCastApp::format_duration(3661.0), "01:01:01");
        assert_eq!(KansoCastApp::format_bytes(512 * 1024), "512 KB");
        assert_eq!(KansoCastApp::format_bytes(2 * 1024 * 1024), "2.00 MB");
        assert!((KansoCastApp::db_to_frac(-60.0) - 0.0).abs() < 1e-5);
        assert!((KansoCastApp::db_to_frac(0.0) - 1.0).abs() < 1e-5);
        assert_eq!(KansoCastApp::vk_label(Some(0x78)), "F9");
        assert_eq!(
            KansoCastApp::next_visibility(LayerVisibility::Both),
            LayerVisibility::StreamOnly
        );
        assert_eq!(LayoutPreset::CreatorStudio.next(), LayoutPreset::LaptopSingle);
        assert_eq!(LayoutPreset::LaptopSingle.next(), LayoutPreset::VerticalTikTok);
        assert_eq!(LayoutPreset::VerticalTikTok.next(), LayoutPreset::CreatorStudio);
        assert_eq!(
            ArmedAction::StopLive,
            ArmedAction::StopLive
        );
        assert_ne!(MergedDeckTab::Scenes, MergedDeckTab::Layers);

        assert_eq!(
            format_dock_mic_label(true, false, 0.5, -60.0, MicLoopbackOutcome::Idle),
            "Rekam 50%"
        );
        assert_eq!(
            format_dock_mic_label(false, true, 0.25, -18.0, MicLoopbackOutcome::CompletedAudible),
            "Putar 25%"
        );
        assert_eq!(
            format_dock_mic_label(false, false, 0.0, -9.5, MicLoopbackOutcome::CompletedAudible),
            "Mic -9.5 dB"
        );
        assert_eq!(
            format_dock_mic_label(false, false, 0.0, -60.0, MicLoopbackOutcome::CompletedSilent),
            "Mic Hening"
        );
        assert_eq!(
            format_dock_mic_label(false, false, 0.0, -60.0, MicLoopbackOutcome::NoMicDetected),
            "No Mic"
        );
        assert_eq!(
            format_dock_mic_label(false, false, 0.0, 0.0, MicLoopbackOutcome::Idle),
            "Tes Mic 4d"
        );
    }
}
