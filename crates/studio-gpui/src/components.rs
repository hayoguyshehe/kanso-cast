use std::time::Duration;

use gpui::{
    App, BoxShadow, Context, Div, ElementId, FontWeight, Hsla, SharedString, Stateful, Window, div,
    prelude::*, px,
};

use crate::icons::ph_icon;
use crate::theme::ThemeTokens;

pub struct StudioTooltip {
    pub label: SharedString,
    pub shortcut: Option<&'static str>,
    pub bg: Hsla,
    pub border: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
    pub recessed_bg: Hsla,
    pub mono_family: SharedString,
    pub radius_btn: f32,
    pub sakuga: bool,
    pub sakuga_shade: Hsla,
}

impl gpui::Render for StudioTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .bg(self.bg)
            .border(px(if self.sakuga { 2.0 } else { 1.0 }))
            .border_color(self.border)
            .rounded(px(if self.sakuga { 9.0 } else { self.radius_btn.min(6.0) }))
            .when(self.sakuga, |el| {
                el.shadow(vec![BoxShadow::new(px(3.0), px(3.0), self.sakuga_shade)])
            })
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(if self.sakuga {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(self.fg)
                    .child(self.label.clone()),
            )
            .when_some(self.shortcut, |el, sc| {
                el.child(
                    div()
                        .px_1()
                        .py(px(1.0))
                        .bg(self.recessed_bg)
                        .border(px(1.0))
                        .border_color(self.border)
                        .rounded(px(self.radius_btn.min(4.0)))
                        .font_family(self.mono_family.clone())
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(self.muted)
                        .child(sc),
                )
            })
    }
}

pub fn with_tooltip(
    el: Stateful<Div>,
    label: impl Into<SharedString>,
    shortcut: Option<&'static str>,
    t: &ThemeTokens,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let bg = t.bg_panel;
    let border = t.card_border;
    let fg = t.text;
    let muted = t.muted;
    let recessed_bg = t.recessed_bg;
    let mono_family = t.mono_family.clone();
    let radius_btn = t.radius_btn;
    let sakuga = t.is_sakuga();
    let sakuga_shade = t.sakuga_shade;
    el.tooltip_show_delay(Duration::from_millis(320))
        .tooltip(move |_, cx: &mut App| {
            let mf = mono_family.clone();
            let lbl = label.clone();
            cx.new(move |_| StudioTooltip {
                label: lbl,
                shortcut,
                bg,
                border,
                fg,
                muted,
                recessed_bg,
                mono_family: mf,
                radius_btn,
                sakuga,
                sakuga_shade,
            })
            .into()
        })
}

/// 60:30:10 neutral card container: resting panels use `t.card_border` (60/30 neutral bands),
/// keeping the 10% accent color strictly for active focus, active tabs, and primary broadcast CTAs.
pub fn studio_card(t: &ThemeTokens, _accent: Option<Hsla>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2p5()
        .bg(t.bg_card)
        .border(t.border_w)
        .border_color(t.card_border)
        .rounded(px(t.radius_card))
        .shadow(t.card_shadow())
}

pub fn section_heading(
    t: &ThemeTokens,
    icon: &'static str,
    title: impl Into<SharedString>,
    _accent: Hsla,
) -> Div {
    let title: SharedString = title.into();
    let icon_node = if t.is_sakuga() {
        div()
            .flex()
            .items_center()
            .justify_center()
            .px_1p5()
            .py_0p5()
            .bg(t.bg_control)
            .border_2()
            .border_color(t.border)
            .rounded(px(8.0))
            .shadow(t.btn_shadow())
            .child(ph_icon(icon, 12.5, t.accent))
    } else if t.is_brutalist() {
        div()
            .flex()
            .items_center()
            .justify_center()
            .px_1p5()
            .py_0p5()
            .bg(t.bg_control)
            .border_2()
            .border_color(t.border)
            .child(ph_icon(icon, 12.5, t.text))
    } else if t.is_craft() || t.is_console() {
        div()
            .flex()
            .items_center()
            .justify_center()
            .px_1()
            .py_0p5()
            .bg(t.recessed_bg)
            .border(px(1.0))
            .border_color(t.hairline)
            .rounded(px(t.radius_btn.min(4.0)))
            .child(ph_icon(icon, 12.5, t.muted))
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .child(ph_icon(icon, 14.0, t.muted))
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(icon_node)
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(12.5))
                .text_color(t.text)
                .child(title),
        )
}

