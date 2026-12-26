use std::time::{Duration, Instant};

use gpui::{BoxShadow, Div, FontWeight, SharedString, div, prelude::*, px};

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

pub const MAX_ACTIVE_BURSTS: usize = 4;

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
}

#[derive(Clone, Copy, Debug)]
pub struct SakugaBurst {
    pub kind: SakugaFxKind,
    pub spawned_at: Instant,
    pub seed: u32,
    pub anchor_x_frac: f32,
    pub anchor_y_frac: f32,
}

#[derive(Clone, Debug)]
pub struct SakugaVfxState {
    pub enabled: bool,
    bursts: Vec<SakugaBurst>,
    next_seed: u32,
}

impl Default for SakugaVfxState {
    fn default() -> Self {
        Self::new(true)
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
        let x_slot = (seed % 4) as f32;
        let y_slot = ((seed / 2) % 3) as f32;
        self.bursts.push(SakugaBurst {
            kind,
            spawned_at: now,
            seed,
            anchor_x_frac: 0.46 + x_slot * 0.07,
            anchor_y_frac: 0.21 + y_slot * 0.04,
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

/// Renders non-interactive cel-shaded anime impact bursts, Yutapon debris cubes,
/// speed lines, Gainax cross sparkles, and katakana SFX stamps over the studio canvas.
pub fn render_sakuga_vfx_layer(
    state: &SakugaVfxState,
    t: &ThemeTokens,
    vp_w: f32,
    vp_h: f32,
) -> Option<Div> {
    if !state.enabled || state.bursts.is_empty() {
        return None;
    }

    let now = Instant::now();
    let mut layer = div().absolute().inset_0().overflow_hidden();

    for burst in &state.bursts {
        let elapsed_ms = now.saturating_duration_since(burst.spawned_at).as_secs_f32() * 1000.0;
        let dur_ms = burst.kind.duration_ms() as f32;
        if elapsed_ms >= dur_ms {
            continue;
        }
        let raw_t = (elapsed_ms / dur_ms).clamp(0.0, 1.0);
        let q_t = quantize_on_twos(raw_t);
        let eased = ease_out_cubic(q_t);
        let fade = if raw_t < 0.68 {
            1.0
        } else {
            ((1.0 - raw_t) / 0.32).clamp(0.0, 1.0)
        };

        let cx_px = (burst.anchor_x_frac * vp_w).clamp(110.0, (vp_w - 140.0).max(110.0));
        let cy_px = (burst.anchor_y_frac * vp_h).clamp(64.0, (vp_h * 0.42).max(64.0));

        // 1. Expanding two-tone cel shockwave ring
        let ring_size = 24.0 + eased * 108.0;
        layer = layer.child(
            div()
                .absolute()
                .left(px(cx_px - ring_size * 0.5))
                .top(px(cy_px - ring_size * 0.5))
                .w(px(ring_size))
                .h(px(ring_size))
                .rounded_full()
                .border(px((2.5 * fade).max(1.0)))
                .border_color(with_alpha(t.border, 0.82 * fade))
                .shadow(vec![BoxShadow::new(
                    px(3.0),
                    px(3.0),
                    with_alpha(t.sakuga_shade, 0.68 * fade),
                )]),
        );

        // 2. Flying Yutapon two-tone debris cubes (paper white + hot pink accent alternating)
        let dirs: &[(f32, f32)] = &[
            (-0.92, -0.38),
            (0.88, -0.44),
            (-0.62, 0.72),
            (0.74, 0.64),
            (0.10, -0.96),
            (-0.28, 0.88),
            (0.98, 0.14),
            (-0.96, 0.18),
        ];
        for (idx, (dx, dy)) in dirs.iter().enumerate() {
            let phase_shift = ((burst.seed as usize + idx) % 3) as f32 * 8.0;
            let dist = 16.0 + eased * (64.0 + phase_shift);
            let cube = (12.0 - q_t * 6.0).max(4.0);
            let is_pink = (idx + burst.seed as usize) % 2 == 1;
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(cx_px + dx * dist - cube * 0.5))
                    .top(px(cy_px + dy * dist - cube * 0.5))
                    .w(px(cube))
                    .h(px(cube))
                    .bg(with_alpha(
                        if is_pink { t.accent } else { t.bg_card },
                        0.95 * fade,
                    ))
                    .border(px(1.5))
                    .border_color(with_alpha(t.border, fade))
                    .rounded(px(2.0))
                    .shadow(vec![BoxShadow::new(
                        px(2.0),
                        px(2.0),
                        with_alpha(t.sakuga_shade, 0.72 * fade),
                    )]),
            );
        }

        // 3. Archetype signature layer (Manga SpeedLines / Gainax SparkleCross / Smoke Puffs)
        match burst.kind.archetype() {
            SakugaArchetype::SpeedLines => {
                for l_idx in 0..4 {
                    let y_off = -24.0 + l_idx as f32 * 15.0;
                    let line_w = 54.0 + eased * 130.0 - l_idx as f32 * 10.0;
                    let x_start = cx_px - 80.0 - eased * 65.0 + l_idx as f32 * 18.0;
                    layer = layer.child(
                        div()
                            .absolute()
                            .left(px(x_start))
                            .top(px(cy_px + y_off))
                            .w(px(line_w.max(24.0)))
                            .h(px(if l_idx % 2 == 0 { 3.0 } else { 2.0 }))
                            .bg(with_alpha(
                                if l_idx % 2 == 0 { t.accent } else { t.accent2 },
                                0.88 * fade,
                            ))
                            .rounded(px(2.0)),
                    );
                }
            }
            SakugaArchetype::SparkleCross => {
                let arm = (18.0 + eased * 44.0) * fade.max(0.25);
                layer = layer
                    .child(
                        div()
                            .absolute()
                            .left(px(cx_px - arm))
                            .top(px(cy_px - 2.0))
                            .w(px(arm * 2.0))
                            .h(px(4.0))
                            .bg(with_alpha(t.accent, 0.92 * fade))
                            .rounded(px(2.0)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(cx_px - 2.0))
                            .top(px(cy_px - arm))
                            .w(px(4.0))
                            .h(px(arm * 2.0))
                            .bg(with_alpha(t.accent2, 0.92 * fade))
                            .rounded(px(2.0)),
                    );
            }
            SakugaArchetype::ImpactBurst => {
                for p_idx in 0..3 {
                    let puff_d = 18.0 + eased * 24.0 - p_idx as f32 * 3.0;
                    let px_off = (p_idx as f32 - 1.0) * (24.0 + eased * 18.0);
                    let py_off = -18.0 - eased * 16.0 + (p_idx % 2) as f32 * 10.0;
                    layer = layer.child(
                        div()
                            .absolute()
                            .left(px(cx_px + px_off - puff_d * 0.5))
                            .top(px(cy_px + py_off))
                            .w(px(puff_d.max(8.0)))
                            .h(px(puff_d.max(8.0)))
                            .rounded_full()
                            .bg(with_alpha(t.bg_card, 0.86 * fade))
                            .border(px(1.5))
                            .border_color(with_alpha(t.accent2, 0.78 * fade)),
                    );
                }
            }
        }

        // 4. Cel-outlined brushed katakana stamp badge
        let pop_y = cy_px - 22.0 - eased * 20.0;
        layer = layer.child(
            div()
                .absolute()
                .left(px(cx_px - 42.0))
                .top(px(pop_y))
                .px_2p5()
                .py_1()
                .bg(with_alpha(t.bg_card, 0.98 * fade))
                .border_2()
                .border_color(with_alpha(t.border, fade))
                .rounded(px(9.0))
                .shadow(vec![BoxShadow::new(
                    px(3.0),
                    px(4.0),
                    with_alpha(t.sakuga_shade, 0.92 * fade),
                )])
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w(px(4.0))
                        .h(px(13.0))
                        .bg(with_alpha(t.accent, fade))
                        .rounded(px(2.0)),
                )
                .child(
                    div()
                        .font_family(sfx_font_family(t))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(with_alpha(t.text, fade))
                        .child(burst.kind.sfx_label()),
                ),
        );
    }

    Some(layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sakuga_vfx_respects_enable_flag_theme_cap_and_expiry() {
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
            assert!(k.duration_ms() >= 400);
        }
    }
}
