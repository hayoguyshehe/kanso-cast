use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use core_types::hide_console_window;
use encoder_output::find_ffmpeg;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const SAMPLE_RATE: f32 = 48_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundPad {
    pub id: String,
    pub label: String,
    pub color: [u8; 3],
    pub builtin_kind: String,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default = "default_pad_vol")]
    pub volume: f32,
}

fn default_pad_vol() -> f32 {
    0.85
}

pub fn default_sound_pads() -> Vec<SoundPad> {
    vec![
        SoundPad {
            id: "airhorn".to_string(),
            label: "Airhorn".to_string(),
            color: [244, 63, 94],
            builtin_kind: "airhorn".to_string(),
            file_path: None,
            volume: 0.75,
        },
        SoundPad {
            id: "chime".to_string(),
            label: "Stream Chime".to_string(),
            color: [34, 211, 238],
            builtin_kind: "chime".to_string(),
            file_path: None,
            volume: 0.85,
        },
        SoundPad {
            id: "rimshot".to_string(),
            label: "Ba-Dum-Tss".to_string(),
            color: [251, 191, 36],
            builtin_kind: "rimshot".to_string(),
            file_path: None,
            volume: 0.80,
        },
        SoundPad {
            id: "victory".to_string(),
            label: "Victory Fanfare".to_string(),
            color: [52, 211, 153],
            builtin_kind: "victory".to_string(),
            file_path: None,
            volume: 0.85,
        },
        SoundPad {
            id: "applause".to_string(),
            label: "Pop Cheer".to_string(),
            color: [99, 102, 241],
            builtin_kind: "applause".to_string(),
            file_path: None,
            volume: 0.80,
        },
        SoundPad {
            id: "buzz".to_string(),
            label: "Fail Buzzer".to_string(),
            color: [239, 68, 68],
            builtin_kind: "buzz".to_string(),
            file_path: None,
            volume: 0.75,
        },
    ]
}

/// Zero-bloat Soundboard & Offline Windows SAPI TTS Manager.
/// Performs zero background threads; generates/decodes PCM only on button trigger.
pub struct SoundboardTtsService {
    pads_path: PathBuf,
    pads: Mutex<Vec<SoundPad>>,
}

