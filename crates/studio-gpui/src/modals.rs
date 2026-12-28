use std::path::PathBuf;

use core_types::{
    LayerFilter, LayerTransform, LayerVisibility, OutputContainer, RateControlMode, SceneLayer,
    SourceKind,
};
use gpui::{Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px};
use kanso_modules::format_pack_size;
use studio_core::updater::UpdateStatus;

use crate::app::KansoCastApp;
use crate::components::{
    badge_chip, cta_button, pill_button, pill_icon_button, studio_card, with_tooltip,
};
use crate::i18n::font_family_for_locale;
use crate::icons;
use crate::input::render_text_input;
use crate::layout::{ComputedGeometry, ResponsiveTier};
use crate::live_dock::{ArmedAction, LayoutPreset, WorkspaceMode};
use crate::popouts::{open_live_feed_popout, open_projector_popout};
use crate::theme::{ThemeTokens, hsla_rgb};

pub fn compute_popover_anchors(geom: &ComputedGeometry, vp_w: f32) -> (f32, f32, f32, f32) {
    let bottom_offset = if geom.tier == ResponsiveTier::Portrait {
        geom.portrait_dock_h + geom.deck_h + 40.0
    } else {
        geom.deck_h + 36.0
    };
    let src_left = (geom.left_sidebar_w + 16.0).clamp(12.0, (vp_w - 280.0).max(12.0));
    let aud_left =
        (geom.left_sidebar_w + geom.center_col_w * 0.45).clamp(12.0, (vp_w - 292.0).max(12.0));
    let raw_out_right = if !geom.dock_as_drawer && geom.right_dock_w > 0.0 {
        geom.right_dock_w + 16.0
    } else {
        16.0
    };
    let out_right = raw_out_right.min((vp_w - 332.0).max(12.0));
    (bottom_offset, src_left, aud_left, out_right)
}

