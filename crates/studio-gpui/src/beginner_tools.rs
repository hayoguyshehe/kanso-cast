use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};
use studio_core::controller::{MicLoopbackOutcome, StarterScenePackKind};

use crate::app::KansoCastApp;
use crate::components::{badge_chip, cta_button, pill_button, pill_icon_button, studio_card};
use crate::icons::{self, ph_icon};
use crate::input::render_text_input;
use crate::live_dock::WorkspaceMode;
use crate::sakuga_vfx::SakugaFxKind;
use crate::theme::{ThemeTokens, hsla_rgb};

pub fn render_preflight_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.64 } else { 0.36 });
    let report = app
        .preflight_report
        .clone()
        .unwrap_or_else(|| app.controller.run_preflight_check(false));
    let (lb_rec, lb_play, lb_prog, lb_peak) = app.controller.mic_loopback_status();
    let scfg = app.controller.stream_config();

    let mut tabs = div().w_full().flex().flex_row().gap_1();
    for (idx, lbl) in [
        (0u8, "1. Cek Pra-Live (15d)"),
        (1u8, "2. Paket 5 Adegan"),
        (2u8, "3. Alert Donasi"),
    ] {
        tabs = tabs.child(
            pill_button(
                SharedString::from(format!("pf-tab-{idx}")),
                t,
                lbl,
                app.preflight_tab == idx,
                t.accent,
            )
            .flex_1()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.preflight_tab = idx;
                cx.notify();
            })),
        );
    }

    let body: Div = match app.preflight_tab {
        0 => {
            let status_item = |ok: bool, lbl_ok: &str, lbl_warn: &str| {
                div()
                    .px_2()
                    .py_1()
                    .bg(ThemeTokens::tint(if ok { t.ok } else { t.warn }, 0.14))
                    .border(px(1.0))
                    .border_color(if ok { t.ok } else { t.warn })
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(ph_icon(
                        if ok { icons::CHECK_CIRCLE } else { icons::WARNING },
                        13.0,
                        if ok { t.ok } else { t.warn },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if ok { t.ok } else { t.warn })
                            .child(if ok { lbl_ok.to_string() } else { lbl_warn.to_string() }),
                    )
            };

            let lb_btn_lbl = format_preflight_mic_label(
                lb_rec,
                lb_play,
                lb_prog,
                lb_peak,
                app.controller.mic_loopback_outcome(),
            );

            studio_card(t, Some(t.accent))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(status_item(
                            report.has_capture_source,
                            "Sumber layar / kamera siap",
                            "Belum ada sumber aktif (tambahkan Layar atau Webcam)",
                        ))
                        .child(status_item(
                            report.has_enabled_stream_target && report.has_stream_key,
                            "Platform tujuan & Stream Key terisi",
                            "Platform atau Stream Key belum diisi (atur di Tab Stream)",
                        ))
                        .child(status_item(
                            report.mic_ready && !report.mic_muted && report.rnnoise_enabled,
                            "Mikrofon aktif, tidak bisu, RNNoise ON",
                            if report.mic_muted {
                                "Mikrofon masih BISU (Mute)"
                            } else {
                                "RNNoise / Balance Mic disarankan diaktifkan"
                            },
                        ))
                        .child(status_item(
                            !report.echo_risk,
                            "Tidak ada risiko gema / echo speaker",
                            "PERINGATAN ECHO: Monitor mic aktif (matikan jika pakai speaker)",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button(
                                "pf-mic-test",
                                t,
                                icons::WAVEFORM,
                                lb_btn_lbl,
                                lb_rec || lb_play,
                                t.accent2,
                            )
                            .flex_1()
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
                        )
                        .child(
                            pill_icon_button(
                                "pf-auto-bal",
                                t,
                                icons::MAGIC_WAND,
                                "Auto-Balance Suara",
                                false,
                                t.ok,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let msg = this.controller.apply_beginner_audio_balance();
                                this.preflight_report = Some(this.controller.run_preflight_check(false));
                                this.trigger_sakuga_fx(SakugaFxKind::Zubaan);
                                this.status_toast = Some((true, msg));
                                cx.notify();
                            })),
                        ),
                )
                .child(div().h(px(1.0)).w_full().bg(t.border))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            pill_icon_button(
                                "pf-net-probe",
                                t,
                                icons::BROADCAST,
                                if app.preflight_busy {
                                    "Mengecek ping server..."
                                } else {
                                    "Cek Ping Server & Saran Awal"
                                },
                                app.preflight_busy,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.preflight_busy {
                                    return;
                                }
                                this.preflight_busy = true;
                                let ctrl = this.controller.clone();
                                cx.spawn(async move |this, cx| {
                                    let rep = cx
                                        .background_executor()
                                        .spawn(async move { ctrl.run_preflight_check(true) })
                                        .await;
                                    let _ = this.update(cx, |app, cx| {
                                        app.preflight_busy = false;
                                        app.preflight_report = Some(rep);
                                        cx.notify();
                                    });
                                })
                                .detach();
                                cx.notify();
                            })),
                        )
                        .when_some(report.network_rtt_ms, |el, rtt| {
                            el.child(badge_chip(t, format!("Ping {rtt} ms"), t.ok, false))
                        }),
                )
                .child(
                    div()
                        .p_2()
                        .bg(t.recessed_bg)
                        .border(px(1.0))
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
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
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text)
                                        .child(format!(
                                            "Saran: {} kbps • {} ({})",
                                            report.recommended_bitrate_kbps,
                                            report.recommended_size.label(),
                                            report.recommendation_label
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted)
                                        .child(format!(
                                            "Auto Bitrate: {} • Auto Size: {} (saran dari ping TCP)",
                                            if scfg.dynamic_bitrate { "ON" } else { "OFF" },
                                            if scfg.auto_stream_size { "ON" } else { "OFF" },
                                        )),
                                ),
                        )
                        .child(
                            pill_button("pf-apply-net", t, "Terapkan + Auto ON", true, t.ok).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    match this.controller.apply_preflight_recommendations(
                                        report.recommended_bitrate_kbps,
                                        report.recommended_size,
                                        true,
                                    ) {
                                        Ok(()) => {
                                            this.preflight_report =
                                                Some(this.controller.run_preflight_check(false));
                                            this.status_toast = Some((
                                                true,
                                                format!(
                                                    "Diterapkan {} kbps + Auto Bitrate & Auto Size ON",
                                                    report.recommended_bitrate_kbps
                                                ),
                                            ));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    cx.notify();
                                }),
                            ),
                        ),
                )
        }
        1 => {
            let mut card = studio_card(t, Some(t.accent2)).child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.muted)
                    .child("Buat 5 adegan lengkap (Starting Soon, Just Chatting, Utama, BRB, Ending) dalam 1 klik (bisa Ctrl+Z):"),
            );
            for (idx, kind, title, desc) in [
                (
                    0,
                    StarterScenePackKind::GamingPc,
                    "Paket Gaming PC + Facecam",
                    "Layar Utama + PiP Webcam + Live Chat Overlay",
                ),
                (
                    1,
                    StarterScenePackKind::MobileGamingCast,
                    "Paket Gaming HP (Cast + Facecam)",
                    "Otomatis aktifkan Cast HP (MLBB/PUBG/FF) + Webcam",
                ),
                (
                    2,
                    StarterScenePackKind::JustChattingPodcast,
                    "Paket Ngobrol / Podcast",
                    "Kamera besar + Lower Third + Live Chat",
                ),
                (
                    3,
                    StarterScenePackKind::VtuberPngTuber,
                    "Paket VTuber / PNGTuber Pemula",
                    "Layar Konten + Avatar Reaktif Suara tanpa kamera",
                ),
            ] {
                card = card.child(
                    div()
                        .id(SharedString::from(format!("pf-pack-{idx}")))
                        .w_full()
                        .p_2()
                        .cursor_pointer()
                        .bg(t.bg_control)
                        .border(t.border_w)
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap_2()
                        .hover(|s| s.bg(ThemeTokens::tint(t.accent2, 0.14)))
                        .child(ph_icon(icons::STACK, 15.0, t.accent2))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.text)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted)
                                        .child(desc),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.controller.apply_starter_scene_pack(kind) {
                                Ok(n) => {
                                    this.selected_layer_id = None;
                                    this.trigger_sakuga_fx(SakugaFxKind::Zubaan);
                                    this.status_toast = Some((
                                        true,
                                        format!("{n} adegan siap live dibuat! Tekan Ctrl+Z untuk batal."),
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
        _ => {
            let mut prov_row = div().w_full().flex().flex_row().flex_wrap().gap_1();
            for (idx, prov) in ["Saweria", "Trakteer", "Sociabuzz", "Bagibagi", "StreamElements"]
                .into_iter()
                .enumerate()
            {
                prov_row = prov_row.child(
                    pill_button(
                        SharedString::from(format!("pf-don-p-{idx}")),
                        t,
                        prov,
                        app.donation_provider.as_ref().eq_ignore_ascii_case(prov),
                        t.accent2,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.donation_provider = SharedString::from(prov);
                        cx.notify();
                    })),
                );
            }

            studio_card(t, Some(t.ok))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text)
                        .child("Tempel URL Overlay Alert dari platform donasi Anda:"),
                )
                .child(prov_row)
                .child(render_text_input(
                    "pf-donate-url",
                    "donate.url",
                    "https://saweria.co/overlays/alert?streamKey=...",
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
                        .gap_1p5()
                        .child(
                            pill_icon_button(
                                "pf-donate-apply",
                                t,
                                icons::PLUS,
                                "Pasang Alert ke Adegan",
                                true,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let url = this.inputs.value("donate.url", "");
                                let prov = this.donation_provider.to_string();
                                match this.controller.setup_donation_alert_url(&prov, &url) {
                                    Ok(msg) => this.status_toast = Some((true, msg)),
                                    Err(err) => this.status_toast = Some((false, err.to_string())),
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "pf-donate-sim",
                                t,
                                icons::SPARKLE,
                                "Simulasikan Donasi (Uji)",
                                false,
                                t.ok,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let prov = this.donation_provider.to_string();
                                this.controller.simulate_test_donation_alert(
                                    "Penonton Uji",
                                    "Rp 25.000",
                                    &format!("Tes alert donasi {prov} berhasil!"),
                                );
                                this.trigger_sakuga_fx(SakugaFxKind::Zubaan);
                                this.status_toast = Some((
                                    true,
                                    "Simulasi donasi diputar (bunyi chime + plugin alert)!".to_string(),
                                ));
                                cx.notify();
                            })),
                        ),
                )
        }
    };

    div()
        .id("preflight-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.preflight_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("preflight-card")
                .w(px((vp_w - 32.0).clamp(300.0, 580.0)))
                .max_h(px((vp_h - 32.0).clamp(320.0, 620.0)))
                .overflow_y_scroll()
                .p_4()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_2p5()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.5))
                                .text_color(t.text)
                                .child("Asisten Pemula: Cek Pra-Live, Adegan & Donasi"),
                        )
                        .child(badge_chip(t, "Zero Ribet", t.ok, true)),
                )
                .child(tabs)
                .child(body)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .gap_2()
                        .child(
                            pill_button("pf-close", t, "Tutup", false, t.muted).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.preflight_open = false;
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            cta_button("pf-golive", t, icons::BROADCAST, "Mulai Live Sekarang", t.ok)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.preflight_open = false;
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
                        ),
                ),
        )
}

