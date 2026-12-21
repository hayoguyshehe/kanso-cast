use std::sync::Arc;
use std::time::Duration;

use core_types::ChatPlatform;
use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, FontWeight, ImageSource, KeyDownEvent,
    ObjectFit, RenderImage, SharedString, TaskExt, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, img, prelude::*, px, size,
};
use studio_core::controller::StudioController;

use crate::components::{badge_chip, cta_button, fit_aspect, pill_button, pill_icon_button};
use crate::icons::{self, ph_icon};
use crate::input::InputStore;
use crate::live_dock::{ChatPlatformFilter, LiveFeedTab};
use crate::theme::{ThemeTokens, hsla_rgb};

pub struct LiveFeedPopoutView {
    pub controller: Arc<StudioController>,
    pub focus_handle: FocusHandle,
    pub inputs: InputStore,
    pub tab: LiveFeedTab,
    pub chat_filter: ChatPlatformFilter,
}

impl LiveFeedPopoutView {
    pub fn new(
        controller: Arc<StudioController>,
        live_refresh: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        if live_refresh {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(180))
                        .await;
                    let alive = this.update(cx, |_, cx| cx.notify());
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        Self {
            controller,
            focus_handle: cx.focus_handle(),
            inputs: InputStore::default(),
            tab: LiveFeedTab::Chat,
            chat_filter: ChatPlatformFilter::All,
        }
    }

    pub fn submit_popout_chat(&mut self, allow_fallback: bool) {
        let txt = self.inputs.value("pop.chat", "");
        let trimmed = txt.trim();
        let msg = if !trimmed.is_empty() {
            trimmed.to_string()
        } else if allow_fallback {
            "Pesan uji dari jendela popout Monitor ke-2!".to_string()
        } else {
            return;
        };
        if !self.controller.is_module_installed("mod.live-chat-pro") {
            let _ = self.controller.install_module("mod.live-chat-pro");
        }
        self.controller
            .chat_pro_push_test(ChatPlatform::YouTube, "Host", &msg);
        self.inputs.set("pop.chat", "");
    }
}