pub fn render_menu_popover(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let profiles = app.controller.list_named_profiles();
    let upd = app.controller.update_status();
    let upd_label = match &upd {
        UpdateStatus::Idle => app.i18n.tr("menu.check_update"),
        UpdateStatus::Checking => "Mengecek update...".to_string(),
        UpdateStatus::UpToDate(v) => format!("Terbaru (v{v})"),
        UpdateStatus::UpdateAvailable { version, .. } => format!("Update v{version} tersedia!"),
        UpdateStatus::Error(_) => "Cek Update (Offline)".to_string(),
    };

    let mut prof_list = div().w_full().flex().flex_col().gap_1();
    for (idx, name) in profiles.into_iter().take(6).enumerate() {
        let n_load = name.clone();
        let n_del = name.clone();
        let del_armed = app.is_armed(&ArmedAction::DeleteProfile(name));
        prof_list = prof_list.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    pill_button(
                        SharedString::from(format!("prof-load-{idx}")),
                        t,
                        n_load.clone(),
                        false,
                        t.accent,
                    )
                    .flex_1()
                    .justify_start()
                    .truncate()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match this.controller.load_named_profile(&n_load) {
                            Ok(()) => {
                                this.menu_open = false;
                                this.status_toast = Some((true, format!("Profil '{n_load}' dimuat")));
                            }
                            Err(err) => this.status_toast = Some((false, err.to_string())),
                        }
                        cx.notify();
                    })),
                )
                .child(
                    with_tooltip(
                        pill_icon_button(
                            SharedString::from(format!("prof-del-{idx}")),
                            t,
                            icons::TRASH,
                            if del_armed { "Yakin?" } else { "" },
                            del_armed,
                            t.danger,
                        )
                        .px_1p5(),
                        "Hapus profil ini",
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.arm_or_confirm(
                            ArmedAction::DeleteProfile(n_del.clone()),
                            "Klik ikon hapus sekali lagi dalam 3.5d untuk menghapus profil ini",
                        ) {
                            match this.controller.delete_named_profile(&n_del) {
                                Ok(()) => {
                                    this.status_toast =
                                        Some((true, format!("Profil '{n_del}' dihapus")));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                        }
                        cx.notify();
                    })),
                ),
        );
    }

    div()
        .id("menu-popover-backdrop")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, _, cx| {
            this.menu_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("menu-popover-card")
                .absolute()
                .top(px(54.0))
                .right(px(12.0))
                .w(px(330.0))
                .max_h(px((vp_h - 72.0).clamp(240.0, 520.0)))
                .overflow_y_scroll()
                .p_3()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_2()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.0))
                        .text_color(t.accent)
                        .child(app.i18n.tr("menu.profiles_header")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(div().flex_1().child(render_text_input(
                            "menu-prof-name",
                            "menu.profile_name",
                            "Nama profil baru...",
                            "Stream-Utama",
                            false,
                            app,
                            t,
                            cx,
                        )))
                        .child(
                            pill_icon_button(
                                "menu-prof-save",
                                t,
                                icons::FLOPPY_DISK,
                                app.i18n.tr("menu.save"),
                                true,
                                t.ok,
                            )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let name = this.inputs.value("menu.profile_name", "Stream-Utama");
                                    match this.controller.save_named_profile(&name) {
                                        Ok(_) => {
                                            this.status_toast =
                                                Some((true, format!("Profil '{name}' tersimpan")));
                                        }
                                        Err(err) => {
                                            this.status_toast = Some((false, err.to_string()));
                                        }
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .child(prof_list)
                .child(div().h(px(1.0)).w_full().bg(t.border))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.5))
                        .text_color(t.accent)
                        .child(app.i18n.tr("menu.layout_header")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button(
                                "menu-pres-creator",
                                t,
                                "Creator",
                                app.layout_preset == LayoutPreset::CreatorStudio,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_layout_preset(LayoutPreset::CreatorStudio);
                                this.menu_open = false;
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "menu-pres-laptop",
                                t,
                                "Laptop",
                                app.layout_preset == LayoutPreset::LaptopSingle,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_layout_preset(LayoutPreset::LaptopSingle);
                                this.menu_open = false;
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "menu-pres-vert",
                                t,
                                "Vertikal",
                                app.layout_preset == LayoutPreset::VerticalTikTok,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_layout_preset(LayoutPreset::VerticalTikTok);
                                this.menu_open = false;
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
                                "menu-mode-pemula",
                                t,
                                app.i18n.tr("menu.beginner_mode"),
                                app.simple_mode,
                                t.accent,
                            )
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.simple_mode = true;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button(
                                "menu-mode-pro",
                                t,
                                app.i18n.tr("menu.pro_mode"),
                                !app.simple_mode,
                                t.accent,
                            )
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.simple_mode = false;
                                    this.save_layout_if_enabled();
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    pill_icon_button(
                        "menu-lang-btn",
                        t,
                        icons::GLOBE,
                        app.i18n
                            .tr_fmt("menu.language_packs", &[("code", &app.i18n.short_badge())]),
                        false,
                        t.accent2,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu_open = false;
                        this.language_modal_open = true;
                        cx.notify();
                    })),
                )
                .child(
                    pill_icon_button(
                        "menu-autoonair",
                        t,
                        icons::CHAT,
                        if app.auto_on_air_mode {
                            "Auto On-Air Live Chat saat Live: AKTIF"
                        } else {
                            "Auto On-Air Live Chat saat Live: OFF"
                        },
                        app.auto_on_air_mode,
                        t.ok,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.auto_on_air_mode = !this.auto_on_air_mode;
                        this.save_layout_if_enabled();
                        cx.notify();
                    })),
                )
                .child(
                    pill_icon_button(
                        "menu-autofocus",
                        t,
                        icons::CORNERS_OUT,
                        if app.auto_focus_on_air {
                            "Auto-Focus Sembunyikan Dock saat Live: AKTIF"
                        } else {
                            "Auto-Focus Sembunyikan Dock saat Live: OFF"
                        },
                        app.auto_focus_on_air,
                        t.accent,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.auto_focus_on_air = !this.auto_focus_on_air;
                        this.save_layout_if_enabled();
                        cx.notify();
                    })),
                )
                .child(
                    pill_icon_button(
                        "menu-ultrawide-dual",
                        t,
                        icons::SPLIT_HORIZONTAL,
                        if app.persisted_layout.ultrawide_dual_dock {
                            "Ultrawide Dual Dock (Setup + Live): AKTIF"
                        } else {
                            "Ultrawide Dual Dock (Setup + Live): OFF"
                        },
                        app.persisted_layout.ultrawide_dual_dock,
                        t.accent2,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.persisted_layout.ultrawide_dual_dock =
                            !this.persisted_layout.ultrawide_dual_dock;
                        this.save_layout_if_enabled();
                        cx.notify();
                    })),
                )
                .child({
                    let island_on = app.controller.is_island_active();
                    pill_icon_button(
                        "menu-island-toggle",
                        t,
                        icons::SPARKLE,
                        if island_on {
                            "Kanso Island Co-Pilot: AKTIF"
                        } else {
                            "Kanso Island Co-Pilot: OFF"
                        },
                        island_on,
                        t.accent2,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_kanso_island(cx);
                        cx.notify();
                    }))
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button(
                                "menu-popout-feed",
                                t,
                                icons::ARROW_SQUARE_OUT,
                                "Lepas Live Feed (Mon 2)",
                                false,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.menu_open = false;
                                open_live_feed_popout(this.controller.clone(), cx);
                                this.status_toast = Some((
                                    true,
                                    "Jendela Live Feed Monitor 2 dibuka".to_string(),
                                ));
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "menu-popout-proj",
                                t,
                                icons::BROADCAST,
                                "Program Projector",
                                false,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.menu_open = false;
                                open_projector_popout(this.controller.clone(), cx);
                                this.status_toast = Some((
                                    true,
                                    "Jendela Program Projector dibuka".to_string(),
                                ));
                                cx.notify();
                            })),
                        ),
                )
                .child(div().h(px(1.0)).w_full().bg(t.border))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.0))
                        .text_color(t.accent2)
                        .child(app.i18n.tr("menu.tools_header")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button("menu-opt", t, icons::WRENCH, "Auto-Optimizer", false, t.accent)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.menu_open = false;
                                    this.optimizer_open = true;
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_icon_button("menu-wiz", t, icons::LIST, "Wizard Awal", false, t.accent2)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.menu_open = false;
                                    this.onboarding_open = true;
                                    this.onboarding_step = 0;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    pill_icon_button(
                        "menu-preflight",
                        t,
                        icons::CHECK_CIRCLE,
                        app.i18n.tr("menu.preflight_btn"),
                        false,
                        t.ok,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu_open = false;
                        this.preflight_open = true;
                        this.preflight_tab = 0;
                        this.preflight_report = Some(this.controller.run_preflight_check(false));
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button("menu-remux", t, icons::VIDEO, "Remux MKV->MP4", false, t.warn)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.menu_open = false;
                                    this.trigger_remux_async(cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_icon_button("menu-diag", t, icons::FIRST_AID, "Diagnostik ZIP", false, t.ok)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    match this.controller.export_diagnostics() {
                                        Ok(p) => {
                                            this.status_toast =
                                                Some((true, format!("Diagnostik: {}", p.display())));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    this.menu_open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button("menu-exp-bak", t, icons::FLOPPY_DISK, "Backup .kansobackup", false, t.accent)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    match this.controller.export_backup(None) {
                                        Ok(p) => {
                                            this.status_toast =
                                                Some((true, format!("Backup: {}", p.display())));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    this.menu_open = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_icon_button("menu-crash-dir", t, icons::FOLDER_OPEN, "Crash Logs", false, t.muted)
                                .on_click(cx.listener(|this, _, _, _| {
                                    this.controller.open_crashes_folder();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(div().flex_1().child(render_text_input(
                            "menu-imp-path",
                            "menu.import_backup",
                            "Path file .kansobackup untuk restore...",
                            "",
                            false,
                            app,
                            t,
                            cx,
                        )))
                        .child({
                            let imp_path_trimmed =
                                app.inputs.value("menu.import_backup", "").trim().to_string();
                            let imp_armed = !imp_path_trimmed.is_empty()
                                && app.is_armed(&ArmedAction::RestoreBackup(imp_path_trimmed));
                            pill_button(
                                "menu-imp-btn",
                                t,
                                if imp_armed { "Yakin Restore?" } else { "Restore" },
                                imp_armed,
                                if imp_armed { t.danger } else { t.warn },
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let raw = this.inputs.value("menu.import_backup", "");
                                let trimmed = raw.trim().to_string();
                                if trimmed.is_empty() {
                                    this.status_toast = Some((
                                        false,
                                        "Masukkan path file .kansobackup terlebih dahulu".to_string(),
                                    ));
                                    cx.notify();
                                    return;
                                }
                                if this.arm_or_confirm(
                                    ArmedAction::RestoreBackup(trimmed.clone()),
                                    "Klik Restore sekali lagi dalam 3.5d untuk menimpa profil aktif dengan backup ini",
                                ) {
                                    let p = PathBuf::from(&trimmed);
                                    match this.controller.import_backup(&p) {
                                        Ok(n) => {
                                            this.status_toast =
                                                Some((true, format!("Backup dipulihkan ({n} berkas)")));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                }
                                cx.notify();
                            }))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_1p5()
                        .child(
                            pill_icon_button(
                                "menu-shortcuts-btn",
                                t,
                                icons::KEYBOARD,
                                app.i18n.tr("menu.shortcuts_btn"),
                                false,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.menu_open = false;
                                this.shortcuts_open = true;
                                cx.notify();
                            })),
                        )
                        .child(match &upd {
                            UpdateStatus::UpdateAvailable { version, .. } => div()
                                .flex_1()
                                .flex()
                                .flex_row()
                                .gap_1()
                                .child(
                                    cta_button(
                                        "menu-upd-btn",
                                        t,
                                        icons::ARROW_SQUARE_OUT,
                                        format!("Unduh v{version}"),
                                        t.ok,
                                    )
                                    .flex_1()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        match this.controller.open_update_download_url() {
                                            Ok(url) => {
                                                this.status_toast = Some((
                                                    true,
                                                    format!("Halaman rilis dibuka: {url}"),
                                                ));
                                            }
                                            Err(err) => {
                                                this.status_toast = Some((false, err.to_string()));
                                            }
                                        }
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    with_tooltip(
                                        pill_icon_button(
                                            "menu-upd-recheck",
                                            t,
                                            icons::ARROWS_CLOCKWISE,
                                            "",
                                            false,
                                            t.accent2,
                                        )
                                        .px_1p5(),
                                        "Cek ulang pembaruan aplikasi",
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.controller.check_updates_async();
                                        cx.notify();
                                    })),
                                )
                                .into_any_element(),
                            _ => pill_icon_button(
                                "menu-upd-btn",
                                t,
                                icons::ARROWS_CLOCKWISE,
                                upd_label,
                                false,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.check_updates_async();
                                cx.notify();
                            }))
                            .into_any_element(),
                        }),
                ),
        )
}

pub fn render_optimizer_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let caps = app.controller.capabilities();
    let rec = &caps.recommended_config;
    let gpu_lbl = caps
        .gpu
        .as_ref()
        .map(|g| format!("{} ({})", g.name, g.backend))
        .unwrap_or_else(|| "Software Fallback".to_string());
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.36 });

    div()
        .id("optimizer-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.optimizer_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("optimizer-card")
                .w(px(500.0))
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
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.5))
                                .text_color(t.accent)
                                .child("Auto-Optimizer Hardware PC"),
                        )
                        .child(
                            div()
                                .id("opt-close-x")
                                .cursor_pointer()
                                .p_1()
                                .child(crate::icons::ph_icon(icons::X, 14.0, t.text))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.optimizer_open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    studio_card(t, Some(t.accent2))
                        .child(div().text_size(px(11.5)).text_color(t.text).child(format!("GPU: {gpu_lbl}")))
                        .child(div().text_size(px(11.0)).text_color(t.muted).child(format!(
                            "Rekomendasi: {}×{} @ {} FPS • {} • {} kbps",
                            rec.width,
                            rec.height,
                            rec.fps,
                            rec.encoder.display_name(),
                            rec.video_bitrate_kbps
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .gap_2()
                        .child(
                            pill_icon_button(
                                "opt-recheck",
                                t,
                                icons::ARROWS_CLOCKWISE,
                                if app.optimizer_busy {
                                    "Menganalisa..."
                                } else {
                                    "Analisa Ulang"
                                },
                                app.optimizer_busy,
                                t.accent2,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.optimizer_busy {
                                    return;
                                }
                                this.optimizer_busy = true;
                                this.status_toast =
                                    Some((true, "Menganalisa GPU & encoder FFmpeg...".into()));
                                let ctrl = this.controller.clone();
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor()
                                        .spawn(async move {
                                            let _ = ctrl.run_auto_optimizer();
                                        })
                                        .await;
                                    let _ = this.update(cx, |app, cx| {
                                        app.optimizer_busy = false;
                                        app.status_toast =
                                            Some((true, "Analisa hardware selesai".into()));
                                        cx.notify();
                                    });
                                })
                                .detach();
                                cx.notify();
                            })),
                        )
                        .child(
                            cta_button("opt-apply", t, icons::CHECK, "Terapkan Pengaturan Terbaik", t.ok)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    match this.controller.apply_recommended_config() {
                                        Ok(()) => {
                                            this.optimizer_open = false;
                                            this.status_toast =
                                                Some((true, "Konfigurasi rekomendasi diterapkan".to_string()));
                                        }
                                        Err(err) => this.status_toast = Some((false, err.to_string())),
                                    }
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

pub fn render_permission_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Option<Stateful<Div>> {
    let pending = app.controller.pending_permissions();
    let req = pending.first()?.clone();
    let pid1 = req.plugin_id.clone();
    let perm1 = req.permission.clone();
    let pid2 = req.plugin_id.clone();
    let perm2 = req.permission.clone();
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.68 } else { 0.42 });

    Some(
        div()
            .id("perm-scrim")
            .absolute()
            .inset_0()
            .bg(scrim)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("perm-card")
                    .w(px(440.0))
                    .p_4()
                    .bg(t.bg_panel)
                    .border(t.border_w)
                    .border_color(t.warn)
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
                            .gap_1p5()
                            .child(crate::icons::ph_icon(icons::SHIELD_WARNING, 16.0, t.warn))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(14.0))
                                    .text_color(t.warn)
                                    .child("Izin Keamanan Plugin"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text)
                            .child(format!(
                                "Plugin '{}' meminta izin '{}'. Izinkan akses ini?",
                                req.plugin_name, req.permission
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap_2()
                            .child(
                                pill_button("perm-deny", t, "Tolak", false, t.danger).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.controller.respond_permission(&pid1, &perm1, false);
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                cta_button("perm-allow", t, icons::CHECK, "Izinkan", t.ok).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.controller.respond_permission(&pid2, &perm2, true);
                                        cx.notify();
                                    }),
                                ),
                            ),
                    ),
            ),
    )
}