pub fn pill_button(
    id: impl Into<ElementId>,
    t: &ThemeTokens,
    label: impl Into<SharedString>,
    active: bool,
    accent: Hsla,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let (bg, fg, border_col) = if active {
        if t.is_brutalist() || t.is_sakuga() {
            (accent, t.on_accent, t.border)
        } else if t.is_craft() || t.is_console() {
            (
                ThemeTokens::tint(accent, 0.16),
                accent,
                ThemeTokens::tint(accent, 0.55),
            )
        } else {
            (ThemeTokens::tint(accent, 0.16), accent, accent)
        }
    } else {
        (t.bg_control, t.text, t.card_border)
    };
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1p5()
        .px_2p5()
        .py_1()
        .cursor_pointer()
        .bg(bg)
        .border(t.border_w)
        .border_color(border_col)
        .rounded(px(t.radius_btn))
        .shadow(t.btn_shadow())
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(11.5))
        .text_color(fg)
        .hover(|s| s.bg(if active { bg } else { ThemeTokens::tint(accent, 0.14) }))
        .child(div().min_w_0().truncate().child(label))
}

pub fn pill_icon_button(
    id: impl Into<ElementId>,
    t: &ThemeTokens,
    icon: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    accent: Hsla,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let has_label = !label.is_empty();
    let (bg, fg, border_col) = if active {
        if t.is_brutalist() || t.is_sakuga() {
            (accent, t.on_accent, t.border)
        } else if t.is_craft() || t.is_console() {
            (
                ThemeTokens::tint(accent, 0.16),
                accent,
                ThemeTokens::tint(accent, 0.55),
            )
        } else {
            (ThemeTokens::tint(accent, 0.18), accent, accent)
        }
    } else {
        (t.bg_control, t.text, t.card_border)
    };
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .when(has_label, |el| el.gap_1p5())
        .px_2p5()
        .py_1()
        .cursor_pointer()
        .bg(bg)
        .border(t.border_w)
        .border_color(border_col)
        .rounded(px(t.radius_btn))
        .shadow(t.btn_shadow())
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(11.5))
        .text_color(fg)
        .hover(|s| s.bg(if active { bg } else { ThemeTokens::tint(accent, 0.14) }))
        .child(ph_icon(icon, 13.0, fg))
        .when(has_label, |el| {
            el.child(div().min_w_0().truncate().child(label))
        })
}

pub fn cta_button(
    id: impl Into<ElementId>,
    t: &ThemeTokens,
    icon: &'static str,
    label: impl Into<SharedString>,
    fill: Hsla,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1p5()
        .px_3()
        .py_1p5()
        .cursor_pointer()
        .bg(fill)
        .border(t.border_w)
        .border_color(if t.is_brutalist() || t.is_sakuga() {
            t.border
        } else {
            fill
        })
        .rounded(px(t.radius_btn))
        .shadow(t.btn_shadow())
        .font_weight(FontWeight::BOLD)
        .text_size(px(12.0))
        .text_color(t.on_accent)
        .hover(|s| s.opacity(0.90))
        .child(ph_icon(icon, 14.0, t.on_accent))
        .child(div().min_w_0().truncate().child(label))
}

pub fn badge_chip(
    t: &ThemeTokens,
    label: impl Into<SharedString>,
    accent: Hsla,
    solid_in_brutal: bool,
) -> Div {
    let label: SharedString = label.into();
    let (bg, fg, border_col) = if solid_in_brutal && (t.is_brutalist() || t.is_sakuga()) {
        (accent, t.on_accent, t.border)
    } else if t.is_craft() || t.is_console() {
        (
            t.recessed_bg,
            accent,
            ThemeTokens::tint(accent, 0.45),
        )
    } else {
        (
            ThemeTokens::tint(accent, 0.16),
            accent,
            if t.is_brutalist() || t.is_sakuga() {
                t.border
            } else {
                accent
            },
        )
    };
    div()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .items_center()
        .px_2()
        .py_0p5()
        .bg(bg)
        .border(t.border_w)
        .border_color(border_col)
        .rounded(px(t.radius_btn))
        .when(t.is_sakuga(), |el| el.shadow(t.btn_shadow()))
        .font_weight(FontWeight::BOLD)
        .text_size(px(10.5))
        .text_color(fg)
        .child(div().min_w_0().truncate().child(label))
}

/// Maintains exact target aspect ratio inside a rectangular container without stretching or collapsing.
pub fn fit_aspect(max_w: f32, max_h: f32, aspect: f32) -> (f32, f32) {
    let safe_w = max_w.max(120.0);
    let safe_h = max_h.max(90.0);
    let a = aspect.max(0.1);
    let mut w = safe_w;
    let mut h = w / a;
    if h > safe_h {
        h = safe_h;
        w = h * a;
    }
    (w.floor(), h.floor())
}

