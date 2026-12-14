use std::collections::VecDeque;
use std::f32::consts::TAU;

use core_types::{linear_to_db, AudioDspConfig};
use nnnoiseless::DenoiseState;

const SAMPLE_RATE: f32 = 48_000.0;
const CHUNK_FRAMES: usize = DenoiseState::FRAME_SIZE; // 480 frames = 10 ms at 48 kHz

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

#[derive(Clone)]
struct StereoBiquad {
    coeffs: BiquadCoeffs,
    x1: [f32; 2],
    x2: [f32; 2],
    y1: [f32; 2],
    y2: [f32; 2],
    last_gain_db: f32,
}

impl StereoBiquad {
    fn new() -> Self {
        Self {
            coeffs: BiquadCoeffs::default(),
            x1: [0.0; 2],
            x2: [0.0; 2],
            y1: [0.0; 2],
            y2: [0.0; 2],
            last_gain_db: 0.0,
        }
    }

    fn update_low_shelf(&mut self, freq_hz: f32, gain_db: f32) {
        if (self.last_gain_db - gain_db).abs() < 0.05 {
            return;
        }
        self.last_gain_db = gain_db;
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = TAU * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 * 0.5 * 2.0f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.coeffs = BiquadCoeffs {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        };
    }

    fn update_peaking(&mut self, freq_hz: f32, q: f32, gain_db: f32) {
        if (self.last_gain_db - gain_db).abs() < 0.05 {
            return;
        }
        self.last_gain_db = gain_db;
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = TAU * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.coeffs = BiquadCoeffs {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        };
    }

    fn update_high_shelf(&mut self, freq_hz: f32, gain_db: f32) {
        if (self.last_gain_db - gain_db).abs() < 0.05 {
            return;
        }
        self.last_gain_db = gain_db;
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = TAU * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 * 0.5 * 2.0f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.coeffs = BiquadCoeffs {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        };
    }

    #[inline]
    fn process_sample(&mut self, ch: usize, x: f32) -> f32 {
        let y = self.coeffs.b0 * x + self.coeffs.b1 * self.x1[ch] + self.coeffs.b2 * self.x2[ch]
            - self.coeffs.a1 * self.y1[ch]
            - self.coeffs.a2 * self.y2[ch];
        self.x2[ch] = self.x1[ch];
        self.x1[ch] = x;
        self.y2[ch] = self.y1[ch];
        self.y1[ch] = y;
        y
    }

    fn update_bandpass(&mut self, freq_hz: f32, q: f32) {
        if (self.last_gain_db - freq_hz).abs() < 1.0 {
            return;
        }
        self.last_gain_db = freq_hz;
        let w0 = TAU * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        self.coeffs = BiquadCoeffs {
            b0: alpha / a0,
            b1: 0.0,
            b2: -alpha / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
        };
    }
}

/// Sidechain 6.5 kHz sibilance detector + gentle high-frequency ducking De-Esser.
#[derive(Clone)]
struct StereoDeEsser {
    detector_bp: StereoBiquad,
    duck_hs: StereoBiquad,
    env: f32,
}

impl StereoDeEsser {
    fn new() -> Self {
        let mut detector_bp = StereoBiquad::new();
        detector_bp.update_bandpass(6500.0, 1.8);
        Self {
            detector_bp,
            duck_hs: StereoBiquad::new(),
            env: 0.0,
        }
    }

    fn process(&mut self, samples: &mut [f32], frames: usize, thresh_db: f32, amount: f32) {
        let thresh_lin = 10.0f32.powf(thresh_db.clamp(-45.0, -4.0) / 20.0);
        let amt = amount.clamp(0.0, 1.0);
        for f in 0..frames {
            let l = samples[f * 2];
            let r = samples[f * 2 + 1];
            let sl = self.detector_bp.process_sample(0, l).abs();
            let sr = self.detector_bp.process_sample(1, r).abs();
            let sib = sl.max(sr);
            let coeff = if sib > self.env { 0.12 } else { 0.01 };
            self.env += (sib - self.env) * coeff;
            let reduction = if self.env > thresh_lin && thresh_lin > 1e-5 {
                let ratio = (self.env / thresh_lin).min(4.0) - 1.0;
                (-ratio * 6.0 * amt).clamp(-12.0, 0.0)
            } else {
                0.0
            };
            if reduction < -0.1 {
                self.duck_hs.update_high_shelf(5500.0, reduction);
                samples[f * 2] = self.duck_hs.process_sample(0, l);
                samples[f * 2 + 1] = self.duck_hs.process_sample(1, r);
            }
        }
    }
}