pub fn render_source_add_popover(
    app: &KansoCastApp,
    t: &ThemeTokens,
    geom: &ComputedGeometry,
    vp_w: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let (bottom_offset, src_left, _, _) = compute_popover_anchors(geom, vp_w);
    let webcams = app.controller.webcams();
    let cam_idx = webcams.first().map(|w| w.index).unwrap_or(0);
    let cam_name = webcams
        .first()
        .map(|w| w.name.clone())
        .unwrap_or_else(|| "Webcam Utama".to_string());

    let catalog = [
        ("Layar / Monitor", SourceKind::DisplayCapture, LayerTransform::full_canvas()),
        ("Jendela / Game", SourceKind::WindowCapture, LayerTransform::full_canvas()),
        (
            "Webcam / Kamera",
            SourceKind::Webcam {
                device_index: cam_idx,
                device_name: cam_name,
            },
            LayerTransform::pip_bottom_right(),
        ),
        (
            "Teks / Lower Third",
            SourceKind::Text {
                content: "KANSOCAST v2.3".to_string(),
                font_size: 30.0,
                color: [248, 250, 252, 255],
                bg_color: Some([20, 20, 20, 220]),
            },
            LayerTransform::lower_third(),
        ),
        (
            "Gambar (PNG / JPG)",
            SourceKind::Image {
                path: String::new(),
            },
            LayerTransform::pip_bottom_right(),
        ),
        (
            "Video / Media (MP4 / MKV)",
            SourceKind::MediaVideo {
                path: String::new(),
                looping: true,
                playing: true,
            },
            LayerTransform::full_canvas(),
        ),
        (
            "Gradasi Warna Latar",
            SourceKind::ColorBackdrop {
                color_a: [24, 24, 48, 255],
                color_b: [236, 72, 153, 255],
            },
            LayerTransform::full_canvas(),
        ),
        ("Alert Box Stream", SourceKind::AlertOverlay, LayerTransform::lower_third()),
        ("Live Chat Overlay", SourceKind::ChatOverlay, LayerTransform::pip_bottom_right()),
    ];

    let mut list = div()
        .id("src-pop-scroll")
        .max_h(px(410.0))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            pill_icon_button(
                "add-src-templates-20",
                t,
                icons::SPARKLE,
                "Template Overlay (20 Gratis)",
                true,
                t.accent2,
            )
            .w_full()
            .justify_start()
            .on_click(cx.listener(|this, _, _, cx| {
                this.source_menu_open = false;
                this.open_template_studio(true, 0);
                cx.notify();
            })),
        )
        .child(
            pill_icon_button(
                "add-src-mobile-cam",
                t,
                icons::VIDEO_CAMERA,
                "Webcam HP (USB / Wi-Fi)",
                true,
                t.accent,
            )
            .w_full()
            .justify_start()
            .on_click(cx.listener(|this, _, _, cx| {
                this.source_menu_open = false;
                match this.controller.add_mobile_webcam_layer(false) {
                    Ok(id) => {
                        this.selected_layer_id = Some(id);
                        this.active_dock_tab = SharedString::from("discover");
                        this.active_module_tab = Some("mod.cast-device".to_string());
                        this.hub_open = true;
                        this.workspace_mode = crate::live_dock::WorkspaceMode::Setup;
                        this.focus_mode = false;
                        this.status_toast =
                            Some((true, "Webcam HP ditambahkan ke kanvas (PiP)".to_string()));
                    }
                    Err(err) => this.status_toast = Some((false, err.to_string())),
                }
                cx.notify();
            })),
        )
        .child(div().h(px(1.0)).w_full().my_0p5().bg(t.hairline));
    for (idx, (lbl, kind, tr)) in catalog.into_iter().enumerate() {
        let lbl_owned = lbl.to_string();
        list = list.child(
            pill_icon_button(
                SharedString::from(format!("add-src-item-{idx}")),
                t,
                icons::PLUS,
                lbl,
                false,
                t.accent2,
            )
            .w_full()
            .justify_start()
            .on_click(cx.listener(move |this, _, _, cx| {
                let sid = this.edited_scene_id();
                let lid = KansoCastApp::unique_layer_id("src");
                this.controller.add_layer(
                    &sid,
                    SceneLayer {
                        id: lid.clone(),
                        name: lbl_owned.clone(),
                        source_kind: kind.clone(),
                        enabled: true,
                        visibility: LayerVisibility::Both,
                        landscape: tr.clone(),
                        portrait: tr.clone(),
                        filter: LayerFilter::default(),
                    },
                );
                this.selected_layer_id = Some(lid);
                this.source_menu_open = false;
                this.workspace_mode = WorkspaceMode::Setup;
                this.active_dock_tab = SharedString::from("inspector");
                this.hub_open = true;
                this.focus_mode = false;
                cx.notify();
            })),
        );
    }

    let feed_mods = [
        ("PNGTuber Avatar Feed", "mod.pngtuber", "avatar"),
        ("VRM 3D VTuber Feed", "mod.vrm-vtuber", "avatar"),
        ("Cast Device Wireless", "mod.cast-device", "wireless"),
        ("Cast Device Network", "mod.cast-device", "network"),
        ("Browser Source Feed", "mod.browser-source", "web"),
        ("Guest Collab Slot 1", "mod.guest-collab", "guest-1"),
    ];
    for (idx, (lbl, mid, fid)) in feed_mods.into_iter().enumerate() {
        if app.controller.is_module_installed(mid) {
            list = list.child(
                pill_icon_button(
                    SharedString::from(format!("add-src-mod-{idx}")),
                    t,
                    icons::SPARKLE,
                    lbl,
                    true,
                    t.ok,
                )
                .w_full()
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let sid = this.edited_scene_id();
                    let lid = KansoCastApp::unique_layer_id(fid);
                    this.controller.add_layer(
                        &sid,
                        SceneLayer {
                            id: lid.clone(),
                            name: lbl.to_string(),
                            source_kind: SourceKind::ModuleFeed {
                                module_id: mid.to_string(),
                                feed_id: fid.to_string(),
                            },
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: LayerTransform::pip_bottom_right(),
                            portrait: LayerTransform::portrait_top_webcam(),
                            filter: LayerFilter::default(),
                        },
                    );
                    this.selected_layer_id = Some(lid);
                    this.source_menu_open = false;
                    cx.notify();
                })),
            );
        }
    }

    div()
        .id("src-pop-backdrop")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, _, cx| {
            this.source_menu_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("src-pop-card")
                .absolute()
                .bottom(px(bottom_offset))
                .left(px(src_left))
                .w(px(268.0))
                .p_2p5()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_1p5()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.0))
                        .text_color(t.accent2)
                        .child("Tambah Sumber ke Layar"),
                )
                .child(list),
        )
}

