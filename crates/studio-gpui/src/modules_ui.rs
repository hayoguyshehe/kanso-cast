use std::path::PathBuf;

use core_types::{
    AiProviderKind, AiSeoRequest, ChatPlatform, LayerFilter, LayerTransform, LayerVisibility,
    OverlayWidget, OverlayWidgetKind, SceneLayer, SourceKind,
};
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};
use kanso_modules::auto_subtitle::SubtitleBackend;
use kanso_modules::auto_switcher::SceneSwitchRule;
use kanso_modules::clip_trimmer::ClipExportMode;
use kanso_modules::stream_deck::list_hid_keyboards;

use crate::app::KansoCastApp;
use crate::components::{badge_chip, cta_button, pill_button, pill_icon_button, studio_card};
use crate::icons;
use crate::input::render_text_input;
use crate::theme::{ThemeTokens, hsla_rgb};

pub fn render_qr_grid(size: usize, bits: &[bool], cell_px: f32, t: &ThemeTokens) -> Div {
    let black = hsla_rgb([14, 14, 18]);
    let white = hsla_rgb([250, 250, 252]);
    let mut grid = div()
        .p_2()
        .bg(white)
        .border(t.border_w)
        .border_color(t.border)
        .rounded(px(t.radius_btn))
        .flex()
        .flex_col();

    for y in 0..size {
        let mut row = div().flex().flex_row();
        for x in 0..size {
            let dark = bits.get(y * size + x).copied().unwrap_or(false);
            row = row.child(
                div()
                    .w(px(cell_px))
                    .h(px(cell_px))
                    .bg(if dark { black } else { white }),
            );
        }
        grid = grid.child(row);
    }
    grid
}

fn add_feed_layer_btn(
    elem_id: &'static str,
    label: &'static str,
    module_id: &'static str,
    feed_id: &'static str,
    layer_name: &'static str,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> gpui::Stateful<Div> {
    cta_button(elem_id, t, icons::PLUS_CIRCLE, label, t.accent2).on_click(cx.listener(
        move |this, _, _, cx| {
            let sid = this.edited_scene_id();
            let lid = KansoCastApp::unique_layer_id(feed_id);
            this.controller.add_layer(
                &sid,
                SceneLayer {
                    id: lid.clone(),
                    name: layer_name.to_string(),
                    source_kind: SourceKind::ModuleFeed {
                        module_id: module_id.to_string(),
                        feed_id: feed_id.to_string(),
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::pip_bottom_right(),
                    portrait: LayerTransform::portrait_top_webcam(),
                    filter: LayerFilter::default(),
                },
            );
            this.selected_layer_id = Some(lid);
            this.status_toast = Some((true, format!("{layer_name} ditambahkan ke adegan")));
            cx.notify();
        },
    ))
}

pub fn render_module_panel(
    app: &KansoCastApp,
    module_id: &str,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let title = app
        .controller
        .module_catalog()
        .into_iter()
        .find(|m| m.id == module_id)
        .map(|m| m.name)
        .unwrap_or_else(|| module_id.to_string());

    let mut wrap = div().w_full().flex().flex_col().gap_2().child(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_1p5()
            .child(
                pill_button("mod-back-catalog", t, "<- Katalog Modul", false, t.accent)
                    .px_2()
                    .py_0p5()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_module_tab = None;
                        cx.notify();
                    })),
            )
            .child(badge_chip(t, module_id.to_string(), t.accent2, true)),
    );

    let body = match module_id {
        "mod.stream-deck" => render_stream_deck(app, t, cx),
        "mod.cast-device" => render_cast_device(app, t, cx),
        "mod.ai-seo" => render_ai_seo(app, t, cx),
        "mod.overlay-builder" => render_overlay_builder(app, t, cx),
        "mod.live-chat-pro" => render_live_chat_pro(app, t, cx),
        "mod.audio-enhance" => render_audio_enhance(app, t, cx),
        "mod.webcam-enhance" => render_webcam_enhance(t, cx),
        "mod.auto-subtitle" => render_auto_subtitle(app, t, cx),
        "mod.pngtuber" => render_pngtuber(app, t, cx),
        "mod.vrm-vtuber" => render_vrm(app, t, cx),
        "mod.live2d-vtuber" => render_live2d(app, t, cx),
        "mod.clip-trimmer" => render_clip_trimmer(app, t, cx),
        "mod.soundboard-tts" => render_soundboard(app, t, cx),
        "mod.auto-switcher" => render_auto_switcher(app, t, cx),
        "mod.virtual-camera" => render_virtual_camera(app, t),
        "mod.browser-source" => render_browser_source(app, t, cx),
        "mod.guest-collab" => render_guest_collab(app, t, cx),
        _ => studio_card(t, Some(t.accent)).child(
            div()
                .text_size(px(11.0))
                .text_color(t.muted)
                .child("Panel modul tidak ditemukan."),
        ),
    };

    wrap = wrap
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(12.5))
                .text_color(t.text)
                .child(title),
        )
        .child(body);
    wrap
}

fn render_stream_deck(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let mut card = studio_card(t, Some(t.accent2));
    if let Some((lan_url, port, qr_opt, bound_kbd)) = app.controller.deck_status() {
        card = card
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text)
                    .child(format!("URL Web Deck (Port {port}): {lan_url}")),
            )
            .when_some(qr_opt, |el, (sz, bits)| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(render_qr_grid(sz, &bits, 4.0, t)),
                )
            })
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.accent2)
                    .child("Tombol Makro Cepat:"),
            );

        let buttons = app.controller.deck_buttons();
        let mut grid = div().w_full().flex().flex_row().flex_wrap().gap_1p5();
        for (i, b) in buttons.into_iter().enumerate() {
            let act = b.action.clone();
            grid = grid.child(
                pill_button(
                    SharedString::from(format!("mod-deck-btn-{i}")),
                    t,
                    b.label,
                    false,
                    hsla_rgb(b.color),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.controller.dispatch_deck_action(act.clone());
                    this.status_toast = Some((true, "Aksi Stream Deck dikirim".to_string()));
                    cx.notify();
                })),
            );
        }
        card = card.child(grid);

        let kbds = list_hid_keyboards();
        card = card.child(div().h(px(1.0)).w_full().bg(t.border)).child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text)
                .child(format!("Keyboard USB Ekstra ({} terdeteksi):", kbds.len())),
        );
        if bound_kbd.is_some() {
            card = card.child(
                pill_button("deck-unbind-kbd", t, "Lepas Keyboard ke-2", true, t.danger).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.controller.deck_unbind_keyboard();
                        cx.notify();
                    }),
                ),
            );
        }
        for (i, kbd) in kbds.into_iter().take(4).enumerate() {
            let hid = kbd.handle_id;
            let is_bound = bound_kbd == Some(hid);
            card = card.child(
                pill_button(
                    SharedString::from(format!("deck-kbd-{i}")),
                    t,
                    kbd.label,
                    is_bound,
                    t.ok,
                )
                .w_full()
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let _ = this.controller.deck_bind_keyboard(hid);
                    cx.notify();
                })),
            );
        }
    }
    card
}

