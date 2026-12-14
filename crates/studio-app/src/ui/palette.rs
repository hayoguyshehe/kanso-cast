//! Dynamic colour palette + shape language (Anime-soft, Retro-pixel, or Neo-Brutalism) for the whole UI.
//!
//! All colour "constants" are functions so a theme switch repaints everything instantly.
#![allow(non_snake_case)]

use std::sync::atomic::{AtomicU8, Ordering};

use core_types::KansoTheme;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Shadow, Stroke, Vec2};
use parking_lot::RwLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiStyle {
    Anime,
    Retro,
    Brutalist,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_root: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_control: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub dark: bool,
    pub style: UiStyle,
}

const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

static PALETTE: RwLock<Palette> = RwLock::new(Palette {
    bg_root: rgb([250, 240, 240]),
    bg_panel: rgb([255, 248, 247]),
    bg_card: rgb([255, 253, 252]),
    bg_control: rgb([248, 229, 233]),
    border: rgb([231, 201, 210]),
    accent: rgb([201, 92, 127]),
    accent2: rgb([140, 124, 199]),
    text: rgb([74, 60, 76]),
    muted: rgb([133, 116, 130]),
    ok: rgb([78, 155, 110]),
    warn: rgb([199, 140, 40]),
    danger: rgb([200, 70, 90]),
    dark: false,
    style: UiStyle::Anime,
});

// 0 = unloaded, 1 = Anime, 2 = Retro, 3 = Brutalist
static LOADED_FONT_STYLE: AtomicU8 = AtomicU8::new(0);

pub fn palette() -> Palette {
    *PALETTE.read()
}

pub fn theme_style(name: &str) -> UiStyle {
    if name.contains("Neo-Brutalism") || name.contains("Brutal") {
        UiStyle::Brutalist
    } else if name.contains("Retro") {
        UiStyle::Retro
    } else {
        UiStyle::Anime
    }
}

/// Theme names containing "Retro" use the hard-edged pixel style.
pub fn theme_is_retro(name: &str) -> bool {
    theme_style(name) == UiStyle::Retro
}

/// Theme names containing "Neo-Brutalism" / "Brutal" use sharp 0px ink-shadow geometry.
pub fn theme_is_brutalist(name: &str) -> bool {
    theme_style(name) == UiStyle::Brutalist
}

fn luminance(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

pub fn palette_from_theme(t: &KansoTheme) -> Palette {
    let dark = luminance(t.bg_root) < 128.0;
    let style = theme_style(&t.name);
    let (ok, warn, danger) = if style == UiStyle::Brutalist {
        if dark {
            ([74, 222, 128], [255, 214, 64], [255, 108, 134])
        } else {
            ([12, 132, 74], [196, 102, 8], [210, 32, 62])
        }
    } else if dark {
        ([140, 220, 170], [250, 205, 120], [255, 140, 150])
    } else {
        ([62, 140, 96], [186, 124, 24], [196, 62, 84])
    };
    Palette {
        bg_root: rgb(t.bg_root),
        bg_panel: rgb(t.bg_panel),
        bg_card: rgb(t.bg_card),
        bg_control: rgb(t.bg_control),
        border: rgb(t.border),
        accent: rgb(t.accent_primary),
        accent2: rgb(t.accent_secondary),
        text: rgb(t.text_primary),
        muted: rgb(t.text_muted),
        ok: rgb(ok),
        warn: rgb(warn),
        danger: rgb(danger),
        dark,
        style,
    }
}

pub fn BG_ROOT() -> Color32 {
    palette().bg_root
}
pub fn BG_PANEL() -> Color32 {
    palette().bg_panel
}
pub fn BG_CARD() -> Color32 {
    palette().bg_card
}
pub fn BG_CONTROL() -> Color32 {
    palette().bg_control
}
pub fn BORDER_SUBTLE() -> Color32 {
    palette().border
}
pub fn CYAN() -> Color32 {
    palette().accent
}
pub fn INDIGO() -> Color32 {
    palette().accent2
}
pub fn EMERALD() -> Color32 {
    palette().ok
}
pub fn AMBER() -> Color32 {
    palette().warn
}
pub fn ROSE() -> Color32 {
    palette().danger
}
pub fn TEXT_PRIMARY() -> Color32 {
    palette().text
}
pub fn TEXT_MUTED() -> Color32 {
    palette().muted
}

pub fn ON_ACCENT() -> Color32 {
    if palette().dark {
        Color32::from_rgb(18, 18, 22)
    } else {
        Color32::WHITE
    }
}

/// Colour with custom alpha (soft highlight fills).
pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Corner radius: 0px sharp corners for Neo-Brutalism, stepped edges for Retro, round for Anime.
pub fn rad(n: u8) -> u8 {
    match palette().style {
        UiStyle::Brutalist => 0,
        UiStyle::Retro => n / 4,
        UiStyle::Anime => ((n as f32) * 1.3 + 3.0).round().min(255.0) as u8,
    }
}

pub fn ui_style() -> UiStyle {
    palette().style
}

pub fn is_retro() -> bool {
    palette().style == UiStyle::Retro
}

pub fn is_brutalist() -> bool {
    palette().style == UiStyle::Brutalist
}

pub fn is_dark() -> bool {
    palette().dark
}

pub fn style_label() -> &'static str {
    match palette().style {
        UiStyle::Brutalist => "Neo-Brutal",
        UiStyle::Retro => "Retro",
        UiStyle::Anime => "Anime",
    }
}

