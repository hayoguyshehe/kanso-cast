use core_types::{ChatPlatform, LayerTransform};
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

use crate::app::KansoCastApp;
use crate::canvas_overlay::ResizeCorner;
use crate::components::{
    badge_chip, cta_button, pill_button, pill_icon_button, studio_card, with_tooltip,
};
use crate::icons::{self, ph_icon};
use crate::input::render_text_input;
use crate::popouts::open_live_feed_popout;
use crate::theme::{ThemeTokens, hsla_rgb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspaceMode {
    Setup,
    OnAir,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayoutPreset {
    CreatorStudio,
    LaptopSingle,
    VerticalTikTok,
}

impl LayoutPreset {
    pub fn label(self) -> &'static str {
        match self {
            LayoutPreset::CreatorStudio => "Creator Studio",
            LayoutPreset::LaptopSingle => "Laptop 1-Layar",
            LayoutPreset::VerticalTikTok => "Vertikal TikTok/Shorts",
        }
    }

    pub fn next(self) -> Self {
        match self {
            LayoutPreset::CreatorStudio => LayoutPreset::LaptopSingle,
            LayoutPreset::LaptopSingle => LayoutPreset::VerticalTikTok,
            LayoutPreset::VerticalTikTok => LayoutPreset::CreatorStudio,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LiveFeedTab {
    Chat,
    Activity,
    QuickDeck,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatPlatformFilter {
    All,
    YouTube,
    Twitch,
    TikTok,
}

#[derive(Clone, Debug)]
pub struct ActivityEvent {
    pub id: String,
    pub kind: &'static str,
    pub accent_tag: &'static str,
    pub author: String,
    pub detail: String,
    pub timestamp: String,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ArmedAction {
    StopLive,
    DeleteScene(String),
    DeleteLayer(String, String),
    DeleteProfile(String),
    RestoreBackup(String),
    DeleteStreamTarget(String),
    ClearActivityFeed,
    ResetHtmlTemplate(String),
    DeleteHtmlTemplate(String),
    ResetOverlayPack(String),
    DeleteOverlayPack(String),
    DeleteOverlayWidget(String, usize),
    DeleteLocalePack(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergedDeckTab {
    Scenes,
    Layers,
}

#[derive(Clone, Debug)]
pub enum ActiveDrag {
    RightDock {
        start_x: f32,
        start_w: f32,
    },
    LeftSidebar {
        start_x: f32,
        start_w: f32,
    },
    BottomDeck {
        start_y: f32,
        start_h: f32,
    },
    PortraitChat {
        start_y: f32,
        start_h: f32,
    },
    AudioFader {
        channel_id: String,
        start_x: f32,
        start_vol: f32,
        track_w: f32,
    },
    CanvasLayerMove {
        scene_id: String,
        layer_id: String,
        is_portrait: bool,
        start_x: f32,
        start_y: f32,
        orig: LayerTransform,
        mon_w: f32,
        mon_h: f32,
    },
    CanvasLayerResize {
        scene_id: String,
        layer_id: String,
        is_portrait: bool,
        corner: ResizeCorner,
        start_x: f32,
        start_y: f32,
        orig: LayerTransform,
        mon_w: f32,
        mon_h: f32,
    },
}

pub fn render_live_feed_dock(
    app: &KansoCastApp,
    t: &ThemeTokens,
    dock_w_opt: Option<f32>,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let tabs: [(LiveFeedTab, &'static str, &'static str, String); 3] = [
        (LiveFeedTab::Chat, "chat", icons::CHAT, app.i18n.tr("live.tab_chat")),
        (
            LiveFeedTab::Activity,
            "activity",
            icons::BELL,
            app.i18n.tr("live.tab_activity"),
        ),
        (
            LiveFeedTab::QuickDeck,
            "quickdeck",
            icons::LIGHTNING,
            app.i18n.tr("live.tab_quickdeck"),
        ),
    ];

    let mut tab_bar = div()
        .w_full()
        .p_1()
        .bg(t.bg_card)
        .border(t.border_w)
        .border_color(t.card_border)
        .rounded(px(t.radius_btn))
        .flex()
        .flex_row()
        .gap_1();

    for (tab, key, ic, lbl) in tabs {
        let active = app.live_feed_tab == tab;
        let fg = if active {
            if t.is_brutalist() || t.is_sakuga() {
                t.on_accent
            } else {
                t.accent
            }
        } else {
            t.muted
        };
        let bg = if active {
            if t.is_brutalist() || t.is_sakuga() {
                t.accent
            } else {
                ThemeTokens::tint(t.accent, 0.16)
            }
        } else {
            t.bg_card
        };
        let b_col = if active {
            if t.is_brutalist() || t.is_sakuga() {
                t.border
            } else {
                t.accent
            }
        } else {
            t.bg_card
        };

        tab_bar = tab_bar.child(
            div()
                .id(SharedString::from(format!("live-tab-{key}")))
                .flex_1()
                .py_1()
                .cursor_pointer()
                .bg(bg)
                .border(t.border_w)
                .border_color(b_col)
                .rounded(px(t.radius_btn))
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_1()
                .child(ph_icon(ic, 12.5, fg))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(fg)
                        .child(lbl),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.live_feed_tab = tab;
                    cx.notify();
                })),
        );
    }

    let body = match app.live_feed_tab {
        LiveFeedTab::Chat => render_live_chat_tab(app, t, cx),
        LiveFeedTab::Activity => render_activity_tab(app, t, cx),
        LiveFeedTab::QuickDeck => render_quick_deck_tab(app, t, cx),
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

    base.p_2()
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
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(ph_icon(icons::BROADCAST, 14.0, t.ok))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(12.5))
                                .text_color(t.text)
                                .child("Live Feed"),
                        )
                        .child(badge_chip(t, "On-Air", t.ok, true)),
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
                                    "live-popout-win",
                                    t,
                                    icons::ARROW_SQUARE_OUT,
                                    "",
                                    false,
                                    t.accent2,
                                )
                                .px_1p5()
                                .py_0p5(),
                                "Lepas Live Feed ke Jendela Monitor ke-2",
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                open_live_feed_popout(this.controller.clone(), cx);
                                this.status_toast = Some((
                                    true,
                                    "Jendela Popout Live Feed dibuka (Monitor 2)".into(),
                                ));
                                cx.notify();
                            })),
                        )
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    "live-switch-setup",
                                    t,
                                    icons::SLIDERS,
                                    "Setup",
                                    false,
                                    t.accent,
                                )
                                .px_2()
                                .py_0p5(),
                                "Beralih ke tab Setup Studio",
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace_mode = WorkspaceMode::Setup;
                                this.save_layout_if_enabled();
                                cx.notify();
                            })),
                        ),
                ),
        )
        .child(tab_bar)
        .child(body)
}

