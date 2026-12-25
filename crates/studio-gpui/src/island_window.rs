use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use core_types::{AudioSourceKind, ChatPlatform};
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point,
    prelude::*, px, size,
};
use kanso_modules::{
    IslandSuggestedAction, IslandToolAction, StudioContextSnapshot, apply_island_window_stealth,
    is_other_app_fullscreen, position_island_window_top_center,
};
use studio_core::controller::StudioController;

use crate::components::{
    badge_chip, led_vu_meter_sized, pill_button, pill_icon_button, with_tooltip,
};
use crate::icons::{self, ph_icon};
use crate::input::{InputStore, render_generic_text_input};
use crate::theme::{ThemeTokens, with_alpha};

static ISLAND_WIN_OPEN: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IslandTab {
    Copilot,
    Controls,
    Chat,
    TimerNotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IslandMorph {
    FullscreenTuck,
    Compact,
    AlertBanner,
    Expanded,
}

impl IslandMorph {
    fn dimensions(self) -> (f32, f32) {
        match self {
            IslandMorph::FullscreenTuck => (120.0, 6.0),
            IslandMorph::Compact => (288.0, 40.0),
            IslandMorph::AlertBanner => (430.0, 48.0),
            IslandMorph::Expanded => (500.0, 420.0),
        }
    }
}

pub struct KansoIslandView {
    controller: Arc<StudioController>,
    focus_handle: FocusHandle,
    inputs: InputStore,
    expanded: bool,
    tab: IslandTab,
    pending_confirm: Option<IslandSuggestedAction>,
    ai_busy: bool,
    transient_banner: Option<(bool, String, Instant)>,
    last_applied_morph: Option<IslandMorph>,
    last_applied_stealth: Option<bool>,
    fullscreen_tucked: bool,
    closing: bool,
}

impl Drop for KansoIslandView {
    fn drop(&mut self) {
        ISLAND_WIN_OPEN.store(false, Ordering::SeqCst);
    }
}

impl KansoIslandView {
    pub fn new(controller: Arc<StudioController>, cx: &mut Context<Self>) -> Self {
        let _ = icons::register_studio_fonts(cx);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let alive = this.update(cx, |view, cx| {
                    if let Some(msg) = view.controller.island_tick_timer() {
                        view.set_banner(true, msg);
                    }
                    if let Some(nudge) = view.controller.island_check_hydration() {
                        view.set_banner(true, nudge);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            controller,
            focus_handle: cx.focus_handle(),
            inputs: InputStore::default(),
            expanded: false,
            tab: IslandTab::Copilot,
            pending_confirm: None,
            ai_busy: false,
            transient_banner: None,
            last_applied_morph: None,
            last_applied_stealth: None,
            fullscreen_tucked: false,
            closing: false,
        }
    }

    fn set_banner(&mut self, ok: bool, msg: String) {
        self.transient_banner = Some((ok, msg, Instant::now()));
    }

    fn active_banner(&mut self) -> Option<(bool, String)> {
        if let Some((ok, msg, ts)) = &self.transient_banner {
            if ts.elapsed() < Duration::from_secs(6) {
                return Some((*ok, msg.clone()));
            }
        }
        self.transient_banner = None;
        None
    }

    fn extract_win32_hwnd(window: &Window) -> Option<isize> {
        let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    fn ask_copilot_async(&mut self, query: String, force_ai: bool, cx: &mut Context<Self>) {
        let clean = query.trim().to_string();
        if clean.is_empty() || self.ai_busy {
            return;
        }
        self.ai_busy = true;
        self.tab = IslandTab::Copilot;
        self.expanded = true;
        cx.notify();

        let ctrl = self.controller.clone();
        cx.spawn(async move |this, cx| {
            let reply = cx
                .background_executor()
                .spawn(async move { ctrl.island_ask_assistant(&clean, force_ai) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.ai_busy = false;
                if reply.actions.len() == 1 && !reply.actions[0].requires_confirmation {
                    let msg = format!("Siap: {}", reply.actions[0].label);
                    view.set_banner(true, msg);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn submit_query_input(&mut self, force_ai: bool, cx: &mut Context<Self>) {
        let q = self.inputs.value("island.query", "");
        if q.trim().is_empty() {
            return;
        }
        self.inputs.set("island.query", "");
        self.ask_copilot_async(q, force_ai, cx);
    }

    fn submit_note_input(&mut self, cx: &mut Context<Self>) {
        let txt = self.inputs.value("island.note", "");
        if txt.trim().is_empty() {
            return;
        }
        self.controller.island_add_note(&txt);
        self.inputs.set("island.note", "");
        self.set_banner(true, "Catatan stream tersimpan".to_string());
        cx.notify();
    }

    fn trigger_suggested_action(&mut self, act: IslandSuggestedAction, cx: &mut Context<Self>) {
        if act.requires_confirmation {
            self.pending_confirm = Some(act);
            cx.notify();
        } else {
            self.run_action_now(act.action, cx);
        }
    }

    fn run_action_now(&mut self, action: IslandToolAction, cx: &mut Context<Self>) {
        match self.controller.island_execute_action(action) {
            Ok(msg) => self.set_banner(true, msg),
            Err(err) => self.set_banner(false, err.to_string()),
        }
        self.pending_confirm = None;
        cx.notify();
    }

    fn format_timer(secs: u64) -> String {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    fn render_copilot_tab(
        &self,
        t: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let hist = self.controller.island_history();

        let mut quick_row = div().w_full().flex().flex_row().flex_wrap().gap_1();
        for (i, (lbl, prompt, force_ai)) in [
            ("Diagnosa", "diagnosa", false),
            ("Simpan Klip", "simpan klip", false),
            ("Tandai Momen", "tandai highlight", false),
            ("Rangkum Chat", "rangkum obrolan chat penonton terbaru dan beri saran balasan", true),
            ("Bantuan", "bantuan", false),
        ]
        .into_iter()
        .enumerate()
        {
            let q = prompt.to_string();
            quick_row = quick_row.child(
                pill_button(
                    SharedString::from(format!("isl-qp-{i}")),
                    t,
                    lbl,
                    false,
                    t.accent2,
                )
                .px_2()
                .py_0p5()
                .text_size(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ask_copilot_async(q.clone(), force_ai, cx);
                })),
            );
        }

        let mut scroll = div()
            .id("isl-copilot-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p_1p5()
            .bg(t.recessed_bg)
            .border(px(1.0))
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_col()
            .gap_1();

        if hist.is_empty() {
            scroll = scroll.child(
                div()
                    .p_2()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child("Kanso Co-Pilot siap. Coba ketik 'diagnosa', 'bisukan mic', 'timer 5m', atau tanya seputar stream Anda."),
            );
        } else {
            for (ei, entry) in hist.iter().enumerate() {
                let is_user = entry.role == "user";
                let mut bubble = div()
                    .w_full()
                    .p_1p5()
                    .bg(if is_user {
                        ThemeTokens::tint(t.accent, 0.14)
                    } else {
                        t.bg_card
                    })
                    .border(px(1.0))
                    .border_color(if is_user { t.accent } else { t.card_border })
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
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if is_user { t.accent } else { t.accent2 })
                                    .child(if is_user {
                                        "Anda".to_string()
                                    } else {
                                        format!("Co-Pilot ({})", entry.source)
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(t.muted)
                                    .child(entry.timestamp.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text)
                            .child(entry.text.clone()),
                    );

                if !entry.actions.is_empty() {
                    let mut act_row = div().flex().flex_row().flex_wrap().gap_1();
                    for (ai, suggested) in entry.actions.iter().enumerate() {
                        let cloned = suggested.clone();
                        let needs_confirm = cloned.requires_confirmation;
                        act_row = act_row.child(
                            pill_button(
                                SharedString::from(format!("isl-act-{ei}-{ai}")),
                                t,
                                if needs_confirm {
                                    format!("{} (Konfirmasi)", cloned.label)
                                } else {
                                    cloned.label.clone()
                                },
                                false,
                                if needs_confirm { t.warn } else { t.ok },
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.trigger_suggested_action(cloned.clone(), cx);
                            })),
                        );
                    }
                    bubble = bubble.child(act_row);
                }
                scroll = scroll.child(bubble);
            }
        }

        let confirm_bar = self.pending_confirm.clone().map(|act| {
            let act_run = act.clone();
            div()
                .w_full()
                .p_1p5()
                .bg(ThemeTokens::tint(t.warn, 0.16))
                .border(px(1.0))
                .border_color(t.warn)
                .rounded(px(t.radius_btn))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1p5()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.warn)
                        .truncate()
                        .child(format!("Konfirmasi aksi live: {}?", act.label)),
                )
                .child(
                    pill_button("isl-confirm-go", t, "Jalankan", true, t.warn)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_action_now(act_run.action.clone(), cx);
                        })),
                )
                .child(
                    pill_button("isl-confirm-cancel", t, "Batal", false, t.muted)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pending_confirm = None;
                            cx.notify();
                        })),
                )
        });

        let input_row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                div().flex_1().min_w_0().child(render_generic_text_input(
                    "isl-query-inp",
                    "island.query",
                    "Perintah 0ms atau tanya Co-Pilot...",
                    "",
                    false,
                    &self.inputs,
                    t,
                    cx,
                    |this, key, seed, window, cx| {
                        this.inputs.focus(key, seed);
                        window.focus(&this.focus_handle, cx);
                    },
                )),
            )
            .child(
                pill_button(
                    "isl-send-local",
                    t,
                    if self.ai_busy { "..." } else { "Kirim" },
                    true,
                    t.accent,
                )
                .px_2p5()
                .text_size(px(10.5))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_query_input(false, cx);
                })),
            )
            .child(
                pill_icon_button("isl-send-ai", t, icons::SPARKLE, "AI", false, t.accent2)
                    .px_2()
                    .text_size(px(10.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.submit_query_input(true, cx);
                    })),
            );

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(quick_row)
            .when_some(confirm_bar, |el, bar| el.child(bar))
            .child(scroll)
            .child(input_row)
    }

    fn render_controls_tab(
        &self,
        snap: &StudioContextSnapshot,
        t: &ThemeTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut sc_row = div().w_full().flex().flex_row().flex_wrap().gap_1();
        for (i, (sid, sname)) in snap.scenes.iter().enumerate() {
            let sid_c = sid.clone();
            let sname_c = sname.clone();
            sc_row = sc_row.child(
                pill_button(
                    SharedString::from(format!("isl-sc-{i}")),
                    t,
                    sname.clone(),
                    *sid == snap.active_scene_id,
                    t.accent,
                )
                .px_2()
                .py_0p5()
                .text_size(px(10.5))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_action_now(
                        IslandToolAction::SwitchScene {
                            scene_id: sid_c.clone(),
                            scene_name: sname_c.clone(),
                        },
                        cx,
                    );
                })),
            );
        }

        let audio_row = div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_1()
            .child(
                pill_icon_button(
                    "isl-ctl-mute",
                    t,
                    icons::MICROPHONE,
                    if snap.mic_muted { "Mic BISU" } else { "Mic Aktif" },
                    snap.mic_muted,
                    t.danger,
                )
                .px_2()
                .text_size(px(10.5))
                .on_click(cx.listener({
                    let target = !snap.mic_muted;
                    move |this, _, _, cx| {
                        this.run_action_now(
                            IslandToolAction::ToggleMicMute { muted: target },
                            cx,
                        );
                    }
                })),
            )
            .child(
                pill_icon_button(
                    "isl-ctl-rnn",
                    t,
                    icons::WAVEFORM,
                    "RNNoise",
                    snap.mic_rnnoise,
                    t.ok,
                )
                .px_2()
                .text_size(px(10.5))
                .on_click(cx.listener({
                    let target = !snap.mic_rnnoise;
                    move |this, _, _, cx| {
                        this.run_action_now(
                            IslandToolAction::ToggleMicRnnoise { enabled: target },
                            cx,
                        );
                    }
                })),
            )
            .child(
                pill_button(
                    "isl-ctl-comp",
                    t,
                    "Compressor",
                    snap.mic_compressor,
                    t.accent2,
                )
                .px_2()
                .text_size(px(10.5))
                .on_click(cx.listener({
                    let target = !snap.mic_compressor;
                    move |this, _, _, cx| {
                        this.run_action_now(
                            IslandToolAction::ToggleMicCompressor { enabled: target },
                            cx,
                        );
                    }
                })),
            );

        let utility_row = div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_1()
            .child(
                pill_icon_button(
                    "isl-ctl-priv",
                    t,
                    icons::LOCK,
                    if snap.privacy_shield { "Privasi ON" } else { "Privasi" },
                    snap.privacy_shield,
                    t.warn,
                )
                .px_2()
                .text_size(px(10.5))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_action_now(IslandToolAction::TogglePrivacyShield, cx);
                })),
            )
            .child(
                pill_icon_button("isl-ctl-replay", t, icons::FILM_SLATE, "Simpan Klip", false, t.ok)
                    .px_2()
                    .text_size(px(10.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_action_now(IslandToolAction::SaveReplayClip, cx);
                    })),
            )
            .child(
                pill_icon_button("isl-ctl-mark", t, icons::BOOKMARK, "Highlight", false, t.accent2)
                    .px_2()
                    .text_size(px(10.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_action_now(
                            IslandToolAction::DropHighlightMarker {
                                label: "Highlight".to_string(),
                            },
                            cx,
                        );
                    })),
            )
            .child(
                pill_icon_button("isl-ctl-snap", t, icons::CAMERA, "Snapshot", false, t.accent)
                    .px_2()
                    .text_size(px(10.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_action_now(IslandToolAction::TakeSnapshot, cx);
                    })),
            )
            .child(
                pill_button(
                    "isl-ctl-studio",
                    t,
                    "Studio Mode",
                    snap.studio_mode,
                    t.accent,
                )
                .px_2()
                .text_size(px(10.5))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_action_now(IslandToolAction::ToggleStudioMode, cx);
                })),
            );

        div().flex_1().min_h_0().w_full().flex().flex_col().child(
            div()
                .id("isl-ctrl-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.muted)
                        .child(format!(
                            "Telemetri: {} fps • Drop {:.1}% • {} • {:.1} LUFS",
                            snap.fps, snap.drop_pct, snap.canvas_label, snap.master_lufs
                        )),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Ganti Adegan Cepat"),
                )
                .child(sc_row)
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Audio & Filter Mic"),
                )
                .child(audio_row)
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Aksi Cepat Streamer"),
                )
                .child(utility_row),
        )
    }

    fn render_chat_tab(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let msgs = self.controller.chat_pro_messages();
        let mut scroll = div()
            .id("isl-chat-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p_1p5()
            .bg(t.recessed_bg)
            .border(px(1.0))
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_col()
            .gap_1();

        if msgs.is_empty() {
            scroll = scroll.child(
                div()
                    .p_2()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child("Belum ada pesan chat masuk (aktifkan modul Live Chat Pro untuk YouTube/Twitch/TikTok)."),
            );
        } else {
            for m in msgs.iter().rev().take(24).rev() {
                let (plat_lbl, plat_col) = match m.platform {
                    ChatPlatform::YouTube => ("YT", t.danger),
                    ChatPlatform::Twitch => ("TW", t.accent2),
                    ChatPlatform::TikTok => ("TT", t.accent),
                };
                scroll = scroll.child(
                    div()
                        .w_full()
                        .px_2()
                        .py_1()
                        .bg(t.bg_card)
                        .border(px(1.0))
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(badge_chip(t, plat_lbl, plat_col, true))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text)
                                .child(format!("{}:", m.author)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(10.5))
                                .text_color(t.text)
                                .truncate()
                                .child(m.text.clone()),
                        ),
                );
            }
        }

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                pill_icon_button(
                    "isl-chat-summarize",
                    t,
                    icons::SPARKLE,
                    "Rangkum Chat via AI Co-Pilot",
                    false,
                    t.accent2,
                )
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ask_copilot_async(
                        "Rangkum pesan chat penonton terbaru menjadi 3 poin inti dan saran interaksi."
                            .to_string(),
                        true,
                        cx,
                    );
                })),
            )
            .child(scroll)
    }

    fn render_timer_notes_tab(&self, t: &ThemeTokens, cx: &mut Context<Self>) -> gpui::Div {
        let timer = self.controller.island_timer();
        let notes = self.controller.island_notes();

        let timer_card = div()
            .w_full()
            .p_2()
            .bg(t.bg_card)
            .border(px(1.0))
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_col()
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
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(if timer.running {
                                format!(
                                    "{} • {}",
                                    timer.label,
                                    Self::format_timer(timer.remaining_secs)
                                )
                            } else {
                                "Timer Segmen / BRB".to_string()
                            }),
                    )
                    .when(timer.running, |el| {
                        el.child(
                            pill_icon_button("isl-tmr-stop", t, icons::STOP, "Stop", false, t.danger)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.controller.island_stop_timer();
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_icon_button("isl-tmr-1m", t, icons::PLAY, "1m", false, t.accent)
                            .flex_1()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.island_start_timer("Countdown", 60);
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_icon_button("isl-tmr-5m", t, icons::PLAY, "BRB 5m", false, t.accent2)
                            .flex_1()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.island_start_timer("BRB", 300);
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_icon_button("isl-tmr-10m", t, icons::PLAY, "10m", false, t.ok)
                            .flex_1()
                            .py_0p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.island_start_timer("Istirahat", 600);
                                cx.notify();
                            })),
                    ),
            );

        let mut notes_scroll = div()
            .id("isl-notes-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p_1p5()
            .bg(t.recessed_bg)
            .border(px(1.0))
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_col()
            .gap_1();

        if notes.is_empty() {
            notes_scroll = notes_scroll.child(
                div()
                    .p_2()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child("Belum ada catatan / checklist stream. Tambahkan di bawah."),
            );
        } else {
            for (ni, note) in notes.into_iter().enumerate() {
                let id_toggle = note.id.clone();
                let id_del = note.id.clone();
                notes_scroll = notes_scroll.child(
                    div()
                        .w_full()
                        .px_2()
                        .py_1()
                        .bg(t.bg_card)
                        .border(px(1.0))
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    SharedString::from(format!("isl-nt-tog-{ni}")),
                                    t,
                                    icons::CHECK,
                                    "",
                                    note.done,
                                    t.ok,
                                )
                                .px_1p5()
                                .py_0p5(),
                                if note.done {
                                    "Tandai catatan belum selesai"
                                } else {
                                    "Tandai catatan selesai"
                                },
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.island_toggle_note(&id_toggle);
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(10.5))
                                .text_color(if note.done { t.muted } else { t.text })
                                .truncate()
                                .child(note.text),
                        )
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    SharedString::from(format!("isl-nt-del-{ni}")),
                                    t,
                                    icons::TRASH,
                                    "",
                                    false,
                                    t.danger,
                                )
                                .px_1p5()
                                .py_0p5(),
                                "Hapus catatan ini",
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.controller.island_delete_note(&id_del);
                                cx.notify();
                            })),
                        ),
                );
            }
        }

        let add_note_row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                div().flex_1().min_w_0().child(render_generic_text_input(
                    "isl-note-inp",
                    "island.note",
                    "Tambah catatan stream / sponsor / topik...",
                    "",
                    false,
                    &self.inputs,
                    t,
                    cx,
                    |this, key, seed, window, cx| {
                        this.inputs.focus(key, seed);
                        window.focus(&this.focus_handle, cx);
                    },
                )),
            )
            .child(
                pill_button("isl-note-add", t, "+ Catat", true, t.accent)
                    .px_2p5()
                    .text_size(px(10.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.submit_note_input(cx);
                    })),
            );

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(timer_card)
            .child(notes_scroll)
            .child(add_note_row)
    }
}