pub fn hard_ink() -> Color32 {
    let p = palette();
    if p.dark {
        Color32::from_rgb(8, 8, 10)
    } else {
        p.border
    }
}

pub fn card_shadow() -> Shadow {
    let p = palette();
    match p.style {
        UiStyle::Brutalist => Shadow {
            offset: [4, 4],
            blur: 0,
            spread: 0,
            color: hard_ink(),
        },
        UiStyle::Retro => Shadow {
            offset: [3, 3],
            blur: 0,
            spread: 0,
            color: tint(p.border, 110),
        },
        UiStyle::Anime => Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 36 } else { 14 }),
        },
    }
}

/// Cohesive themed panel card: soft pastel in Anime, stepped Retro, or stark 2px ink + hard offset shadow in Neo-Brutalism.
pub fn card_frame_styled(
    ui: &mut egui::Ui,
    accent: Option<Color32>,
    body: impl FnOnce(&mut egui::Ui),
) {
    let p = palette();
    let border_col = if p.style == UiStyle::Brutalist {
        p.border
    } else {
        accent.map(|a| mix(p.border, a, 0.35)).unwrap_or(p.border)
    };
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(sw(1.0), border_col))
        .corner_radius(CornerRadius::same(rad(10)))
        .shadow(card_shadow())
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
}

pub fn section_heading(ui: &mut egui::Ui, icon: &str, title: &str, accent: Color32) {
    ui.horizontal(|ui| {
        if is_brutalist() {
            egui::Frame::new()
                .fill(accent)
                .stroke(Stroke::new(2.0_f32, BORDER_SUBTLE()))
                .corner_radius(CornerRadius::same(0))
                .inner_margin(egui::Margin::symmetric(5, 2))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(icon).color(ON_ACCENT()).size(fs(12.5)));
                });
        } else {
            ui.label(egui::RichText::new(icon).color(accent).size(fs(13.5)));
        }
        ui.label(
            egui::RichText::new(title)
                .strong()
                .size(fs(12.0))
                .color(TEXT_PRIMARY()),
        );
    });
}

/// Stroke width: chunky ink outlines for Retro & Neo-Brutalism.
pub fn sw(w: f32) -> f32 {
    if matches!(palette().style, UiStyle::Retro | UiStyle::Brutalist) {
        w * 2.0
    } else {
        w
    }
}

/// Font size scale: guarantees readable minimum size (accessibility).
pub fn fs(n: f32) -> f32 {
    (n * 1.1).max(11.5)
}