pub fn render_app_audio_popover(
    app: &KansoCastApp,
    t: &ThemeTokens,
    geom: &ComputedGeometry,
    vp_w: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let (bottom_offset, _, aud_left, _) = compute_popover_anchors(geom, vp_w);
    let procs = app.controller.audio_processes();
    let mut list = div()
        .id("app-aud-scroll")
        .max_h(px(230.0))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1();

    for (i, p) in procs.into_iter().take(18).enumerate() {
        let pid = p.pid;
        let pname = p.name.clone();
        list = list.child(
            pill_button(
                SharedString::from(format!("add-app-aud-{i}")),
                t,
                format!("{} (PID {})", p.name, p.pid),
                false,
                t.ok,
            )
            .w_full()
            .justify_start()
            .truncate()
            .on_click(cx.listener(move |this, _, _, cx| {
                match this.controller.add_app_audio_channel(pid, pname.clone()) {
                    Ok(_) => {
                        this.status_toast = Some((true, format!("Audio '{pname}' ditambahkan")));
                    }
                    Err(err) => this.status_toast = Some((false, err.to_string())),
                }
                this.app_audio_menu_open = false;
                cx.notify();
            })),
        );
    }

    div()
        .id("aud-pop-backdrop")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, _, cx| {
            this.app_audio_menu_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("aud-pop-card")
                .absolute()
                .bottom(px(bottom_offset))
                .left(px(aud_left))
                .w(px(280.0))
                .p_2p5()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_1p5()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(badge_chip(t, "Per-App Loopback (WASAPI)", t.ok, true))
                        .child(
                            with_tooltip(
                                pill_icon_button("aud-proc-refresh", t, icons::ARROWS_CLOCKWISE, "", false, t.ok)
                                    .px_1p5(),
                                "Segarkan daftar aplikasi audio",
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.refresh_audio_processes();
                                cx.notify();
                            })),
                        ),
                )
                .child(list),
        )
}

