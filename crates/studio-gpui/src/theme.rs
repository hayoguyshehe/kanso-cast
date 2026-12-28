use core_types::KansoTheme;
use gpui::{BoxShadow, FontWeight, Hsla, Pixels, Rgba, SharedString, px};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkinStyle {
    Craft,
    Console,
    Anime,
    Sakuga,
    Retro,
    Brutalist,
}

pub fn theme_style(name: &str) -> SkinStyle {
    if name.contains("(Craft)") {
        SkinStyle::Craft
    } else if name.contains("(Console)") {
        SkinStyle::Console
    } else if name.contains("Sakuga") {
        SkinStyle::Sakuga
    } else if name.contains("Neo-Brutalism") || name.contains("Brutal") {
        SkinStyle::Brutalist
    } else if name.contains("Retro") {
        SkinStyle::Retro
    } else {
        SkinStyle::Anime
    }
}

pub fn hsla_rgb(c: [u8; 3]) -> Hsla {
    Rgba {
        r: c[0] as f32 / 255.0,
        g: c[1] as f32 / 255.0,
        b: c[2] as f32 / 255.0,
        a: 1.0,
    }
    .into()
}

pub fn with_alpha(c: Hsla, a: f32) -> Hsla {
    let mut out = c;
    out.a = a.clamp(0.0, 1.0);
    out
}

pub fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2])]
}