pub fn apply_palette(ctx: &egui::Context, theme: &KansoTheme) {
    let p = palette_from_theme(theme);
    *PALETTE.write() = p;

    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg_root;
    v.window_fill = p.bg_panel;
    v.extreme_bg_color = p.bg_card;
    v.faint_bg_color = p.bg_control;
    v.window_stroke = Stroke::new(sw(1.0), p.border);
    v.window_corner_radius = CornerRadius::same(rad(10));
    v.menu_corner_radius = CornerRadius::same(rad(8));
    v.hyperlink_color = p.accent;
    v.window_shadow = match p.style {
        UiStyle::Brutalist => Shadow {
            offset: [6, 6],
            blur: 0,
            spread: 0,
            color: hard_ink(),
        },
        UiStyle::Retro => Shadow {
            offset: [4, 4],
            blur: 0,
            spread: 0,
            color: Color32::from_black_alpha(70),
        },
        UiStyle::Anime => Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(40),
        },
    };
    v.popup_shadow = v.window_shadow;

    let hover_fill = if p.dark {
        mix(p.bg_control, p.accent, 0.18)
    } else {
        mix(p.bg_control, p.accent, 0.14)
    };
    let active_fill = mix(p.bg_control, p.accent, 0.30);
    let interactive_stroke = if p.style == UiStyle::Brutalist {
        p.border
    } else {
        p.accent
    };

    v.widgets.noninteractive.bg_fill = p.bg_panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(sw(1.0), p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(rad(6));

    v.widgets.inactive.bg_fill = p.bg_control;
    v.widgets.inactive.weak_bg_fill = p.bg_control;
    v.widgets.inactive.bg_stroke = Stroke::new(sw(1.0), p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.corner_radius = CornerRadius::same(rad(6));

    v.widgets.hovered.bg_fill = hover_fill;
    v.widgets.hovered.weak_bg_fill = hover_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(sw(1.0), interactive_stroke);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.corner_radius = CornerRadius::same(rad(6));

    v.widgets.active.bg_fill = active_fill;
    v.widgets.active.weak_bg_fill = active_fill;
    v.widgets.active.bg_stroke = Stroke::new(sw(1.0), interactive_stroke);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.active.corner_radius = CornerRadius::same(rad(6));

    v.widgets.open.bg_fill = hover_fill;
    v.widgets.open.weak_bg_fill = hover_fill;
    v.widgets.open.corner_radius = CornerRadius::same(rad(6));

    v.selection.bg_fill = tint(p.accent, 70);
    v.selection.stroke = Stroke::new(sw(1.0), interactive_stroke);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        // Generous spacing prevents buttons from colliding and keeps click targets comfortable.
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.interact_size = Vec2::new(36.0, 28.0);
        s.spacing.window_margin = egui::Margin::same(12);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.spacing.slider_width = 150.0;
        s.spacing.combo_width = 120.0;
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.tooltip_width = 320.0;
        s.interaction.tooltip_delay = 0.25;
    });

    ensure_fonts(ctx, p.style);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn load_font(path: &str) -> Option<FontData> {
    std::fs::read(path).ok().map(FontData::from_owned)
}