fn render_cast_device(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let mut card = studio_card(t, Some(t.accent));
    if let Some((lan_url, qr_opt, stats)) = app.controller.cast_status() {
        card = card
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text)
                    .child(format!("Mirror HP Tanpa Aplikasi: {lan_url}")),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!(
                        "Frame Nirkabel: {} ({}) • Network: {} • ADB: {} device",
                        stats.wireless_frames,
                        stats.wireless_resolution,
                        stats.network_frames,
                        stats.adb_devices.len()
                    )),
            )
            .when_some(qr_opt, |el, (sz, bits)| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(render_qr_grid(sz, &bits, 4.0, t)),
                )
            })
            .child(add_feed_layer_btn(
                "cast-add-layer",
                "+ Tambah Cast ke Layar",
                "mod.cast-device",
                "wireless",
                "Cast Device (Wireless)",
                t,
                cx,
            ))
            .child(
                render_text_input(
                    "cast-pull-url",
                    "cast.pull_url",
                    "srt://... / rtsp://... / http://...",
                    "",
                    false,
                    app,
                    t,
                    cx,
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1p5()
                    .child(
                        pill_button(
                            "cast-pull-start",
                            t,
                            "Pull Stream LAN",
                            stats.network_pull_active,
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let url = this.inputs.value("cast.pull_url", "");
                            match this.controller.cast_start_network_pull(&url) {
                                Ok(()) => {
                                    this.status_toast = Some((true, "LAN Cast Pull dimulai".to_string()));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button("cast-pull-stop", t, "Stop Pull", false, t.danger).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.cast_stop_network_pull();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                pill_button("cast-adb-launch", t, "Mirror Android USB (scrcpy)", false, t.ok)
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Err(err) = this.controller.cast_launch_android_scrcpy(None) {
                            this.status_toast = Some((false, err.to_string()));
                        }
                        cx.notify();
                    })),
            );
    }
    card
}

fn render_ai_seo(app: &KansoCastApp, t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    let cfg = app.controller.ai_config();
    let cfg_prov = cfg.clone();
    let providers = [
        AiProviderKind::Gemini,
        AiProviderKind::OpenAi,
        AiProviderKind::DeepSeek,
        AiProviderKind::Anthropic,
        AiProviderKind::OpenRouter,
        AiProviderKind::CustomOpenAi,
    ];

    let mut card = studio_card(t, Some(t.accent))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(11.0)).text_color(t.muted).child("Provider:"))
                .child(
                    pill_button("ai-cycle-prov", t, cfg.provider.label(), true, t.accent).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let mut next = cfg_prov.clone();
                            let idx = providers
                                .iter()
                                .position(|p| *p == next.provider)
                                .map(|i| (i + 1) % providers.len())
                                .unwrap_or(0);
                            next.provider = providers[idx];
                            next.model = next.provider.default_model().to_string();
                            this.inputs.set("ai.model", next.model.clone());
                            this.controller.set_ai_config(next);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(render_text_input(
            "ai-api-key",
            "ai.api_key",
            "Tempel API Key AI Anda (BYOK)...",
            &cfg.api_key,
            true,
            app,
            t,
            cx,
        ))
        .child(render_text_input(
            "ai-model-inp",
            "ai.model",
            "Model ID",
            &cfg.model,
            false,
            app,
            t,
            cx,
        ))
        .child(render_text_input(
            "ai-topic-inp",
            "ai.topic",
            "Topik Stream (mis: Push Rank Valorant)",
            "Push Rank Santai Malam Ini",
            false,
            app,
            t,
            cx,
        ))
        .child(render_text_input(
            "ai-game-inp",
            "ai.game",
            "Game / Kategori",
            "Valorant",
            false,
            app,
            t,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1p5()
                .child(
                    pill_icon_button("ai-run-offline", t, icons::SPARKLE, "Template Offline", false, t.accent2)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let req = AiSeoRequest {
                                topic: this.inputs.value("ai.topic", "Live Stream Seru"),
                                game_or_category: this.inputs.value("ai.game", "Gaming"),
                                language: "Indonesia".to_string(),
                                tone: "Santai & Ramah".to_string(),
                                target_platform: "YouTube & TikTok".to_string(),
                            };
                            match this.controller.run_ai_seo(&req, false) {
                                Ok(_) => this.status_toast = Some((true, "SEO offline selesai dibuat".to_string())),
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                )
                .child(
                    cta_button("ai-run-api", t, icons::MAGIC_WAND, "Generate AI", t.accent)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut next_cfg = this.controller.ai_config();
                            next_cfg.api_key = this.inputs.value("ai.api_key", &next_cfg.api_key);
                            next_cfg.model = this.inputs.value("ai.model", &next_cfg.model);
                            this.controller.set_ai_config(next_cfg);
                            let req = AiSeoRequest {
                                topic: this.inputs.value("ai.topic", "Live Stream Seru"),
                                game_or_category: this.inputs.value("ai.game", "Gaming"),
                                language: "Indonesia".to_string(),
                                tone: "Energetik".to_string(),
                                target_platform: "YouTube".to_string(),
                            };
                            match this.controller.run_ai_seo(&req, true) {
                                Ok(_) => this.status_toast = Some((true, "AI SEO selesai!".to_string())),
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                ),
        );

    if let Some(res) = app.controller.last_ai_seo() {
        let top_title = res.titles.first().cloned().unwrap_or_default();
        card = card
            .child(div().h(px(1.0)).w_full().bg(t.border))
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.ok)
                    .child(format!("Judul: {top_title}")),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!("Tags: {}", res.tags.join(", "))),
            );
    }
    card
}

fn get_or_default_active_pack(app: &KansoCastApp) -> (String, core_types::CustomOverlayPack) {
    let packs = app.controller.overlay_packs();
    let pid = app
        .controller
        .active_overlay_pack_id()
        .unwrap_or_else(|| "pack-custom".to_string());
    let pack = packs
        .into_iter()
        .find(|p| p.id == pid)
        .unwrap_or(core_types::CustomOverlayPack {
            id: pid.clone(),
            name: "Custom Pack".to_string(),
            author: "Creator".to_string(),
            widgets: Vec::new(),
        });
    (pid, pack)
}

fn sync_widget_inputs_from_pack(
    app: &mut KansoCastApp,
    pack_id: &str,
    widget_idx: usize,
) {
    if let Some(pack) = app
        .controller
        .overlay_packs()
        .into_iter()
        .find(|p| p.id == pack_id)
    {
        if pack.widgets.is_empty() {
            app.selected_overlay_widget_idx = 0;
            app.inputs.clear_key("ovl.w_title");
            app.inputs.clear_key("ovl.w_subtitle");
        } else {
            let idx = widget_idx.min(pack.widgets.len() - 1);
            app.selected_overlay_widget_idx = idx;
            let w = &pack.widgets[idx];
            app.inputs.set("ovl.w_title", w.title.clone());
            app.inputs.set("ovl.w_subtitle", w.subtitle.clone());
        }
    }
}