fn conn_dot(label: &str, status: &str, active_col: gpui::Hsla, t: &ThemeTokens) -> Div {
    let connected = status.to_ascii_lowercase().contains("connect")
        && !status.to_ascii_lowercase().contains("disconnect");
    let dot_col = if connected { active_col } else { t.muted };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .px_1p5()
        .py_0p5()
        .bg(t.recessed_bg)
        .border(px(1.0))
        .border_color(t.card_border)
        .rounded(px(t.radius_btn.min(4.0)))
        .child(
            div()
                .size(px(6.0))
                .rounded(px(if t.is_brutalist() || t.is_retro() { 0.0 } else { 99.0 }))
                .bg(dot_col),
        )
        .child(
            div()
                .text_size(px(9.5))
                .font_weight(FontWeight::BOLD)
                .text_color(if connected { t.text } else { t.muted })
                .child(label.to_string()),
        )
}

fn render_live_chat_tab(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let installed = app.controller.is_module_installed("mod.live-chat-pro");
    let status = app.controller.chat_pro_status();
    let vis = app.controller.chat_pro_overlay_visible();
    let all_msgs = app.controller.chat_pro_messages();
    let filtered_msgs: Vec<_> = all_msgs
        .into_iter()
        .filter(|m| match app.chat_filter {
            ChatPlatformFilter::All => true,
            ChatPlatformFilter::YouTube => m.platform == ChatPlatform::YouTube,
            ChatPlatformFilter::Twitch => m.platform == ChatPlatform::Twitch,
            ChatPlatformFilter::TikTok => m.platform == ChatPlatform::TikTok,
        })
        .collect();

    let filters: [(ChatPlatformFilter, &str, &str); 4] = [
        (ChatPlatformFilter::All, "all", "Semua"),
        (ChatPlatformFilter::YouTube, "yt", "YT"),
        (ChatPlatformFilter::Twitch, "tw", "TW"),
        (ChatPlatformFilter::TikTok, "tt", "TT"),
    ];
    let mut filter_row = div().w_full().flex().flex_row().gap_1();
    for (flt, key, lbl) in filters {
        filter_row = filter_row.child(
            pill_button(
                SharedString::from(format!("chat-flt-{key}")),
                t,
                lbl,
                app.chat_filter == flt,
                t.accent,
            )
            .flex_1()
            .px_1p5()
            .py_0p5()
            .text_size(px(10.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chat_filter = flt;
                cx.notify();
            })),
        );
    }

    let mut feed_scroll = div()
        .id("live-dock-chat-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .p_1p5()
        .bg(t.recessed_bg)
        .border(t.border_w)
        .border_color(t.card_border)
        .rounded(px(t.radius_card))
        .flex()
        .flex_col()
        .gap_1p5();

    if filtered_msgs.is_empty() {
        feed_scroll = feed_scroll.child(
            div()
                .w_full()
                .p_3()
                .bg(t.bg_card)
                .border(t.border_w)
                .border_color(t.card_border)
                .rounded(px(t.radius_card))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.5))
                        .text_color(t.text)
                        .child("Belum ada pesan chat masuk"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child(if installed {
                            "Hubungkan YouTube, Twitch, atau TikTok untuk membaca chat langsung tanpa Alt-Tab."
                        } else {
                            "Modul Live Chat Pro bersifat Zero-Bloat (0 MB sebelum diaktifkan). Aktifkan 1 klik atau uji chat di bawah."
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            cta_button("live-chat-seed", t, icons::CHAT, "+ Uji Pesan", t.ok)
                                .flex_1()
                                .py_1()
                                .text_size(px(10.5))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.controller.is_module_installed("mod.live-chat-pro") {
                                        let _ = this.controller.install_module("mod.live-chat-pro");
                                    }
                                    this.controller.chat_pro_push_test(
                                        ChatPlatform::YouTube,
                                        "RakaGaming",
                                        "Gambar stream mulus banget 60fps!",
                                    );
                                    this.controller.chat_pro_push_test(
                                        ChatPlatform::TikTok,
                                        "NadiaVibes",
                                        "Halo kak! Mic-nya jernih gak ada noise",
                                    );
                                    this.controller.chat_pro_push_test(
                                        ChatPlatform::Twitch,
                                        "BimaDev",
                                        "Wih rapi banget layout On-Air-nya!",
                                    );
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_icon_button(
                                "live-chat-cfg",
                                t,
                                icons::GEAR,
                                "Atur",
                                false,
                                t.accent,
                            )
                            .px_2()
                            .py_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.controller.is_module_installed("mod.live-chat-pro") {
                                    let _ = this.controller.install_module("mod.live-chat-pro");
                                }
                                this.workspace_mode = WorkspaceMode::Setup;
                                this.active_dock_tab = SharedString::from("discover");
                                this.active_module_tab = Some("mod.live-chat-pro".to_string());
                                cx.notify();
                            })),
                        ),
                ),
        );
    } else {
        for msg in filtered_msgs.iter().rev().take(60).rev() {
            let (plat_lbl, plat_col) = match msg.platform {
                ChatPlatform::YouTube => ("YT", t.danger),
                ChatPlatform::Twitch => ("TW", t.accent2),
                ChatPlatform::TikTok => ("TT", t.accent),
            };
            let card_border = if msg.is_donation { t.warn } else { t.card_border };
            feed_scroll = feed_scroll.child(
                div()
                    .w_full()
                    .p_1p5()
                    .bg(if msg.is_donation {
                        ThemeTokens::tint(t.warn, 0.14)
                    } else {
                        t.bg_card
                    })
                    .border(px(1.0))
                    .border_color(card_border)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_col()
                    .gap_0p5()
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
                                    .child(badge_chip(t, plat_lbl, plat_col, false))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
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
                    .when(msg.is_donation && !msg.donation_label.is_empty(), |el| {
                        el.child(badge_chip(t, msg.donation_label.clone(), t.warn, true))
                    })
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text)
                            .child(msg.text.clone()),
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
                        .gap_1()
                        .child(conn_dot("YT", &status.youtube_status, t.danger, t))
                        .child(conn_dot("TW", &status.twitch_status, t.accent2, t))
                        .child(conn_dot("TT", &status.tiktok_status, t.accent, t)),
                )
                .child(
                    pill_button(
                        "live-chat-overlay-tog",
                        t,
                        if vis { "Di Kanvas" } else { "Lokal Saja" },
                        vis,
                        t.ok,
                    )
                    .px_1p5()
                    .py_0p5()
                    .text_size(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.controller.is_module_installed("mod.live-chat-pro") {
                            let _ = this.controller.install_module("mod.live-chat-pro");
                        }
                        this.controller.set_chat_pro_overlay_visible(!vis);
                        cx.notify();
                    })),
                ),
        )
        .child(filter_row)
        .child(feed_scroll)
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().child(render_text_input(
                    "live-chat-quick-inp",
                    "live.chat_quick",
                    "Kirim catatan / uji chat...",
                    "",
                    false,
                    app,
                    t,
                    cx,
                )))
                .child(
                    cta_button("live-chat-send", t, icons::ARROW_RIGHT, "Kirim", t.accent)
                        .px_2p5()
                        .py_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.controller.is_module_installed("mod.live-chat-pro") {
                                let _ = this.controller.install_module("mod.live-chat-pro");
                            }
                            let msg = this.inputs.value("live.chat_quick", "");
                            let trimmed = msg.trim();
                            if !trimmed.is_empty() {
                                this.controller.chat_pro_push_test(
                                    ChatPlatform::YouTube,
                                    "Host",
                                    trimmed,
                                );
                                this.inputs.set("live.chat_quick", "");
                            }
                            cx.notify();
                        })),
                ),
        )
}