fn luminance(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

fn rel_lum(c: [u8; 3]) -> f32 {
    let lin = |u: u8| {
        let s = u as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

#[derive(Clone)]
pub struct ThemeTokens {
    pub name: String,
    pub style: SkinStyle,
    pub dark: bool,
    pub bg_root: Hsla,
    pub bg_panel: Hsla,
    pub bg_card: Hsla,
    pub bg_control: Hsla,
    pub recessed_bg: Hsla,
    pub border: Hsla,
    pub hairline: Hsla,
    pub card_border: Hsla,
    pub accent: Hsla,
    pub accent2: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub ok: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub on_accent: Hsla,
    pub hard_ink: Hsla,
    pub sakuga_shade: Hsla,
    pub radius_card: f32,
    pub radius_btn: f32,
    pub border_w: Pixels,
    pub font_family: SharedString,
    pub mono_family: SharedString,
    pub base_weight: FontWeight,
}

impl ThemeTokens {
    pub fn from_theme(t: &KansoTheme) -> Self {
        let dark = luminance(t.bg_root) < 128.0;
        let style = theme_style(&t.name);
        let (ok, warn, danger) = match style {
            SkinStyle::Brutalist | SkinStyle::Sakuga => {
                if dark {
                    ([74, 222, 128], [255, 214, 64], [255, 108, 134])
                } else {
                    ([12, 132, 74], [196, 102, 8], [210, 32, 62])
                }
            }
            SkinStyle::Craft | SkinStyle::Console => {
                if dark {
                    ([52, 211, 153], [245, 178, 66], [248, 92, 106])
                } else {
                    ([16, 132, 84], [194, 114, 14], [204, 42, 62])
                }
            }
            _ => {
                if dark {
                    ([140, 220, 170], [250, 205, 120], [255, 140, 150])
                } else {
                    ([62, 140, 96], [186, 124, 24], [196, 62, 84])
                }
            }
        };

        // Pick whichever foreground (crisp white or deep ink) yields higher WCAG contrast on accent_primary.
        let acc_l = rel_lum(t.accent_primary);
        let white_c = 1.05 / (acc_l + 0.05);
        let dark_c = (acc_l + 0.05) / 0.056;
        let on_accent = if white_c >= dark_c {
            hsla_rgb([255, 255, 255])
        } else {
            hsla_rgb([16, 17, 20])
        };

        let border_rgb = t.border;
        let hard_ink = if dark {
            hsla_rgb([8, 8, 10])
        } else {
            hsla_rgb(border_rgb)
        };
        let sakuga_shade = if t.name.contains("Manga Ink") {
            hsla_rgb([207, 210, 220])
        } else {
            hsla_rgb([184, 179, 255])
        };

        let hairline = match style {
            SkinStyle::Craft => {
                if dark {
                    with_alpha(hsla_rgb([255, 255, 255]), 0.09)
                } else {
                    with_alpha(hsla_rgb([15, 23, 42]), 0.11)
                }
            }
            _ => hsla_rgb(t.border),
        };

        let recessed_bg = hsla_rgb(mix_rgb(
            t.bg_root,
            if dark { [4, 5, 8] } else { [204, 208, 214] },
            0.35,
        ));

        // 60:30:10 neutral card structure across styles: keep cards calm and structural.
        let card_border = match style {
            SkinStyle::Craft => hairline,
            SkinStyle::Brutalist | SkinStyle::Console | SkinStyle::Retro | SkinStyle::Sakuga => {
                hsla_rgb(t.border)
            }
            SkinStyle::Anime => hsla_rgb(mix_rgb(t.border, t.bg_control, 0.25)),
        };

        let (radius_card, radius_btn, border_px, font_family, mono_family, base_weight) =
            match style {
                SkinStyle::Craft => (
                    10.0,
                    7.0,
                    1.0,
                    SharedString::from("Segoe UI"),
                    SharedString::from("Consolas"),
                    FontWeight::NORMAL,
                ),
                SkinStyle::Console => (
                    4.0,
                    4.0,
                    1.0,
                    SharedString::from("Segoe UI"),
                    SharedString::from("Consolas"),
                    FontWeight::MEDIUM,
                ),
                SkinStyle::Brutalist => (
                    0.0,
                    0.0,
                    2.0,
                    SharedString::from("Segoe UI"),
                    SharedString::from("Consolas"),
                    FontWeight::SEMIBOLD,
                ),
                SkinStyle::Sakuga => (
                    13.0,
                    10.0,
                    2.0,
                    SharedString::from("Segoe UI"),
                    SharedString::from("Consolas"),
                    FontWeight::SEMIBOLD,
                ),
                SkinStyle::Retro => (
                    2.0,
                    2.0,
                    2.0,
                    SharedString::from("MS Gothic"),
                    SharedString::from("Consolas"),
                    FontWeight::NORMAL,
                ),
                SkinStyle::Anime => (
                    12.0,
                    9.0,
                    1.0,
                    SharedString::from("Segoe UI"),
                    SharedString::from("Consolas"),
                    FontWeight::NORMAL,
                ),
            };

        Self {
            name: t.name.clone(),
            style,
            dark,
            bg_root: hsla_rgb(t.bg_root),
            bg_panel: hsla_rgb(t.bg_panel),
            bg_card: hsla_rgb(t.bg_card),
            bg_control: hsla_rgb(t.bg_control),
            recessed_bg,
            border: hsla_rgb(t.border),
            hairline,
            card_border,
            accent: hsla_rgb(t.accent_primary),
            accent2: hsla_rgb(t.accent_secondary),
            text: hsla_rgb(t.text_primary),
            muted: hsla_rgb(t.text_muted),
            ok: hsla_rgb(ok),
            warn: hsla_rgb(warn),
            danger: hsla_rgb(danger),
            on_accent,
            hard_ink,
            sakuga_shade,
            radius_card,
            radius_btn,
            border_w: px(border_px),
            font_family,
            mono_family,
            base_weight,
        }
    }

    pub fn is_craft(&self) -> bool {
        self.style == SkinStyle::Craft
    }

    pub fn is_console(&self) -> bool {
        self.style == SkinStyle::Console
    }

    pub fn is_brutalist(&self) -> bool {
        self.style == SkinStyle::Brutalist
    }

    pub fn is_retro(&self) -> bool {
        self.style == SkinStyle::Retro
    }

    pub fn is_sakuga(&self) -> bool {
        self.style == SkinStyle::Sakuga
    }

    pub fn style_label(&self) -> &'static str {
        match self.style {
            SkinStyle::Craft => "Craft",
            SkinStyle::Console => "Console",
            SkinStyle::Brutalist => "Neo-Brutal",
            SkinStyle::Retro => "Retro",
            SkinStyle::Sakuga => "Sakuga",
            SkinStyle::Anime => "Anime",
        }
    }

    pub fn tint(color: Hsla, alpha: f32) -> Hsla {
        with_alpha(color, alpha)
    }

    pub fn btn_shadow(&self) -> Vec<BoxShadow> {
        match self.style {
            SkinStyle::Sakuga => vec![BoxShadow::new(px(2.0), px(3.0), self.sakuga_shade)],
            _ => Vec::new(),
        }
    }

    pub fn card_shadow(&self) -> Vec<BoxShadow> {
        match self.style {
            SkinStyle::Sakuga => vec![BoxShadow::new(px(4.0), px(5.0), self.sakuga_shade)],
            SkinStyle::Brutalist => vec![BoxShadow::new(px(4.0), px(4.0), self.hard_ink)],
            SkinStyle::Retro => vec![BoxShadow::new(
                px(3.0),
                px(3.0),
                with_alpha(self.border, 0.43),
            )],
            SkinStyle::Craft => vec![
                BoxShadow::new(
                    px(0.0),
                    px(2.0),
                    with_alpha(hsla_rgb([0, 0, 0]), if self.dark { 0.28 } else { 0.05 }),
                )
                .blur_radius(px(12.0)),
            ],
            SkinStyle::Console => vec![
                BoxShadow::new(
                    px(0.0),
                    px(1.0),
                    with_alpha(hsla_rgb([0, 0, 0]), if self.dark { 0.30 } else { 0.07 }),
                )
                .blur_radius(px(4.0)),
            ],
            SkinStyle::Anime => vec![
                BoxShadow::new(
                    px(0.0),
                    px(3.0),
                    with_alpha(hsla_rgb([0, 0, 0]), if self.dark { 0.18 } else { 0.06 }),
                )
                .blur_radius(px(10.0)),
            ],
        }
    }

    pub fn modal_shadow(&self) -> Vec<BoxShadow> {
        match self.style {
            SkinStyle::Sakuga => vec![BoxShadow::new(px(7.0), px(8.0), self.sakuga_shade)],
            SkinStyle::Brutalist => vec![BoxShadow::new(px(6.0), px(6.0), self.hard_ink)],
            SkinStyle::Retro => vec![BoxShadow::new(
                px(5.0),
                px(5.0),
                with_alpha(hsla_rgb([0, 0, 0]), 0.35),
            )],
            SkinStyle::Craft | SkinStyle::Console | SkinStyle::Anime => vec![
                BoxShadow::new(
                    px(0.0),
                    px(12.0),
                    with_alpha(hsla_rgb([0, 0, 0]), if self.dark { 0.50 } else { 0.18 }),
                )
                .blur_radius(px(28.0)),
            ],
        }
    }

    pub fn logo_shadow(&self) -> Vec<BoxShadow> {
        match self.style {
            SkinStyle::Sakuga => vec![BoxShadow::new(px(3.0), px(3.0), self.sakuga_shade)],
            SkinStyle::Brutalist => vec![BoxShadow::new(px(3.0), px(3.0), self.hard_ink)],
            _ => Vec::new(),
        }
    }

    pub fn with_locale_font(mut self, font: SharedString) -> Self {
        self.font_family = font;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast_rgb(a: [u8; 3], b: [u8; 3]) -> f32 {
        let (la, lb) = (rel_lum(a), rel_lum(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn every_builtin_theme_wcag_contrast() {
        for t in core_types::builtin_themes() {
            let body = contrast_rgb(t.text_primary, t.bg_panel);
            let muted = contrast_rgb(t.text_muted, t.bg_card);
            let accent = contrast_rgb(t.accent_primary, t.bg_card);
            assert!(body >= 7.0, "{}: body contrast {body:.1}", t.name);
            assert!(muted >= 3.5, "{}: muted contrast {muted:.1}", t.name);
            assert!(accent >= 3.0, "{}: accent contrast {accent:.1}", t.name);
        }
    }

    #[test]
    fn style_mapping_and_tokens() {
        let builtins = core_types::builtin_themes();
        assert_eq!(builtins.len(), 15);
        for th in &builtins {
            let tok = ThemeTokens::from_theme(th);
            if th.name.contains("(Craft)") {
                assert_eq!(tok.style, SkinStyle::Craft);
                assert_eq!(tok.style_label(), "Craft");
            } else if th.name.contains("(Console)") {
                assert_eq!(tok.style, SkinStyle::Console);
                assert_eq!(tok.style_label(), "Console");
            } else if th.name.contains("Sakuga") {
                assert_eq!(tok.style, SkinStyle::Sakuga);
                assert_eq!(tok.radius_card, 13.0);
                assert_eq!(tok.border_w, px(2.0));
                assert_eq!(tok.style_label(), "Sakuga");
                assert!(!tok.btn_shadow().is_empty());
            } else if th.name.contains("Neo-Brutalism") {
                assert_eq!(tok.style, SkinStyle::Brutalist);
                assert_eq!(tok.radius_card, 0.0);
                assert_eq!(tok.border_w, px(2.0));
                assert_eq!(tok.style_label(), "Neo-Brutal");
            } else if th.name.contains("Retro") {
                assert_eq!(tok.style, SkinStyle::Retro);
                assert_eq!(tok.radius_card, 2.0);
                assert_eq!(tok.style_label(), "Retro");
            } else {
                assert_eq!(tok.style, SkinStyle::Anime);
                assert_eq!(tok.style_label(), "Anime");
            }
        }
    }
}