/// Pure Rust Dual-Tap Hann-Windowed Fractional Pitch Shifter (`-12..+12` semitones).
#[derive(Clone)]
struct DualTapPitchShifter {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    phase: f32,
}

impl DualTapPitchShifter {
    const WIN_SIZE: usize = 2048;

    fn new() -> Self {
        Self {
            buf_l: vec![0.0; Self::WIN_SIZE],
            buf_r: vec![0.0; Self::WIN_SIZE],
            write_pos: 0,
            phase: 0.0,
        }
    }

    fn read_frac(buf: &[f32], pos: f32) -> f32 {
        let n = buf.len() as f32;
        let wrapped = ((pos % n) + n) % n;
        let idx0 = wrapped.floor() as usize % buf.len();
        let idx1 = (idx0 + 1) % buf.len();
        let frac = wrapped - wrapped.floor();
        buf[idx0] * (1.0 - frac) + buf[idx1] * frac
    }

    fn process(&mut self, samples: &mut [f32], frames: usize, semitones: f32) {
        let ratio = 2.0f32.powf(semitones.clamp(-12.0, 12.0) / 12.0);
        let rate_delta = (1.0 - ratio) / (Self::WIN_SIZE as f32 * 0.5);
        let n = Self::WIN_SIZE as f32;
        for f in 0..frames {
            self.buf_l[self.write_pos] = samples[f * 2];
            self.buf_r[self.write_pos] = samples[f * 2 + 1];

            let p0 = self.phase;
            let p1 = (self.phase + 0.5).fract();
            let d0 = p0 * (n * 0.5);
            let d1 = p1 * (n * 0.5);
            let w0 = 0.5 - 0.5 * (TAU * p0).cos();
            let w1 = 0.5 - 0.5 * (TAU * p1).cos();

            let wp = self.write_pos as f32;
            let out_l = Self::read_frac(&self.buf_l, wp - d0) * w0
                + Self::read_frac(&self.buf_l, wp - d1) * w1;
            let out_r = Self::read_frac(&self.buf_r, wp - d0) * w0
                + Self::read_frac(&self.buf_r, wp - d1) * w1;

            samples[f * 2] = out_l;
            samples[f * 2 + 1] = out_r;

            self.write_pos = (self.write_pos + 1) % Self::WIN_SIZE;
            self.phase = (self.phase + rate_delta).rem_euclid(1.0);
        }
    }
}