impl SoundboardTtsService {
    pub fn new(module_dir: PathBuf) -> Self {
        let pads_path = module_dir.join("sound_pads.json");
        let pads = fs::read_to_string(&pads_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<SoundPad>>(&s).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(default_sound_pads);
        Self {
            pads_path,
            pads: Mutex::new(pads),
        }
    }

    pub fn pads(&self) -> Vec<SoundPad> {
        self.pads.lock().clone()
    }

    pub fn upsert_pad(&self, pad: SoundPad) {
        {
            let mut guard = self.pads.lock();
            if let Some(pos) = guard.iter().position(|p| p.id == pad.id) {
                guard[pos] = pad;
            } else {
                guard.push(pad);
            }
            self.persist(&guard);
        }
    }

    pub fn render_pad_pcm(&self, pad_id: &str) -> Result<(Vec<f32>, f32)> {
        let pad = self
            .pads
            .lock()
            .iter()
            .find(|p| p.id == pad_id)
            .cloned()
            .ok_or_else(|| anyhow!("Sound pad '{pad_id}' not found"))?;
        if let Some(ref path_str) = pad.file_path {
            let p = Path::new(path_str.trim());
            if p.exists() {
                let pcm = decode_audio_file_to_48k_stereo(p)?;
                return Ok((pcm, pad.volume));
            }
        }
        Ok((synthesize_builtin_pad_48k_stereo(&pad.builtin_kind), pad.volume))
    }

    fn persist(&self, pads: &[SoundPad]) {
        if let Some(parent) = self.pads_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(pads) {
            let _ = fs::write(&self.pads_path, json);
        }
    }
}

/// Synthesizes crisp procedural 48 kHz stereo PCM for built-in broadcast soundboard effects.
pub fn synthesize_builtin_pad_48k_stereo(kind: &str) -> Vec<f32> {
    let dur_secs = match kind {
        "victory" => 0.85,
        "airhorn" => 0.75,
        "applause" => 0.90,
        _ => 0.55,
    };
    let frames = (SAMPLE_RATE * dur_secs) as usize;
    let mut out = Vec::with_capacity(frames * 2);

    for f in 0..frames {
        let t = f as f32 / SAMPLE_RATE;
        let u = t / dur_secs;
        let env = (t * 45.0).min(1.0) * (1.0 - u).powf(0.75);
        let sample = match kind {
            "airhorn" => {
                // Triple brassy horn harmonics with snappy envelope
                let f1 = (TAU * 392.0 * t).sin() + 0.5 * (TAU * 784.0 * t).sin();
                let f2 = (TAU * 466.16 * t).sin();
                let burst = if (t > 0.14 && t < 0.18) || (t > 0.30 && t < 0.34) {
                    0.25
                } else {
                    1.0
                };
                ((f1 * 0.45 + f2 * 0.45).tanh() * 0.45) * env * burst
            }
            "victory" => {
                let freq = if u < 0.25 {
                    523.25
                } else if u < 0.50 {
                    659.25
                } else if u < 0.72 {
                    783.99
                } else {
                    1046.5
                };
                ((TAU * freq * t).sin() * 0.35 + (TAU * freq * 1.5 * t).sin() * 0.15) * env
            }
            "rimshot" => {
                let freq = if u < 0.3 { 220.0 } else if u < 0.6 { 280.0 } else { 880.0 };
                let s = (TAU * freq * t).sin() * 0.35 + ((f * 7919) % 100) as f32 * 0.002;
                s * env
            }
            "buzz" => {
                let sq = if (TAU * 110.0 * t).sin() >= 0.0 { 1.0 } else { -1.0 };
                let sq2 = if (TAU * 116.5 * t).sin() >= 0.0 { 1.0 } else { -1.0 };
                (sq + sq2) * 0.16 * env
            }
            "applause" => {
                let mut h = (f as u32).wrapping_mul(1664525).wrapping_add(1013904223);
                h ^= h >> 13;
                let n = ((h & 0xFFFF) as f32 / 32768.0) - 1.0;
                let clap = (TAU * 14.0 * t).sin() * 0.5 + 0.5;
                n * 0.28 * clap * env
            }
            _ => {
                // "chime" C6 + E6 sparkle
                ((TAU * 1046.5 * t).sin() * 0.25 + (TAU * 1318.5 * t).sin() * 0.20) * env
            }
        };
        out.push(sample.clamp(-0.9, 0.9));
        out.push(sample.clamp(-0.9, 0.9));
    }
    out
}

/// Decodes an external audio file (`.wav`, `.mp3`, `.ogg`, `.flac`) into 48 kHz stereo `f32` PCM via FFmpeg.
pub fn decode_audio_file_to_48k_stereo(path: &Path) -> Result<Vec<f32>> {
    if !path.exists() {
        anyhow::bail!("Audio file not found: {:?}", path);
    }
    let ffmpeg = find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg binary not found"))?;
    let mut cmd = Command::new(&ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        &path.to_string_lossy(),
        "-t",
        "15",
        "-f",
        "f32le",
        "-acodec",
        "pcm_f32le",
        "-ac",
        "2",
        "-ar",
        "48000",
        "pipe:1",
    ]);
    hide_console_window(&mut cmd);
    let out = cmd.output().context("decode audio clip with ffmpeg")?;
    if !out.status.success() {
        anyhow::bail!(
            "Failed decoding audio '{}': {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let count = out.stdout.len() / 4;
    let mut pcm = Vec::with_capacity(count);
    for chunk in out.stdout.chunks_exact(4) {
        pcm.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(pcm)
}

/// Parses standard uncompressed PCM16 or IEEE float32 WAV bytes and normalizes to 48 kHz stereo `f32`.
pub fn parse_pcm_wav_to_48k_stereo(wav: &[u8]) -> Result<Vec<f32>> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        anyhow::bail!("Not a valid RIFF/WAVE header");
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 22050u32;
    let mut bits_per_sample = 16u16;
    let mut raw_data: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let size = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]])
            as usize;
        pos += 8;
        let end = (pos + size).min(wav.len());
        if id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([wav[pos], wav[pos + 1]]);
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]).max(1);
            sample_rate = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]).max(8000);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
        } else if id == b"data" {
            raw_data = Some(&wav[pos..end]);
            break;
        }
        pos = end + (size % 2);
    }

    let data = raw_data.ok_or_else(|| anyhow!("Missing WAV data chunk"))?;
    let mono_or_stereo: Vec<f32> = match (audio_format, bits_per_sample) {
        (1, 16) => data
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
        (3, 32) => data
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
        _ => anyhow::bail!("Unsupported WAV format ({audio_format}, {bits_per_sample}-bit)"),
    };

    let ch = channels as usize;
    let src_frames = mono_or_stereo.len() / ch;
    if src_frames == 0 {
        return Ok(Vec::new());
    }
    let out_frames =
        ((src_frames as u64 * 48_000) / u64::from(sample_rate)).max(1) as usize;
    let step = sample_rate as f64 / 48_000.0;
    let mut out = Vec::with_capacity(out_frames * 2);
    for i in 0..out_frames {
        let p = i as f64 * step;
        let idx0 = (p.floor() as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1).min(src_frames - 1);
        let frac = (p - idx0 as f64) as f32;
        let l0 = mono_or_stereo[idx0 * ch];
        let l1 = mono_or_stereo[idx1 * ch];
        let r0 = if ch >= 2 { mono_or_stereo[idx0 * ch + 1] } else { l0 };
        let r1 = if ch >= 2 { mono_or_stereo[idx1 * ch + 1] } else { l1 };
        out.push(l0 * (1.0 - frac) + l1 * frac);
        out.push(r0 * (1.0 - frac) + r1 * frac);
    }
    Ok(out)
}