fn render_overlay_builder(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let packs = app.controller.overlay_packs();
    let active_id = app.controller.active_overlay_pack_id();
    let templates = app.controller.html_overlay_templates();
    let active_cat = app.overlay_template_category.as_ref();
    let dup_label = app.inputs.value("ovl.dup_name", "");
    let base_url_opt = app.controller.overlay_templates_base_url();

    let mut card = studio_card(t, Some(t.accent2))
        // --- Section A: 19 Free Editable HTML Broadcast Studios ---
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("19 Template Studio Gratis (Editable)"),
                )
                .child(badge_chip(t, "100% Free", t.ok, true)),
        )
        .child(
            div()
                .text_size(px(10.0))
                .text_color(t.muted)
                .child(
                    base_url_opt
                        .map(|u| format!("Server Studio Aktif: {u}/index.html"))
                        .unwrap_or_else(|| {
                            "Edit di Studio HTML (browser) atau langsung ubah widget native di bawah.".to_string()
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_1p5()
                .child(
                    cta_button(
                        "ovl-open-hub",
                        t,
                        icons::GLOBE,
                        "Buka Hub (19 Studio)",
                        t.accent2,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        match this.controller.open_overlay_templates_hub() {
                            Ok(url) => {
                                this.status_toast = Some((true, format!("Hub 19 Template dibuka: {url}")));
                            }
                            Err(err) => {
                                this.status_toast = Some((false, err.to_string()));
                            }
                        }
                        cx.notify();
                    })),
                )
                .child(
                    pill_icon_button(
                        "ovl-open-tpl-dir",
                        t,
                        icons::FOLDER_OPEN,
                        "Folder HTML",
                        false,
                        t.accent,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.controller.open_overlay_templates_folder();
                        this.status_toast = Some((true, "Folder template editable dibuka".into()));
                        cx.notify();
                    })),
                ),
        )
        .child(render_text_input(
            "ovl-dup-name-inp",
            "ovl.dup_name",
            "Nama salinan kustom (opsional saat klik Duplikat)",
            "",
            false,
            app,
            t,
            cx,
        ));

    // Category filter tabs
    let mut cat_row = div().flex().flex_row().flex_wrap().gap_1();
    for (c_idx, cat) in ["Semua", "Horor", "Anti-Mainstream", "Hero & Awal", "Custom"]
        .into_iter()
        .enumerate()
    {
        let is_sel = active_cat == cat;
        cat_row = cat_row.child(
            pill_button(
                SharedString::from(format!("ovl-cat-{c_idx}")),
                t,
                cat,
                is_sel,
                t.accent2,
            )
            .px_2()
            .py_0p5()
            .text_size(px(10.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.overlay_template_category = SharedString::from(cat);
                cx.notify();
            })),
        );
    }
    card = card.child(cat_row);

    // Filtered scrollable gallery list
    let filtered: Vec<_> = templates
        .into_iter()
        .filter(|tpl| active_cat == "Semua" || tpl.category == active_cat)
        .collect();

    let mut tpl_scroll = div()
        .id("ovl-tpl-scroll")
        .max_h(px(280.0))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_1p5()
        .bg(t.recessed_bg)
        .border(px(1.0))
        .border_color(t.hairline)
        .rounded(px(t.radius_btn));

    if filtered.is_empty() {
        tpl_scroll = tpl_scroll.child(
            div()
                .p_2()
                .text_size(px(10.5))
                .text_color(t.muted)
                .child("Belum ada template Custom. Klik 'Duplikat' pada template mana saja untuk membuat versi kustom."),
        );
    } else {
        for (idx, tpl) in filtered.into_iter().enumerate() {
            let swatch = hsla_rgb([tpl.accent_rgba[0], tpl.accent_rgba[1], tpl.accent_rgba[2]]);
            let f_open = tpl.filename.clone();
            let f_canvas = tpl.filename.clone();
            let f_dup = tpl.filename.clone();
            let f_reset = tpl.filename.clone();
            let t_open = tpl.title.clone();
            let t_canvas = tpl.title.clone();
            let native_id = tpl.native_preset_id.clone();
            let is_native_active = active_id.as_deref() == Some(native_id.as_str());
            let dup_seed = dup_label.clone();

            tpl_scroll = tpl_scroll.child(
                div()
                    .w_full()
                    .p_2()
                    .bg(t.bg_panel)
                    .border(px(1.0))
                    .border_color(if is_native_active { t.accent2 } else { t.hairline })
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
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .flex_1()
                                    .child(div().w(px(9.0)).h(px(9.0)).rounded_full().bg(swatch))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.text)
                                            .truncate()
                                            .child(tpl.title),
                                    ),
                            )
                            .child(badge_chip(
                                t,
                                if tpl.is_builtin { tpl.category } else { "Custom".to_string() },
                                swatch,
                                false,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(t.muted)
                            .child(tpl.summary),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_1()
                            .child(
                                pill_icon_button(
                                    SharedString::from(format!("ovl-tpl-edit-{idx}")),
                                    t,
                                    icons::ARROW_SQUARE_OUT,
                                    "Edit Studio",
                                    false,
                                    t.accent,
                                )
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.open_html_overlay_template(&f_open) {
                                        Ok(u) => {
                                            this.status_toast = Some((true, format!("Studio '{t_open}' dibuka ({u})")));
                                        }
                                        Err(e) => {
                                            this.status_toast = Some((false, e.to_string()));
                                        }
                                    }
                                    cx.notify();
                                })),
                            )
                            .when(tpl.is_builtin, |el| {
                                el.child(
                                    pill_button(
                                        SharedString::from(format!("ovl-tpl-native-{idx}")),
                                        t,
                                        "Pakai Native",
                                        is_native_active,
                                        t.accent2,
                                    )
                                    .px_2()
                                    .py_0p5()
                                    .text_size(px(10.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.controller.set_active_overlay_pack(Some(native_id.clone()));
                                        sync_widget_inputs_from_pack(this, &native_id, 0);
                                        this.status_toast = Some((true, "Overlay native GPU diaktifkan".into()));
                                        cx.notify();
                                    })),
                                )
                            })
                            .child(
                                pill_button(
                                    SharedString::from(format!("ovl-tpl-canvas-{idx}")),
                                    t,
                                    "Ke Canvas",
                                    false,
                                    t.ok,
                                )
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.apply_html_template_to_browser_source(&f_canvas, &t_canvas) {
                                        Ok(url) => {
                                            let sid = this.edited_scene_id();
                                            let already_added = this
                                                .controller
                                                .scenes()
                                                .into_iter()
                                                .find(|s| s.id == sid)
                                                .is_some_and(|s| {
                                                    s.layers.iter().any(|l| {
                                                        matches!(
                                                            &l.source_kind,
                                                            SourceKind::ModuleFeed { module_id, feed_id }
                                                                if module_id == "mod.browser-source" && feed_id == "web"
                                                        )
                                                    })
                                                });
                                            if !already_added {
                                                let lid = KansoCastApp::unique_layer_id("web");
                                                this.controller.add_layer(
                                                    &sid,
                                                    SceneLayer {
                                                        id: lid.clone(),
                                                        name: format!("Overlay: {t_canvas}"),
                                                        source_kind: SourceKind::ModuleFeed {
                                                            module_id: "mod.browser-source".to_string(),
                                                            feed_id: "web".to_string(),
                                                        },
                                                        enabled: true,
                                                        visibility: LayerVisibility::Both,
                                                        landscape: LayerTransform::full_canvas(),
                                                        portrait: LayerTransform::full_canvas(),
                                                        filter: LayerFilter::default(),
                                                    },
                                                );
                                                this.selected_layer_id = Some(lid);
                                            }
                                            this.status_toast = Some((true, format!("Template HTML '{t_canvas}' aktif di Canvas ({url})")));
                                        }
                                        Err(e) => {
                                            this.status_toast = Some((false, e.to_string()));
                                        }
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                pill_icon_button(
                                    SharedString::from(format!("ovl-tpl-dup-{idx}")),
                                    t,
                                    icons::COPY,
                                    "Duplikat",
                                    false,
                                    t.muted,
                                )
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.duplicate_html_overlay_template(&f_dup, &dup_seed) {
                                        Ok(copy) => {
                                            this.overlay_template_category = SharedString::from("Custom");
                                            this.status_toast = Some((true, format!("Salinan '{}' dibuat", copy.filename)));
                                        }
                                        Err(e) => {
                                            this.status_toast = Some((false, e.to_string()));
                                        }
                                    }
                                    cx.notify();
                                })),
                            )
                            .when(tpl.is_builtin, |el| {
                                el.child(
                                    pill_icon_button(
                                        SharedString::from(format!("ovl-tpl-rst-{idx}")),
                                        t,
                                        icons::ARROW_CLOCKWISE,
                                        "Reset",
                                        false,
                                        t.warn,
                                    )
                                    .px_2()
                                    .py_0p5()
                                    .text_size(px(10.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        match this.controller.reset_html_overlay_template(&f_reset) {
                                            Ok(()) => {
                                                this.status_toast = Some((true, "Template HTML di-reset ke bawaan".into()));
                                            }
                                            Err(e) => {
                                                this.status_toast = Some((false, e.to_string()));
                                            }
                                        }
                                        cx.notify();
                                    })),
                                )
                            }),
                    ),
            );
        }
    }
    card = card.child(tpl_scroll);

    // --- Section B: Live In-App Native GPU Widget Editor ---
    let active_pack = active_id
        .as_ref()
        .and_then(|aid| packs.iter().find(|p| &p.id == aid))
        .cloned();

    card = card
        .child(div().h(px(1.0)).w_full().bg(t.hairline))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Editor Widget Native (Live GPU)"),
                )
                .child(
                    pill_button("ovl-clear", t, "Matikan", active_id.is_none(), t.muted).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.controller.set_active_overlay_pack(None);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(
                    pill_button("ovl-add-lower", t, "+ Lower Third", false, t.ok)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let (pid, mut pack) = get_or_default_active_pack(this);
                            pack.widgets.push(OverlayWidget {
                                id: KansoCastApp::unique_layer_id("ovw"),
                                label: "Lower Third".to_string(),
                                kind: OverlayWidgetKind::LowerThird,
                                x: 0.04,
                                y: 0.85,
                                w: 0.36,
                                h: 0.09,
                                bg_rgba: [15, 20, 30, 220],
                                accent_rgba: [244, 114, 182, 255],
                                text_rgba: [255, 255, 255, 255],
                                title: "KANSOCAST CREATOR".to_string(),
                                subtitle: "Live Streaming Sekarang".to_string(),
                                progress: 1.0,
                                visible: true,
                            });
                            let new_idx = pack.widgets.len() - 1;
                            this.controller.upsert_overlay_pack(pack);
                            this.controller.set_active_overlay_pack(Some(pid.clone()));
                            sync_widget_inputs_from_pack(this, &pid, new_idx);
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-goal", t, "+ Goal Bar", false, t.accent)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let (pid, mut pack) = get_or_default_active_pack(this);
                            pack.widgets.push(OverlayWidget {
                                id: KansoCastApp::unique_layer_id("ovg"),
                                label: "Goal Bar".to_string(),
                                kind: OverlayWidgetKind::GoalBar,
                                x: 0.03,
                                y: 0.04,
                                w: 0.28,
                                h: 0.055,
                                bg_rgba: [15, 23, 42, 215],
                                accent_rgba: [34, 211, 238, 255],
                                text_rgba: [248, 250, 252, 255],
                                title: "Follower Goal 70%".to_string(),
                                subtitle: String::new(),
                                progress: 0.70,
                                visible: true,
                            });
                            let new_idx = pack.widgets.len() - 1;
                            this.controller.upsert_overlay_pack(pack);
                            this.controller.set_active_overlay_pack(Some(pid.clone()));
                            sync_widget_inputs_from_pack(this, &pid, new_idx);
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-cam", t, "+ Cam Frame", false, t.accent2)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let (pid, mut pack) = get_or_default_active_pack(this);
                            pack.widgets.push(OverlayWidget {
                                id: KansoCastApp::unique_layer_id("ovc"),
                                label: "Webcam Frame".to_string(),
                                kind: OverlayWidgetKind::WebcamFrame,
                                x: 0.72,
                                y: 0.66,
                                w: 0.25,
                                h: 0.28,
                                bg_rgba: [15, 23, 42, 0],
                                accent_rgba: [52, 211, 153, 255],
                                text_rgba: [248, 250, 252, 255],
                                title: "FACECAM".to_string(),
                                subtitle: String::new(),
                                progress: 1.0,
                                visible: true,
                            });
                            let new_idx = pack.widgets.len() - 1;
                            this.controller.upsert_overlay_pack(pack);
                            this.controller.set_active_overlay_pack(Some(pid.clone()));
                            sync_widget_inputs_from_pack(this, &pid, new_idx);
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-ticker", t, "+ Ticker", false, t.warn)
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let (pid, mut pack) = get_or_default_active_pack(this);
                            pack.widgets.push(OverlayWidget {
                                id: KansoCastApp::unique_layer_id("ovt"),
                                label: "Ticker Bar".to_string(),
                                kind: OverlayWidgetKind::Ticker,
                                x: 0.10,
                                y: 0.91,
                                w: 0.80,
                                h: 0.055,
                                bg_rgba: [18, 20, 28, 220],
                                accent_rgba: [251, 191, 36, 255],
                                text_rgba: [248, 250, 252, 255],
                                title: "Selamat datang di live stream! Ramaikan chat~".to_string(),
                                subtitle: String::new(),
                                progress: 1.0,
                                visible: true,
                            });
                            let new_idx = pack.widgets.len() - 1;
                            this.controller.upsert_overlay_pack(pack);
                            this.controller.set_active_overlay_pack(Some(pid.clone()));
                            sync_widget_inputs_from_pack(this, &pid, new_idx);
                            cx.notify();
                        })),
                ),
        );

    if let Some(pack) = active_pack {
        let pack_id = pack.id.clone();
        let pid_dup = pack_id.clone();
        let pid_rst = pack_id.clone();

        card = card.child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_1()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.accent2)
                        .child(format!("Aktif: {}", pack.name)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button("ovl-pack-dup", t, "Duplikat Pack", false, t.muted)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.duplicate_overlay_pack(&pid_dup) {
                                        Ok(c) => {
                                            sync_widget_inputs_from_pack(this, &c.id, 0);
                                            this.status_toast = Some((true, format!("Pack '{}' dibuat", c.name)));
                                        }
                                        Err(e) => this.status_toast = Some((false, e.to_string())),
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("ovl-pack-rst", t, "Reset Pack", false, t.warn)
                                .px_2()
                                .py_0p5()
                                .text_size(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.controller.reset_overlay_pack_to_default(&pid_rst) {
                                        Ok(r) => {
                                            sync_widget_inputs_from_pack(this, &r.id, 0);
                                            this.status_toast = Some((true, "Pack di-reset ke bawaan".into()));
                                        }
                                        Err(e) => this.status_toast = Some((false, e.to_string())),
                                    }
                                    cx.notify();
                                })),
                        ),
                ),
        );

        if !pack.widgets.is_empty() {
            let w_idx = app.selected_overlay_widget_idx.min(pack.widgets.len() - 1);
            let mut w_pills = div().flex().flex_row().flex_wrap().gap_1();
            for (wi, w) in pack.widgets.iter().enumerate() {
                let pid_sel = pack_id.clone();
                w_pills = w_pills.child(
                    pill_button(
                        SharedString::from(format!("ovl-wsel-{wi}")),
                        t,
                        format!(
                            "{}{}",
                            if w.visible { "" } else { "[Off] " },
                            w.label
                        ),
                        wi == w_idx,
                        t.accent,
                    )
                    .px_2()
                    .py_0p5()
                    .text_size(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        sync_widget_inputs_from_pack(this, &pid_sel, wi);
                        cx.notify();
                    })),
                );
            }
            card = card.child(w_pills);

            let sel_w = &pack.widgets[w_idx];
            let p_save = pack.clone();
            let p_vis = pack.clone();
            let p_del = pack.clone();
            let w_vis_now = sel_w.visible;

            card = card
                .child(render_text_input(
                    "ovl-w-title-inp",
                    "ovl.w_title",
                    "Judul widget...",
                    &sel_w.title,
                    false,
                    app,
                    t,
                    cx,
                ))
                .child(render_text_input(
                    "ovl-w-sub-inp",
                    "ovl.w_subtitle",
                    "Subjudul / handle...",
                    &sel_w.subtitle,
                    false,
                    app,
                    t,
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "ovl-w-save",
                                t,
                                icons::CHECK,
                                "Simpan Teks",
                                true,
                                t.ok,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = p_save.clone();
                                if let Some(w) = next.widgets.get_mut(w_idx) {
                                    w.title = this.inputs.value("ovl.w_title", &w.title);
                                    w.subtitle = this.inputs.value("ovl.w_subtitle", &w.subtitle);
                                }
                                this.controller.upsert_overlay_pack(next);
                                this.status_toast = Some((true, "Teks widget diperbarui di GPU canvas".into()));
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "ovl-w-vis",
                                t,
                                if w_vis_now { icons::EYE } else { icons::EYE_SLASH },
                                if w_vis_now { "Tampil" } else { "Tersembunyi" },
                                w_vis_now,
                                t.accent,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = p_vis.clone();
                                if let Some(w) = next.widgets.get_mut(w_idx) {
                                    w.visible = !w.visible;
                                }
                                this.controller.upsert_overlay_pack(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "ovl-w-del",
                                t,
                                icons::TRASH,
                                "Hapus",
                                false,
                                t.danger,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = p_del.clone();
                                if w_idx < next.widgets.len() {
                                    next.widgets.remove(w_idx);
                                    let pid = next.id.clone();
                                    this.controller.upsert_overlay_pack(next);
                                    sync_widget_inputs_from_pack(this, &pid, w_idx.saturating_sub(1));
                                    cx.notify();
                                }
                            })),
                        ),
                );

            // Accent color swatches
            let mut color_row = div().flex().flex_row().flex_wrap().items_center().gap_1().child(
                div().text_size(px(10.0)).text_color(t.muted).child("Aksen:"),
            );
            for (ci, (cname, rgba)) in [
                ("Cyan", [34u8, 211, 238, 255]),
                ("Sakura", [244, 114, 182, 255]),
                ("Amber", [251, 191, 36, 255]),
                ("Merah", [244, 63, 94, 255]),
                ("Hijau", [52, 211, 153, 255]),
                ("Putih", [248, 250, 252, 255]),
            ]
            .into_iter()
            .enumerate()
            {
                let p_col = pack.clone();
                let swatch_c = hsla_rgb([rgba[0], rgba[1], rgba[2]]);
                color_row = color_row.child(
                    pill_button(
                        SharedString::from(format!("ovl-wcol-{ci}")),
                        t,
                        cname,
                        sel_w.accent_rgba == rgba,
                        swatch_c,
                    )
                    .px_1p5()
                    .py_0p5()
                    .text_size(px(9.5))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = p_col.clone();
                        if let Some(w) = next.widgets.get_mut(w_idx) {
                            w.accent_rgba = rgba;
                        }
                        this.controller.upsert_overlay_pack(next);
                        cx.notify();
                    })),
                );
            }
            card = card.child(color_row);

            // Layout nudges (X, Y, W)
            let mut pos_row = div().flex().flex_row().flex_wrap().items_center().gap_1().child(
                div().text_size(px(10.0)).text_color(t.muted).child("Posisi:"),
            );
            for (ni, (nlabel, dx, dy, dw)) in [
                ("X-", -0.02f32, 0.0f32, 0.0f32),
                ("X+", 0.02, 0.0, 0.0),
                ("Y-", 0.0, -0.02, 0.0),
                ("Y+", 0.0, 0.02, 0.0),
                ("W-", 0.0, 0.0, -0.03),
                ("W+", 0.0, 0.0, 0.03),
            ]
            .into_iter()
            .enumerate()
            {
                let p_pos = pack.clone();
                pos_row = pos_row.child(
                    pill_button(
                        SharedString::from(format!("ovl-wnudge-{ni}")),
                        t,
                        nlabel,
                        false,
                        t.accent,
                    )
                    .px_1p5()
                    .py_0p5()
                    .text_size(px(9.5))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = p_pos.clone();
                        if let Some(w) = next.widgets.get_mut(w_idx) {
                            w.x = (w.x + dx).clamp(0.0, 0.90);
                            w.y = (w.y + dy).clamp(0.0, 0.92);
                            w.w = (w.w + dw).clamp(0.08, 0.96);
                        }
                        this.controller.upsert_overlay_pack(next);
                        cx.notify();
                    })),
                );
            }
            card = card.child(pos_row);
        }
    }

    // Quick preset list (compact scrollable)
    let mut preset_scroll = div()
        .id("ovl-native-pack-scroll")
        .max_h(px(110.0))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_1();
    for (i, p) in packs.into_iter().enumerate() {
        let is_act = active_id.as_deref() == Some(p.id.as_str());
        let pid = p.id.clone();
        preset_scroll = preset_scroll.child(
            pill_button(
                SharedString::from(format!("ovl-pack-{i}")),
                t,
                format!("{} ({})", p.name, p.widgets.len()),
                is_act,
                t.accent,
            )
            .px_2()
            .py_0p5()
            .text_size(px(10.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.controller.set_active_overlay_pack(Some(pid.clone()));
                sync_widget_inputs_from_pack(this, &pid, 0);
                cx.notify();
            })),
        );
    }
    card = card.child(preset_scroll);

    // --- Section C: AI / Offline Prompt Generator ---
    card = card
        .child(div().h(px(1.0)).w_full().bg(t.hairline))
        .child(render_text_input(
            "ovl-ai-prompt",
            "ovl.prompt",
            "Buat preset baru via prompt (mis: tema sakura / cyber neon)",
            "Minimalis pastel pink streamer",
            false,
            app,
            t,
            cx,
        ))
        .child(
            cta_button("ovl-gen-ai", t, icons::MAGIC_WAND, "Generate Preset Baru", t.accent2)
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    let prompt = this.inputs.value("ovl.prompt", "Cyber Neon Pack");
                    match this.controller.generate_overlay_with_ai(&prompt) {
                        Ok(p) => {
                            sync_widget_inputs_from_pack(this, &p.id, 0);
                            this.status_toast = Some((true, format!("Overlay '{}' aktif", p.name)));
                        }
                        Err(err) => this.status_toast = Some((false, err.to_string())),
                    }
                    cx.notify();
                })),
        );

    card
}

