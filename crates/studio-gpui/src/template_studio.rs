use core_types::{
    CustomOverlayPack, LayerFilter, LayerTransform, LayerVisibility, OverlayWidget,
    OverlayWidgetKind, SceneLayer, SourceKind,
};
use gpui::{Context, Div, FontWeight, Hsla, SharedString, Stateful, div, prelude::*, px};
use kanso_modules::{
    builtin_html_overlay_templates, is_builtin_overlay_pack_id, HtmlOverlayTemplate,
};

use crate::app::KansoCastApp;
use crate::components::{
    badge_chip, cta_button, pill_button, pill_icon_button, studio_card, with_tooltip,
};
use crate::icons::{self, ph_icon};
use crate::input::render_text_input;
use crate::live_dock::ArmedAction;
use crate::theme::{ThemeTokens, hsla_rgb, with_alpha};

pub fn get_or_default_active_pack(app: &KansoCastApp) -> (String, CustomOverlayPack) {
    let packs = app.controller.overlay_packs();
    let pid = app
        .controller
        .active_overlay_pack_id()
        .unwrap_or_else(|| "pack-custom".to_string());
    let pack = packs
        .into_iter()
        .find(|p| p.id == pid)
        .unwrap_or(CustomOverlayPack {
            id: pid.clone(),
            name: "Custom Pack".to_string(),
            author: "Creator".to_string(),
            widgets: Vec::new(),
        });
    (pid, pack)
}

pub fn sync_widget_inputs_from_pack(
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

pub fn apply_html_template_with_layer(
    app: &mut KansoCastApp,
    filename: &str,
    title: &str,
) {
    match app
        .controller
        .apply_html_template_to_browser_source(filename, title)
    {
        Ok(_url) => {
            let sid = app.edited_scene_id();
            let already_added = app
                .controller
                .scenes()
                .into_iter()
                .find(|s| s.id == sid)
                .is_some_and(|s| {
                    s.layers.iter().any(|l| {
                        l.enabled
                            && matches!(
                                &l.source_kind,
                                SourceKind::ModuleFeed { module_id, feed_id }
                                    if module_id == "mod.browser-source" && feed_id == "web"
                            )
                    })
                });
            if !already_added {
                let lid = KansoCastApp::unique_layer_id("web");
                app.controller.add_layer(
                    &sid,
                    SceneLayer {
                        id: lid.clone(),
                        name: format!("Overlay: {title}"),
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
                app.selected_layer_id = Some(lid);
            }
            app.status_toast = Some((
                true,
                format!("Overlay HTML '{title}' aktif di Kanvas"),
            ));
        }
        Err(e) => {
            app.status_toast = Some((false, e.to_string()));
        }
    }
}

fn activate_template_primary(
    app: &mut KansoCastApp,
    tpl: &HtmlOverlayTemplate,
    close_modal: bool,
    switch_to_edit: bool,
) {
    app.selected_overlay_template_id = Some(tpl.id.clone());
    if tpl.is_builtin {
        app.controller
            .set_active_overlay_pack(Some(tpl.native_preset_id.clone()));
        sync_widget_inputs_from_pack(app, &tpl.native_preset_id, 0);
        if switch_to_edit {
            app.overlay_panel_tab = 1;
        }
        app.status_toast = Some((
            true,
            format!("Template '{}' aktif (Mode GPU) — siap diedit", tpl.title),
        ));
    } else {
        apply_html_template_with_layer(app, &tpl.filename, &tpl.title);
    }
    if close_modal {
        app.template_gallery_open = false;
    }
}

fn deactivate_all_overlays(app: &mut KansoCastApp) {
    app.controller.set_active_overlay_pack(None);
    let sid = app.edited_scene_id();
    let _ = app.controller.deactivate_html_template_on_scene(&sid);
    app.status_toast = Some((true, "Semua overlay dimatikan dari kanvas".into()));
}

fn filter_templates(
    templates: Vec<HtmlOverlayTemplate>,
    active_cat: &str,
    query: &str,
) -> Vec<HtmlOverlayTemplate> {
    let q = query.trim().to_ascii_lowercase();
    templates
        .into_iter()
        .filter(|tpl| {
            let cat_ok = active_cat == "Semua" || tpl.category == active_cat;
            if !cat_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            tpl.title.to_ascii_lowercase().contains(&q)
                || tpl.summary.to_ascii_lowercase().contains(&q)
                || tpl.category.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

fn resolve_template_active_mode<'a>(
    tpl: &HtmlOverlayTemplate,
    active_pack_id: Option<&str>,
    active_html_file: Option<&str>,
) -> Option<&'a str> {
    let html_on = active_html_file == Some(tpl.filename.as_str());
    let gpu_on = tpl.is_builtin && active_pack_id == Some(tpl.native_preset_id.as_str());
    match (gpu_on, html_on) {
        (true, true) => Some("GPU+HTML"),
        (true, false) => Some("GPU"),
        (false, true) => Some("HTML"),
        (false, false) => None,
    }
}

fn render_template_mini_preview(
    tpl: &HtmlOverlayTemplate,
    active_mode: Option<&str>,
    selected: bool,
    height_px: f32,
    t: &ThemeTokens,
) -> Div {
    let bg_col = hsla_rgb([tpl.bg_rgba[0], tpl.bg_rgba[1], tpl.bg_rgba[2]]);
    let accent = hsla_rgb([tpl.accent_rgba[0], tpl.accent_rgba[1], tpl.accent_rgba[2]]);
    let border_col = if active_mode.is_some() {
        t.ok
    } else if selected {
        t.accent
    } else {
        t.card_border
    };
    let bar_bg = with_alpha(hsla_rgb([8, 10, 14]), 0.86);
    let compact = height_px <= 56.0;
    let cam_w = if compact { 26.0 } else { 38.0 };
    let cam_h = if compact { 16.0 } else { 24.0 };
    let goal_w = if compact { 38.0 } else { 62.0 };
    let lower_w = if compact { 50.0 } else { 78.0 };

    let mut stage = div()
        .w_full()
        .h(px(height_px))
        .relative()
        .overflow_hidden()
        .bg(bg_col)
        .border(if active_mode.is_some() || selected {
            px(1.5)
        } else {
            px(1.0)
        })
        .border_color(border_col)
        .rounded(px(t.radius_btn.max(4.0)))
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(with_alpha(accent, 0.08)),
        )
        // Top-left Goal Bar / Status Wireframe (varies subtly by category)
        .when(tpl.category == "Horor", |st| {
            st.child(
                div()
                    .absolute()
                    .top(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .py(px(1.5))
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.55))
                    .rounded(px(3.0))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(accent))
                    .child(
                        div()
                            .w(px(if compact { 20.0 } else { 30.0 }))
                            .h(px(2.5))
                            .bg(with_alpha(hsla_rgb([236, 240, 246]), 0.8))
                            .rounded(px(1.5)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .w(px(lower_w))
                    .h(px(if compact { 8.0 } else { 11.0 }))
                    .p(px(2.0))
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.7))
                    .rounded(px(2.0))
                    .flex()
                    .items_center()
                    .child(div().w(px(lower_w * 0.7)).h(px(2.5)).bg(accent).rounded(px(1.0))),
            )
        })
        .when(tpl.category == "Anti-Mainstream", |st| {
            st.child(
                div()
                    .absolute()
                    .top(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .w(px(if compact { 46.0 } else { 74.0 }))
                    .h(px(if compact { 9.0 } else { 12.0 }))
                    .px_1()
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.65))
                    .rounded(px(2.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(6.0)).h(px(4.0)).bg(accent).rounded(px(1.0)))
                    .child(
                        div()
                            .flex_1()
                            .h(px(2.5))
                            .bg(with_alpha(hsla_rgb([236, 240, 246]), 0.75))
                            .rounded(px(1.0)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .w(px(if compact { 54.0 } else { 88.0 }))
                    .h(px(if compact { 7.0 } else { 9.0 }))
                    .p(px(1.5))
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.55))
                    .rounded(px(2.0))
                    .child(div().w(px(if compact { 28.0 } else { 48.0 })).h_full().bg(accent).rounded(px(1.0))),
            )
        })
        .when(tpl.category != "Horor" && tpl.category != "Anti-Mainstream", |st| {
            st.child(
                div()
                    .absolute()
                    .top(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .w(px(goal_w))
                    .h(px(if compact { 7.0 } else { 9.0 }))
                    .p(px(1.5))
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.55))
                    .rounded(px(3.0))
                    .child(div().w(px(goal_w * 0.65)).h_full().bg(accent).rounded(px(2.0))),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(if compact { 5.0 } else { 7.0 }))
                    .left(px(if compact { 5.0 } else { 7.0 }))
                    .w(px(lower_w))
                    .px_1()
                    .py(px(if compact { 2.0 } else { 3.5 }))
                    .bg(bar_bg)
                    .border(px(1.0))
                    .border_color(with_alpha(accent, 0.65))
                    .rounded(px(3.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(accent))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(2.5))
                                    .bg(hsla_rgb([236, 240, 246]))
                                    .rounded(px(1.5)),
                            )
                            .child(
                                div()
                                    .w(px(lower_w * 0.45))
                                    .h(px(2.0))
                                    .bg(with_alpha(hsla_rgb([203, 213, 225]), 0.65))
                                    .rounded(px(1.5)),
                            ),
                    ),
            )
        })
        // Bottom-right Webcam Frame wireframe
        .child(
            div()
                .absolute()
                .bottom(px(if compact { 5.0 } else { 7.0 }))
                .right(px(if compact { 5.0 } else { 7.0 }))
                .w(px(cam_w))
                .h(px(cam_h))
                .bg(with_alpha(hsla_rgb([18, 24, 38]), 0.72))
                .border(px(1.5))
                .border_color(accent)
                .rounded(px(3.0)),
        );

    if let Some(mode_lbl) = active_mode {
        stage = stage.child(
            div()
                .absolute()
                .top(px(5.0))
                .right(px(5.0))
                .px_1p5()
                .py(px(1.5))
                .bg(hsla_rgb([12, 30, 22]))
                .border(px(1.0))
                .border_color(hsla_rgb([52, 211, 153]))
                .rounded(px(4.0))
                .text_size(px(8.5))
                .font_weight(FontWeight::BOLD)
                .text_color(hsla_rgb([134, 239, 172]))
                .child(format!("AKTIF • {mode_lbl}")),
        );
    }

    stage
}