/// Applies 1-click Pro Audio presets (`Neutral`, `Broadcast Radio`, `Podcast Warm`, `VTuber Crisp`, `Anti-Keyboard`).
pub fn apply_audio_enhance_preset(cfg: &mut AudioDspConfig, preset: &str) {
    cfg.enhance.preset = preset.to_string();
    match preset {
        "Broadcast Radio" => {
            cfg.noise_suppression = true;
            cfg.noise_gate_enabled = true;
            cfg.noise_gate_threshold_db = -42.0;
            cfg.eq_low_db = 3.5;
            cfg.eq_mid_db = 1.5;
            cfg.eq_high_db = 3.0;
            cfg.compressor_enabled = true;
            cfg.compressor_threshold_db = -18.0;
            cfg.compressor_ratio = 4.5;
            cfg.limiter_enabled = true;
            cfg.enhance.deesser_enabled = true;
        }
        "Podcast Warm" => {
            cfg.noise_suppression = true;
            cfg.noise_gate_enabled = true;
            cfg.noise_gate_threshold_db = -45.0;
            cfg.eq_low_db = 4.0;
            cfg.eq_mid_db = -1.0;
            cfg.eq_high_db = 1.5;
            cfg.compressor_enabled = true;
            cfg.compressor_threshold_db = -20.0;
            cfg.compressor_ratio = 3.2;
            cfg.limiter_enabled = true;
            cfg.enhance.deesser_enabled = true;
        }
        "VTuber Crisp" => {
            cfg.noise_suppression = true;
            cfg.noise_gate_enabled = true;
            cfg.noise_gate_threshold_db = -44.0;
            cfg.eq_low_db = -1.5;
            cfg.eq_mid_db = 2.0;
            cfg.eq_high_db = 4.0;
            cfg.compressor_enabled = true;
            cfg.compressor_threshold_db = -16.0;
            cfg.compressor_ratio = 4.0;
            cfg.limiter_enabled = true;
            cfg.enhance.deesser_enabled = true;
        }
        "Anti-Keyboard" => {
            cfg.noise_suppression = true;
            cfg.noise_gate_enabled = true;
            cfg.noise_gate_threshold_db = -36.0;
            cfg.eq_low_db = -3.0;
            cfg.eq_mid_db = 1.0;
            cfg.eq_high_db = -1.5;
            cfg.compressor_enabled = true;
            cfg.compressor_threshold_db = -18.0;
            cfg.compressor_ratio = 4.0;
            cfg.limiter_enabled = true;
        }
        _ => {
            cfg.eq_low_db = 0.0;
            cfg.eq_mid_db = 0.0;
            cfg.eq_high_db = 0.0;
            cfg.enhance.deesser_enabled = false;
            cfg.enhance.pitch_semitones = 0.0;
        }
    }
}

/// Estimates ambient noise floor in dBFS from captured PCM buffer to calibrate Noise Gate.
pub fn estimate_noise_floor_db(samples_interleaved: &[f32]) -> f32 {
    if samples_interleaved.is_empty() {
        return -50.0;
    }
    let rms = (samples_interleaved.iter().map(|s| s * s).sum::<f32>()
        / samples_interleaved.len() as f32)
        .sqrt();
    (linear_to_db(rms) + 6.0).clamp(-55.0, -20.0)
}

/// Real-time 48 kHz stereo DSP broadcast processor:
/// Sync Offset Delay -> AI Noise Suppression (RNNoise) -> Noise Gate -> 3-Band EQ -> Compressor -> Limiter.
pub struct ChannelDspProcessor {
    rnnoise_l: Box<DenoiseState<'static>>,
    rnnoise_r: Box<DenoiseState<'static>>,
    rn_in_l: [f32; CHUNK_FRAMES],
    rn_in_r: [f32; CHUNK_FRAMES],
    rn_out_l: [f32; CHUNK_FRAMES],
    rn_out_r: [f32; CHUNK_FRAMES],
    eq_low: StereoBiquad,
    eq_mid: StereoBiquad,
    eq_high: StereoBiquad,
    delay_ring: VecDeque<f32>,
    gate_gain: f32,
    comp_env: f32,
    limiter_env: f32,
    de_esser: StereoDeEsser,
    pitch_shifter: DualTapPitchShifter,
}

impl Default for ChannelDspProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl ChannelDspProcessor {
    pub fn new() -> Self {
        Self {
            rnnoise_l: DenoiseState::new(),
            rnnoise_r: DenoiseState::new(),
            rn_in_l: [0.0; CHUNK_FRAMES],
            rn_in_r: [0.0; CHUNK_FRAMES],
            rn_out_l: [0.0; CHUNK_FRAMES],
            rn_out_r: [0.0; CHUNK_FRAMES],
            eq_low: StereoBiquad::new(),
            eq_mid: StereoBiquad::new(),
            eq_high: StereoBiquad::new(),
            delay_ring: VecDeque::new(),
            gate_gain: 1.0,
            comp_env: 0.0,
            limiter_env: 0.0,
            de_esser: StereoDeEsser::new(),
            pitch_shifter: DualTapPitchShifter::new(),
        }
    }