impl gpui::Render for KansoIslandView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.controller.active_theme();
        let t = ThemeTokens::from_theme(&th);
        let cfg = self.controller.island_config();

        if !self.controller.is_island_active() || !cfg.floating_desktop {
            if !self.closing {
                self.closing = true;
                window.remove_window();
            }
            return div().size_full().bg(with_alpha(t.bg_root, 0.0));
        }

        let hwnd = Self::extract_win32_hwnd(window).unwrap_or(0);
        if hwnd != 0 && self.last_applied_stealth != Some(cfg.stream_safe_stealth) {
            apply_island_window_stealth(hwnd, cfg.stream_safe_stealth);
            self.last_applied_stealth = Some(cfg.stream_safe_stealth);
        }

        let tucked = hwnd != 0 && cfg.auto_hide_fullscreen && !self.expanded && is_other_app_fullscreen(hwnd);
        self.fullscreen_tucked = tucked;

        let alerts = self.controller.health_alerts();
        let banner = self.active_banner();
        let has_proactive = cfg.proactive_alerts && (!alerts.is_empty() || banner.is_some());

        let morph = if self.expanded {
            IslandMorph::Expanded
        } else if has_proactive {
            IslandMorph::AlertBanner
        } else if tucked {
            IslandMorph::FullscreenTuck
        } else {
            IslandMorph::Compact
        };

        if self.last_applied_morph != Some(morph) {
            let (mw, mh) = morph.dimensions();
            window.resize(size(px(mw), px(mh)));
            if hwnd != 0 {
                position_island_window_top_center(hwnd, mw, mh, window.scale_factor());
            }
            self.last_applied_morph = Some(morph);
        }

        let snap = self.controller.island_snapshot_context();
        let timer = self.controller.island_timer();
        let channels = self.controller.audio_channels();
        let mic_ch = channels
            .iter()
            .find(|c| {
                matches!(c.source_kind, AudioSourceKind::Microphone)
                    || c.id.to_ascii_lowercase().contains("mic")
            });
        let (mic_rms, mic_peak, mic_muted) = mic_ch
            .map(|c| (c.rms_db, c.peak_db, c.muted))
            .unwrap_or((-60.0, -60.0, snap.mic_muted));

        let outer = div()
            .size_full()
            .bg(with_alpha(t.bg_root, 0.0))
            .font_family(t.font_family.clone())
            .text_color(t.text);

        let shell = match morph {
            IslandMorph::FullscreenTuck => div()
                .id("isl-tuck")
                .size_full()
                .cursor_pointer()
                .bg(ThemeTokens::tint(t.accent, 0.85))
                .rounded_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expanded = true;
                    cx.notify();
                }))
                .into_any_element(),

            IslandMorph::Compact => {
                let status_col = if snap.is_streaming {
                    t.danger
                } else if snap.is_recording {
                    t.warn
                } else {
                    t.ok
                };
                let status_txt = if timer.running {
                    Self::format_timer(timer.remaining_secs)
                } else if snap.is_streaming {
                    format!("LIVE • {}", snap.active_scene_name)
                } else if snap.is_recording {
                    format!("REC • {}", snap.active_scene_name)
                } else {
                    snap.active_scene_name.clone()
                };

                div()
                    .id("isl-compact")
                    .size_full()
                    .px_2p5()
                    .bg(with_alpha(t.bg_root, 0.96))
                    .border(t.border_w)
                    .border_color(if snap.is_streaming {
                        t.danger
                    } else {
                        t.card_border
                    })
                    .rounded_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = true;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .flex_1()
                            .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(status_col))
                            .child(ph_icon(icons::SPARKLE, 12.0, t.accent2))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .truncate()
                                    .child(status_txt),
                            ),
                    )
                    .child(
                        div()
                            .w(px(64.0))
                            .child(led_vu_meter_sized(mic_rms, mic_peak, mic_muted, 8, 6.0, &t)),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                "isl-cmp-mic",
                                &t,
                                icons::MICROPHONE,
                                "",
                                mic_muted,
                                t.danger,
                            )
                            .px_1p5()
                            .py_0p5(),
                            if mic_muted {
                                "Aktifkan Mikrofon"
                            } else {
                                "Bisukan Mikrofon"
                            },
                            None,
                            &t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.run_action_now(
                                IslandToolAction::ToggleMicMute { muted: !mic_muted },
                                cx,
                            );
                        })),
                    )
                    .into_any_element()
            }

            IslandMorph::AlertBanner => {
                let first_alert = alerts.first().cloned();
                let (is_err, text_msg) = if let Some(ref al) = first_alert {
                    (true, al.message.clone())
                } else if let Some((ok, ref m)) = banner {
                    (!ok, m.clone())
                } else {
                    (false, "Pemberitahuan Kanso Island".to_string())
                };
                let accent_c = if is_err { t.danger } else { t.ok };

                div()
                    .id("isl-alert")
                    .size_full()
                    .px_3()
                    .bg(with_alpha(t.bg_root, 0.97))
                    .border(t.border_w)
                    .border_color(accent_c)
                    .rounded_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .id("isl-al-msg")
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.expanded = true;
                                cx.notify();
                            }))
                            .child(ph_icon(
                                if is_err { icons::WARNING } else { icons::SPARKLE },
                                13.0,
                                accent_c,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(accent_c)
                                    .truncate()
                                    .child(text_msg),
                            ),
                    )
                    .when_some(first_alert, |el, al| {
                        let kind = al.kind;
                        el.child(
                            pill_icon_button(
                                "isl-al-fix",
                                &t,
                                icons::FIRST_AID,
                                "Perbaiki",
                                true,
                                t.danger,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_action_now(
                                    IslandToolAction::QuickFixHealthAlert { kind },
                                    cx,
                                );
                            })),
                        )
                    })
                    .child(
                        with_tooltip(
                            pill_icon_button("isl-al-exp", &t, icons::CARET_DOWN, "", false, t.accent)
                                .px_1p5()
                                .py_0p5(),
                            "Buka panel Kanso Island",
                            None,
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.expanded = true;
                            this.transient_banner = None;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            }

            IslandMorph::Expanded => {
                let header = div()
                    .w_full()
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
                            .child(ph_icon(icons::SPARKLE, 14.0, t.accent2))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child("Kanso Island"),
                            )
                            .child(badge_chip(
                                &t,
                                if cfg.stream_safe_stealth {
                                    "Stealth ON"
                                } else {
                                    "Stealth OFF"
                                },
                                if cfg.stream_safe_stealth { t.ok } else { t.muted },
                                true,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(
                                pill_icon_button(
                                    "isl-to-inapp",
                                    &t,
                                    icons::ARROW_SQUARE_OUT,
                                    "Ke In-App",
                                    false,
                                    t.muted,
                                )
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut next = this.controller.island_config();
                                    next.floating_desktop = false;
                                    this.controller.set_island_config(next);
                                    cx.notify();
                                })),
                            )
                            .child(
                                with_tooltip(
                                    pill_icon_button(
                                        "isl-collapse",
                                        &t,
                                        icons::CARET_UP,
                                        "",
                                        false,
                                        t.accent,
                                    )
                                    .px_1p5()
                                    .py_0p5(),
                                    "Ciutkan ke bilah ringkas",
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.expanded = false;
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button("isl-off", &t, icons::X, "OFF", true, t.danger)
                                    .px_2()
                                    .py_0p5()
                                    .text_size(px(10.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = this.controller.set_island_enabled(false);
                                        cx.notify();
                                    })),
                            ),
                    );

                let mut tabs_row = div().w_full().flex().flex_row().gap_1();
                for (tab, id, lbl) in [
                    (IslandTab::Copilot, "isl-tab-cp", "Co-Pilot"),
                    (IslandTab::Controls, "isl-tab-ct", "Kontrol"),
                    (IslandTab::Chat, "isl-tab-ch", "Chat"),
                    (IslandTab::TimerNotes, "isl-tab-tn", "Timer & Catatan"),
                ] {
                    tabs_row = tabs_row.child(
                        pill_button(id, &t, lbl, self.tab == tab, t.accent)
                            .flex_1()
                            .py_0p5()
                            .text_size(px(10.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tab = tab;
                                cx.notify();
                            })),
                    );
                }

                let body = match self.tab {
                    IslandTab::Copilot => self.render_copilot_tab(&t, cx),
                    IslandTab::Controls => self.render_controls_tab(&snap, &t, cx),
                    IslandTab::Chat => self.render_chat_tab(&t, cx),
                    IslandTab::TimerNotes => self.render_timer_notes_tab(&t, cx),
                };

                let status_banner = banner.map(|(ok, txt)| {
                    let c = if ok { t.ok } else { t.danger };
                    div()
                        .w_full()
                        .px_2()
                        .py_1()
                        .bg(ThemeTokens::tint(c, 0.14))
                        .border(px(1.0))
                        .border_color(c)
                        .rounded(px(t.radius_btn))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c)
                        .truncate()
                        .child(txt)
                });

                div()
                    .id("isl-expanded")
                    .track_focus(&self.focus_handle)
                    .size_full()
                    .p_3()
                    .bg(with_alpha(t.bg_root, 0.98))
                    .border(t.border_w)
                    .border_color(t.accent)
                    .rounded(px(t.radius_card.max(18.0)))
                    .shadow(t.card_shadow())
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.inputs.focused_key.is_some() {
                            this.inputs.blur();
                            cx.notify();
                        }
                    }))
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                        let key = ev.keystroke.key.as_str();
                        if key.eq_ignore_ascii_case("enter") {
                            if this.inputs.is_focused("island.query") {
                                this.submit_query_input(false, cx);
                                this.inputs.blur();
                                cx.notify();
                                return;
                            }
                            if this.inputs.is_focused("island.note") {
                                this.submit_note_input(cx);
                                this.inputs.blur();
                                cx.notify();
                                return;
                            }
                        } else if key.eq_ignore_ascii_case("escape") {
                            if this.inputs.focused_key.is_some() {
                                this.inputs.blur();
                            } else {
                                this.expanded = false;
                            }
                            cx.notify();
                            return;
                        }
                        if this.inputs.handle_key_down(ev, cx) {
                            cx.notify();
                        }
                    }))
                    .child(header)
                    .child(tabs_row)
                    .when_some(status_banner, |el, b| el.child(b))
                    .child(body)
                    .into_any_element()
            }
        };

        outer.child(shell)
    }
}

pub fn open_kanso_island_window(controller: Arc<StudioController>, cx: &mut App) {
    if ISLAND_WIN_OPEN.swap(true, Ordering::SeqCst) {
        return;
    }

    let origin_x = if let Some(disp) = cx.primary_display() {
        let b = disp.bounds();
        b.origin.x + (b.size.width - px(288.0)) / 2.0
    } else {
        px(500.0)
    };
    let bounds = Bounds {
        origin: point(origin_x, px(8.0)),
        size: size(px(288.0), px(40.0)),
    };

    let options = WindowOptions {
        kind: WindowKind::PopUp,
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        focus: false,
        show: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };

    let open_task = cx.open_window(options, move |_, cx| {
        cx.new(|cx| KansoIslandView::new(controller.clone(), cx))
    });
    cx.spawn(async move |_cx| {
        if let Err(err) = open_task.await {
            ISLAND_WIN_OPEN.store(false, Ordering::SeqCst);
            tracing::warn!("Gagal membuka jendela Kanso Island: {err}");
        }
    })
    .detach();
}