fn render_live_chat_pro(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let st = app.controller.chat_pro_status();
    let msgs = app.controller.chat_pro_messages();
    let vis = app.controller.chat_pro_overlay_visible();
    let theme = app.controller.chat_pro_theme();

    let mut card = studio_card(t, Some(t.accent))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(10.5)).text_color(t.muted).child(format!(
                    "Twitch: {} • YT: {} • TT: {}",
                    st.twitch_status, st.youtube_status, st.tiktok_status
                )))
                .child(
                    pill_button("chat-vis-tog", t, if vis { "Di Canvas: ON" } else { "Di Canvas: OFF" }, vis, t.ok)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.set_chat_pro_overlay_visible(!vis);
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
                    div().flex_1().child(render_text_input(
                        "chat-tw-ch",
                        "chat.twitch",
                        "Channel Twitch...",
                        "",
                        false,
                        app,
                        t,
                        cx,
                    )),
                )
                .child(
                    pill_button("chat-tw-btn", t, "Twitch", false, t.accent2).on_click(
                        cx.listener(|this, _, _, cx| {
                            let ch = this.inputs.value("chat.twitch", "");
                            let _ = this.controller.chat_pro_connect_twitch(&ch);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    div().flex_1().child(render_text_input(
                        "chat-yt-id",
                        "chat.yt_video",
                        "YouTube Video ID / URL",
                        "",
                        false,
                        app,
                        t,
                        cx,
                    )),
                )
                .child(
                    pill_button("chat-yt-btn", t, "YouTube", false, t.danger).on_click(
                        cx.listener(|this, _, _, cx| {
                            let vid = this.inputs.value("chat.yt_video", "");
                            let key = this.inputs.value("ai.api_key", "");
                            if let Err(err) = this.controller.chat_pro_connect_youtube(&vid, &key) {
                                this.status_toast = Some((false, err.to_string()));
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    div().flex_1().child(render_text_input(
                        "chat-tt-ws",
                        "chat.tt_ws",
                        "ws://127.0.0.1:21213 (TikFinity)",
                        "ws://127.0.0.1:21213",
                        false,
                        app,
                        t,
                        cx,
                    )),
                )
                .child(
                    pill_button("chat-tt-btn", t, "TikTok", false, t.accent).on_click(
                        cx.listener(|this, _, _, cx| {
                            let ws = this.inputs.value("chat.tt_ws", "ws://127.0.0.1:21213");
                            if let Err(err) = this.controller.chat_pro_connect_tiktok(&ws, "tiktok") {
                                this.status_toast = Some((false, err.to_string()));
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button("chat-test-msg", t, "+ Uji Pesan", false, t.ok)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.chat_pro_push_test(
                                ChatPlatform::YouTube,
                                "Viewer01",
                                "Halo kak, gambar & suaranya jernih banget!",
                            );
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("chat-style-btn", t, format!("Tema: {}", theme.style), true, t.accent2)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut next = theme.clone();
                            next.style = match next.style.as_str() {
                                "Neon Card" => "Compact Minimal".to_string(),
                                "Compact Minimal" => "Sakura Bubble".to_string(),
                                _ => "Neon Card".to_string(),
                            };
                            this.controller.set_chat_pro_theme(next);
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("chat-disc-all", t, "Putus", false, t.danger).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.controller.chat_pro_disconnect_all();
                            cx.notify();
                        }),
                    ),
                ),
        );

    for m in msgs.iter().rev().take(4) {
        card = card.child(
            div()
                .text_size(px(10.5))
                .text_color(t.text)
                .child(format!("[{:?}] {}: {}", m.platform, m.author, m.text)),
        );
    }
    card
}

fn render_audio_enhance(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let chs = app.controller.audio_channels();
    let mic_pres = chs
        .iter()
        .find(|c| c.id == "mic")
        .map(|c| c.dsp.enhance.preset.clone())
        .unwrap_or_else(|| "Neutral".to_string());

    studio_card(t, Some(t.ok))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text)
                .child(format!("Preset Mic Aktif: {mic_pres}")),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.muted)
                .child("Preset Broadcast, Podcast, De-Esser, Sidechain Auto-Ducking, & Voice Pitch FX tersedia lengkap di tab Suara."),
        )
        .child(
            cta_button("jump-to-audio", t, icons::WAVEFORM, "Buka Kontrol Pro Suara", t.ok)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.active_module_tab = None;
                    this.active_dock_tab = SharedString::from("audio");
                    cx.notify();
                })),
        )
}