pub fn render_output_popover(
    app: &KansoCastApp,
    t: &ThemeTokens,
    geom: &ComputedGeometry,
    vp_w: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let caps = app.controller.capabilities();
    let cfg = app.controller.config();
    let scfg = app.controller.stream_config();
    let encoders = caps.available_encoders.clone();
    let (bottom_offset, _, _, dock_offset) = compute_popover_anchors(geom, vp_w);

    let mut dly_row = div().w_full().flex().flex_row().items_center().gap_1().child(
        div()
            .text_size(px(10.5))
            .text_color(t.muted)
            .child("Delay:"),
    );
    for d in [0u32, 15, 30, 60] {
        dly_row = dly_row.child(
            pill_button(
                SharedString::from(format!("out-dly-{d}")),
                t,
                format!("{d}s"),
                scfg.stream_delay_secs == d,
                t.warn,
            )
            .flex_1()
            .px_1p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                let mut next = this.controller.stream_config();
                next.stream_delay_secs = d;
                this.apply_stream_config(next);
                cx.notify();
            })),
        );
    }

    div()
        .id("output-pop-backdrop")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, _, cx| {
            this.output_popover_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("output-pop-card")
                .absolute()
                .bottom(px(bottom_offset))
                .right(px(dock_offset))
                .w(px(320.0))
                .p_3()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(t.border)
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_2()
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
                                .text_size(px(12.0))
                                .text_color(t.accent)
                                .child("Pengaturan Output & Encoder"),
                        )
                        .child(badge_chip(t, format!("{} FPS", cfg.fps), t.accent2, false)),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button(
                                "out-pop-enc",
                                t,
                                cfg.encoder.display_name(),
                                true,
                                t.accent,
                            )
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
                            pill_button(
                                "out-pop-rc",
                                t,
                                cfg.rate_control.display_name(),
                                true,
                                t.accent2,
                            )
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
                            pill_button("out-pop-fps30", t, "30 FPS", cfg.fps == 30, t.accent)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut next = this.controller.config();
                                    next.fps = 30;
                                    this.apply_recording_config(next);
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill_button("out-pop-fps60", t, "60 FPS", cfg.fps == 60, t.accent)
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
                                "out-pop-gop",
                                t,
                                format!("GOP {}s", cfg.keyframe_interval_secs),
                                true,
                                t.accent2,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.keyframe_interval_secs =
                                    if next.keyframe_interval_secs == 2 { 1 } else { 2 };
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
                            pill_button(
                                "out-pop-mkv",
                                t,
                                "MKV",
                                cfg.container == OutputContainer::Mkv,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.container = OutputContainer::Mkv;
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "out-pop-mp4",
                                t,
                                "MP4",
                                cfg.container == OutputContainer::Mp4,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.config();
                                next.container = OutputContainer::Mp4;
                                this.apply_recording_config(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button("out-pop-automp4", t, "AutoMP4", cfg.auto_remux_mkv, t.ok)
                                .flex_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let mut next = this.controller.config();
                                    next.auto_remux_mkv = !next.auto_remux_mkv;
                                    this.apply_recording_config(next);
                                    cx.notify();
                                })),
                        ),
                )
                .child(dly_row)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .child(
                            pill_button(
                                "out-pop-dynbit",
                                t,
                                if scfg.dynamic_bitrate { "Auto Bitrate: ON" } else { "Auto Bitrate: OFF" },
                                scfg.dynamic_bitrate,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.dynamic_bitrate = !next.dynamic_bitrate;
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "out-pop-autosize",
                                t,
                                if scfg.auto_stream_size { "Auto Size: ON" } else { "Auto Size: OFF" },
                                scfg.auto_stream_size,
                                t.accent2,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.auto_stream_size = !next.auto_stream_size;
                                this.apply_stream_config(next);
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
                            pill_button(
                                "out-pop-recon",
                                t,
                                "Auto-Reconnect",
                                scfg.auto_reconnect,
                                t.ok,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.auto_reconnect = !next.auto_reconnect;
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_button(
                                "out-pop-size",
                                t,
                                format!("Size: {}", scfg.stream_output_size.label()),
                                scfg.stream_output_size != core_types::StreamOutputSize::MatchCanvas,
                                t.accent,
                            )
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut next = this.controller.stream_config();
                                next.stream_output_size = next.stream_output_size.cycle();
                                this.apply_stream_config(next);
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    pill_icon_button(
                        "out-pop-stream-tab",
                        t,
                        icons::BROADCAST,
                        "Atur Stream Key & Multistream ->",
                        false,
                        t.accent2,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.output_popover_open = false;
                        this.workspace_mode = WorkspaceMode::Setup;
                        this.active_dock_tab = SharedString::from("stream");
                        this.hub_open = true;
                        this.focus_mode = false;
                        cx.notify();
                    })),
                ),
        )
}