fn category_counts(templates: &[HtmlOverlayTemplate]) -> [(&'static str, usize); 5] {
    let mut horor = 0usize;
    let mut anti = 0usize;
    let mut hero = 0usize;
    let mut custom = 0usize;
    for tpl in templates {
        match tpl.category.as_str() {
            "Horor" => horor += 1,
            "Anti-Mainstream" => anti += 1,
            "Hero & Awal" => hero += 1,
            _ => custom += 1,
        }
    }
    [
        ("Semua", templates.len()),
        ("Horor", horor),
        ("Anti-Mainstream", anti),
        ("Hero & Awal", hero),
        ("Custom", custom),
    ]
}

pub fn render_template_gallery_modal(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let all_templates = app.controller.html_overlay_templates();
    let counts = category_counts(&all_templates);
    let active_cat = app.overlay_template_category.as_ref();
    let search_q = app.inputs.value("ovl.search", "");
    let filtered = filter_templates(all_templates.clone(), active_cat, &search_q);
    let active_pack_id = app.controller.active_overlay_pack_id();
    let active_html_file = app.controller.active_html_template_filename();

    let modal_w = (vp_w - 48.0).clamp(360.0, 920.0);
    let modal_h = (vp_h - 52.0).clamp(440.0, 740.0);
    let cols = if modal_w >= 760.0 {
        3
    } else if modal_w >= 500.0 {
        2
    } else {
        1
    };

    // Resolve currently inspected template in footer bar
    let selected_tpl = app
        .selected_overlay_template_id
        .as_deref()
        .and_then(|sid| filtered.iter().find(|x| x.id == sid))
        .or_else(|| {
            active_pack_id.as_deref().and_then(|pid| {
                filtered
                    .iter()
                    .find(|x| x.is_builtin && x.native_preset_id == pid)
            })
        })
        .or_else(|| filtered.first())
        .cloned()
        .or_else(|| {
            app.selected_overlay_template_id
                .as_deref()
                .and_then(|sid| all_templates.iter().find(|x| x.id == sid))
                .cloned()
        });

    let mut cat_row = div().w_full().flex().flex_row().flex_wrap().gap_1();
    for (ci, (cat, count)) in counts.into_iter().enumerate() {
        let is_sel = active_cat == cat;
        cat_row = cat_row.child(
            pill_button(
                SharedString::from(format!("gal-cat-{ci}")),
                t,
                format!("{cat} ({count})"),
                is_sel,
                t.accent,
            )
            .px_2()
            .py_0p5()
            .text_size(px(10.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.overlay_template_category = SharedString::from(cat);
                cx.notify();
            })),
        );
    }

    let mut grid = div()
        .id("tpl-gallery-grid-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .p_2()
        .bg(t.recessed_bg)
        .border(px(1.0))
        .border_color(t.hairline)
        .rounded(px(t.radius_btn))
        .flex()
        .flex_col()
        .gap_2();

    if filtered.is_empty() {
        grid = grid.child(
            div()
                .w_full()
                .py_6()
                .px_4()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(ph_icon(icons::MAGNIFYING_GLASS, 22.0, t.muted))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child(if active_cat == "Custom" {
                            "Belum ada template Custom"
                        } else {
                            "Tidak ada template yang cocok dengan pencarian"
                        }),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child("Pilih template mana saja lalu klik 'Duplikat' untuk membuat versi kustom milikmu."),
                )
                .child(
                    pill_button("gal-empty-reset", t, "Tampilkan Semua Template", true, t.accent)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.overlay_template_category = SharedString::from("Semua");
                            this.inputs.clear_key("ovl.search");
                            cx.notify();
                        })),
                ),
        );
    } else {
        for (row_idx, chunk) in filtered.chunks(cols).enumerate() {
            let mut row = div().w_full().flex().flex_row().gap_2();
            for (col_idx, tpl) in chunk.iter().enumerate() {
                let idx = row_idx * cols + col_idx;
                let active_mode = resolve_template_active_mode(
                    tpl,
                    active_pack_id.as_deref(),
                    active_html_file.as_deref(),
                );
                let is_selected = selected_tpl.as_ref().is_some_and(|s| s.id == tpl.id);
                let tpl_select = tpl.clone();
                let tpl_apply = tpl.clone();
                let f_studio = tpl.filename.clone();
                let t_studio = tpl.title.clone();
                let swatch = hsla_rgb([tpl.accent_rgba[0], tpl.accent_rgba[1], tpl.accent_rgba[2]]);
                let border_col = if active_mode.is_some() {
                    t.ok
                } else if is_selected {
                    t.accent
                } else {
                    t.card_border
                };

                let primary_lbl = if active_mode.is_some() {
                    "Aktif"
                } else if tpl.is_builtin {
                    "Pasang"
                } else {
                    "Pasang HTML"
                };

                row = row.child(
                    div()
                        .id(SharedString::from(format!("gal-card-{idx}")))
                        .flex_1()
                        .min_w_0()
                        .p_2()
                        .cursor_pointer()
                        .bg(t.bg_card)
                        .border(if is_selected || active_mode.is_some() {
                            px(1.5)
                        } else {
                            t.border_w
                        })
                        .border_color(border_col)
                        .rounded(px(t.radius_card))
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_overlay_template_id = Some(tpl_select.id.clone());
                            cx.notify();
                        }))
                        .child(render_template_mini_preview(
                            tpl,
                            active_mode,
                            is_selected,
                            76.0,
                            t,
                        ))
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
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .w(px(8.0))
                                                .h(px(8.0))
                                                .flex_none()
                                                .rounded_full()
                                                .border(px(1.0))
                                                .border_color(t.hairline)
                                                .bg(swatch),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text)
                                                .child(tpl.title.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.muted)
                                        .child(if tpl.is_builtin {
                                            tpl.category.clone()
                                        } else {
                                            "Custom".to_string()
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(30.0))
                                .overflow_hidden()
                                .text_size(px(10.0))
                                .line_height(px(14.0))
                                .text_color(t.muted)
                                .child(tpl.summary.clone()),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(
                                    pill_icon_button(
                                        SharedString::from(format!("gal-apply-{idx}")),
                                        t,
                                        if active_mode.is_some() {
                                            icons::CHECK
                                        } else {
                                            icons::PLAY
                                        },
                                        primary_lbl,
                                        true,
                                        if active_mode.is_some() { t.ok } else { t.accent },
                                    )
                                    .flex_1()
                                    .px_2()
                                    .py_0p5()
                                    .text_size(px(10.5))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        activate_template_primary(this, &tpl_apply, true, true);
                                        cx.stop_propagation();
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    with_tooltip(
                                        pill_icon_button(
                                            SharedString::from(format!("gal-studio-{idx}")),
                                            t,
                                            icons::ARROW_SQUARE_OUT,
                                            "Studio",
                                            false,
                                            t.accent2,
                                        )
                                        .px_2()
                                        .py_0p5()
                                        .text_size(px(10.5)),
                                        "Buka editor Studio HTML lengkap di browser",
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        match this.controller.open_html_overlay_template(&f_studio) {
                                            Ok(u) => {
                                                this.status_toast = Some((
                                                    true,
                                                    format!("Studio '{t_studio}' dibuka ({u})"),
                                                ));
                                            }
                                            Err(e) => this.status_toast = Some((false, e.to_string())),
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    })),
                                ),
                        ),
                );
            }
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1().min_w_0());
            }
            grid = grid.child(row);
        }
    }

    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.36 });

    let mut card = div()
        .id("tpl-gallery-modal-card")
        .w(px(modal_w))
        .h(px(modal_h))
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
        // Pinned Header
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
                                .gap_2()
                                .child(ph_icon(icons::SPARKLE, 15.0, t.accent2))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(14.0))
                                        .text_color(t.text)
                                        .child("Galeri Template Broadcast"),
                                )
                                .child(badge_chip(t, "20 Gratis • Editable", t.ok, true)),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.muted)
                                .truncate()
                                .child("Pilih tema lalu klik 'Pasang' (GPU 60fps siap edit) atau 'Mode HTML' untuk versi animasi penuh."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "gal-open-hub",
                                t,
                                icons::GLOBE,
                                "Hub Browser",
                                false,
                                t.accent2,
                            )
                            .px_2()
                            .py_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                match this.controller.open_overlay_templates_hub() {
                                    Ok(url) => {
                                        this.status_toast = Some((
                                            true,
                                            format!("Hub 19 Studio dibuka di browser ({url})"),
                                        ));
                                    }
                                    Err(err) => this.status_toast = Some((false, err.to_string())),
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                "gal-open-folder",
                                t,
                                icons::FOLDER_OPEN,
                                "Folder",
                                false,
                                t.accent,
                            )
                            .px_2()
                            .py_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.controller.open_overlay_templates_folder();
                                this.status_toast =
                                    Some((true, "Folder template HTML dibuka".into()));
                                cx.notify();
                            })),
                        )
                        .child(
                            with_tooltip(
                                pill_icon_button("gal-close-x", t, icons::X, "", false, t.muted)
                                    .px_1p5()
                                    .py_1(),
                                "Tutup galeri template",
                                Some("Esc"),
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.template_gallery_open = false;
                                this.overlay_dup_prompt_open = false;
                                cx.notify();
                            })),
                        ),
                ),
        )
        // Pinned Search + Category Filter Row
        .child(
            div()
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
                        .gap_1p5()
                        .child(div().flex_1().min_w_0().child(render_text_input(
                            "gal-search-inp",
                            "ovl.search",
                            "Cari nama atau gaya template... (mis: horor, vhs, cozy, cyber)",
                            "",
                            false,
                            app,
                            t,
                            cx,
                        )))
                        .when(!search_q.is_empty(), |row| {
                            row.child(
                                pill_icon_button(
                                    "gal-search-clear",
                                    t,
                                    icons::X,
                                    "Bersihkan",
                                    false,
                                    t.muted,
                                )
                                .px_2()
                                .py_1()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.inputs.clear_key("ovl.search");
                                    cx.notify();
                                })),
                            )
                        }),
                )
                .child(cat_row),
        )
        .child(grid);

    // Optional Inline Duplicate Name Prompt Bar (progressive disclosure)
    if app.overlay_dup_prompt_open {
        if let Some(ref sel) = selected_tpl {
            let f_dup = sel.filename.clone();
            let t_dup = sel.title.clone();
            card = card.child(
                div()
                    .w_full()
                    .p_2()
                    .bg(t.bg_card)
                    .border(t.border_w)
                    .border_color(t.accent2)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(format!("Salin '{t_dup}':")),
                    )
                    .child(div().flex_1().min_w_0().child(render_text_input(
                        "gal-dup-name-inp",
                        "ovl.dup_name",
                        "Nama template custom baru...",
                        &format!("{t_dup} Custom"),
                        false,
                        app,
                        t,
                        cx,
                    )))
                    .child(
                        cta_button("gal-dup-confirm", t, icons::COPY, "Buat Salinan", t.accent2)
                            .px_2p5()
                            .py_1()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let label = this.inputs.value("ovl.dup_name", "");
                                match this
                                    .controller
                                    .duplicate_html_overlay_template(&f_dup, &label)
                                {
                                    Ok(copy) => {
                                        this.overlay_template_category =
                                            SharedString::from("Custom");
                                        this.selected_overlay_template_id = Some(copy.id.clone());
                                        this.overlay_dup_prompt_open = false;
                                        this.inputs.clear_key("ovl.dup_name");
                                        this.status_toast = Some((
                                            true,
                                            format!("Salinan kustom '{}' dibuat", copy.title),
                                        ));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("gal-dup-cancel", t, "Batal", false, t.muted)
                            .px_2()
                            .py_1()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.overlay_dup_prompt_open = false;
                                cx.notify();
                            })),
                    ),
            );
        }
    }

    // Pinned Selected-Template Management Bar
    if let Some(sel) = selected_tpl {
        let f_html = sel.filename.clone();
        let t_html = sel.title.clone();
        let f_rst = sel.filename.clone();
        let f_del = sel.filename.clone();
        let t_del = sel.title.clone();
        let t_dup_seed = sel.title.clone();
        let swatch = hsla_rgb([sel.accent_rgba[0], sel.accent_rgba[1], sel.accent_rgba[2]]);
        let arm_reset = ArmedAction::ResetHtmlTemplate(f_rst.clone());
        let arm_del = ArmedAction::DeleteHtmlTemplate(f_del.clone());
        let is_reset_armed = app.is_armed(&arm_reset);
        let is_del_armed = app.is_armed(&arm_del);

        let mut footer_btns = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(
                pill_icon_button(
                    "gal-foot-html-canvas",
                    t,
                    icons::MONITOR,
                    "Mode HTML ke Kanvas",
                    false,
                    t.ok,
                )
                .px_2p5()
                .py_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    apply_html_template_with_layer(this, &f_html, &t_html);
                    this.template_gallery_open = false;
                    cx.notify();
                })),
            )
            .child(
                pill_icon_button(
                    "gal-foot-dup",
                    t,
                    icons::COPY,
                    "Duplikat",
                    app.overlay_dup_prompt_open,
                    t.accent2,
                )
                .px_2p5()
                .py_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.overlay_dup_prompt_open = !this.overlay_dup_prompt_open;
                    if this.overlay_dup_prompt_open {
                        this.inputs.set("ovl.dup_name", format!("{t_dup_seed} Custom"));
                    }
                    cx.notify();
                })),
            );

        if sel.is_builtin {
            footer_btns = footer_btns.child(
                pill_icon_button(
                    "gal-foot-reset",
                    t,
                    icons::ARROW_CLOCKWISE,
                    if is_reset_armed {
                        "Konfirmasi Reset?"
                    } else {
                        "Reset Bawaan"
                    },
                    is_reset_armed,
                    if is_reset_armed { t.danger } else { t.warn },
                )
                .px_2p5()
                .py_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.arm_or_confirm(
                        ArmedAction::ResetHtmlTemplate(f_rst.clone()),
                        "Klik sekali lagi untuk me-reset template HTML ke bawaan asli",
                    ) {
                        match this.controller.reset_html_overlay_template(&f_rst) {
                            Ok(()) => {
                                this.status_toast =
                                    Some((true, "Template HTML dikembalikan ke bawaan".into()));
                            }
                            Err(e) => this.status_toast = Some((false, e.to_string())),
                        }
                    }
                    cx.notify();
                })),
            );
        } else {
            footer_btns = footer_btns.child(
                pill_icon_button(
                    "gal-foot-del",
                    t,
                    icons::TRASH,
                    if is_del_armed {
                        "Konfirmasi Hapus?"
                    } else {
                        "Hapus"
                    },
                    is_del_armed,
                    t.danger,
                )
                .px_2p5()
                .py_1()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.arm_or_confirm(
                        ArmedAction::DeleteHtmlTemplate(f_del.clone()),
                        "Klik sekali lagi untuk menghapus salinan template HTML ini",
                    ) {
                        match this.controller.delete_custom_html_overlay_template(&f_del) {
                            Ok(()) => {
                                this.selected_overlay_template_id = None;
                                this.status_toast =
                                    Some((true, format!("Template '{t_del}' dihapus")));
                            }
                            Err(e) => this.status_toast = Some((false, e.to_string())),
                        }
                    }
                    cx.notify();
                })),
            );
        }

        card = card.child(
            div()
                .w_full()
                .pt_2()
                .border_t(px(1.0))
                .border_color(t.hairline)
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .w(px(10.0))
                                .h(px(10.0))
                                .flex_none()
                                .rounded_full()
                                .border(px(1.0))
                                .border_color(t.hairline)
                                .bg(swatch),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(t.muted)
                                .child("Dipilih:"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.text)
                                .child(sel.title),
                        ),
                )
                .child(footer_btns),
        );
    }

    div()
        .id("tpl-gallery-backdrop")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.template_gallery_open = false;
            this.overlay_dup_prompt_open = false;
            cx.notify();
        }))
        .child(card)
}