/// Hardware 18-segment LED broadcast VU meter with RMS bar + Peak hold indicator
/// (Teenage Engineering / console rack style, 100% Pure Rust Flexbox).
pub fn led_vu_meter(
    rms_db: f32,
    peak_db: f32,
    muted: bool,
    segments: usize,
    t: &ThemeTokens,
) -> Div {
    led_vu_meter_sized(rms_db, peak_db, muted, segments, 11.0, t)
}

/// Variable-height hardware LED VU meter bar for compact mixer rows (`7.0px`) and full panels.
pub fn led_vu_meter_sized(
    rms_db: f32,
    peak_db: f32,
    muted: bool,
    segments: usize,
    height_px: f32,
    t: &ThemeTokens,
) -> Div {
    let n = segments.max(8);
    let rms_frac = if muted {
        0.0
    } else {
        ((rms_db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
    };
    let peak_frac = if muted {
        0.0
    } else {
        ((peak_db.clamp(-60.0, 0.0) + 60.0) / 60.0).clamp(0.0, 1.0)
    };

    let lit_rms = (rms_frac * n as f32).round() as usize;
    let peak_idx = if !muted && peak_db > -57.0 {
        Some(((peak_frac * n as f32).ceil() as usize).saturating_sub(1).min(n - 1))
    } else {
        None
    };

    let green_end = (n * 2) / 3;
    let amber_end = (n * 8) / 9;

    let mut row = div()
        .flex_1()
        .h(px(height_px))
        .p(px(1.0))
        .bg(t.recessed_bg)
        .border(px(1.0))
        .border_color(t.card_border)
        .rounded(px(t.radius_btn.min(3.0)))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0));

    for i in 0..n {
        let seg_col = if i < green_end {
            t.ok
        } else if i < amber_end {
            t.warn
        } else {
            t.danger
        };
        let is_lit = !muted && (i < lit_rms || peak_idx == Some(i));
        let fill = if is_lit {
            seg_col
        } else {
            ThemeTokens::tint(t.border, if t.dark { 0.35 } else { 0.40 })
        };
        row = row.child(
            div()
                .flex_1()
                .h_full()
                .bg(fill)
                .rounded(px(if t.is_brutalist() || t.is_retro() { 0.0 } else { 1.0 })),
        );
    }
    row
}

/// Hardware-style status strip pill with a circular indicator LED and tabular monospace label.
pub fn status_led_pill(
    label: impl Into<SharedString>,
    led_col: Hsla,
    active: bool,
    t: &ThemeTokens,
) -> Div {
    let label: SharedString = label.into();
    let (bg, border_col, fg) = if active {
        if t.is_brutalist() || t.is_sakuga() {
            (led_col, t.border, t.on_accent)
        } else {
            (
                ThemeTokens::tint(led_col, 0.16),
                ThemeTokens::tint(led_col, 0.55),
                led_col,
            )
        }
    } else {
        (t.recessed_bg, t.card_border, t.muted)
    };
    let dot_fill = if active && (t.is_brutalist() || t.is_sakuga()) {
        t.on_accent
    } else {
        led_col
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_1()
        .bg(bg)
        .border(t.border_w)
        .border_color(border_col)
        .rounded(px(t.radius_btn))
        .font_family(t.mono_family.clone())
        .font_weight(FontWeight::BOLD)
        .text_size(px(10.5))
        .text_color(fg)
        .child(
            div()
                .size(px(7.0))
                .rounded(px(if t.is_brutalist() || t.is_retro() { 0.0 } else { 99.0 }))
                .bg(dot_fill),
        )
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::fit_aspect;

    #[test]
    fn fit_aspect_preserves_ratio_within_bounds() {
        let (w1, h1) = fit_aspect(1200.0, 500.0, 16.0 / 9.0);
        assert!(w1 <= 1200.0 && h1 <= 500.0);
        assert!((w1 / h1 - 16.0 / 9.0).abs() < 0.02);

        let (w2, h2) = fit_aspect(440.0, 500.0, 16.0 / 9.0);
        assert!(w2 <= 440.0 && h2 <= 500.0);
        assert!((w2 / h2 - 16.0 / 9.0).abs() < 0.02);

        let (w3, h3) = fit_aspect(800.0, 480.0, 9.0 / 16.0);
        assert!(w3 <= 800.0 && h3 <= 480.0);
        assert!((w3 / h3 - 9.0 / 16.0).abs() < 0.02);
    }
}