/// Generates 100% offline spoken TTS voice audio via built-in OS speech synthesis (SAPI on Windows, `say` on macOS).
pub fn synthesize_windows_tts_48k_stereo(text: &str, rate: i32) -> Result<Vec<f32>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        anyhow::bail!("TTS text is empty");
    }

    #[cfg(windows)]
    {
        let tmp_wav = std::env::temp_dir().join(format!(
            "kanso_tts_{}_{}.wav",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));

        let script = concat!(
            "Add-Type -AssemblyName System.Speech; ",
            "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer; ",
            "$s.Rate = [int]$env:KANSO_TTS_RATE; ",
            "$s.SetOutputToWaveFile($env:KANSO_TTS_WAV); ",
            "$s.Speak($env:KANSO_TTS_TEXT); ",
            "$s.Dispose();"
        );

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("KANSO_TTS_TEXT", trimmed)
            .env("KANSO_TTS_RATE", rate.clamp(-6, 6).to_string())
            .env("KANSO_TTS_WAV", tmp_wav.to_string_lossy().as_ref());
        hide_console_window(&mut cmd);
        let out = cmd.output().context("launch Windows SAPI TTS")?;

        let wav_res = fs::read(&tmp_wav);
        let _ = fs::remove_file(&tmp_wav);
        if !out.status.success() {
            anyhow::bail!(
                "Windows SAPI TTS failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let wav = wav_res.context("read generated TTS WAV")?;
        return parse_pcm_wav_to_48k_stereo(&wav);
    }

    #[cfg(target_os = "macos")]
    {
        let wpm = (180 + rate.clamp(-6, 6) * 15).clamp(90, 300);
        let tmp_aiff = std::env::temp_dir().join(format!(
            "kanso_tts_{}_{}.aiff",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let out = Command::new("/usr/bin/say")
            .args([
                "-r",
                &wpm.to_string(),
                "-o",
                &tmp_aiff.to_string_lossy(),
                "--",
                trimmed,
            ])
            .output()
            .context("launch macOS say TTS")?;
        if !out.status.success() {
            let _ = fs::remove_file(&tmp_aiff);
            anyhow::bail!(
                "macOS say TTS failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let pcm = decode_audio_file_to_48k_stereo(&tmp_aiff);
        let _ = fs::remove_file(&tmp_aiff);
        return pcm;
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = rate;
        anyhow::bail!("System TTS on Linux requires espeak-ng/piper (Cross-Platform Phase 4)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_pads_synthesize_stereo_and_wav_parses_cleanly() {
        for kind in ["airhorn", "chime", "rimshot", "victory", "applause", "buzz"] {
            let pcm = synthesize_builtin_pad_48k_stereo(kind);
            assert!(pcm.len() > 48_000, "pad {kind} too short");
            assert_eq!(pcm.len() % 2, 0);
            let peak = pcm.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
            assert!(peak > 0.05 && peak <= 0.91);
        }

        // Construct valid 24 kHz mono PCM16 WAV (240 samples = 10ms) -> expect ~480 stereo frames (960 samples).
        let n_samples = 240u32;
        let data_bytes = n_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // Mono
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(24_000u32 * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for _ in 0..n_samples {
            wav.extend_from_slice(&8192i16.to_le_bytes());
        }

        let resampled = parse_pcm_wav_to_48k_stereo(&wav).expect("parse WAV");
        assert_eq!(resampled.len(), 480 * 2);
        assert!((resampled[0] - 0.25).abs() < 0.01);
        assert!((resampled[1] - 0.25).abs() < 0.01);
    }
}