pub fn render_overlay_builder(
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let packs = app.controller.overlay_packs();
    let active_pack_id = app.controller.active_overlay_pack_id();
    let active_pack = active_pack_id
        .as_ref()
        .and_then(|aid| packs.iter().find(|p| &p.id == aid))
        .cloned();
    let templates = app.controller.html_overlay_templates();
    let active_html_file = app.controller.active_html_template_filename();
    let active_html_title = active_html_file.as_deref().map(|f| {
        templates
            .iter()
            .find(|x| x.filename == f)
            .map(|x| x.title.clone())
            .unwrap_or_else(|| f.to_string())
    });

    let mut root = div().w_full().flex().flex_col().gap_2();

    // --- 1. Active Overlay Status Banner ---
    let mut status_card = studio_card(t, Some(t.accent2));
    if active_pack.is_some() || active_html_title.is_some() {
        let active_name = active_pack
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| active_html_title.clone())
            .unwrap_or_default();
        let mode_badge = match (&active_pack, &active_html_title) {
            (Some(_), Some(_)) => "GPU + HTML",
            (Some(_), None) => "GPU 60fps",
            (None, Some(_)) => "HTML Penuh",
            (None, None) => "",
        };
        status_card = status_card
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
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(div().w(px(8.0)).h(px(8.0)).flex_none().rounded_full().bg(t.ok))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(active_name),
                            ),
                    )
                    .child(badge_chip(t, mode_badge, t.ok, true)),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .when(active_pack.is_some(), |row| {
                        row.child(
                            pill_icon_button(
                                "ovl-banner-edit",
                                t,
                                icons::PENCIL_SIMPLE,
                                "Edit Overlay",
                                app.overlay_panel_tab == 1,
                                t.accent,
                            )
                            .flex_1()
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.overlay_panel_tab = 1;
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        pill_icon_button(
                            "ovl-banner-off",
                            t,
                            icons::EYE_SLASH,
                            "Matikan",
                            false,
                            t.muted,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(10.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            deactivate_all_overlays(this);
                            cx.notify();
                        })),
                    ),
            );
    } else {
        status_card = status_card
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
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("Belum ada overlay aktif"),
                    )
                    .child(badge_chip(t, "20 Gratis", t.accent2, false)),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child("Pilih tema dari Galeri Penuh untuk dipasang 1-klik ke kanvas."),
            )
            .child(
                cta_button(
                    "ovl-open-full-gallery",
                    t,
                    icons::SPARKLE,
                    "Jelajahi 20 Template",
                    t.accent2,
                )
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.template_gallery_open = true;
                    cx.notify();
                })),
            );
    }
    root = root.child(status_card);

    // --- 2. 3-Tab Segmented Workspace Switcher (Zero Wall of Controls) ---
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

    let tab_items: [(u8, &str, Hsla); 3] = [
        (0, "Galeri", t.accent),
        (1, "Edit Aktif", t.accent2),
        (2, "Kelola & AI", t.ok),
    ];
    for (idx, lbl, col) in tab_items {
        let active = app.overlay_panel_tab == idx;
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
                .id(SharedString::from(format!("ovl-subtab-{idx}")))
                .flex_1()
                .py_1()
                .cursor_pointer()
                .bg(bg)
                .border(t.border_w)
                .border_color(b_col)
                .rounded(px(t.radius_btn))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::BOLD)
                .text_color(fg)
                .child(lbl)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.overlay_panel_tab = idx;
                    cx.notify();
                })),
        );
    }
    root = root.child(tab_bar);

    // --- 3. Tab Body ---
    let body = match app.overlay_panel_tab {
        1 => render_dock_tab_edit_aktif(app, active_pack, t, cx),
        2 => render_dock_tab_kelola_ai(app, &packs, &templates, t, cx),
        _ => render_dock_tab_galeri(
            app,
            &templates,
            active_pack_id.as_deref(),
            active_html_file.as_deref(),
            t,
            cx,
        ),
    };

    root.child(body)
}