fn render_activity_tab(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let markers = app.controller.highlight_markers();

    let mut feed_scroll = div()
        .id("live-dock-activity-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .p_1p5()
        .bg(t.recessed_bg)
        .border(t.border_w)
        .border_color(t.card_border)
        .rounded(px(t.radius_card))
        .flex()
        .flex_col()
        .gap_1p5();

    if app.activity_feed.is_empty() && markers.is_empty() {
        feed_scroll = feed_scroll.child(
            div()
                .w_full()
                .p_3()
                .bg(t.bg_card)
                .border(t.border_w)
                .border_color(t.card_border)
                .rounded(px(t.radius_card))
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.5))
                        .text_color(t.text)
                        .child("Feed Aktivitas & Donasi Kosong"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child("Donasi Saweria/Trakteer, status live, dan highlight marker rekaman tampil di sini secara real-time."),
                ),
        );
    } else {
        for ev in app.activity_feed.iter().rev() {
            let col = match ev.accent_tag {
                "warn" => t.warn,
                "ok" => t.ok,
                "accent2" => t.accent2,
                _ => t.accent,
            };
            feed_scroll = feed_scroll.child(
                div()
                    .w_full()
                    .p_1p5()
                    .bg(t.bg_card)
                    .border(px(1.0))
                    .border_color(if ev.accent_tag == "warn" { col } else { t.card_border })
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
                            .gap_1()
                            .child(badge_chip(t, ev.kind, col, ev.accent_tag == "warn"))
                            .child(
                                div()
                                    .font_family(t.mono_family.clone())
                                    .text_size(px(9.5))
                                    .text_color(t.muted)
                                    .child(ev.timestamp.clone()),
                            ),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.0))
                            .text_color(t.text)
                            .child(ev.author.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.muted)
                            .child(ev.detail.clone()),
                    ),
            );
        }

        for m in markers.iter().rev() {
            feed_scroll = feed_scroll.child(
                div()
                    .w_full()
                    .p_1p5()
                    .bg(t.bg_card)
                    .border(px(1.0))
                    .border_color(t.card_border)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(badge_chip(t, "Marker", t.accent2, false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_1p5()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(t.text)
                            .child(m.label.clone()),
                    )
                    .child(
                        div()
                            .font_family(t.mono_family.clone())
                            .text_size(px(10.0))
                            .text_color(t.muted)
                            .child(format!("@{}s", m.timestamp_secs)),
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
            div()
                .w_full()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    cta_button("act-test-don", t, icons::SPARKLE, "+ Uji Donasi", t.warn)
                        .flex_1()
                        .py_1()
                        .text_size(px(10.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.push_activity(
                                "Saweria",
                                "warn",
                                "DinaKawaii • Rp 50.000",
                                "Semangat live-nya bang! Coba tes pindah scene.",
                            );
                            cx.notify();
                        })),
                )
                .child(
                    pill_icon_button("act-drop-mark", t, icons::BOOKMARK, "+ Tandai", false, t.accent2)
                        .px_2()
                        .py_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let m = this.controller.drop_highlight_marker("Highlight");
                            this.push_activity(
                                "Highlight",
                                "accent2",
                                "Marker Rekaman",
                                format!("Ditandai @ {}s", m.timestamp_secs),
                            );
                            cx.notify();
                        })),
                )
                .child({
                    let clear_armed = app.is_armed(&ArmedAction::ClearActivityFeed);
                    with_tooltip(
                        pill_icon_button(
                            "act-clear",
                            t,
                            icons::TRASH,
                            if clear_armed { "Yakin?" } else { "" },
                            clear_armed,
                            t.danger,
                        )
                        .px_1p5()
                        .py_1(),
                        "Bersihkan riwayat aktivitas & marker",
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.arm_or_confirm(
                            ArmedAction::ClearActivityFeed,
                            "Klik ikon hapus sekali lagi untuk membersihkan semua aktivitas & marker",
                        ) {
                            this.activity_feed.clear();
                            this.controller.clear_highlight_markers();
                            this.status_toast =
                                Some((true, "Feed aktivitas & marker dibersihkan".into()));
                        }
                        cx.notify();
                    }))
                }),
        )
        .child(feed_scroll)
}