pub fn render_shortcuts_modal(
    _app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.36 });
    let shortcuts: [(&str, &str); 10] = [
        ("Ctrl + K", "Buka Command Palette (cari semua aksi & fitur)"),
        ("? atau F1", "Buka / tutup panduan shortcut studio"),
        ("Ctrl + Z", "Urungkan hapus scene / layer & pergeseran kanvas"),
        ("F12", "Toggle Live Focus Mode (sembunyikan dock & panel)"),
        ("F11", "Toggle Studio Mode (Preview <-> Program)"),
        ("Esc", "Tutup popover, modal, atau keluar dari Focus Mode"),
        ("Double-click Fader", "Reset volume channel ke Unity 100% (0 dB)"),
        ("Klik 2x Hapus / Stop", "Pengaman 3.5 detik anti-salah klik saat siaran"),
        ("Drag Isi Layer", "Pindah posisi layer langsung di kanvas Preview"),
        ("Drag Sudut Layer", "Ubah ukuran + snap magnetik ke garis tengah & 1/3"),
    ];

    let mut grid = div().w_full().flex().flex_col().gap_1p5();
    for (idx, (keys, desc)) in shortcuts.into_iter().enumerate() {
        let row_bg = if idx % 2 == 0 {
            t.bg_control
        } else {
            t.recessed_bg
        };
        grid = grid.child(
            div()
                .w_full()
                .px_2p5()
                .py_1p5()
                .bg(row_bg)
                .border(px(1.0))
                .border_color(t.card_border)
                .rounded(px(t.radius_btn))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .min_w(px(154.0))
                        .px_2()
                        .py_0p5()
                        .bg(ThemeTokens::tint(t.accent, 0.16))
                        .border(px(1.0))
                        .border_color(t.accent)
                        .rounded(px(t.radius_btn))
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.accent)
                        .child(keys),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(11.5))
                        .text_color(t.text)
                        .child(desc),
                ),
        );
    }

    div()
        .id("shortcuts-modal-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.shortcuts_open = false;
            cx.notify();
        }))
        .child(
            studio_card(t, Some(t.accent))
                .id("shortcuts-modal-card")
                .w(px(560.0))
                .max_w(px(700.0))
                .p_4()
                .shadow(t.modal_shadow())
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
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(icons::ph_icon(icons::KEYBOARD, 16.0, t.accent))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(14.0))
                                        .text_color(t.text)
                                        .child("Panduan Shortcut & Kontrol Studio"),
                                ),
                        )
                        .child(
                            badge_chip(t, "v2.3 UX", t.accent2, false),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted)
                        .child("Arahkan kursor ke tombol ikon mana saja untuk melihat tooltip dan shortcut-nya."),
                )
                .child(grid)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(
                            pill_icon_button(
                                "shortcuts-open-palette",
                                t,
                                icons::MAGNIFYING_GLASS,
                                "Buka Command Palette (Ctrl+K)",
                                false,
                                t.accent2,
                            )
                            .on_click(cx.listener(|this, _, window: &mut Window, cx| {
                                this.shortcuts_open = false;
                                this.cmd_palette_open = true;
                                this.cmd_selected_idx = 0;
                                this.inputs.set("cmd.query", "");
                                this.inputs.focus("cmd.query", "");
                                window.focus(&this.focus_handle, cx);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                        )
                        .child(
                            cta_button("shortcuts-close-btn", t, icons::CHECK, "Tutup", t.accent)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shortcuts_open = false;
                                    cx.notify();
                                })),
                        ),
                ),
        )
}