pub fn render_session_recap_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.36 });
    let recap = app.controller.last_session_recap();

    div()
        .id("recap-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.recap_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("recap-card")
                .w(px((vp_w - 32.0).clamp(300.0, 460.0)))
                .max_h(px((vp_h - 32.0).clamp(260.0, 520.0)))
                .overflow_y_scroll()
                .p_4()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_2p5()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.0))
                                .text_color(t.text)
                                .child("Ringkasan Sesi Selesai"),
                        )
                        .child(badge_chip(
                            t,
                            recap.as_ref().map(|r| r.mode.clone()).unwrap_or_else(|| "Selesai".to_string()),
                            t.ok,
                            true,
                        )),
                )
                .when_some(recap, |el, r| {
                    el.child(
                        studio_card(t, Some(t.accent))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(format!(
                                        "Durasi: {} • Ukuran Output: {} ({} kbps)",
                                        KansoCastApp::format_duration(r.duration_secs),
                                        r.final_resolution,
                                        r.final_bitrate_kbps
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(if r.drop_pct > 2.0 { t.warn } else { t.ok })
                                    .child(format!(
                                        "Total Frame: {} • Drop: {} ({:.1}%) • Highlight Ditandai: {}",
                                        r.frames_total,
                                        r.frames_dropped,
                                        r.drop_pct,
                                        r.highlight_count
                                    )),
                            )
                            .when_some(r.output_path, |card, p| {
                                card.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(t.muted)
                                        .truncate()
                                        .child(format!("Berkas: {p}")),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            cta_button(
                                "recap-open-clip",
                                t,
                                icons::FILM_STRIP,
                                "Potong Klip 9:16 (Shorts/TikTok)",
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.recap_open = false;
                                if !this.controller.is_module_installed("mod.clip-trimmer") {
                                    let _ = this.controller.install_module("mod.clip-trimmer");
                                }
                                this.workspace_mode = WorkspaceMode::Setup;
                                this.hub_open = true;
                                this.focus_mode = false;
                                this.active_dock_tab = SharedString::from("discover");
                                this.active_module_tab = Some("mod.clip-trimmer".to_string());
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "recap-open-folder",
                                t,
                                icons::FOLDER_OPEN,
                                "Buka Folder",
                                false,
                                t.accent,
                            )
                            .on_click(cx.listener(|this, _, _, _| {
                                this.controller.open_output_folder();
                            })),
                        ),
                )
                .child(
                    pill_button("recap-close", t, "Tutup Ringkasan", false, t.muted)
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.recap_open = false;
                            cx.notify();
                        })),
                ),
        )
}