fn render_dock_tab_galeri(
    app: &KansoCastApp,
    templates: &[HtmlOverlayTemplate],
    active_pack_id: Option<&str>,
    active_html_file: Option<&str>,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let active_cat = app.overlay_template_category.as_ref();
    let search_q = app.inputs.value("ovl.search", "");
    let filtered = filter_templates(templates.to_vec(), active_cat, &search_q);

    let mut cat_row = div().w_full().flex().flex_row().flex_wrap().gap_1();
    for (ci, (cat, count)) in category_counts(templates).into_iter().enumerate() {
        let short_lbl = match cat {
            "Anti-Mainstream" => format!("Anti-Main ({count})"),
            "Hero & Awal" => format!("Hero ({count})"),
            _ => format!("{cat} ({count})"),
        };
        cat_row = cat_row.child(
            pill_button(
                SharedString::from(format!("ovl-dcat-{ci}")),
                t,
                short_lbl,
                active_cat == cat,
                t.accent2,
            )
            .px_1p5()
            .py_0p5()
            .text_size(px(9.5))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.overlay_template_category = SharedString::from(cat);
                cx.notify();
            })),
        );
    }

    let visible_count = filtered.len();

    let mut card = studio_card(t, Some(t.accent))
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
                        .text_size(px(11.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child("Pilih Tema Cepat"),
                )
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.muted)
                        .child(format!("{visible_count} tema")),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().child(render_text_input(
                    "ovl-dock-search",
                    "ovl.search",
                    "Cari tema (horor, vhs, cozy...)",
                    "",
                    false,
                    app,
                    t,
                    cx,
                )))
                .when(!search_q.is_empty(), |row| {
                    row.child(
                        with_tooltip(
                            pill_icon_button("ovl-dock-sclear", t, icons::X, "", false, t.muted)
                                .px_1p5()
                                .py_1(),
                            "Hapus pencarian template",
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inputs.clear_key("ovl.search");
                            cx.notify();
                        })),
                    )
                }),
        )
        .child(cat_row);

    // Zero nested scrollbars: dock scrolls naturally as one calm vertical column.
    if filtered.is_empty() {
        card = card.child(
            div()
                .w_full()
                .p_2p5()
                .bg(t.recessed_bg)
                .border(px(1.0))
                .border_color(t.hairline)
                .rounded(px(t.radius_btn))
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child("Belum ada template yang cocok."),
                )
                .child(
                    pill_button("ovl-dock-reset-filter", t, "Reset Filter", true, t.accent)
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.overlay_template_category = SharedString::from("Semua");
                            this.inputs.clear_key("ovl.search");
                            cx.notify();
                        })),
                ),
        );
    } else {
        for (idx, tpl) in filtered.into_iter().enumerate() {
            let active_mode =
                resolve_template_active_mode(&tpl, active_pack_id, active_html_file);
            let is_expanded = app.selected_overlay_template_id.as_deref() == Some(tpl.id.as_str());
            let tpl_apply = tpl.clone();
            let tpl_toggle_id = tpl.id.clone();
            let f_html = tpl.filename.clone();
            let t_html = tpl.title.clone();
            let f_studio = tpl.filename.clone();
            let t_studio = tpl.title.clone();
            let f_dup = tpl.filename.clone();
            let f_rst = tpl.filename.clone();
            let f_del = tpl.filename.clone();
            let t_del = tpl.title.clone();
            let native_id = tpl.native_preset_id.clone();

            let arm_rst = ArmedAction::ResetHtmlTemplate(f_rst.clone());
            let arm_del = ArmedAction::DeleteHtmlTemplate(f_del.clone());
            let is_rst_armed = app.is_armed(&arm_rst);
            let is_del_armed = app.is_armed(&arm_del);

            let mut item = div()
                .w_full()
                .p_2()
                .bg(t.bg_panel)
                .border(px(1.0))
                .border_color(if active_mode.is_some() {
                    t.ok
                } else if is_expanded {
                    t.accent
                } else {
                    t.hairline
                })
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
                        .gap_2()
                        .child(
                            div().w(px(74.0)).flex_none().child(render_template_mini_preview(
                                &tpl,
                                None,
                                is_expanded,
                                42.0,
                                t,
                            )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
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
                                                .truncate()
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.text)
                                                .child(tpl.title.clone()),
                                        )
                                        .when_some(active_mode, |el, m| {
                                            el.child(badge_chip(t, m, t.ok, true))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .text_color(t.muted)
                                        .truncate()
                                        .child(format!(
                                            "{} • {}",
                                            if tpl.is_builtin {
                                                tpl.category.as_str()
                                            } else {
                                                "Custom"
                                            },
                                            tpl.summary
                                        )),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                SharedString::from(format!("ovl-dock-use-{idx}")),
                                t,
                                if active_mode.is_some() {
                                    icons::CHECK
                                } else {
                                    icons::PLAY
                                },
                                if active_mode.is_some() {
                                    "Aktif"
                                } else if tpl.is_builtin {
                                    "Pasang"
                                } else {
                                    "Pasang HTML"
                                },
                                true,
                                if active_mode.is_some() { t.ok } else { t.accent },
                            )
                            .flex_1()
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                activate_template_primary(this, &tpl_apply, false, true);
                                cx.notify();
                            })),
                        )
                        .child(
                            pill_icon_button(
                                SharedString::from(format!("ovl-dock-opts-{idx}")),
                                t,
                                if is_expanded {
                                    icons::CARET_UP
                                } else {
                                    icons::CARET_DOWN
                                },
                                "Opsi",
                                is_expanded,
                                t.accent2,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.selected_overlay_template_id.as_deref()
                                    == Some(tpl_toggle_id.as_str())
                                {
                                    this.selected_overlay_template_id = None;
                                } else {
                                    this.selected_overlay_template_id = Some(tpl_toggle_id.clone());
                                }
                                cx.notify();
                            })),
                        ),
                );

            if is_expanded {
                let mut drawer = div()
                    .w_full()
                    .p_1p5()
                    .bg(t.recessed_bg)
                    .border(px(1.0))
                    .border_color(t.hairline)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1();

                if tpl.is_builtin {
                    let nid = native_id.clone();
                    drawer = drawer.child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-edit-{idx}")),
                            t,
                            icons::PENCIL_SIMPLE,
                            "Edit Teks",
                            false,
                            t.accent,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.set_active_overlay_pack(Some(nid.clone()));
                            sync_widget_inputs_from_pack(this, &nid, 0);
                            this.overlay_panel_tab = 1;
                            cx.notify();
                        })),
                    );
                }

                drawer = drawer
                    .child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-html-{idx}")),
                            t,
                            icons::MONITOR,
                            "Mode HTML",
                            false,
                            t.ok,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            apply_html_template_with_layer(this, &f_html, &t_html);
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-studio-{idx}")),
                            t,
                            icons::ARROW_SQUARE_OUT,
                            "Studio HTML",
                            false,
                            t.accent2,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.controller.open_html_overlay_template(&f_studio) {
                                Ok(u) => {
                                    this.status_toast =
                                        Some((true, format!("Studio '{t_studio}' dibuka ({u})")));
                                }
                                Err(e) => this.status_toast = Some((false, e.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-dup-{idx}")),
                            t,
                            icons::COPY,
                            "Duplikat",
                            false,
                            t.muted,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.controller.duplicate_html_overlay_template(&f_dup, "") {
                                Ok(copy) => {
                                    this.overlay_template_category = SharedString::from("Custom");
                                    this.selected_overlay_template_id = Some(copy.id.clone());
                                    this.status_toast = Some((
                                        true,
                                        format!("Salinan kustom '{}' dibuat", copy.title),
                                    ));
                                }
                                Err(e) => this.status_toast = Some((false, e.to_string())),
                            }
                            cx.notify();
                        })),
                    );

                if tpl.is_builtin {
                    drawer = drawer.child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-rst-{idx}")),
                            t,
                            icons::ARROW_CLOCKWISE,
                            if is_rst_armed { "Konfirmasi?" } else { "Reset" },
                            is_rst_armed,
                            if is_rst_armed { t.danger } else { t.warn },
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.arm_or_confirm(
                                ArmedAction::ResetHtmlTemplate(f_rst.clone()),
                                "Klik sekali lagi untuk reset template HTML ke bawaan",
                            ) {
                                match this.controller.reset_html_overlay_template(&f_rst) {
                                    Ok(()) => {
                                        this.status_toast =
                                            Some((true, "Template HTML di-reset ke bawaan".into()));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                            }
                            cx.notify();
                        })),
                    );
                } else {
                    drawer = drawer.child(
                        pill_icon_button(
                            SharedString::from(format!("ovl-opt-del-{idx}")),
                            t,
                            icons::TRASH,
                            if is_del_armed { "Konfirmasi?" } else { "Hapus" },
                            is_del_armed,
                            t.danger,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.arm_or_confirm(
                                ArmedAction::DeleteHtmlTemplate(f_del.clone()),
                                "Klik sekali lagi untuk menghapus template kustom ini",
                            ) {
                                match this.controller.delete_custom_html_overlay_template(&f_del) {
                                    Ok(()) => {
                                        this.selected_overlay_template_id = None;
                                        this.status_toast =
                                            Some((true, format!("Template '{t_del}' dihapus")));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                            }
                            cx.notify();
                        })),
                    );
                }

                item = item.child(drawer);
            }

            card = card.child(item);
        }
    }

    card
}