    /// Processes an interleaved 48 kHz stereo `f32` buffer (`960` samples = 10 ms) in place.
    /// Returns `(vad_speech_prob, gain_reduction_db)`.
    pub fn process_chunk(&mut self, samples: &mut [f32], cfg: &AudioDspConfig) -> (f32, f32) {
        let frames = (samples.len() / 2).min(CHUNK_FRAMES);
        if frames == 0 {
            return (0.0, 0.0);
        }

        // 1. Positive Sync Offset (ms delay ring)
        let delay_samples = if cfg.sync_offset_ms > 0 {
            (cfg.sync_offset_ms.clamp(0, 500) as usize) * 48 * 2
        } else {
            0
        };
        if delay_samples > 0 {
            for s in samples.iter_mut() {
                self.delay_ring.push_back(*s);
                *s = if self.delay_ring.len() > delay_samples {
                    self.delay_ring.pop_front().unwrap_or(0.0)
                } else {
                    0.0
                };
            }
        } else if !self.delay_ring.is_empty() {
            self.delay_ring.clear();
        }

        // 2. AI Noise Suppression via Pure Rust RNNoise (`nnnoiseless`)
        let mut vad_prob = 0.0f32;
        if cfg.noise_suppression && frames == CHUNK_FRAMES {
            for i in 0..CHUNK_FRAMES {
                self.rn_in_l[i] = samples[i * 2] * 32767.0;
                self.rn_in_r[i] = samples[i * 2 + 1] * 32767.0;
            }
            let vad_l = self.rnnoise_l.process_frame(&mut self.rn_out_l, &self.rn_in_l);
            let vad_r = self.rnnoise_r.process_frame(&mut self.rn_out_r, &self.rn_in_r);
            vad_prob = (vad_l + vad_r) * 0.5;
            for i in 0..CHUNK_FRAMES {
                samples[i * 2] = self.rn_out_l[i] / 32767.0;
                samples[i * 2 + 1] = self.rn_out_r[i] / 32767.0;
            }
        }

        // 3. Noise Gate
        if cfg.noise_gate_enabled {
            let peak = samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
            let level_db = linear_to_db(peak);
            let target = if level_db >= cfg.noise_gate_threshold_db {
                1.0
            } else {
                0.001
            };
            let coeff = if target > self.gate_gain { 0.35 } else { 0.08 };
            self.gate_gain += (target - self.gate_gain) * coeff;
            for s in samples.iter_mut() {
                *s *= self.gate_gain;
            }
        }

        // 4. 3-Band EQ (Low 120 Hz, Mid 1 kHz, High 6 kHz)
        let use_low = cfg.eq_low_db.abs() > 0.05;
        let use_mid = cfg.eq_mid_db.abs() > 0.05;
        let use_high = cfg.eq_high_db.abs() > 0.05;
        if use_low {
            self.eq_low.update_low_shelf(120.0, cfg.eq_low_db.clamp(-12.0, 12.0));
        }
        if use_mid {
            self.eq_mid
                .update_peaking(1000.0, 1.0, cfg.eq_mid_db.clamp(-12.0, 12.0));
        }
        if use_high {
            self.eq_high
                .update_high_shelf(6000.0, cfg.eq_high_db.clamp(-12.0, 12.0));
        }
        if use_low || use_mid || use_high {
            for f in 0..frames {
                let mut l = samples[f * 2];
                let mut r = samples[f * 2 + 1];
                if use_low {
                    l = self.eq_low.process_sample(0, l);
                    r = self.eq_low.process_sample(1, r);
                }
                if use_mid {
                    l = self.eq_mid.process_sample(0, l);
                    r = self.eq_mid.process_sample(1, r);
                }
                if use_high {
                    l = self.eq_high.process_sample(0, l);
                    r = self.eq_high.process_sample(1, r);
                }
                samples[f * 2] = l;
                samples[f * 2 + 1] = r;
            }
        }

        // 5. Compressor
        let mut max_gr_db = 0.0f32;
        if cfg.compressor_enabled {
            let thresh_db = cfg.compressor_threshold_db.clamp(-48.0, -1.0);
            let ratio = cfg.compressor_ratio.max(1.0);
            let att = 1.0 - (-1.0 / (0.010 * SAMPLE_RATE)).exp();
            let rel = 1.0 - (-1.0 / (0.100 * SAMPLE_RATE)).exp();

            for f in 0..frames {
                let l = samples[f * 2];
                let r = samples[f * 2 + 1];
                let level = l.abs().max(r.abs());
                let c = if level > self.comp_env { att } else { rel };
                self.comp_env += (level - self.comp_env) * c;
                let env_db = linear_to_db(self.comp_env);
                if env_db > thresh_db {
                    let over = env_db - thresh_db;
                    let gain_red_db = over * (1.0 - 1.0 / ratio);
                    max_gr_db = max_gr_db.max(gain_red_db);
                    let gain = 10.0f32.powf(-gain_red_db / 20.0);
                    samples[f * 2] = l * gain;
                    samples[f * 2 + 1] = r * gain;
                }
            }
        }

        // 6. Optional De-Esser & Pure Rust Pitch Shifter (`mod.audio-enhance`)
        if cfg.enhance.deesser_enabled {
            self.de_esser.process(
                samples,
                frames,
                cfg.enhance.deesser_threshold_db,
                cfg.enhance.deesser_amount,
            );
        }
        if cfg.enhance.pitch_semitones.abs() > 0.05 {
            self.pitch_shifter
                .process(samples, frames, cfg.enhance.pitch_semitones);
        }

        // 7. Hard Broadcast Limiter
        if cfg.limiter_enabled {
            let ceiling = 10.0f32.powf(cfg.limiter_ceiling_db.clamp(-12.0, -0.1) / 20.0);
            for s in samples.iter_mut() {
                let abs = s.abs();
                if abs > ceiling {
                    *s = s.signum() * ceiling;
                }
                self.limiter_env = (self.limiter_env * 0.95).max(abs);
            }
        }

        (vad_prob, max_gr_db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(slice: &[f32]) -> f32 {
        (slice.iter().map(|s| s * s).sum::<f32>() / slice.len().max(1) as f32).sqrt()
    }

    #[test]
    fn rnnoise_suppresses_stationary_hiss() {
        let mut proc = ChannelDspProcessor::new();
        let cfg = AudioDspConfig {
            noise_suppression: true,
            limiter_enabled: false,
            ..Default::default()
        };

        // Stationary fan/mic hiss (~1.0s adaptation window for RNNoise recurrent state)
        let mut seed = 123456789u32;
        let mut initial_rms = 0.0;
        let mut final_rms = 0.0;

        for round in 0..100 {
            let mut chunk = vec![0.0f32; CHUNK_FRAMES * 2];
            for s in chunk.iter_mut() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = ((seed >> 16) as f32 / 32768.0) - 1.0;
                *s = n * 0.025;
            }
            if round == 5 {
                initial_rms = rms(&chunk);
            }
            proc.process_chunk(&mut chunk, &cfg);
            if round == 99 {
                final_rms = rms(&chunk);
            }
        }

        assert!(
            final_rms < initial_rms * 0.55,
            "Expected RNNoise to attenuate stationary hiss: before={initial_rms}, after={final_rms}"
        );
    }

    #[test]
    fn noise_gate_compressor_and_limiter_behave_accurately() {
        let mut proc = ChannelDspProcessor::new();

        // Noise gate on -55 dB signal with -40 dB threshold
        let mut quiet = vec![0.0018f32; CHUNK_FRAMES * 2];
        let gate_cfg = AudioDspConfig {
            noise_gate_enabled: true,
            noise_gate_threshold_db: -40.0,
            limiter_enabled: false,
            ..Default::default()
        };
        for _ in 0..25 {
            quiet.fill(0.0018);
            proc.process_chunk(&mut quiet, &gate_cfg);
        }
        assert!(rms(&quiet) < 0.0005, "Expected gate to silence signal: {}", rms(&quiet));

        // Compressor + Limiter on hot 0.9 amplitude tone
        let mut proc2 = ChannelDspProcessor::new();
        let comp_cfg = AudioDspConfig {
            compressor_enabled: true,
            compressor_threshold_db: -18.0,
            compressor_ratio: 4.0,
            limiter_enabled: true,
            limiter_ceiling_db: -3.0,
            ..Default::default()
        };
        let ceiling_lin = 10.0f32.powf(-3.0 / 20.0);
        let mut hot = vec![0.9f32; CHUNK_FRAMES * 2];
        let (_, gr_db) = proc2.process_chunk(&mut hot, &comp_cfg);
        assert!(gr_db > 1.0, "Expected compressor gain reduction > 1 dB, got {gr_db}");
        let peak = hot.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak <= ceiling_lin + 1e-4,
            "Limiter exceeded ceiling {ceiling_lin}: got {peak}"
        );
    }