/// Uses fonts that ship with Windows (zero download): Segoe UI/Yu Gothic for Anime, MS Gothic for Retro, bold semibold/YuGothB for Neo-Brutalism.
fn ensure_fonts(ctx: &egui::Context, style: UiStyle) {
    let style_code = match style {
        UiStyle::Anime => 1,
        UiStyle::Retro => 2,
        UiStyle::Brutalist => 3,
    };
    if LOADED_FONT_STYLE.load(Ordering::Relaxed) == style_code {
        return;
    }
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let f = |name: &str| format!(r"{dir}\Fonts\{name}");

    let mut defs = FontDefinitions::default();
    let mut prop_chain: Vec<String> = Vec::new();
    let mut mono_chain: Vec<String> = Vec::new();

    let primary: &[(&str, &str)] = match style {
        UiStyle::Brutalist => &[("sys-seguisb", "seguisb.ttf"), ("sys-yugothb", "YuGothB.ttc")],
        UiStyle::Retro => &[("sys-msgothic", "msgothic.ttc"), ("sys-consola", "consola.ttf")],
        UiStyle::Anime => &[("sys-segoe", "segoeui.ttf"), ("sys-yugothic", "YuGothM.ttc")],
    };
    for (key, file) in primary {
        if let Some(data) = load_font(&f(file)) {
            defs.font_data.insert((*key).to_string(), std::sync::Arc::new(data));
            prop_chain.push((*key).to_string());
        }
    }
    // Japanese fallback glyphs for all styles.
    for (key, file) in [("sys-meiryo", "meiryo.ttc"), ("sys-msgothic-fb", "msgothic.ttc")] {
        if prop_chain.iter().any(|k| k == key) {
            continue;
        }
        if let Some(data) = load_font(&f(file)) {
            defs.font_data.insert(key.to_string(), std::sync::Arc::new(data));
            prop_chain.push(key.to_string());
        }
    }
    let mono_font = if style == UiStyle::Brutalist {
        "consolab.ttf"
    } else {
        "consola.ttf"
    };
    if let Some(data) = load_font(&f(mono_font)).or_else(|| load_font(&f("consola.ttf"))) {
        defs.font_data
            .insert("sys-consola-mono".to_string(), std::sync::Arc::new(data));
        mono_chain.push("sys-consola-mono".to_string());
    }

    if !prop_chain.is_empty() {
        let fam = defs.families.entry(FontFamily::Proportional).or_default();
        for (i, k) in prop_chain.iter().enumerate() {
            fam.insert(i, k.clone());
        }
    }
    if !mono_chain.is_empty() {
        let fam = defs.families.entry(FontFamily::Monospace).or_default();
        for (i, k) in mono_chain.iter().enumerate() {
            fam.insert(i, k.clone());
        }
    }
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
    ctx.set_fonts(defs);
    LOADED_FONT_STYLE.store(style_code, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let lin = |c: u8| {
            let s = c as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let l = |c: Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        let (la, lb) = (l(a), l(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn every_builtin_theme_has_readable_text_and_accent() {
        for t in core_types::builtin_themes() {
            let p = palette_from_theme(&t);
            let body = contrast(p.text, p.bg_panel);
            let muted = contrast(p.muted, p.bg_card);
            let accent = contrast(p.accent, p.bg_card);
            assert!(body >= 7.0, "{}: body text contrast {body:.1}", t.name);
            assert!(muted >= 3.5, "{}: muted text contrast {muted:.1}", t.name);
            assert!(accent >= 3.0, "{}: accent contrast {accent:.1}", t.name);
        }
    }

    static PALETTE_TEST_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

    #[test]
    fn retro_detection_and_shape_scale() {
        let _guard = PALETTE_TEST_LOCK.lock();
        let ctx = egui::Context::default();
        assert_eq!(theme_style("Showa Kissaten (Retro)"), UiStyle::Retro);
        assert_eq!(theme_style("Sakura Pastel (Anime)"), UiStyle::Anime);
        assert_eq!(theme_style("Tokyo Zine (Neo-Brutalism)"), UiStyle::Brutalist);
        assert!(theme_is_retro("Showa Kissaten (Retro)"));
        assert!(!theme_is_retro("Sakura Pastel (Anime)"));
        assert!(theme_is_brutalist("Tokyo Zine (Neo-Brutalism)"));
        assert!(theme_is_brutalist("Midnight Ink (Neo-Brutalism)"));

        let brutal = core_types::builtin_themes()
            .into_iter()
            .find(|t| t.name == "Tokyo Zine (Neo-Brutalism)")
            .expect("Tokyo Zine theme exists");
        apply_palette(&ctx, &brutal);
        assert_eq!(rad(10), 0);
        assert_eq!(style_label(), "Neo-Brutal");
    }

    #[test]
    fn phosphor_fonts_and_styles_apply_without_panic() {
        let _guard = PALETTE_TEST_LOCK.lock();
        let ctx = egui::Context::default();
        for th in core_types::builtin_themes() {
            apply_palette(&ctx, &th);
            assert_eq!(ui_style(), theme_style(&th.name));
        }
    }
}