impl gpui::Render for LiveFeedPopoutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.controller.active_theme();
        let t = ThemeTokens::from_theme(&th);
        let status = self.controller.chat_pro_status();
        let msgs = self.controller.chat_pro_messages();
        let vis = self.controller.chat_pro_overlay_visible();
        let scenes = self.controller.scenes();
        let active_id = self.controller.active_scene_id();
        let markers = self.controller.highlight_markers();

        let filtered: Vec<_> = msgs
            .into_iter()
            .filter(|m| match self.chat_filter {
                ChatPlatformFilter::All => true,
                ChatPlatformFilter::YouTube => m.platform == ChatPlatform::YouTube,
                ChatPlatformFilter::Twitch => m.platform == ChatPlatform::Twitch,
                ChatPlatformFilter::TikTok => m.platform == ChatPlatform::TikTok,
            })
            .collect();

        let tab_bar = div()
            .w_full()
            .p_1()
            .bg(t.bg_card)
            .border(t.border_w)
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_row()
            .gap_1()
            .child(
                pill_icon_button(
                    "pop-tab-chat",
                    &t,
                    icons::CHAT,
                    "Chat",
                    self.tab == LiveFeedTab::Chat,
                    t.accent,
                )
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = LiveFeedTab::Chat;
                    cx.notify();
                })),
            )
            .child(
                pill_icon_button(
                    "pop-tab-act",
                    &t,
                    icons::BELL,
                    "Marker",
                    self.tab == LiveFeedTab::Activity,
                    t.accent,
                )
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = LiveFeedTab::Activity;
                    cx.notify();
                })),
            )
            .child(
                pill_icon_button(
                    "pop-tab-qd",
                    &t,
                    icons::LIGHTNING,
                    "Adegan",
                    self.tab == LiveFeedTab::QuickDeck,
                    t.accent,
                )
                .flex_1()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.tab = LiveFeedTab::QuickDeck;
                    cx.notify();
                })),
            );

        let body = match self.tab {
            LiveFeedTab::Chat => {
                let mut flt_row = div().w_full().flex().flex_row().gap_1();
                for (f, k, lbl) in [
                    (ChatPlatformFilter::All, "all", "Semua"),
                    (ChatPlatformFilter::YouTube, "yt", "YT"),
                    (ChatPlatformFilter::Twitch, "tw", "TW"),
                    (ChatPlatformFilter::TikTok, "tt", "TT"),
                ] {
                    flt_row = flt_row.child(
                        pill_button(
                            SharedString::from(format!("pop-flt-{k}")),
                            &t,
                            lbl,
                            self.chat_filter == f,
                            t.accent,
                        )
                        .flex_1()
                        .py_0p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.chat_filter = f;
                            cx.notify();
                        })),
                    );
                }

                let mut scroll = div()
                    .id("popout-chat-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p_2()
                    .bg(t.recessed_bg)
                    .border(t.border_w)
                    .border_color(t.card_border)
                    .rounded(px(t.radius_card))
                    .flex()
                    .flex_col()
                    .gap_1p5();

                if filtered.is_empty() {
                    scroll = scroll.child(
                        div()
                            .p_3()
                            .bg(t.bg_card)
                            .border(t.border_w)
                            .border_color(t.card_border)
                            .rounded(px(t.radius_card))
                            .text_size(px(11.0))
                            .text_color(t.muted)
                            .child("Menunggu pesan chat YouTube / Twitch / TikTok masuk..."),
                    );
                } else {
                    for msg in filtered.iter().rev().take(80).rev() {
                        let (plat_lbl, plat_col) = match msg.platform {
                            ChatPlatform::YouTube => ("YT", t.danger),
                            ChatPlatform::Twitch => ("TW", t.accent2),
                            ChatPlatform::TikTok => ("TT", t.accent),
                        };
                        scroll = scroll.child(
                            div()
                                .w_full()
                                .p_1p5()
                                .bg(t.bg_card)
                                .border(px(1.0))
                                .border_color(t.card_border)
                                .rounded(px(t.radius_btn))
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap_1()
                                                .child(badge_chip(&t, plat_lbl, plat_col, false))
                                                .child(
                                                    div()
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_size(px(10.5))
                                                        .text_color(t.text)
                                                        .child(msg.author.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family(t.mono_family.clone())
                                                .text_size(px(9.5))
                                                .text_color(t.muted)
                                                .child(msg.timestamp.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text)
                                        .child(msg.text.clone()),
                                ),
                        );
                    }
                }

                let q = self.inputs.value("pop.chat", "");
                let chat_focused = self.inputs.is_focused("pop.chat");
                let chat_display = if q.is_empty() && !chat_focused {
                    "Ketik catatan host atau uji chat...".to_string()
                } else if chat_focused {
                    format!("{q}|")
                } else {
                    q.clone()
                };
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(t.muted)
                                    .child(format!(
                                        "YT: {} • TW: {} • TT: {}",
                                        status.youtube_status,
                                        status.twitch_status,
                                        status.tiktok_status
                                    )),
                            )
                            .child(
                                pill_button(
                                    "pop-chat-vis",
                                    &t,
                                    if vis { "Di Kanvas" } else { "Lokal" },
                                    vis,
                                    t.ok,
                                )
                                .px_1p5()
                                .py_0p5()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.controller.set_chat_pro_overlay_visible(!vis);
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(flt_row)
                    .child(scroll)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(
                                div()
                                    .id("pop-chat-inp")
                                    .flex_1()
                                    .min_w_0()
                                    .px_2()
                                    .py_1()
                                    .cursor_text()
                                    .bg(t.recessed_bg)
                                    .border(if chat_focused { px(2.0) } else { t.border_w })
                                    .border_color(if chat_focused {
                                        t.accent
                                    } else {
                                        t.card_border
                                    })
                                    .rounded(px(t.radius_btn))
                                    .text_size(px(11.0))
                                    .text_color(if q.is_empty() && !chat_focused {
                                        t.muted
                                    } else {
                                        t.text
                                    })
                                    .truncate()
                                    .child(chat_display)
                                    .on_click(cx.listener(|this, _, window: &mut Window, cx| {
                                        let seed = this.inputs.value("pop.chat", "");
                                        this.inputs.focus("pop.chat", &seed);
                                        window.focus(&this.focus_handle, cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                cta_button("pop-chat-send", &t, icons::CHAT, "+ Uji", t.ok)
                                    .px_2p5()
                                    .py_1()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.submit_popout_chat(true);
                                        cx.notify();
                                    })),
                            ),
                    )
            }
            LiveFeedTab::Activity => {
                let mut scroll = div()
                    .id("popout-act-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p_2()
                    .bg(t.recessed_bg)
                    .border(t.border_w)
                    .border_color(t.card_border)
                    .rounded(px(t.radius_card))
                    .flex()
                    .flex_col()
                    .gap_1p5();
                if markers.is_empty() {
                    scroll = scroll.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.muted)
                            .child("Belum ada Highlight Marker. Klik tombol di bawah untuk menandai momen."),
                    );
                } else {
                    for m in markers.iter().rev() {
                        scroll = scroll.child(
                            div()
                                .p_1p5()
                                .bg(t.bg_card)
                                .border(px(1.0))
                                .border_color(t.card_border)
                                .rounded(px(t.radius_btn))
                                .flex()
                                .flex_row()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text)
                                        .child(m.label.clone()),
                                )
                                .child(badge_chip(&t, format!("@{}s", m.timestamp_secs), t.accent2, false)),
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
                        cta_button("pop-mark-add", &t, icons::BOOKMARK, "+ Tandai Highlight", t.accent2)
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let _ = this.controller.drop_highlight_marker("Highlight");
                                cx.notify();
                            })),
                    )
                    .child(scroll)
            }
            LiveFeedTab::QuickDeck => {
                let mut grid = div().w_full().flex().flex_col().gap_1p5();
                for (i, sc) in scenes.into_iter().enumerate() {
                    let sid = sc.id.clone();
                    grid = grid.child(
                        pill_button(
                            SharedString::from(format!("pop-sc-{i}")),
                            &t,
                            sc.name,
                            sc.id == active_id,
                            t.accent,
                        )
                        .w_full()
                        .justify_start()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.set_active_scene(&sid);
                            cx.notify();
                        })),
                    );
                }
                div().flex_1().min_h_0().w_full().flex().flex_col().gap_2().child(grid)
            }
        };

        div()
            .id("popout-live-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .p_2p5()
            .bg(t.bg_root)
            .text_color(t.text)
            .font_family(t.font_family.clone())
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
                if ev.keystroke.key.eq_ignore_ascii_case("enter")
                    && this.inputs.is_focused("pop.chat")
                {
                    this.submit_popout_chat(false);
                    this.inputs.blur();
                    cx.notify();
                    return;
                }
                if this.inputs.handle_key_down(ev, cx) {
                    cx.notify();
                }
            }))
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
                            .child(ph_icon(icons::BROADCAST, 15.0, t.ok))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.0))
                                    .text_color(t.text)
                                    .child("Live Feed Popout"),
                            ),
                    )
                    .child(badge_chip(&t, "Monitor 2", t.ok, true)),
            )
            .child(tab_bar)
            .child(body)
    }
}