fn push_new_widget_and_activate(app: &mut KansoCastApp, widget: OverlayWidget) {
    let (pid, mut pack) = get_or_default_active_pack(app);
    pack.widgets.push(widget);
    let new_idx = pack.widgets.len() - 1;
    app.controller.upsert_overlay_pack(pack);
    app.controller.set_active_overlay_pack(Some(pid.clone()));
    sync_widget_inputs_from_pack(app, &pid, new_idx);
    app.overlay_add_widget_open = false;
    app.overlay_panel_tab = 1;
}

fn render_dock_tab_edit_aktif(
    app: &KansoCastApp,
    active_pack: Option<CustomOverlayPack>,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let Some(pack) = active_pack else {
        return studio_card(t, Some(t.accent2))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("Belum Ada Overlay GPU Aktif"),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.muted)
                    .child("Pilih salah satu dari 20 template gratis untuk langsung mengedit teks, warna, & posisi di sini."),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(
                        cta_button(
                            "ovl-empty-gallery",
                            t,
                            icons::SPARKLE,
                            "Pilih Template (20)",
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.template_gallery_open = true;
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            "ovl-empty-blank",
                            t,
                            icons::PLUS,
                            "Dari Kosong",
                            false,
                            t.accent,
                        )
                        .px_2()
                        .on_click(cx.listener(|this, _, _, cx| {
                            push_new_widget_and_activate(
                                this,
                                OverlayWidget {
                                    id: KansoCastApp::unique_layer_id("ovw"),
                                    label: "Lower Third".to_string(),
                                    kind: OverlayWidgetKind::LowerThird,
                                    x: 0.04,
                                    y: 0.85,
                                    w: 0.36,
                                    h: 0.09,
                                    bg_rgba: [15, 20, 30, 220],
                                    accent_rgba: [59, 130, 246, 255],
                                    text_rgba: [255, 255, 255, 255],
                                    title: "KANSOCAST CREATOR".to_string(),
                                    subtitle: "Live Streaming Sekarang".to_string(),
                                    progress: 1.0,
                                    visible: true,
                                },
                            );
                            cx.notify();
                        })),
                    ),
            );
    };

    let pack_id = pack.id.clone();
    let is_builtin_pack = is_builtin_overlay_pack_id(&pack_id);
    let pid_dup = pack_id.clone();
    let pid_rst = pack_id.clone();
    let pid_del = pack_id.clone();
    let arm_pack_rst = ArmedAction::ResetOverlayPack(pack_id.clone());
    let arm_pack_del = ArmedAction::DeleteOverlayPack(pack_id.clone());
    let is_pack_rst_armed = app.is_armed(&arm_pack_rst);
    let is_pack_del_armed = app.is_armed(&arm_pack_del);

    let mut card = studio_card(t, Some(t.accent2))
        // 1. Pack Header Bar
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
                        .text_size(px(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child(format!("{} ({} widget)", pack.name, pack.widgets.len())),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            pill_icon_button(
                                "ovl-pack-dup",
                                t,
                                icons::COPY,
                                "Duplikat",
                                false,
                                t.muted,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match this.controller.duplicate_overlay_pack(&pid_dup) {
                                    Ok(c) => {
                                        sync_widget_inputs_from_pack(this, &c.id, 0);
                                        this.status_toast = Some((
                                            true,
                                            format!("Salinan pack '{}' aktif", c.name),
                                        ));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                                cx.notify();
                            })),
                        )
                        .child(if is_builtin_pack {
                            pill_icon_button(
                                "ovl-pack-rst",
                                t,
                                icons::ARROW_CLOCKWISE,
                                if is_pack_rst_armed { "Konfirmasi?" } else { "Reset" },
                                is_pack_rst_armed,
                                if is_pack_rst_armed { t.danger } else { t.warn },
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.arm_or_confirm(
                                    ArmedAction::ResetOverlayPack(pid_rst.clone()),
                                    "Klik sekali lagi untuk me-reset pack ini ke bawaan asli",
                                ) {
                                    match this.controller.reset_overlay_pack_to_default(&pid_rst) {
                                        Ok(r) => {
                                            sync_widget_inputs_from_pack(this, &r.id, 0);
                                            this.status_toast =
                                                Some((true, "Pack di-reset ke bawaan".into()));
                                        }
                                        Err(e) => this.status_toast = Some((false, e.to_string())),
                                    }
                                }
                                cx.notify();
                            }))
                        } else {
                            pill_icon_button(
                                "ovl-pack-del",
                                t,
                                icons::TRASH,
                                if is_pack_del_armed { "Konfirmasi?" } else { "Hapus" },
                                is_pack_del_armed,
                                t.danger,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.arm_or_confirm(
                                    ArmedAction::DeleteOverlayPack(pid_del.clone()),
                                    "Klik sekali lagi untuk menghapus custom pack ini",
                                ) {
                                    match this.controller.delete_custom_overlay_pack(&pid_del) {
                                        Ok(()) => {
                                            this.inputs.clear_key("ovl.w_title");
                                            this.inputs.clear_key("ovl.w_subtitle");
                                            this.status_toast =
                                                Some((true, "Custom pack dihapus".into()));
                                        }
                                        Err(e) => this.status_toast = Some((false, e.to_string())),
                                    }
                                }
                                cx.notify();
                            }))
                        }),
                ),
        );

    // 2. Widget Selector Strip + Single `+ Widget` Toggle
    let w_idx = if pack.widgets.is_empty() {
        0
    } else {
        app.selected_overlay_widget_idx.min(pack.widgets.len() - 1)
    };

    let mut w_pills = div().w_full().flex().flex_row().flex_wrap().items_center().gap_1();
    for (wi, w) in pack.widgets.iter().enumerate() {
        let pid_sel = pack_id.clone();
        w_pills = w_pills.child(
            pill_icon_button(
                SharedString::from(format!("ovl-wsel-{wi}")),
                t,
                if w.visible { icons::EYE } else { icons::EYE_SLASH },
                w.label.clone(),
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
    w_pills = w_pills.child(
        pill_icon_button(
            "ovl-toggle-add-widget",
            t,
            if app.overlay_add_widget_open { icons::X } else { icons::PLUS },
            "Widget",
            app.overlay_add_widget_open,
            t.ok,
        )
        .px_2()
        .py_0p5()
        .text_size(px(10.0))
        .on_click(cx.listener(|this, _, _, cx| {
            this.overlay_add_widget_open = !this.overlay_add_widget_open;
            cx.notify();
        })),
    );
    card = card.child(w_pills);

    if app.overlay_add_widget_open {
        card = card.child(
            div()
                .w_full()
                .p_1p5()
                .bg(t.recessed_bg)
                .border(px(1.0))
                .border_color(t.hairline)
                .rounded(px(t.radius_btn))
                .flex()
                .flex_row()
                .flex_wrap()
                .gap_1()
                .child(
                    pill_button("ovl-add-lower", t, "+ Lower Third", false, t.ok)
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            push_new_widget_and_activate(
                                this,
                                OverlayWidget {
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
                                },
                            );
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-goal", t, "+ Goal Bar", false, t.accent)
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            push_new_widget_and_activate(
                                this,
                                OverlayWidget {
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
                                },
                            );
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-cam", t, "+ Cam Frame", false, t.accent2)
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            push_new_widget_and_activate(
                                this,
                                OverlayWidget {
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
                                },
                            );
                            cx.notify();
                        })),
                )
                .child(
                    pill_button("ovl-add-ticker", t, "+ Ticker", false, t.warn)
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            push_new_widget_and_activate(
                                this,
                                OverlayWidget {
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
                                },
                            );
                            cx.notify();
                        })),
                ),
        );
    }

    // 3. Selected Widget Inspector
    if pack.widgets.is_empty() {
        card = card.child(
            div()
                .p_2()
                .bg(t.recessed_bg)
                .border(px(1.0))
                .border_color(t.hairline)
                .rounded(px(t.radius_btn))
                .text_size(px(10.5))
                .text_color(t.muted)
                .child("Pack ini belum memiliki widget. Klik '+ Widget' di atas untuk menambah elemen overlay."),
        );
    } else {
        let sel_w = &pack.widgets[w_idx];
        let draft_title = app.inputs.value("ovl.w_title", &sel_w.title);
        let draft_sub = app.inputs.value("ovl.w_subtitle", &sel_w.subtitle);
        let dirty = draft_title != sel_w.title || draft_sub != sel_w.subtitle;

        let p_save = pack.clone();
        let p_vis = pack.clone();
        let p_del = pack.clone();
        let w_vis_now = sel_w.visible;
        let arm_w_del = ArmedAction::DeleteOverlayWidget(pack_id.clone(), w_idx);
        let is_w_del_armed = app.is_armed(&arm_w_del);

        // Visual circular accent swatches (clean 22x22 dots)
        let mut swatch_row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_1()
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.muted)
                    .child("Warna Aksen"),
            );
        let mut dots = div().flex().flex_row().flex_wrap().items_center().gap_1();
        for (ci, (cname, rgba)) in [
            ("Cyan", [34u8, 211, 238, 255]),
            ("Sakura", [244, 114, 182, 255]),
            ("Amber", [251, 191, 36, 255]),
            ("Merah", [244, 63, 94, 255]),
            ("Hijau", [52, 211, 153, 255]),
            ("Ungu", [192, 132, 252, 255]),
            ("Oranye", [249, 115, 22, 255]),
            ("Putih", [248, 250, 252, 255]),
        ]
        .into_iter()
        .enumerate()
        {
            let p_col = pack.clone();
            let active_col = sel_w.accent_rgba == rgba;
            let swatch_c = hsla_rgb([rgba[0], rgba[1], rgba[2]]);
            let lum = 0.2126 * rgba[0] as f32 + 0.7152 * rgba[1] as f32 + 0.0722 * rgba[2] as f32;
            let check_ink = if lum > 155.0 {
                hsla_rgb([15, 23, 42])
            } else {
                hsla_rgb([255, 255, 255])
            };

            dots = dots.child(
                with_tooltip(
                    div()
                        .id(SharedString::from(format!("ovl-swatch-{ci}")))
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(swatch_c)
                        .border(if active_col { px(2.0) } else { px(1.0) })
                        .border_color(if active_col { t.text } else { t.border })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(active_col, |d| d.child(ph_icon(icons::CHECK, 10.5, check_ink))),
                    cname,
                    None,
                    t,
                )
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
        swatch_row = swatch_row.child(dots);

        // Clean aligned position/size stepper rows (same pattern as render_dock_edit)
        let nudge_row = |id_base: &str,
                         label: String,
                         dx: f32,
                         dy: f32,
                         dw: f32,
                         dp: f32,
                         cx: &mut Context<KansoCastApp>| {
            let p_minus = pack.clone();
            let p_plus = pack.clone();
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_1()
                .child(div().text_size(px(10.5)).text_color(t.muted).child(label))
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
                                let mut next = p_minus.clone();
                                if let Some(w) = next.widgets.get_mut(w_idx) {
                                    w.x = (w.x - dx).clamp(0.0, 0.90);
                                    w.y = (w.y - dy).clamp(0.0, 0.92);
                                    w.w = (w.w - dw).clamp(0.08, 0.96);
                                    w.progress = (w.progress - dp).clamp(0.0, 1.0);
                                }
                                this.controller.upsert_overlay_pack(next);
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
                                let mut next = p_plus.clone();
                                if let Some(w) = next.widgets.get_mut(w_idx) {
                                    w.x = (w.x + dx).clamp(0.0, 0.90);
                                    w.y = (w.y + dy).clamp(0.0, 0.92);
                                    w.w = (w.w + dw).clamp(0.08, 0.96);
                                    w.progress = (w.progress + dp).clamp(0.0, 1.0);
                                }
                                this.controller.upsert_overlay_pack(next);
                                cx.notify();
                            })),
                        ),
                )
        };

        let matching_html = builtin_html_overlay_templates()
            .into_iter()
            .find(|x| x.native_preset_id == pack_id);

        card = card
            .child(div().h(px(1.0)).w_full().bg(t.hairline))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.muted)
                            .child("Judul / Teks Utama"),
                    )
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
                    .child(
                        div()
                            .pt_1()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.muted)
                            .child("Subjudul / Handle"),
                    )
                    .child(render_text_input(
                        "ovl-w-sub-inp",
                        "ovl.w_subtitle",
                        "Subjudul / handle...",
                        &sel_w.subtitle,
                        false,
                        app,
                        t,
                        cx,
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        pill_icon_button(
                            "ovl-w-save",
                            t,
                            icons::CHECK,
                            if dirty { "Terapkan Teks" } else { "Tersimpan" },
                            dirty,
                            if dirty { t.ok } else { t.muted },
                        )
                        .flex_1()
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
                            this.status_toast =
                                Some((true, "Teks widget diterapkan ke kanvas GPU".into()));
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            "ovl-w-vis",
                            t,
                            if w_vis_now { icons::EYE } else { icons::EYE_SLASH },
                            if w_vis_now { "Tampil" } else { "Sembunyi" },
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
                        with_tooltip(
                            pill_icon_button(
                                "ovl-w-del",
                                t,
                                icons::TRASH,
                                if is_w_del_armed { "Konfirmasi?" } else { "" },
                                is_w_del_armed,
                                t.danger,
                            )
                            .px_2()
                            .py_0p5()
                            .text_size(px(10.0)),
                            "Hapus widget overlay ini",
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.arm_or_confirm(
                                ArmedAction::DeleteOverlayWidget(p_del.id.clone(), w_idx),
                                "Klik ikon hapus sekali lagi untuk menghapus widget ini",
                            ) {
                                let mut next = p_del.clone();
                                if w_idx < next.widgets.len() {
                                    next.widgets.remove(w_idx);
                                    let pid = next.id.clone();
                                    this.controller.upsert_overlay_pack(next);
                                    sync_widget_inputs_from_pack(
                                        this,
                                        &pid,
                                        w_idx.saturating_sub(1),
                                    );
                                    this.status_toast =
                                        Some((true, "Widget dihapus dari pack".into()));
                                }
                            }
                            cx.notify();
                        })),
                    ),
            )
            .child(div().h(px(1.0)).w_full().bg(t.hairline))
            .child(swatch_row)
            .child(nudge_row(
                "ovl-pos-x",
                format!("Posisi Horizontal (X): {:.0}%", sel_w.x * 100.0),
                0.02,
                0.0,
                0.0,
                0.0,
                cx,
            ))
            .child(nudge_row(
                "ovl-pos-y",
                format!("Posisi Vertikal (Y): {:.0}%", sel_w.y * 100.0),
                0.0,
                0.02,
                0.0,
                0.0,
                cx,
            ))
            .child(nudge_row(
                "ovl-pos-w",
                format!("Lebar Elemen: {:.0}%", sel_w.w * 100.0),
                0.0,
                0.0,
                0.03,
                0.0,
                cx,
            ))
            .when(sel_w.kind == OverlayWidgetKind::GoalBar, |c| {
                c.child(nudge_row(
                    "ovl-pos-prog",
                    format!("Target Progress: {:.0}%", sel_w.progress * 100.0),
                    0.0,
                    0.0,
                    0.0,
                    0.05,
                    cx,
                ))
            })
            .when_some(matching_html, |c, tpl| {
                let f_html = tpl.filename.clone();
                let t_html = tpl.title.clone();
                c.child(div().h(px(1.0)).w_full().bg(t.hairline)).child(
                    pill_icon_button(
                        "ovl-open-matching-html",
                        t,
                        icons::ARROW_SQUARE_OUT,
                        "Buka Editor HTML Lengkap (Browser)",
                        false,
                        t.accent2,
                    )
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match this.controller.open_html_overlay_template(&f_html) {
                            Ok(u) => {
                                this.status_toast =
                                    Some((true, format!("Studio '{t_html}' dibuka ({u})")));
                            }
                            Err(e) => this.status_toast = Some((false, e.to_string())),
                        }
                        cx.notify();
                    })),
                )
            });
    }

    card
}