    #[test]
    fn sync_offset_delays_impulse_exact_samples() {
        let mut proc = ChannelDspProcessor::new();
        let cfg = AudioDspConfig {
            sync_offset_ms: 10, // 10 ms at 48kHz = 480 frames = full 1-chunk delay
            limiter_enabled: false,
            ..Default::default()
        };

        let mut chunk1 = vec![0.0f32; CHUNK_FRAMES * 2];
        chunk1[0] = 0.75;
        chunk1[1] = 0.75;
        proc.process_chunk(&mut chunk1, &cfg);
        assert_eq!(chunk1[0], 0.0, "First chunk must output zero while buffering 10ms delay");

        let mut chunk2 = vec![0.0f32; CHUNK_FRAMES * 2];
        proc.process_chunk(&mut chunk2, &cfg);
        assert!(
            (chunk2[0] - 0.75).abs() < 1e-5,
            "Delayed impulse should arrive in chunk 2 sample 0, got {}",
            chunk2[0]
        );
    }

    #[test]
    fn deesser_attenuates_high_sibilant_tone_and_pitch_shifter_runs() {
        let mut proc = ChannelDspProcessor::new();
        let mut cfg = AudioDspConfig::default();
        cfg.limiter_enabled = false;
        cfg.enhance.deesser_enabled = true;
        cfg.enhance.deesser_threshold_db = -30.0;
        cfg.enhance.deesser_amount = 0.9;

        let mut in_rms = 0.0f32;
        let mut out_rms = 0.0f32;
        let mut sample_idx = 0usize;
        for round in 0..16 {
            let mut chunk = vec![0.0f32; CHUNK_FRAMES * 2];
            for f in 0..CHUNK_FRAMES {
                let t = sample_idx as f32 / SAMPLE_RATE;
                let s = 0.4 * (TAU * 6500.0 * t).sin();
                chunk[f * 2] = s;
                chunk[f * 2 + 1] = s;
                sample_idx += 1;
            }
            if round == 15 {
                in_rms = rms(&chunk);
            }
            proc.process_chunk(&mut chunk, &cfg);
            if round == 15 {
                out_rms = rms(&chunk);
            }
        }
        assert!(
            out_rms < in_rms * 0.88,
            "Expected De-Esser attenuation on 6.5 kHz tone: before={in_rms}, after={out_rms}"
        );

        let mut pitch_cfg = AudioDspConfig::default();
        apply_audio_enhance_preset(&mut pitch_cfg, "Broadcast Radio");
        pitch_cfg.enhance.pitch_semitones = 4.0;
        let mut pitch_proc = ChannelDspProcessor::new();
        for round in 0..10 {
            let mut chunk = vec![0.0f32; CHUNK_FRAMES * 2];
            for f in 0..CHUNK_FRAMES {
                let t = (round * CHUNK_FRAMES + f) as f32 / SAMPLE_RATE;
                let s = 0.25 * (TAU * 220.0 * t).sin();
                chunk[f * 2] = s;
                chunk[f * 2 + 1] = s;
            }
            pitch_proc.process_chunk(&mut chunk, &pitch_cfg);
            assert!(chunk.iter().all(|s| s.is_finite()));
            if round > 5 {
                assert!(rms(&chunk) > 0.05);
            }
        }
    }
}