fn render_quick_deck_tab(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let scenes = app.controller.scenes();
    let active_id = app.controller.active_scene_id();
    let pads = app.controller.soundboard_pads();
    let sb_installed = app.controller.is_module_installed("mod.soundboard-tts");
    let shield_on = app.controller.is_privacy_shield_active();
    let mic_muted = app
        .controller
        .audio_channels()
        .into_iter()
        .find(|c| c.id == "mic")
        .map(|c| c.muted)
        .unwrap_or(false);

    let mut scene_grid = div().w_full().flex().flex_row().flex_wrap().gap_1();
    for (idx, sc) in scenes.into_iter().enumerate() {
        let sid = sc.id.clone();
        let active = sc.id == active_id;
        scene_grid = scene_grid.child(
            pill_button(
                SharedString::from(format!("qd-sc-{idx}")),
                t,
                sc.name,
                active,
                t.accent,
            )
            .px_2()
            .py_1()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.controller.set_active_scene(&sid);
                cx.notify();
            })),
        );
    }

    let mut pad_grid = div().w_full().flex().flex_row().flex_wrap().gap_1();
    for (idx, pad) in pads.into_iter().enumerate() {
        let pid = pad.id.clone();
        pad_grid = pad_grid.child(
            pill_button(
                SharedString::from(format!("qd-pad-{idx}")),
                t,
                pad.label,
                false,
                hsla_rgb(pad.color),
            )
            .px_2()
            .py_1()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Err(err) = this.controller.soundboard_play_pad(&pid) {
                    this.status_toast = Some((false, err.to_string()));
                }
                cx.notify();
            })),
        );
    }

    let scroll = div()
        .id("live-dock-qd-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            studio_card(t, Some(t.accent))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.0))
                        .text_color(t.text)
                        .child("Pindah Adegan Cepat (Live)"),
                )
                .child(scene_grid),
        )
        .child(
            studio_card(t, Some(t.warn))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.0))
                        .text_color(t.text)
                        .child("Aksi Cepat Produser"),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_icon_button("qd-clip", t, icons::FILM_STRIP, "Simpan Klip", false, t.warn)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.controller.replay_stats().is_running {
                                        let _ = this.controller.start_replay_buffer();
                                    }
                                    match this.controller.save_replay_clip() {
                                        Ok(p) => {
                                            this.status_toast =
                                                Some((true, format!("Klip: {}", p.display())));
                                            this.push_activity(
                                                "Klip",
                                                "warn",
                                                "Klip Replay Disimpan",
                                                p.display().to_string(),
                                            );
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_icon_button("qd-snap", t, icons::CAMERA, "Snapshot", false, t.accent2)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    match this.controller.take_program_snapshot() {
                                        Ok(p) => {
                                            this.status_toast =
                                                Some((true, format!("Snapshot: {}", p.display())));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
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
                            pill_icon_button(
                                "qd-privacy",
                                t,
                                if shield_on { icons::SHIELD_WARNING } else { icons::SHIELD_CHECK },
                                if shield_on { "Privasi ON" } else { "Privasi Shield" },
                                shield_on,
                                t.danger,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let _ = this.controller.toggle_privacy_shield();
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "qd-mic-mute",
                                t,
                                if mic_muted { icons::SPEAKER_SLASH } else { icons::MICROPHONE },
                                if mic_muted { "Mic Bisu" } else { "Bisukan Mic" },
                                mic_muted,
                                t.danger,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(mic) = this
                                    .controller
                                    .audio_channels()
                                    .into_iter()
                                    .find(|c| c.id == "mic")
                                {
                                    this.controller.set_audio_channel("mic", mic.volume, !mic.muted);
                                }
                                cx.notify();
                            })),
                        ),
                ),
        )
        .child(
            studio_card(t, Some(t.ok))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.0))
                                .text_color(t.text)
                                .child("Soundboard"),
                        )
                        .when(!sb_installed, |el| {
                            el.child(
                                pill_button("qd-sb-enable", t, "Aktifkan", false, t.ok)
                                    .px_2()
                                    .py_0p5()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let _ = this.controller.install_module("mod.soundboard-tts");
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(if sb_installed {
                    pad_grid
                } else {
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child("Modul Soundboard & TTS tidak memakan RAM sebelum diaktifkan.")
                }),
        );

    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(scroll)
}