fn render_dock_tab_kelola_ai(
    app: &KansoCastApp,
    packs: &[CustomOverlayPack],
    templates: &[HtmlOverlayTemplate],
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let base_url_opt = app.controller.overlay_templates_base_url();
    let custom_html: Vec<_> = templates.iter().filter(|x| !x.is_builtin).cloned().collect();
    let custom_packs: Vec<_> = packs
        .iter()
        .filter(|p| !is_builtin_overlay_pack_id(&p.id))
        .cloned()
        .collect();

    let mut wrap = div().w_full().flex().flex_col().gap_2();

    // Card 1: Browser Hub & Local Folder
    wrap = wrap.child(
        studio_card(t, Some(t.accent2))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("Studio HTML & Folder Lokal"),
                    )
                    .child(badge_chip(
                        t,
                        if base_url_opt.is_some() {
                            "Server Aktif"
                        } else {
                            "Siap"
                        },
                        if base_url_opt.is_some() {
                            t.ok
                        } else {
                            t.muted
                        },
                        false,
                    )),
            )
            .child(
                div()
                    .text_size(px(10.0))
                    .text_color(t.muted)
                    .child("Semua perubahan file .html disimpan terpisah sehingga template bawaan tetap aman."),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        cta_button(
                            "ovl-mng-hub",
                            t,
                            icons::GLOBE,
                            "Hub 19 Studio",
                            t.accent2,
                        )
                        .flex_1()
                        .on_click(cx.listener(|this, _, _, cx| {
                            match this.controller.open_overlay_templates_hub() {
                                Ok(u) => {
                                    this.status_toast =
                                        Some((true, format!("Hub 19 Studio dibuka ({u})")));
                                }
                                Err(e) => this.status_toast = Some((false, e.to_string())),
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        pill_icon_button(
                            "ovl-mng-dir",
                            t,
                            icons::FOLDER_OPEN,
                            "Buka Folder",
                            false,
                            t.accent,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.controller.open_overlay_templates_folder();
                            this.status_toast =
                                Some((true, "Folder template editable dibuka".into()));
                            cx.notify();
                        })),
                    ),
            ),
    );

    // Card 2: User's Custom HTML Copies & Custom Native Packs
    let mut my_card = studio_card(t, Some(t.accent)).child(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("Template Custom Saya"),
            )
            .child(badge_chip(
                t,
                format!("{} item", custom_html.len() + custom_packs.len()),
                t.accent,
                false,
            )),
    );

    if custom_html.is_empty() && custom_packs.is_empty() {
        my_card = my_card.child(
            div()
                .p_2()
                .bg(t.recessed_bg)
                .border(px(1.0))
                .border_color(t.hairline)
                .rounded(px(t.radius_btn))
                .text_size(px(10.0))
                .text_color(t.muted)
                .child("Belum ada template kustom. Duplikat template dari Galeri atau buat lewat Generator AI di bawah."),
        );
    } else {
        for (ci, tpl) in custom_html.into_iter().enumerate() {
            let f_use = tpl.filename.clone();
            let t_use = tpl.title.clone();
            let f_del = tpl.filename.clone();
            let t_del = tpl.title.clone();
            let arm = ArmedAction::DeleteHtmlTemplate(f_del.clone());
            let is_armed = app.is_armed(&arm);
            my_card = my_card.child(
                div()
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .bg(t.bg_panel)
                    .border(px(1.0))
                    .border_color(t.hairline)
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
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(format!("{} (HTML)", tpl.title)),
                    )
                    .child(
                        pill_button(
                            SharedString::from(format!("my-html-use-{ci}")),
                            t,
                            "Pasang",
                            false,
                            t.ok,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            apply_html_template_with_layer(this, &f_use, &t_use);
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                SharedString::from(format!("my-html-del-{ci}")),
                                t,
                                icons::TRASH,
                                if is_armed { "Konfirmasi?" } else { "" },
                                is_armed,
                                t.danger,
                            )
                            .px_1p5()
                            .py_0p5()
                            .text_size(px(9.5)),
                            "Hapus salinan HTML kustom ini",
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.arm_or_confirm(
                                ArmedAction::DeleteHtmlTemplate(f_del.clone()),
                                "Klik sekali lagi untuk menghapus salinan HTML ini",
                            ) {
                                match this.controller.delete_custom_html_overlay_template(&f_del) {
                                    Ok(()) => {
                                        this.status_toast =
                                            Some((true, format!("Template '{t_del}' dihapus")));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                            }
                            cx.notify();
                        })),
                    ),
            );
        }

        for (pi, pack) in custom_packs.into_iter().enumerate() {
            let pid_use = pack.id.clone();
            let pid_del = pack.id.clone();
            let pname = pack.name.clone();
            let arm = ArmedAction::DeleteOverlayPack(pid_del.clone());
            let is_armed = app.is_armed(&arm);
            my_card = my_card.child(
                div()
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .bg(t.bg_panel)
                    .border(px(1.0))
                    .border_color(t.hairline)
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
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(format!("{} (GPU)", pack.name)),
                    )
                    .child(
                        pill_button(
                            SharedString::from(format!("my-pack-use-{pi}")),
                            t,
                            "Edit",
                            false,
                            t.accent,
                        )
                        .px_2()
                        .py_0p5()
                        .text_size(px(9.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.controller.set_active_overlay_pack(Some(pid_use.clone()));
                            sync_widget_inputs_from_pack(this, &pid_use, 0);
                            this.overlay_panel_tab = 1;
                            cx.notify();
                        })),
                    )
                    .child(
                        with_tooltip(
                            pill_icon_button(
                                SharedString::from(format!("my-pack-del-{pi}")),
                                t,
                                icons::TRASH,
                                if is_armed { "Konfirmasi?" } else { "" },
                                is_armed,
                                t.danger,
                            )
                            .px_1p5()
                            .py_0p5()
                            .text_size(px(9.5)),
                            "Hapus pack overlay kustom ini",
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.arm_or_confirm(
                                ArmedAction::DeleteOverlayPack(pid_del.clone()),
                                "Klik sekali lagi untuk menghapus pack kustom ini",
                            ) {
                                match this.controller.delete_custom_overlay_pack(&pid_del) {
                                    Ok(()) => {
                                        this.status_toast =
                                            Some((true, format!("Pack '{pname}' dihapus")));
                                    }
                                    Err(e) => this.status_toast = Some((false, e.to_string())),
                                }
                            }
                            cx.notify();
                        })),
                    ),
            );
        }
    }
    wrap = wrap.child(my_card);

    // Card 3: AI / Offline Prompt Overlay Generator
    wrap = wrap.child(
        studio_card(t, Some(t.ok))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("Buat Overlay Otomatis (AI / Offline)"),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        pill_button("ovl-seed-sakura", t, "Cozy Pastel", false, t.accent2)
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inputs.set("ovl.prompt", "Minimalis sakura pink pastel chill stream");
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("ovl-seed-cyber", t, "Cyber Esports", false, t.accent)
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inputs.set("ovl.prompt", "Cyber neon esports kontras tinggi");
                                cx.notify();
                            })),
                    )
                    .child(
                        pill_button("ovl-seed-gold", t, "Lux Amber", false, t.warn)
                            .px_2()
                            .py_0p5()
                            .text_size(px(9.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.inputs.set("ovl.prompt", "Warm gold amber podcast talkshow");
                                cx.notify();
                            })),
                    ),
            )
            .child(render_text_input(
                "ovl-ai-prompt",
                "ovl.prompt",
                "Deskripsikan gaya overlay (mis: sakura pastel atau cyber neon)",
                "Minimalis pastel pink streamer",
                false,
                app,
                t,
                cx,
            ))
            .child(
                cta_button(
                    "ovl-gen-ai",
                    t,
                    icons::MAGIC_WAND,
                    if app.ai_overlay_busy {
                        "Membuat Overlay..."
                    } else {
                        "Buat & Pasang Overlay"
                    },
                    t.ok,
                )
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.ai_overlay_busy {
                        return;
                    }
                    let prompt = this.inputs.value("ovl.prompt", "Cyber Neon Pack");
                    this.ai_overlay_busy = true;
                    this.status_toast = Some((true, "Membuat overlay di latar belakang...".into()));
                    let ctrl = this.controller.clone();
                    cx.spawn(async move |this, cx| {
                        let res = cx
                            .background_executor()
                            .spawn(async move { ctrl.generate_overlay_with_ai(&prompt) })
                            .await;
                        let _ = this.update(cx, |app, cx| {
                            app.ai_overlay_busy = false;
                            match res {
                                Ok(p) => {
                                    sync_widget_inputs_from_pack(app, &p.id, 0);
                                    app.overlay_panel_tab = 1;
                                    app.status_toast = Some((
                                        true,
                                        format!("Overlay '{}' dibuat & dipasang", p.name),
                                    ));
                                }
                                Err(err) => app.status_toast = Some((false, err.to_string())),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                    cx.notify();
                })),
            ),
    );

    wrap
}