fn render_webcam_enhance(t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    studio_card(t, Some(t.accent))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.muted)
                .child("GPU Shader LUT, Exposure, Temperature/Tint, Skin Smoothing, Sharpening, & Portrait Bokeh Blur tersedia per-layer di tab Edit."),
        )
        .child(
            cta_button("jump-to-edit", t, icons::SLIDERS, "Buka Inspector Webcam", t.accent)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.active_module_tab = None;
                    this.active_dock_tab = SharedString::from("inspector");
                    cx.notify();
                })),
        )
}

fn render_auto_subtitle(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let cfg = app.controller.subtitle_config();
    let cues = app.controller.subtitle_cues();
    let status = app.controller.subtitle_status();
    let c1 = cfg.clone();
    let c2 = cfg.clone();

    let mut card = studio_card(t, Some(t.accent2))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.muted)
                .child(format!("Status: {status}")),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button(
                        "sub-ovl-tog",
                        t,
                        if cfg.overlay_enabled { "Caption Canvas: ON" } else { "Caption Canvas: OFF" },
                        cfg.overlay_enabled,
                        t.ok,
                    )
                    .flex_1()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = c1.clone();
                        next.overlay_enabled = !next.overlay_enabled;
                        this.controller.set_subtitle_config(next);
                        cx.notify();
                    })),
                )
                .child(
                    pill_button("sub-backend-cyc", t, cfg.backend.label(), true, t.accent2).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let mut next = c2.clone();
                            next.backend = match next.backend {
                                SubtitleBackend::OpenAiWhisper => SubtitleBackend::Deepgram,
                                SubtitleBackend::Deepgram => SubtitleBackend::GeminiAudio,
                                SubtitleBackend::GeminiAudio => SubtitleBackend::LocalWhisperCli,
                                SubtitleBackend::LocalWhisperCli => SubtitleBackend::OpenAiWhisper,
                            };
                            this.controller.set_subtitle_config(next);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(render_text_input(
            "sub-test-inp",
            "sub.test",
            "Ketik teks uji subtitle...",
            "Halo semuanya selamat datang di live stream!",
            false,
            app,
            t,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button("sub-push-test", t, "+ Uji Teks", false, t.accent)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let txt = this.inputs.value("sub.test", "Tes Live Subtitle KansoCast");
                            this.controller.subtitle_push_test_cue(&txt);
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("sub-export", t, "Export .SRT/.VTT", true, t.ok).on_click(
                        cx.listener(|this, _, _, cx| {
                            match this.controller.subtitle_export_now() {
                                Ok((srt, _)) => {
                                    this.status_toast = Some((true, format!("Transkrip: {}", srt.display())));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    pill_button("sub-clear", t, "Bersihkan", false, t.danger).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.controller.subtitle_clear();
                            cx.notify();
                        }),
                    ),
                ),
        );

    for cue in cues.iter().rev().take(3) {
        card = card.child(
            div()
                .text_size(px(10.5))
                .text_color(t.text)
                .child(format!("• {}", cue.text)),
        );
    }
    card
}

fn render_pngtuber(app: &KansoCastApp, t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    let cfg = app.controller.pngtuber_config();
    let state = app.controller.pngtuber_state();
    let c_up = cfg.clone();
    let card = studio_card(t, Some(t.accent))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text)
                .child(format!("Status Avatar: {:?} | Bounce {:.0}px", state, cfg.bounce_px)),
        )
        .child(render_text_input(
            "pngt-idle-inp",
            "pngtuber.idle",
            "Path sprite Idle PNG/WebP (kosong = maskot bawaan)",
            &cfg.idle_path,
            false,
            app,
            t,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button("pngt-save", t, "Simpan Sprite", true, t.accent).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let mut next = c_up.clone();
                            next.idle_path = this.inputs.value("pngtuber.idle", &next.idle_path);
                            this.controller.set_pngtuber_config(next);
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    add_feed_layer_btn(
                        "pngt-add-layer",
                        "+ Ke Layar",
                        "mod.pngtuber",
                        "avatar",
                        "PNGTuber Avatar",
                        t,
                        cx,
                    )
                    .flex_1(),
                ),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.muted)
                .child("Ekspresi Cepat:"),
        );

    let mut expr_row = div().flex().flex_row().flex_wrap().gap_1();
    for expr in ["Idle", "Joy", "Angry", "Surprised"] {
        expr_row = expr_row.child(
            pill_button(SharedString::from(format!("pngt-ex-{expr}")), t, expr, false, t.accent2)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.controller.pngtuber_trigger_expression(expr);
                    cx.notify();
                })),
        );
    }
    card.child(expr_row)
}

