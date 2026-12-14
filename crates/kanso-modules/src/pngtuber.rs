use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
use capture_win::{CapturedFrame, LatestFrameSlot};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tracing::info;

const AVATAR_SIZE: u32 = 360;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PngTuberState {
    Idle,
    Talk,
    Blink,
    TalkBlink,
    Scream,
    CustomExpression,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PngTuberConfig {
    pub idle_path: String,
    pub talk_path: String,
    pub blink_path: String,
    pub talk_blink_path: String,
    pub scream_path: String,
    pub talk_threshold_db: f32,
    pub scream_threshold_db: f32,
    pub bounce_px: f32,
    pub blink_interval_ms: u64,
}

impl Default for PngTuberConfig {
    fn default() -> Self {
        Self {
            idle_path: String::new(),
            talk_path: String::new(),
            blink_path: String::new(),
            talk_blink_path: String::new(),
            scream_path: String::new(),
            talk_threshold_db: -36.0,
            scream_threshold_db: -10.0,
            bounce_px: 18.0,
            blink_interval_ms: 3200,
        }
    }
}

struct SpriteBank {
    idle: Vec<u8>,
    talk: Vec<u8>,
    blink: Vec<u8>,
    talk_blink: Vec<u8>,
    scream: Vec<u8>,
    expressions: HashMap<String, Vec<u8>>,
}

impl SpriteBank {
    fn from_config(cfg: &PngTuberConfig) -> Self {
        let fallback_idle = render_procedural_mascot(false, false, false);
        let fallback_talk = render_procedural_mascot(true, false, false);
        let fallback_blink = render_procedural_mascot(false, true, false);
        let fallback_talk_blink = render_procedural_mascot(true, true, false);
        let fallback_scream = render_procedural_mascot(true, false, true);
        let mut bank = Self {
            idle: load_scaled_sprite(&cfg.idle_path).unwrap_or(fallback_idle),
            talk: load_scaled_sprite(&cfg.talk_path).unwrap_or(fallback_talk),
            blink: load_scaled_sprite(&cfg.blink_path).unwrap_or(fallback_blink),
            talk_blink: load_scaled_sprite(&cfg.talk_blink_path).unwrap_or(fallback_talk_blink),
            scream: load_scaled_sprite(&cfg.scream_path).unwrap_or(fallback_scream),
            expressions: HashMap::new(),
        };
        bank.expressions.insert(
            "Joy".to_string(),
            render_procedural_mascot(true, true, false),
        );
        bank
    }

    fn sprite_for(&self, state: PngTuberState, expr_name: &str) -> &[u8] {
        if state == PngTuberState::CustomExpression {
            if let Some(s) = self.expressions.get(expr_name) {
                return s;
            }
        }
        match state {
            PngTuberState::Idle => &self.idle,
            PngTuberState::Talk => &self.talk,
            PngTuberState::Blink => &self.blink,
            PngTuberState::TalkBlink => &self.talk_blink,
            PngTuberState::Scream => &self.scream,
            PngTuberState::CustomExpression => &self.talk,
        }
    }
}

/// Pure Rust reactive PNGTuber runtime (`mod.pngtuber`).
/// Outputs transparent RGBA8 frames into `LatestFrameSlot` driven by mic level, VAD, blink timer, and spring bounce.
pub struct PngTuberService {
    cfg: Arc<RwLock<PngTuberConfig>>,
    sprites: Arc<RwLock<SpriteBank>>,
    mic_db_x100: Arc<AtomicI32>,
    active_expression: Arc<RwLock<Option<(String, Instant)>>>,
    current_state: Arc<RwLock<PngTuberState>>,
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl PngTuberService {
    pub fn start(initial_cfg: PngTuberConfig, slot: LatestFrameSlot) -> Result<Self> {
        let sprites = Arc::new(RwLock::new(SpriteBank::from_config(&initial_cfg)));
        let cfg = Arc::new(RwLock::new(initial_cfg));
        let mic_db_x100 = Arc::new(AtomicI32::new(-6000));
        let active_expression = Arc::new(RwLock::new(None));
        let current_state = Arc::new(RwLock::new(PngTuberState::Idle));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let w_cfg = cfg.clone();
        let w_spr = sprites.clone();
        let w_db = mic_db_x100.clone();
        let w_expr = active_expression.clone();
        let w_st = current_state.clone();
        let w_stop = stop_flag.clone();

        let handle = thread::Builder::new()
            .name("kanso-pngtuber".to_string())
            .spawn(move || {
                run_pngtuber_loop(slot, w_cfg, w_spr, w_db, w_expr, w_st, w_stop);
            })?;

        info!("PNGTuber reactive avatar engine started");
        Ok(Self {
            cfg,
            sprites,
            mic_db_x100,
            active_expression,
            current_state,
            stop_flag,
            handle: Some(handle),
        })
    }

    pub fn config(&self) -> PngTuberConfig {
        self.cfg.read().clone()
    }

    pub fn set_config(&self, next: PngTuberConfig) {
        let next_bank = SpriteBank::from_config(&next);
        *self.sprites.write() = next_bank;
        *self.cfg.write() = next;
    }

    pub fn update_mic_db(&self, peak_db: f32) {
        self.mic_db_x100
            .store((peak_db * 100.0).round() as i32, Ordering::Relaxed);
    }

    pub fn trigger_expression(&self, name: &str) {
        *self.active_expression.write() =
            Some((name.to_string(), Instant::now() + Duration::from_secs(3)));
    }

    pub fn current_state(&self) -> PngTuberState {
        *self.current_state.read()
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for PngTuberService {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn evaluate_pngtuber_state(
    mic_db: f32,
    talk_thresh_db: f32,
    scream_thresh_db: f32,
    is_blinking: bool,
    has_expr: bool,
) -> PngTuberState {
    if has_expr {
        return PngTuberState::CustomExpression;
    }
    if mic_db >= scream_thresh_db {
        return PngTuberState::Scream;
    }
    let talking = mic_db >= talk_thresh_db;
    match (talking, is_blinking) {
        (false, false) => PngTuberState::Idle,
        (true, false) => PngTuberState::Talk,
        (false, true) => PngTuberState::Blink,
        (true, true) => PngTuberState::TalkBlink,
    }
}

fn run_pngtuber_loop(
    slot: LatestFrameSlot,
    cfg: Arc<RwLock<PngTuberConfig>>,
    sprites: Arc<RwLock<SpriteBank>>,
    mic_db_x100: Arc<AtomicI32>,
    active_expression: Arc<RwLock<Option<(String, Instant)>>>,
    current_state: Arc<RwLock<PngTuberState>>,
    stop: Arc<AtomicBool>,
) {
    let mut seq = 0u64;
    let mut bounce_pos = 0.0f32;
    let mut bounce_vel = 0.0f32;
    let mut was_talking = false;
    let started = Instant::now();
    let mut canvas = vec![0u8; (AVATAR_SIZE * AVATAR_SIZE * 4) as usize];

    while !stop.load(Ordering::Relaxed) {
        let cfg_snap = cfg.read().clone();
        let mic_db = mic_db_x100.load(Ordering::Relaxed) as f32 / 100.0;
        let talking = mic_db >= cfg_snap.talk_threshold_db;
        if talking && !was_talking {
            bounce_vel = -cfg_snap.bounce_px.clamp(0.0, 40.0) * 10.0;
        }
        was_talking = talking;

        // Critically-damped bounce spring physics.
        let dt = 1.0 / 30.0;
        let k = 180.0;
        let damp = 18.0;
        let accel = -k * bounce_pos - damp * bounce_vel;
        bounce_vel += accel * dt;
        bounce_pos = (bounce_pos + bounce_vel * dt).clamp(-36.0, 12.0);

        let period = cfg_snap.blink_interval_ms.max(800);
        let phase_ms = started.elapsed().as_millis() as u64 % period;
        let blinking = phase_ms >= period.saturating_sub(140);

        let expr_opt = {
            let mut ex = active_expression.write();
            if let Some((ref name, until)) = *ex {
                if Instant::now() < until {
                    Some(name.clone())
                } else {
                    *ex = None;
                    None
                }
            } else {
                None
            }
        };

        let state = evaluate_pngtuber_state(
            mic_db,
            cfg_snap.talk_threshold_db,
            cfg_snap.scream_threshold_db,
            blinking,
            expr_opt.is_some(),
        );
        *current_state.write() = state;

        let bank = sprites.read();
        let src = bank.sprite_for(state, expr_opt.as_deref().unwrap_or(""));
        shift_rgba_vertical(src, &mut canvas, AVATAR_SIZE, AVATAR_SIZE, bounce_pos.round() as i32);

        seq += 1;
        slot.store(CapturedFrame {
            width: AVATAR_SIZE,
            height: AVATAR_SIZE,
            rgba: canvas.clone(),
            seq,
        });

        thread::sleep(Duration::from_millis(33));
    }
}

pub fn shift_rgba_vertical(src: &[u8], dst: &mut [u8], w: u32, h: u32, dy: i32) {
    dst.fill(0);
    let row_bytes = (w * 4) as usize;
    for y in 0..h as i32 {
        let src_y = y - dy;
        if src_y >= 0 && src_y < h as i32 {
            let s_off = (src_y as usize) * row_bytes;
            let d_off = (y as usize) * row_bytes;
            dst[d_off..d_off + row_bytes].copy_from_slice(&src[s_off..s_off + row_bytes]);
        }
    }
}

fn load_scaled_sprite(path: &str) -> Option<Vec<u8>> {
    let p = Path::new(path.trim());
    if path.trim().is_empty() || !p.exists() {
        return None;
    }
    let bytes = fs::read(p).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let resized = image::imageops::resize(
        &img,
        AVATAR_SIZE,
        AVATAR_SIZE,
        image::imageops::FilterType::CatmullRom,
    );
    Some(resized.into_raw())
}

/// Clean procedural transparent mascot avatar so PNGTuber works immediately before user supplies PNGs.
fn render_procedural_mascot(talk: bool, blink: bool, scream: bool) -> Vec<u8> {
    let mut out = vec![0u8; (AVATAR_SIZE * AVATAR_SIZE * 4) as usize];
    let cx = AVATAR_SIZE as f32 * 0.5;
    let cy = AVATAR_SIZE as f32 * 0.54;
    let r = AVATAR_SIZE as f32 * 0.34;
    let body_col = if scream {
        [244u8, 63, 94, 255]
    } else if talk {
        [34u8, 211, 238, 255]
    } else {
        [99u8, 102, 241, 255]
    };

    for y in 0..AVATAR_SIZE {
        for x in 0..AVATAR_SIZE {
            let fx = x as f32;
            let fy = y as f32;
            let dx = fx - cx;
            let dy = fy - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * AVATAR_SIZE + x) * 4) as usize;

            // Stylized cat ears + round head.
            let left_ear = fx > cx - r * 0.85 && fx < cx - r * 0.25 && fy > cy - r * 1.28 && fy < cy - r * 0.5;
            let right_ear = fx > cx + r * 0.25 && fx < cx + r * 0.85 && fy > cy - r * 1.28 && fy < cy - r * 0.5;
            if dist <= r || left_ear || right_ear {
                out[idx] = body_col[0];
                out[idx + 1] = body_col[1];
                out[idx + 2] = body_col[2];
                out[idx + 3] = 255;
            }
            if dist <= r * 0.88 {
                out[idx] = 17;
                out[idx + 1] = 24;
                out[idx + 2] = 39;
                out[idx + 3] = 255;

                // Eyes
                let ey = cy - r * 0.14;
                let lx = cx - r * 0.34;
                let rx = cx + r * 0.34;
                let l_eye = if blink {
                    (fx - lx).abs() < 20.0 && (fy - ey).abs() < 3.5
                } else {
                    (fx - lx).powi(2) + (fy - ey).powi(2) < 15.0 * 15.0
                };
                let r_eye = if blink {
                    (fx - rx).abs() < 20.0 && (fy - ey).abs() < 3.5
                } else {
                    (fx - rx).powi(2) + (fy - ey).powi(2) < 15.0 * 15.0
                };
                if l_eye || r_eye {
                    out[idx] = 241;
                    out[idx + 1] = 245;
                    out[idx + 2] = 249;
                    out[idx + 3] = 255;
                }

                // Mouth
                let my = cy + r * 0.28;
                let mouth_h = if scream {
                    24.0
                } else if talk {
                    14.0
                } else {
                    3.0
                };
                if (fx - cx).abs() < 24.0 && (fy - my).abs() < mouth_h {
                    out[idx] = 244;
                    out[idx + 1] = 114;
                    out[idx + 2] = 182;
                    out[idx + 3] = 255;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pngtuber_state_transitions_bounce_and_transparent_alpha() {
        assert_eq!(
            evaluate_pngtuber_state(-50.0, -35.0, -10.0, false, false),
            PngTuberState::Idle
        );
        assert_eq!(
            evaluate_pngtuber_state(-22.0, -35.0, -10.0, false, false),
            PngTuberState::Talk
        );
        assert_eq!(
            evaluate_pngtuber_state(-22.0, -35.0, -10.0, true, false),
            PngTuberState::TalkBlink
        );
        assert_eq!(
            evaluate_pngtuber_state(-5.0, -35.0, -10.0, false, false),
            PngTuberState::Scream
        );
        assert_eq!(
            evaluate_pngtuber_state(-50.0, -35.0, -10.0, false, true),
            PngTuberState::CustomExpression
        );

        let slot = LatestFrameSlot::new();
        let svc = PngTuberService::start(PngTuberConfig::default(), slot.clone())
            .expect("start pngtuber");
        svc.update_mic_db(-18.0);
        thread::sleep(Duration::from_millis(90));
        let frame = slot.latest().expect("frame generated");
        assert_eq!((frame.width, frame.height), (AVATAR_SIZE, AVATAR_SIZE));
        assert_eq!(frame.rgba[3], 0, "Top-left corner must stay transparent (alpha=0)");
        let center_idx = (((AVATAR_SIZE / 2) * AVATAR_SIZE + (AVATAR_SIZE / 2)) * 4) as usize;
        assert_eq!(frame.rgba[center_idx + 3], 255, "Center avatar must be opaque");
        assert_eq!(svc.current_state(), PngTuberState::Talk);
    }
}