pub struct ProjectorPopoutView {
    pub controller: Arc<StudioController>,
    pub preview_image: Option<Arc<RenderImage>>,
    pub last_seq: u64,
    pub show_safe_zone: bool,
}

impl ProjectorPopoutView {
    pub fn new(
        controller: Arc<StudioController>,
        live_refresh: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        if live_refresh {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(33))
                        .await;
                    let alive = this.update(cx, |app, cx| {
                        app.refresh_frame();
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        let mut view = Self {
            controller,
            preview_image: None,
            last_seq: 0,
            show_safe_zone: false,
        };
        view.refresh_frame();
        view
    }

    pub fn refresh_frame(&mut self) {
        if let Some(frame) = self.controller.latest_preview() {
            if frame.seq != self.last_seq {
                self.last_seq = frame.seq;
                if let Some(img) = crate::app::KansoCastApp::rgba_frame_to_render_image(&frame) {
                    self.preview_image = Some(img);
                }
            }
        }
    }
}

impl gpui::Render for ProjectorPopoutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.controller.active_theme();
        let t = ThemeTokens::from_theme(&th);
        let cfg = self.controller.config();
        let s_stats = self.controller.stream_stats();
        let vp = window.viewport_size();
        let (cw, ch) = cfg.canvas_mode.dimensions();
        let aspect = (cw.max(1) as f32) / (ch.max(1) as f32);
        let (mw, mh) = fit_aspect(
            (vp.width.as_f32() - 24.0).max(200.0),
            (vp.height.as_f32() - 60.0).max(160.0),
            aspect,
        );

        div()
            .id("projector-popout-root")
            .size_full()
            .bg(hsla_rgb([10, 11, 15]))
            .text_color(t.text)
            .font_family(t.font_family.clone())
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(36.0))
                    .w_full()
                    .px_3()
                    .bg(t.bg_panel)
                    .border_b(px(1.0))
                    .border_color(t.card_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(badge_chip(
                                &t,
                                if s_stats.is_streaming {
                                    "PROGRAM • LIVE"
                                } else {
                                    "PROGRAM PROJECTOR"
                                },
                                if s_stats.is_streaming { t.ok } else { t.accent },
                                true,
                            ))
                            .child(
                                div()
                                    .font_family(t.mono_family.clone())
                                    .text_size(px(10.5))
                                    .text_color(t.muted)
                                    .child(format!("{cw}×{ch} • {} FPS", cfg.fps)),
                            ),
                    )
                    .child(
                        pill_button(
                            "proj-safe-tog",
                            &t,
                            "Garis Aman 9:16",
                            self.show_safe_zone,
                            t.accent,
                        )
                        .px_2()
                        .py_0p5()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_safe_zone = !this.show_safe_zone;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .w(px(mw))
                            .h(px(mh))
                            .bg(hsla_rgb([16, 15, 22]))
                            .border(px(1.0))
                            .border_color(t.card_border)
                            .rounded(px(t.radius_card))
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(self.preview_image.clone(), |el, handle| {
                                el.child(
                                    img(ImageSource::Render(handle))
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                )
                            })
                            .when(self.preview_image.is_none(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.muted)
                                        .child("Program Output Projector Siap"),
                                )
                            })
                            .when(self.show_safe_zone, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left_1_3()
                                        .right_1_3()
                                        .border_l(px(1.0))
                                        .border_r(px(1.0))
                                        .border_color(ThemeTokens::tint(t.accent, 0.55)),
                                )
                            }),
                    ),
            )
    }
}

pub fn open_live_feed_popout(controller: Arc<StudioController>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(420.0), px(760.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(320.0), px(440.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("KansoCast — Live Feed Popout".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, move |_, cx| {
        cx.new(|cx| LiveFeedPopoutView::new(controller.clone(), true, cx))
    })
    .detach_and_log_err(cx);
}

pub fn open_projector_popout(controller: Arc<StudioController>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(960.0), px(580.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(480.0), px(300.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("KansoCast — Program Projector".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(options, move |_, cx| {
        cx.new(|cx| ProjectorPopoutView::new(controller.clone(), true, cx))
    })
    .detach_and_log_err(cx);
}