fn render_vrm(app: &KansoCastApp, t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    let mut card = studio_card(t, Some(t.accent2));
    if let Some((port, model_lbl, track)) = app.controller.vrm_status() {
        card = card
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text)
                    .child(format!(
                        "VSeeFace UDP Port: {port} • Model: {model_lbl} • Paket VMC: {}",
                        track.packets_received
                    )),
            )
            .child(render_text_input(
                "vrm-path-inp",
                "vrm.path",
                "Path file .vrm / .glb...",
                &app.controller.vrm_config().model_path,
                false,
                app,
                t,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("vrm-load", t, "Muat Model", true, t.accent2).on_click(
                            cx.listener(|this, _, _, cx| {
                                let p = this.inputs.value("vrm.path", "");
                                match this.controller.vrm_load_model(&PathBuf::from(p.trim())) {
                                    Ok(lbl) => this.status_toast = Some((true, format!("VRM dimuat: {lbl}"))),
                                    Err(err) => this.status_toast = Some((false, err.to_string())),
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        pill_button("vrm-clear", t, "Reset", false, t.muted).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.vrm_clear_model();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(add_feed_layer_btn(
                "vrm-add-layer",
                "+ Tambah VRM 3D ke Layar",
                "mod.vrm-vtuber",
                "avatar",
                "VRM 3D VTuber",
                t,
                cx,
            ));
    }
    card
}

fn render_live2d(app: &KansoCastApp, t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    let url = app.controller.live2d_vts_url();
    let status = app.controller.live2d_vts_status();
    let hotkeys = app.controller.live2d_hotkeys();
    let sdk = app.controller.live2d_probe_sdk();

    let mut card = studio_card(t, Some(t.accent))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text)
                .child(format!("VTube Studio Bridge: {status}")),
        )
        .child(render_text_input(
            "l2d-vts-url",
            "l2d.url",
            "ws://127.0.0.1:8001",
            &url,
            false,
            app,
            t,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button("l2d-sync", t, "Sync Hotkeys VTS", true, t.accent)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next_url = this.inputs.value("l2d.url", "ws://127.0.0.1:8001");
                            this.controller.set_live2d_vts_url(&next_url);
                            match this.controller.live2d_sync_hotkeys() {
                                Ok(list) => {
                                    this.status_toast =
                                        Some((true, format!("{} hotkey VTS tersinkron", list.len())));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("l2d-probe", t, "Cek Cubism SDK", false, t.accent2).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(res) = this.controller.live2d_probe_sdk() {
                                this.status_toast = Some((res.dll_found, res.message));
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .when_some(sdk, |el, s| {
            el.child(
                div()
                    .text_size(px(10.0))
                    .text_color(if s.dll_found { t.ok } else { t.muted })
                    .child(s.message),
            )
        });

    for (i, hk) in hotkeys.into_iter().take(6).enumerate() {
        let hid = hk.hotkey_id.clone();
        card = card.child(
            pill_button(
                SharedString::from(format!("l2d-hk-{i}")),
                t,
                hk.name,
                false,
                t.accent2,
            )
            .w_full()
            .on_click(cx.listener(move |this, _, _, cx| {
                let _ = this.controller.live2d_trigger_hotkey(&hid);
                cx.notify();
            })),
        );
    }
    card
}

fn render_clip_trimmer(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let media = app.controller.clip_list_media();
    let markers = app.controller.highlight_markers();
    let job = app.controller.clip_job_status();
    let default_path = media
        .first()
        .map(|m| m.path.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut card = studio_card(t, Some(t.warn))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(t.text)
                .child(format!(
                    "File Media: {} • Highlight Marks: {}",
                    media.len(),
                    markers.len()
                )),
        )
        .child(render_text_input(
            "clip-src-path",
            "clip.path",
            "Pilih atau ketik path .mkv / .mp4...",
            &default_path,
            false,
            app,
            t,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(div().flex_1().child(render_text_input(
                    "clip-start",
                    "clip.start",
                    "Mulai (detik)",
                    "0",
                    false,
                    app,
                    t,
                    cx,
                )))
                .child(div().flex_1().child(render_text_input(
                    "clip-end",
                    "clip.end",
                    "Akhir (detik)",
                    "15",
                    false,
                    app,
                    t,
                    cx,
                ))),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1p5()
                .child(
                    cta_button("clip-exp-lossless", t, icons::FILM_STRIP, "Trim Lossless", t.warn)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let p = PathBuf::from(this.inputs.value("clip.path", ""));
                            let s: f32 = this.inputs.value("clip.start", "0").parse().unwrap_or(0.0);
                            let e: f32 = this.inputs.value("clip.end", "15").parse().unwrap_or(15.0);
                            this.controller.clip_export_async(
                                p,
                                s,
                                e,
                                ClipExportMode::LosslessTrim,
                                "Highlight".to_string(),
                            );
                            cx.notify();
                        })),
                )
                .child(
                    cta_button("clip-exp-9-16", t, icons::VIDEO, "Export 9:16 Shorts", t.accent2)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let p = PathBuf::from(this.inputs.value("clip.path", ""));
                            let s: f32 = this.inputs.value("clip.start", "0").parse().unwrap_or(0.0);
                            let e: f32 = this.inputs.value("clip.end", "15").parse().unwrap_or(15.0);
                            this.controller.clip_export_async(
                                p,
                                s,
                                e,
                                ClipExportMode::Vertical9x16,
                                "Shorts".to_string(),
                            );
                            cx.notify();
                        })),
                ),
        )
        .when(job.busy, |el| {
            el.child(div().text_size(px(10.5)).text_color(t.warn).child("Sedang memproses klip FFmpeg..."))
        })
        .when_some(job.last_output, |el, out| {
            el.child(div().text_size(px(10.5)).text_color(t.ok).child(format!("Selesai: {}", out.display())))
        });

    for (i, item) in media.into_iter().take(4).enumerate() {
        let path_str = item.path.to_string_lossy().into_owned();
        card = card.child(
            pill_button(
                SharedString::from(format!("clip-pick-{i}")),
                t,
                item.name,
                false,
                t.accent,
            )
            .w_full()
            .justify_start()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.inputs.set("clip.path", path_str.clone());
                cx.notify();
            })),
        );
    }
    card
}