pub fn open_directory_in_os(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

pub fn render_language_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let packs = app.i18n.list_packs();
    let installed_count = packs.iter().filter(|p| p.installed).count();
    let total_count = packs.len();
    let downloading_any = app.i18n.downloading_code.is_some();
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.36 });

    let mut list = div()
        .id("lang-pack-scroll")
        .w_full()
        .max_h(px((vp_h - 265.0).clamp(180.0, 410.0)))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1p5();

    for (idx, pack) in packs.into_iter().enumerate() {
        let is_active = app.i18n.active_code == pack.code;
        let is_downloading = app.i18n.downloading_code.as_deref() == Some(&pack.code);
        let size_lbl = if pack.installed && pack.disk_bytes > 0 {
            format_pack_size(pack.disk_bytes)
        } else {
            pack.approx_size.clone()
        };
        let (status_lbl, status_col) = if is_active {
            (app.i18n.tr("lang.badge_active"), t.ok)
        } else if pack.builtin {
            (app.i18n.tr("lang.badge_builtin"), t.accent)
        } else if pack.installed {
            (app.i18n.tr("lang.badge_downloaded"), t.accent2)
        } else {
            (app.i18n.tr("lang.badge_not_downloaded"), t.muted)
        };

        let row_bg = if is_active {
            ThemeTokens::tint(t.ok, if t.dark { 0.14 } else { 0.10 })
        } else {
            t.bg_card
        };
        let row_border = if is_active { t.ok } else { t.card_border };
        let native_font = font_family_for_locale(&pack.code, &t.font_family);

        let code_use = pack.code.clone();
        let name_use = pack.native_name.clone();
        let code_dl = pack.code.clone();
        let code_del = pack.code.clone();
        let del_armed = app.is_armed(&ArmedAction::DeleteLocalePack(pack.code.clone()));

        let action_el = if is_active {
            pill_icon_button(
                SharedString::from(format!("lang-act-{idx}")),
                t,
                icons::CHECK,
                app.i18n.tr("lang.btn_active"),
                true,
                t.ok,
            )
            .px_2p5()
            .py_1()
            .into_any_element()
        } else if pack.installed {
            let mut row_btns = div().flex().flex_row().items_center().gap_1().child(
                pill_icon_button(
                    SharedString::from(format!("lang-use-{idx}")),
                    t,
                    icons::CHECK_CIRCLE,
                    app.i18n.tr("lang.btn_use"),
                    true,
                    t.accent,
                )
                .px_2p5()
                .py_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    match this.i18n.activate(&code_use) {
                        Ok(()) => {
                            this.save_layout_if_enabled();
                            let msg = this.i18n.tr_fmt(
                                "lang.toast_activated",
                                &[("name", &name_use), ("code", &code_use)],
                            );
                            this.status_toast = Some((true, msg));
                        }
                        Err(err) => {
                            this.status_toast = Some((false, err.to_string()));
                        }
                    }
                    cx.notify();
                })),
            );
            if !pack.builtin {
                let warn_msg = app
                    .i18n
                    .tr_fmt("lang.toast_delete_confirm", &[("code", &code_del)]);
                row_btns = row_btns.child(
                    with_tooltip(
                        pill_icon_button(
                            SharedString::from(format!("lang-del-{idx}")),
                            t,
                            icons::TRASH,
                            if del_armed {
                                app.i18n.tr("lang.btn_delete_confirm")
                            } else {
                                String::new()
                            },
                            del_armed,
                            t.danger,
                        )
                        .px_1p5()
                        .py_1(),
                        app.i18n.tr("lang.btn_delete"),
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.arm_or_confirm(
                            ArmedAction::DeleteLocalePack(code_del.clone()),
                            &warn_msg,
                        ) {
                            match this.i18n.delete_pack(&code_del) {
                                Ok(_) => {
                                    this.save_layout_if_enabled();
                                    let msg = this.i18n.tr_fmt(
                                        "lang.toast_deleted",
                                        &[("code", &code_del)],
                                    );
                                    this.status_toast = Some((true, msg));
                                }
                                Err(err) => this.status_toast = Some((false, err.to_string())),
                            }
                        }
                        cx.notify();
                    })),
                );
            }
            row_btns.into_any_element()
        } else {
            pill_icon_button(
                SharedString::from(format!("lang-dl-{idx}")),
                t,
                icons::ARROW_SQUARE_OUT,
                if is_downloading {
                    app.i18n.tr("lang.btn_downloading")
                } else {
                    app.i18n.tr("lang.btn_download")
                },
                is_downloading,
                t.accent2,
            )
            .px_2p5()
            .py_1()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.i18n.downloading_code.is_none() {
                    this.start_download_locale_pack(code_dl.clone(), cx);
                }
            }))
            .into_any_element()
        };

        let is_busy_dim = downloading_any && !pack.installed && !is_downloading;
        list = list.child(
            div()
                .id(SharedString::from(format!("lang-row-{idx}")))
                .w_full()
                .px_2p5()
                .py_2()
                .bg(row_bg)
                .border(t.border_w)
                .border_color(row_border)
                .rounded(px(t.radius_btn))
                .when(is_busy_dim, |el| el.opacity(0.65))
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
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .bg(t.recessed_bg)
                                        .border(px(1.0))
                                        .border_color(t.card_border)
                                        .rounded(px(t.radius_btn.min(5.0)))
                                        .font_family(t.mono_family.clone())
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(10.0))
                                        .text_color(t.accent)
                                        .child(pack.code.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(native_font)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(12.5))
                                        .text_color(t.text)
                                        .child(pack.native_name),
                                )
                                .child(badge_chip(t, status_lbl, status_col, is_active)),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.muted)
                                .truncate()
                                .child(format!("{} • {} • {}", pack.name, pack.region, size_lbl)),
                        ),
                )
                .child(action_el),
        );
    }

    div()
        .id("language-modal-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.language_modal_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("language-modal-card")
                .w(px((vp_w - 40.0).clamp(380.0, 620.0)))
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
                        .w_full()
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
                                .child(crate::icons::ph_icon(icons::GLOBE, 17.0, t.accent))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(14.0))
                                        .text_color(t.text)
                                        .child(app.i18n.tr("lang.modal_title")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(badge_chip(
                                    t,
                                    format!("{installed_count}/{total_count}"),
                                    t.accent2,
                                    false,
                                ))
                                .child(
                                    pill_icon_button(
                                        "lang-close-top",
                                        t,
                                        icons::X,
                                        "",
                                        false,
                                        t.muted,
                                    )
                                    .px_1p5()
                                    .py_0p5()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.language_modal_open = false;
                                        cx.notify();
                                    })),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.muted)
                        .child(app.i18n.tr("lang.modal_subtitle")),
                )
                .child(list)
                .child(
                    div()
                        .px_2p5()
                        .py_1p5()
                        .bg(t.recessed_bg)
                        .border(px(1.0))
                        .border_color(t.card_border)
                        .rounded(px(t.radius_btn))
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child(app.i18n.tr("lang.zero_bloat_note")),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            pill_icon_button(
                                "lang-open-folder",
                                t,
                                icons::FOLDER_OPEN,
                                app.i18n.tr("lang.btn_open_folder"),
                                false,
                                t.accent2,
                            )
                            .on_click(cx.listener(|this, _, _, _| {
                                open_directory_in_os(this.i18n.root_dir());
                            })),
                        )
                        .child(
                            cta_button(
                                "lang-close-btn",
                                t,
                                icons::CHECK,
                                app.i18n.tr("lang.btn_close"),
                                t.accent,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.language_modal_open = false;
                                cx.notify();
                            })),
                        ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{PersistedLayout, compute_geometry};

    #[test]
    fn popover_anchors_stay_within_viewport_all_tiers() {
        let mut layout = PersistedLayout::default();
        layout.ultrawide_dual_dock = true;
        for (w, h) in [(1080.0, 1920.0), (960.0, 1040.0), (1380.0, 860.0), (2560.0, 1080.0)] {
            let geom = compute_geometry(w, h, true, 0.0, &layout);
            let (bottom, src_l, aud_l, out_r) = compute_popover_anchors(&geom, w);
            assert!(bottom >= 200.0 && bottom < h, "bottom {bottom} out of bounds for {w}x{h}");
            assert!(src_l >= 12.0 && src_l + 268.0 <= w - 12.0, "src {src_l} overflows {w}");
            assert!(aud_l >= 12.0 && aud_l + 280.0 <= w - 12.0, "aud {aud_l} overflows {w}");
            assert!(out_r >= 12.0 && w - out_r - 320.0 >= 12.0, "out_r {out_r} overflows {w}");
        }
    }
}
