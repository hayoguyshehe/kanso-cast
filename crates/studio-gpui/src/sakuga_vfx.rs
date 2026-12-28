use std::time::{Duration, Instant};

use gpui::{BoxShadow, Div, FontWeight, SharedString, div, prelude::*, px};

use crate::i18n::I18nState;
use crate::theme::{ThemeTokens, with_alpha};

fn sfx_font_family(t: &ThemeTokens) -> SharedString {
    #[cfg(windows)]
    {
        let _ = t;
        SharedString::from("Yu Gothic UI")
    }
    #[cfg(target_os = "macos")]
    {
        let _ = t;
        SharedString::from("Hiragino Sans")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        t.font_family.clone()
    }
}

pub const MAX_ACTIVE_BURSTS: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SakugaArchetype {
    ImpactBurst,
    SpeedLines,
    SparkleCross,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SakugaFxKind {
    Don,
    Zubaan,
    Shun,
    Bashi,
    Kira,
    Kachi,
}

impl SakugaFxKind {
    pub fn sfx_label(self) -> &'static str {
        match self {
            SakugaFxKind::Don => "ドン!",
            SakugaFxKind::Zubaan => "ズバァン!!",
            SakugaFxKind::Shun => "シュンッ!",
            SakugaFxKind::Bashi => "バシッ!",
            SakugaFxKind::Kira => "キラッ!",
            SakugaFxKind::Kachi => "カチッ!",
        }
    }

    pub fn duration_ms(self) -> u64 {
        match self {
            SakugaFxKind::Zubaan => 560,
            SakugaFxKind::Don => 520,
            SakugaFxKind::Kira => 480,
            SakugaFxKind::Bashi => 460,
            SakugaFxKind::Shun | SakugaFxKind::Kachi => 420,
        }
    }

    pub fn archetype(self) -> SakugaArchetype {
        match self {
            SakugaFxKind::Don | SakugaFxKind::Zubaan => SakugaArchetype::ImpactBurst,
            SakugaFxKind::Shun | SakugaFxKind::Bashi => SakugaArchetype::SpeedLines,
            SakugaFxKind::Kira | SakugaFxKind::Kachi => SakugaArchetype::SparkleCross,
        }
    }

    pub fn action_tag_key(self) -> &'static str {
        match self {
            SakugaFxKind::Don => "sakuga.on_air",
            SakugaFxKind::Zubaan => "sakuga.studio_ready",
            SakugaFxKind::Shun => "sakuga.scene",
            SakugaFxKind::Bashi => "sakuga.snap_lock",
            SakugaFxKind::Kira => "sakuga.theme",
            SakugaFxKind::Kachi => "sakuga.toggle_ok",
        }
    }

    pub fn action_tag(self) -> &'static str {
        match self {
            SakugaFxKind::Don => "ON-AIR",
            SakugaFxKind::Zubaan => "STUDIO READY",
            SakugaFxKind::Shun => "SCENE",
            SakugaFxKind::Bashi => "SNAP / LOCK",
            SakugaFxKind::Kira => "TEMA SAKUGA",
            SakugaFxKind::Kachi => "TOGGLE OK",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SakugaBurst {
    pub kind: SakugaFxKind,
    pub spawned_at: Instant,
    pub seed: u32,
}

#[derive(Clone, Debug)]
pub struct SakugaVfxState {
    pub enabled: bool,
    bursts: Vec<SakugaBurst>,
    next_seed: u32,
}

impl Default for SakugaVfxState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl SakugaVfxState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            bursts: Vec::new(),
            next_seed: 1,
        }
    }

    pub fn spawn(&mut self, kind: SakugaFxKind, is_sakuga_theme: bool) {
        self.spawn_at(kind, is_sakuga_theme, Instant::now());
    }

    pub fn spawn_at(&mut self, kind: SakugaFxKind, is_sakuga_theme: bool, now: Instant) {
        if !self.enabled || !is_sakuga_theme {
            return;
        }
        if self.bursts.len() >= MAX_ACTIVE_BURSTS {
            let remove_count = self.bursts.len() + 1 - MAX_ACTIVE_BURSTS;
            self.bursts.drain(0..remove_count);
        }
        let seed = self.next_seed;
        self.next_seed = self.next_seed.wrapping_add(1).max(1);
        self.bursts.push(SakugaBurst {
            kind,
            spawned_at: now,
            seed,
        });
    }

    pub fn prune_expired(&mut self) {
        self.prune_expired_at(Instant::now());
    }

    pub fn prune_expired_at(&mut self, now: Instant) {
        self.bursts.retain(|b| {
            now.saturating_duration_since(b.spawned_at) < Duration::from_millis(b.kind.duration_ms())
        });
    }

    pub fn clear(&mut self) {
        self.bursts.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.bursts.is_empty()
    }

    pub fn active_count(&self) -> usize {
        self.bursts.len()
    }
}

/// Snaps linear `0..1` progress into 10 stepped anime frames ("animated on twos").
pub fn quantize_on_twos(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    (clamped * 10.0).floor() / 10.0
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c).powi(3)
}