fn render_soundboard(app: &KansoCastApp, t: &ThemeTokens, cx: &mut Context<KansoCastApp>) -> Div {
    let pads = app.controller.soundboard_pads();
    let mut grid = div().w_full().flex().flex_row().flex_wrap().gap_1p5();
    for (i, pad) in pads.into_iter().enumerate() {
        let pid = pad.id.clone();
        grid = grid.child(
            pill_button(
                SharedString::from(format!("snd-pad-{i}")),
                t,
                pad.label,
                false,
                hsla_rgb(pad.color),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Err(err) = this.controller.soundboard_play_pad(&pid) {
                    this.status_toast = Some((false, err.to_string()));
                }
                cx.notify();
            })),
        );
    }

    studio_card(t, Some(t.ok))
        .child(grid)
        .child(div().h(px(1.0)).w_full().bg(t.border))
        .child(render_text_input(
            "tts-text-inp",
            "tts.text",
            "Ketik ucapan SAPI TTS offline...",
            "Terima kasih sudah mampir di live stream!",
            false,
            app,
            t,
            cx,
        ))
        .child(
            cta_button("tts-speak-btn", t, icons::SPEAKER_HIGH, "Ucapkan via TTS Offline", t.ok)
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    let txt = this.inputs.value("tts.text", "Terima kasih!");
                    if let Err(err) = this.controller.soundboard_speak_tts(&txt, 0) {
                        this.status_toast = Some((false, err.to_string()));
                    }
                    cx.notify();
                })),
        )
}

