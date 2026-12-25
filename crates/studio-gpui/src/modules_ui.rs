use std::path::PathBuf;

use core_types::{
    AiProviderKind, AiSeoRequest, ChatPlatform, LayerFilter, LayerTransform, LayerVisibility,
    SceneLayer, SourceKind,
};
use gpui::{Context, Div, FontWeight, SharedString, div, prelude::*, px};
use kanso_modules::auto_subtitle::SubtitleBackend;
use kanso_modules::auto_switcher::SceneSwitchRule;
use kanso_modules::clip_trimmer::ClipExportMode;
use kanso_modules::stream_deck::list_hid_keyboards;

use crate::app::KansoCastApp;
use crate::components::{
    badge_chip, cta_button, pill_button, pill_icon_button, studio_card, with_tooltip,
};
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
    let title = if module_id == "mod.overlay-builder" {
        "Studio Template & Overlay".to_string()
    } else {
        app.controller
            .module_catalog()
            .into_iter()
            .find(|m| m.id == module_id)
            .map(|m| m.name)
            .unwrap_or_else(|| module_id.to_string())
    };

    let mut wrap = div().w_full().flex().flex_col().gap_2().child(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_1p5()
            .child(
                pill_button("mod-back-catalog", t, "<- Katalog", false, t.accent)
                    .px_2()
                    .py_0p5()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_module_tab = None;
                        cx.notify();
                    })),
            )
            .child(if module_id == "mod.overlay-builder" {
                pill_icon_button(
                    "mod-ovl-open-gallery",
                    t,
                    icons::CORNERS_OUT,
                    "Galeri Penuh",
                    app.template_gallery_open,
                    t.accent2,
                )
                .px_2()
                .py_0p5()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.template_gallery_open = true;
                    cx.notify();
                }))
                .into_any_element()
            } else {
                badge_chip(t, module_id.to_string(), t.accent2, true).into_any_element()
            }),
    );

    let body = match module_id {
        "mod.stream-deck" => render_stream_deck(app, t, cx),
        "mod.cast-device" => render_cast_device(app, t, cx),
        "mod.ai-seo" => render_ai_seo(app, t, cx),
        "mod.overlay-builder" => crate::template_studio::render_overlay_builder(app, t, cx),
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
        "mod.kanso-island" => render_kanso_island(app, t, cx),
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
                    match this.controller.deck_bind_keyboard(hid) {
                        Ok(()) => {
                            this.status_toast = Some((
                                true,
                                "Keyboard USB ke-2 terpasang sebagai Stream Deck".to_string(),
                            ));
                        }
                        Err(err) => this.status_toast = Some((false, err.to_string())),
                    }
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
        let webcam_urls = app.controller.cast_webcam_urls();
        let active_qr = webcam_urls
            .as_ref()
            .and_then(|(_, _, wqr)| wqr.clone())
            .or(qr_opt);
        let usb_url = webcam_urls
            .as_ref()
            .map(|(_, u, _)| u.clone())
            .unwrap_or_default();
        let webcam_lan_url = webcam_urls
            .as_ref()
            .map(|(w, _, _)| w.clone())
            .unwrap_or_else(|| format!("{lan_url}&mode=webcam"));

        card = card
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(format!("Webcam HP Wi-Fi: {webcam_lan_url}")),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child(format!("Cast Layar / Studio: {lan_url}")),
            )
            .when(!usb_url.is_empty(), |el| {
                el.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(10.0))
                        .text_color(if stats.wired_adb_reverse_active { t.ok } else { t.muted })
                        .child(format!(
                            "URL USB ADB ({}): {usb_url}",
                            if stats.wired_adb_reverse_active { "Aktif" } else { "Siap" }
                        )),
                )
            })
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child(format!(
                        "Nirkabel: {} frame ({}) • LAN Pull: {} • ADB USB: {} device{}",
                        stats.wireless_frames,
                        stats.wireless_resolution,
                        stats.network_frames,
                        stats.adb_devices.len(),
                        if stats.wired_scrcpy_camera_active { " • Kamera scrcpy Aktif" } else { "" }
                    )),
            )
            .when_some(active_qr, |el, (sz, bits)| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .child(render_qr_grid(sz, &bits, 3.5, t))
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(t.muted)
                                .child("Scan QR di HP (1 Wi-Fi) • Jika kamera diblokir browser HTTP, gunakan USB ADB di bawah atau DroidCam/IP Webcam LAN"),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_icon_button(
                            "cast-add-webcam-pip",
                            t,
                            icons::VIDEO_CAMERA,
                            "+ Webcam HP (PiP)",
                            true,
                            t.accent,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.add_mobile_webcam_layer(false) {
                                Ok(id) => {
                                    this.selected_layer_id = Some(id);
                                    this.status_toast = Some((
                                        true,
                                        "Webcam HP (Wi-Fi/USB) ditambahkan ke kanvas (PiP)".to_string(),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button(
                            "cast-add-lan-pip",
                            t,
                            "+ Feed LAN (PiP)",
                            false,
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.add_mobile_webcam_layer(true) {
                                Ok(id) => {
                                    this.selected_layer_id = Some(id);
                                    this.status_toast = Some((
                                        true,
                                        "Feed Webcam LAN (DroidCam/IP) ditambahkan (PiP)".to_string(),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(add_feed_layer_btn(
                "cast-add-layer",
                "+ Tambah Cast Penuh ke Layar",
                "mod.cast-device",
                "wireless",
                "Cast Device (Wireless)",
                t,
                cx,
            ))
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child("Tips DroidCam/IP Webcam Wi-Fi: isi http://IP-HP:8080/video atau :4747/video lalu klik Pull Stream LAN"),
            )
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
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("Mode Kabel USB (Zero Latency & Stabil):"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        pill_button(
                            "cast-usb-start",
                            t,
                            "Webcam USB (ADB)",
                            stats.wired_adb_reverse_active,
                            t.ok,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.cast_start_usb_webcam(None) {
                                Ok(url) => {
                                    this.status_toast = Some((
                                        true,
                                        format!("USB Webcam siap — buka di HP: {url}"),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button("cast-usb-stop", t, "Stop USB", false, t.danger).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.controller.cast_stop_usb_webcam();
                                this.status_toast =
                                    Some((true, "Tunnel USB ADB Webcam dihentikan".to_string()));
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
                        pill_button(
                            "cast-usb-cam-front",
                            t,
                            "Kamera Depan (USB)",
                            stats.wired_scrcpy_camera_active,
                            t.accent,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.cast_launch_android_camera_scrcpy(None, true) {
                                Ok(()) => {
                                    this.status_toast = Some((
                                        true,
                                        "Kamera depan Android via USB (scrcpy) diluncurkan".to_string(),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_button(
                            "cast-usb-cam-back",
                            t,
                            "Belakang",
                            false,
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.cast_launch_android_camera_scrcpy(None, false) {
                                Ok(()) => {
                                    this.status_toast = Some((
                                        true,
                                        "Kamera belakang Android via USB (scrcpy) diluncurkan".to_string(),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(
                pill_button("cast-adb-launch", t, "Mirror Layar Android USB (scrcpy)", false, t.ok)
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        match this.controller.cast_launch_android_scrcpy(None) {
                            Ok(()) => {
                                this.status_toast = Some((
                                    true,
                                    "Mirror Android USB (scrcpy) diluncurkan".to_string(),
                                ));
                            }
                            Err(err) => this.status_toast = Some((false, err.to_string())),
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
                    cta_button(
                        "ai-run-api",
                        t,
                        icons::MAGIC_WAND,
                        if app.ai_seo_busy { "Memproses AI..." } else { "Generate AI" },
                        t.accent,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.ai_seo_busy {
                            return;
                        }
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
                        this.ai_seo_busy = true;
                        this.status_toast =
                            Some((true, "Menghubungi provider AI untuk SEO stream...".into()));
                        let ctrl = this.controller.clone();
                        cx.spawn(async move |this, cx| {
                            let res = cx
                                .background_executor()
                                .spawn(async move { ctrl.run_ai_seo(&req, true) })
                                .await;
                            let _ = this.update(cx, |app, cx| {
                                app.ai_seo_busy = false;
                                match res {
                                    Ok(_) => {
                                        app.status_toast =
                                            Some((true, "AI SEO selesai dibuat!".to_string()));
                                    }
                                    Err(err) => {
                                        app.status_toast = Some((false, err.to_string()));
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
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
                            match this.controller.chat_pro_connect_twitch(&ch) {
                                Ok(()) => {
                                    this.status_toast = Some((
                                        true,
                                        format!("Twitch chat '{}' dihubungkan", ch.trim()),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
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
                            if vid.trim().is_empty() {
                                this.status_toast = Some((
                                    false,
                                    "Masukkan Video ID atau URL YouTube Live terlebih dahulu"
                                        .to_string(),
                                ));
                                cx.notify();
                                return;
                            }
                            let key = this.inputs.value("chat.yt_api_key", "");
                            match this
                                .controller
                                .chat_pro_connect_youtube(vid.trim(), key.trim())
                            {
                                Ok(()) => {
                                    this.status_toast = Some((
                                        true,
                                        "Koneksi YouTube Live Chat dimulai".to_string(),
                                    ));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(render_text_input(
            "chat-yt-key",
            "chat.yt_api_key",
            "YouTube Data API v3 Key (khusus YouTube Live)...",
            "",
            true,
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
                    pill_button(
                        "l2d-sync",
                        t,
                        if app.live2d_sync_busy {
                            "Menyinkronkan..."
                        } else {
                            "Sync Hotkeys VTS"
                        },
                        true,
                        t.accent,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.live2d_sync_busy {
                            return;
                        }
                        let next_url = this.inputs.value("l2d.url", "ws://127.0.0.1:8001");
                        this.controller.set_live2d_vts_url(&next_url);
                        this.live2d_sync_busy = true;
                        this.status_toast =
                            Some((true, "Menghubungkan ke VTube Studio...".into()));
                        let ctrl = this.controller.clone();
                        cx.spawn(async move |this, cx| {
                            let res = cx
                                .background_executor()
                                .spawn(async move { ctrl.live2d_sync_hotkeys() })
                                .await;
                            let _ = this.update(cx, |app, cx| {
                                app.live2d_sync_busy = false;
                                match res {
                                    Ok(list) => {
                                        app.status_toast = Some((
                                            true,
                                            format!("{} hotkey VTS tersinkron", list.len()),
                                        ));
                                    }
                                    Err(err) => {
                                        app.status_toast = Some((false, err.to_string()));
                                    }
                                }
                                cx.notify();
                            });
                        })
                        .detach();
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
                if let Err(err) = this.controller.live2d_trigger_hotkey(&hid) {
                    this.status_toast = Some((false, err.to_string()));
                }
                cx.notify();
            })),
        );
    }
    card
}

fn trigger_clip_export(
    app: &mut KansoCastApp,
    default_path: &str,
    mode: ClipExportMode,
    title: &str,
) {
    let raw_path = app.inputs.value("clip.path", default_path);
    if raw_path.trim().is_empty() {
        app.status_toast = Some((
            false,
            "Pilih atau ketik path file video (.mkv/.mp4) terlebih dahulu".to_string(),
        ));
        return;
    }
    let s: f32 = app
        .inputs
        .value("clip.start", "0")
        .trim()
        .parse()
        .unwrap_or(-1.0);
    let e: f32 = app
        .inputs
        .value("clip.end", "15")
        .trim()
        .parse()
        .unwrap_or(-1.0);
    if !s.is_finite() || !e.is_finite() || s < 0.0 || e <= s {
        app.status_toast = Some((
            false,
            "Rentang waktu klip tidak valid (pastikan Akhir > Mulai >= 0)".to_string(),
        ));
        return;
    }
    app.controller
        .clip_export_async(PathBuf::from(raw_path.trim()), s, e, mode, title.to_string());
    app.status_toast = Some((true, format!("Memproses {title} di latar belakang...")));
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
    let def_lossless = default_path.clone();
    let def_shorts = default_path.clone();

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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            trigger_clip_export(
                                this,
                                &def_lossless,
                                ClipExportMode::LosslessTrim,
                                "Highlight",
                            );
                            cx.notify();
                        })),
                )
                .child(
                    cta_button("clip-exp-9-16", t, icons::VIDEO, "Export 9:16 Shorts", t.accent2)
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            trigger_clip_export(
                                this,
                                &def_shorts,
                                ClipExportMode::Vertical9x16,
                                "Shorts",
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
        })
        .when_some(job.last_error, |el, err| {
            el.child(div().text_size(px(10.5)).text_color(t.danger).child(format!("Error: {err}")))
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
        let target_scene = app
            .auto_switcher_target_scene_id
            .as_deref()
            .and_then(|id| scenes.iter().find(|s| s.id == id))
            .or_else(|| scenes.first())
            .map(|s| s.id.clone())
            .unwrap_or_else(|| app.controller.active_scene_id());
        let target_name = scenes
            .iter()
            .find(|s| s.id == target_scene)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Adegan Utama".to_string());
        let scene_ids_names: Vec<(String, String)> =
            scenes.iter().map(|s| (s.id.clone(), s.name.clone())).collect();
        let rules_for_add = rules.clone();
        let cur_target_for_pick = target_scene.clone();
        let ids_for_pick = scene_ids_names.clone();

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
                pill_button(
                    "asw-pick-scene",
                    t,
                    format!("Target Adegan: {target_name}"),
                    true,
                    t.accent2,
                )
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !ids_for_pick.is_empty() {
                        let next_i = ids_for_pick
                            .iter()
                            .position(|(id, _)| *id == cur_target_for_pick)
                            .map(|i| (i + 1) % ids_for_pick.len())
                            .unwrap_or(0);
                        this.auto_switcher_target_scene_id = Some(ids_for_pick[next_i].0.clone());
                    }
                    cx.notify();
                })),
            )
            .child(
                pill_button("asw-add-rule", t, "+ Tambah Aturan Jendela", false, t.accent)
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let pat = this.inputs.value("asw.pattern", "valorant");
                        if pat.trim().is_empty() {
                            this.status_toast = Some((
                                false,
                                "Kata kunci aturan jendela tidak boleh kosong".to_string(),
                            ));
                            cx.notify();
                            return;
                        }
                        let mut next = rules_for_add.clone();
                        next.push(SceneSwitchRule {
                            id: KansoCastApp::unique_layer_id("rule"),
                            pattern: pat.trim().to_string(),
                            match_process: false,
                            target_scene_id: target_scene.clone(),
                            enabled: true,
                        });
                        this.controller.auto_switcher_set_rules(next);
                        this.status_toast = Some((true, "Aturan Auto Switcher ditambahkan".into()));
                        cx.notify();
                    })),
            );

        if !rules.is_empty() {
            card = card.child(div().h(px(1.0)).w_full().bg(t.border)).child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(format!("Aturan Aktif ({}):", rules.len())),
            );
            for (ri, rule) in rules.iter().enumerate() {
                let sname = scene_ids_names
                    .iter()
                    .find(|(id, _)| *id == rule.target_scene_id)
                    .map(|(_, n)| n.as_str())
                    .unwrap_or(&rule.target_scene_id);
                let rules_tog = rules.clone();
                let rules_del = rules.clone();
                let r_id = rule.id.clone();
                let r_id_del = rule.id.clone();
                card = card.child(
                    div()
                        .w_full()
                        .p_1p5()
                        .bg(t.recessed_bg)
                        .border(px(1.0))
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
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
                                .text_size(px(10.0))
                                .text_color(if rule.enabled { t.text } else { t.muted })
                                .child(format!("'{}' -> {}", rule.pattern, sname)),
                        )
                        .child(
                            pill_button(
                                SharedString::from(format!("asw-tog-{ri}")),
                                t,
                                if rule.enabled { "Aktif" } else { "Mati" },
                                rule.enabled,
                                t.ok,
                            )
                            .px_1p5()
                            .py_0p5()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = rules_tog.clone();
                                if let Some(item) = next.iter_mut().find(|x| x.id == r_id) {
                                    item.enabled = !item.enabled;
                                }
                                this.controller.auto_switcher_set_rules(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            with_tooltip(
                                pill_icon_button(
                                    SharedString::from(format!("asw-del-{ri}")),
                                    t,
                                    icons::TRASH,
                                    "",
                                    false,
                                    t.danger,
                                )
                                .px_1p5()
                                .py_0p5(),
                                "Hapus aturan Auto-Switcher ini",
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = rules_del.clone();
                                next.retain(|x| x.id != r_id_del);
                                this.controller.auto_switcher_set_rules(next);
                                cx.notify();
                            })),
                        ),
                );
            }
        }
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

fn render_kanso_island(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let active = app.controller.is_island_active();
    let cfg = app.controller.island_config();
    let hist = app.controller.island_history();

    let mut card = studio_card(t, Some(t.accent2))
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
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Asisten Dynamic Notch & AI Co-Pilot"),
                )
                .child(badge_chip(
                    t,
                    if active { "AKTIF" } else { "OFF" },
                    if active { t.ok } else { t.muted },
                    true,
                )),
        )
        .child(
            pill_icon_button(
                "mod-isl-master",
                t,
                icons::SPARKLE,
                if active {
                    "Matikan Kanso Island (OFF)"
                } else {
                    "Aktifkan Kanso Island (ON)"
                },
                active,
                if active { t.danger } else { t.ok },
            )
            .w_full()
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_kanso_island(cx);
                cx.notify();
            })),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_1()
                .child(
                    pill_button(
                        "mod-isl-mode-float",
                        t,
                        "Floating Desktop Notch",
                        cfg.floating_desktop,
                        t.accent,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.floating_desktop = true;
                        this.controller.set_island_config(next);
                        if this.controller.is_island_active() {
                            crate::island_window::open_kanso_island_window(
                                this.controller.clone(),
                                cx,
                            );
                        }
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "mod-isl-mode-inapp",
                        t,
                        "In-App Top Bar",
                        !cfg.floating_desktop,
                        t.accent2,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.floating_desktop = false;
                        this.controller.set_island_config(next);
                        cx.notify();
                    })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(
                    pill_icon_button(
                        "mod-isl-stealth",
                        t,
                        icons::SHIELD_CHECK,
                        if cfg.stream_safe_stealth {
                            "Anti-Capture: ON"
                        } else {
                            "Anti-Capture: OFF"
                        },
                        cfg.stream_safe_stealth,
                        t.ok,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.stream_safe_stealth = !next.stream_safe_stealth;
                        this.controller.set_island_config(next);
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "mod-isl-tuck",
                        t,
                        if cfg.auto_hide_fullscreen {
                            "Auto-Tuck Game: ON"
                        } else {
                            "Auto-Tuck Game: OFF"
                        },
                        cfg.auto_hide_fullscreen,
                        t.accent,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.auto_hide_fullscreen = !next.auto_hide_fullscreen;
                        this.controller.set_island_config(next);
                        cx.notify();
                    })),
                )
                .child(
                    pill_icon_button(
                        "mod-isl-proactive",
                        t,
                        icons::BELL,
                        if cfg.proactive_alerts {
                            "Alert Proaktif: ON"
                        } else {
                            "Alert Proaktif: OFF"
                        },
                        cfg.proactive_alerts,
                        t.warn,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.proactive_alerts = !next.proactive_alerts;
                        this.controller.set_island_config(next);
                        cx.notify();
                    })),
                )
                .child(
                    pill_button(
                        "mod-isl-hydra",
                        t,
                        if cfg.hydration_interval_mins == 0 {
                            "Pengingat Minum: OFF".to_string()
                        } else {
                            format!("Pengingat Minum: {}m", cfg.hydration_interval_mins)
                        },
                        cfg.hydration_interval_mins > 0,
                        t.accent2,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mut next = this.controller.island_config();
                        next.hydration_interval_mins = match next.hydration_interval_mins {
                            0 => 30,
                            30 => 45,
                            45 => 60,
                            _ => 0,
                        };
                        this.controller.set_island_config(next);
                        cx.notify();
                    })),
                ),
        )
        .child(render_text_input(
            "mod-isl-inp",
            "mod.island.ask",
            "Ketik perintah (diagnosa, timer 5m, catat ...) / tanya AI...",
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
                    pill_button("mod-isl-ask-local", t, "Jalankan 0ms", true, t.accent)
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let q = this.inputs.value("mod.island.ask", "");
                            if q.trim().is_empty() {
                                return;
                            }
                            this.inputs.set("mod.island.ask", "");
                            let ctrl = this.controller.clone();
                            cx.spawn(async move |this, cx| {
                                let reply = cx
                                    .background_executor()
                                    .spawn(async move { ctrl.island_ask_assistant(&q, false) })
                                    .await;
                                let _ = this.update(cx, |app, cx| {
                                    app.status_toast = Some((true, reply.reply));
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                )
                .child(
                    pill_icon_button(
                        "mod-isl-ask-ai",
                        t,
                        icons::SPARKLE,
                        "Tanya BYOK AI",
                        false,
                        t.accent2,
                    )
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let q = this.inputs.value("mod.island.ask", "");
                        if q.trim().is_empty() {
                            return;
                        }
                        this.inputs.set("mod.island.ask", "");
                        let ctrl = this.controller.clone();
                        this.status_toast = Some((true, "Menghubungi AI Co-Pilot...".to_string()));
                        cx.spawn(async move |this, cx| {
                            let reply = cx
                                .background_executor()
                                .spawn(async move { ctrl.island_ask_assistant(&q, true) })
                                .await;
                            let _ = this.update(cx, |app, cx| {
                                app.status_toast = Some((true, reply.reply));
                                cx.notify();
                            });
                        })
                        .detach();
                    })),
                ),
        );

    if let Some(last) = hist.iter().rev().find(|e| e.role == "assistant") {
        let mut resp = div()
            .w_full()
            .p_2()
            .bg(t.recessed_bg)
            .border(px(1.0))
            .border_color(t.card_border)
            .rounded(px(t.radius_btn))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text)
                    .child(last.text.clone()),
            );

        if !last.actions.is_empty() {
            let mut row = div().flex().flex_row().flex_wrap().gap_1();
            for (i, act) in last.actions.iter().enumerate() {
                let action = act.action.clone();
                row = row.child(
                    pill_button(
                        SharedString::from(format!("mod-isl-act-{i}")),
                        t,
                        act.label.clone(),
                        false,
                        if act.requires_confirmation {
                            t.warn
                        } else {
                            t.ok
                        },
                    )
                    .px_2()
                    .py_0p5()
                    .text_size(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match this.controller.island_execute_action(action.clone()) {
                            Ok(msg) => this.status_toast = Some((true, msg)),
                            Err(err) => this.status_toast = Some((false, err.to_string())),
                        }
                        cx.notify();
                    })),
                );
            }
            resp = resp.child(row);
        }
        card = card.child(resp);
    }

    card
}