/// Renders a sleek, non-interactive Manga Action Stamp docked cleanly at the bottom-right
/// corner above the status bar ("animated on twos") without obstructing the video canvas.
/// Full particle bursts live in the HTML5 Canvas 2D surfaces (Overlay #20 & Touch Stream Deck).
pub fn render_sakuga_vfx_layer(
    state: &SakugaVfxState,
    i18n: &I18nState,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
) -> Option<Div> {
    if !state.enabled {
        return None;
    }

    let burst = state.bursts.last()?;
    let now = Instant::now();
    let elapsed_ms = now.saturating_duration_since(burst.spawned_at).as_secs_f32() * 1000.0;
    let dur_ms = burst.kind.duration_ms() as f32;
    if elapsed_ms >= dur_ms {
        return None;
    }

    let raw_t = (elapsed_ms / dur_ms).clamp(0.0, 1.0);
    let q_t = quantize_on_twos(raw_t);
    let eased = ease_out_cubic(q_t);
    let fade = if raw_t < 0.72 {
        1.0
    } else {
        ((1.0 - raw_t) / 0.28).clamp(0.0, 1.0)
    };
    let slide_x = (1.0 - eased) * 26.0;
    let bottom_px = if vp_h < 220.0 { 28.0 } else { 36.0 };

    let accent_col = match burst.kind.archetype() {
        SakugaArchetype::SpeedLines => t.accent2,
        _ => t.accent,
    };
    let dash_scale = 0.45 + 0.55 * eased;

    let stamp = div()
        .absolute()
        .bottom(px(bottom_px))
        .right(px(16.0 + slide_x))
        .max_w(px((vp_w - 32.0).max(180.0)))
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            // 3 tapered horizontal speed-dash lines (flat fill, no BoxShadow)
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(3.0))
                .child(
                    div()
                        .w(px(20.0 * dash_scale))
                        .h(px(2.5))
                        .rounded(px(1.5))
                        .bg(with_alpha(accent_col, 0.92 * fade)),
                )
                .child(
                    div()
                        .w(px(13.0 * dash_scale))
                        .h(px(2.0))
                        .rounded(px(1.5))
                        .bg(with_alpha(t.accent2, 0.85 * fade)),
                )
                .child(
                    div()
                        .w(px(7.0 * dash_scale))
                        .h(px(2.0))
                        .rounded(px(1.5))
                        .bg(with_alpha(accent_col, 0.75 * fade)),
                ),
        )
        .child(
            // Solid Manga Stamp Card with clean cel drop-shadow
            div()
                .px_3()
                .py_1p5()
                .bg(with_alpha(t.bg_card, 0.98 * fade))
                .border(px(2.5))
                .border_color(with_alpha(t.border, fade))
                .rounded(px(8.0))
                .shadow(vec![BoxShadow::new(
                    px(4.0),
                    px(4.0),
                    with_alpha(t.sakuga_shade, 0.92 * fade),
                )])
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(4.0))
                        .h(px(18.0))
                        .rounded(px(2.0))
                        .bg(with_alpha(accent_col, fade)),
                )
                .child(
                    div()
                        .font_family(sfx_font_family(t))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(with_alpha(t.text, fade))
                        .child(burst.kind.sfx_label()),
                )
                .child(div().w(px(1.5)).h(px(13.0)).bg(with_alpha(t.card_border, fade)))
                .child(
                    div()
                        .font_family(t.font_family.clone())
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(with_alpha(accent_col, fade))
                        .child(i18n.tr(burst.kind.action_tag_key())),
                ),
        );

    Some(div().absolute().inset_0().overflow_hidden().child(stamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sakuga_vfx_respects_enable_flag_theme_cap_and_expiry() {
        assert!(!SakugaVfxState::default().enabled);

        let now = Instant::now();
        let mut st = SakugaVfxState::new(false);
        st.spawn_at(SakugaFxKind::Don, true, now);
        assert_eq!(st.active_count(), 0);

        st.enabled = true;
        st.spawn_at(SakugaFxKind::Don, false, now);
        assert_eq!(st.active_count(), 0);

        for i in 0..8 {
            st.spawn_at(
                if i % 2 == 0 {
                    SakugaFxKind::Don
                } else {
                    SakugaFxKind::Kira
                },
                true,
                now + Duration::from_millis(i * 10),
            );
        }
        assert_eq!(st.active_count(), MAX_ACTIVE_BURSTS);
        assert_eq!(st.bursts[0].kind, SakugaFxKind::Kira);

        st.prune_expired_at(now + Duration::from_millis(600));
        assert!(st.is_empty());
    }

    #[test]
    fn quantize_on_twos_and_katakana_sfx_labels_are_valid() {
        assert_eq!(quantize_on_twos(0.0), 0.0);
        assert_eq!(quantize_on_twos(0.14), 0.1);
        assert_eq!(quantize_on_twos(1.0), 1.0);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);

        let all = [
            SakugaFxKind::Don,
            SakugaFxKind::Zubaan,
            SakugaFxKind::Shun,
            SakugaFxKind::Bashi,
            SakugaFxKind::Kira,
            SakugaFxKind::Kachi,
        ];
        for k in all {
            assert!(!k.sfx_label().is_empty());
            assert!(!k.action_tag().is_empty());
            assert!(k.duration_ms() >= 400);
        }
    }
}