fn render_auto_switcher(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let mut card = studio_card(t, Some(t.accent2));
    if let Some((enabled, fg, rules)) = app.controller.auto_switcher_state() {
        let scenes = app.controller.scenes();
        let target_scene = scenes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| app.controller.active_scene_id());

        card = card
            .child(
                pill_button(
                    "asw-enable",
                    t,
                    if enabled { "Auto Switcher: AKTIF" } else { "Auto Switcher: NONAKTIF" },
                    enabled,
                    t.ok,
                )
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.controller.auto_switcher_set_enabled(!enabled);
                    cx.notify();
                })),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!("Fokus Jendela Saat Ini: {} ({})", fg.title, fg.process_name)),
            )
            .child(render_text_input(
                "asw-pattern-inp",
                "asw.pattern",
                "Kata kunci judul / nama .exe...",
                "valorant",
                false,
                app,
                t,
                cx,
            ))
            .child(
                pill_button("asw-add-rule", t, "+ Tambah Aturan Jendela", false, t.accent)
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let pat = this.inputs.value("asw.pattern", "game");
                        let mut next = rules.clone();
                        next.push(SceneSwitchRule {
                            id: KansoCastApp::unique_layer_id("rule"),
                            pattern: pat,
                            match_process: false,
                            target_scene_id: target_scene.clone(),
                            enabled: true,
                        });
                        this.controller.auto_switcher_set_rules(next);
                        cx.notify();
                    })),
            );
    }
    card
}

fn render_virtual_camera(app: &KansoCastApp, t: &ThemeTokens) -> Div {
    let mut card = studio_card(t, Some(t.accent));
    if let Some((st, qr_opt)) = app.controller.virtual_cam_status() {
        card = card
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text)
                    .child(format!("MJPEG Feed (Zero Driver): {}", st.mjpeg_url)),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!(
                        "Klien: {} • Frame terkirim: {} • DirectShow: {}",
                        st.connected_clients,
                        st.frames_served,
                        st.directshow_devices.len()
                    )),
            )
            .when_some(qr_opt, |el, (sz, bits)| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(render_qr_grid(sz, &bits, 4.0, t)),
                )
            });
    }
    card
}

fn render_browser_source(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let mut card = studio_card(t, Some(t.accent2));
    if let Some((cfg, status, detected, frames)) = app.controller.browser_source_info() {
        let cfg_save = cfg.clone();
        card = card
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!(
                        "Browser: {} • Status: {status} • Frame: {frames}",
                        detected.as_deref().unwrap_or("System Fallback")
                    )),
            )
            .child(render_text_input(
                "brs-url-inp",
                "brs.url",
                "https://... URL widget / alert",
                &cfg.url,
                false,
                app,
                t,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("brs-apply", t, "Terapkan URL", true, t.accent2).on_click(
                            cx.listener(move |this, _, _, cx| {
                                let mut next = cfg_save.clone();
                                next.url = this.inputs.value("brs.url", &next.url);
                                this.controller.browser_source_set_config(next);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        add_feed_layer_btn(
                            "brs-add-layer",
                            "+ Ke Layar",
                            "mod.browser-source",
                            "web",
                            "Browser Source",
                            t,
                            cx,
                        )
                        .flex_1(),
                    ),
            );
    }
    card
}

fn render_guest_collab(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let mut card = studio_card(t, Some(t.ok));
    if let Some((invite, qr_opt, slots, asios)) = app.controller.guest_collab_info() {
        card = card
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text)
                    .child(format!("Link Undangan Tamu Slot 1: {invite}")),
            )
            .when_some(qr_opt, |el, (sz, bits)| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(render_qr_grid(sz, &bits, 3.5, t)),
                )
            })
            .child(add_feed_layer_btn(
                "guest-add-1",
                "+ Tambah Tamu Slot 1 ke Layar",
                "mod.guest-collab",
                "guest-1",
                "Guest Slot 1",
                t,
                cx,
            ))
            .child(render_text_input(
                "guest-srt-inp",
                "guest.srt",
                "srt://... URL Guest SRT",
                "",
                false,
                app,
                t,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button("guest-srt-start", t, "Hubungkan SRT Slot 1", false, t.ok)
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let url = this.inputs.value("guest.srt", "");
                                if let Err(err) = this.controller.guest_collab_start_srt(1, &url) {
                                    this.status_toast = Some((false, err.to_string()));
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("guest-srt-stop", t, "Stop SRT", false, t.danger).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.guest_collab_stop_srt();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child(format!(
                        "Slots aktif: {} • ASIO Drivers terdeteksi: {}",
                        slots.len(),
                        asios.len()
                    )),
            );
    }
    card
}