/// Formats the Pre-Flight modal microphone loopback button label from live progress and outcome.
pub(crate) fn format_preflight_mic_label(
    rec: bool,
    play: bool,
    prog: f32,
    peak_db: f32,
    outcome: MicLoopbackOutcome,
) -> String {
    if rec {
        format!("Merekam Mic... {:.0}%", prog * 100.0)
    } else if play {
        format!("Memutar Balik... {:.0}% ({:.1} dB)", prog * 100.0, peak_db)
    } else {
        match outcome {
            MicLoopbackOutcome::CompletedAudible => {
                format!("Rekam Tes Mic 4d (Terakhir {:.1} dB)", peak_db)
            }
            MicLoopbackOutcome::CompletedSilent => {
                "Tes Selesai: Mic Hening (-60 dB) — Cek Input".to_string()
            }
            MicLoopbackOutcome::NoMicDetected => {
                "Mikrofon Tidak Terdeteksi — Cek Perangkat".to_string()
            }
            MicLoopbackOutcome::Idle => "Rekam Tes Mic 4 Detik -> Putar Balik".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_mic_label_formats_all_loopback_states() {
        assert_eq!(
            format_preflight_mic_label(true, false, 0.42, -60.0, MicLoopbackOutcome::Idle),
            "Merekam Mic... 42%"
        );
        assert_eq!(
            format_preflight_mic_label(
                false,
                true,
                0.75,
                -14.2,
                MicLoopbackOutcome::CompletedAudible
            ),
            "Memutar Balik... 75% (-14.2 dB)"
        );
        assert_eq!(
            format_preflight_mic_label(false, false, 0.0, -12.4, MicLoopbackOutcome::CompletedAudible),
            "Rekam Tes Mic 4d (Terakhir -12.4 dB)"
        );
        assert_eq!(
            format_preflight_mic_label(false, false, 0.0, -60.0, MicLoopbackOutcome::CompletedSilent),
            "Tes Selesai: Mic Hening (-60 dB) — Cek Input"
        );
        assert_eq!(
            format_preflight_mic_label(false, false, 0.0, -60.0, MicLoopbackOutcome::NoMicDetected),
            "Mikrofon Tidak Terdeteksi — Cek Perangkat"
        );
        // Idle never leaks "0.0 dB" even if a stale 0.0 float is passed.
        let idle = format_preflight_mic_label(false, false, 0.0, 0.0, MicLoopbackOutcome::Idle);
        assert_eq!(idle, "Rekam Tes Mic 4 Detik -> Putar Balik");
        assert!(!idle.contains("0.0 dB"));
    }
}
