use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use base64::Engine;
use core_types::{hide_console_window, LayerVisibility, OverlayCommand, PluginOverlayBatch};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{info, warn};

const SUBTITLE_SAMPLE_RATE: usize = 16_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubtitleBackend {
    OpenAiWhisper,
    Deepgram,
    GeminiAudio,
    LocalWhisperCli,
}

impl SubtitleBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAiWhisper => "OpenAI Whisper API",
            Self::Deepgram => "Deepgram Nova-2 API",
            Self::GeminiAudio => "Google Gemini Audio",
            Self::LocalWhisperCli => "Local Whisper CLI (Offline GGML)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleConfig {
    pub backend: SubtitleBackend,
    pub language: String,
    pub api_key: String,
    pub custom_endpoint: String,
    pub local_model_filename: String,
    pub overlay_enabled: bool,
    pub font_size: f32,
    pub y_norm: f32,
}

impl Default for SubtitleConfig {
    fn default() -> Self {
        Self {
            backend: SubtitleBackend::OpenAiWhisper,
            language: "id".to_string(),
            api_key: String::new(),
            custom_endpoint: String::new(),
            local_model_filename: "ggml-tiny.bin".to_string(),
            overlay_enabled: true,
            font_size: 20.0,
            y_norm: 0.86,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Real-time speech-to-text auto-subtitle worker (`mod.auto-subtitle`).
/// Receives 16 kHz mono mic chunks only when installed, transcribes via Cloud API or local Whisper CLI,
/// renders canvas captions, and exports `.srt`/`.vtt` transcripts.
pub struct AutoSubtitleService {
    cfg: Arc<RwLock<SubtitleConfig>>,
    cues: Arc<RwLock<VecDeque<SubtitleCue>>>,
    last_status: Arc<RwLock<String>>,
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AutoSubtitleService {
    pub fn start(
        initial_cfg: SubtitleConfig,
        module_runtime_dir: PathBuf,
    ) -> Result<(Self, SyncSender<Vec<f32>>)> {
        let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(256);
        let cfg = Arc::new(RwLock::new(initial_cfg));
        let cues = Arc::new(RwLock::new(VecDeque::with_capacity(200)));
        let last_status = Arc::new(RwLock::new("Listening for speech...".to_string()));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let w_cfg = cfg.clone();
        let w_cues = cues.clone();
        let w_status = last_status.clone();
        let w_stop = stop_flag.clone();

        let handle = thread::Builder::new()
            .name("kanso-auto-subtitle".to_string())
            .spawn(move || {
                run_subtitle_worker(rx, w_cfg, w_cues, w_status, w_stop, module_runtime_dir);
            })?;

        info!("Auto-Subtitle worker initialized");
        Ok((
            Self {
                cfg,
                cues,
                last_status,
                stop_flag,
                handle: Some(handle),
            },
            tx,
        ))
    }

    pub fn config(&self) -> SubtitleConfig {
        self.cfg.read().clone()
    }

    pub fn set_config(&self, next: SubtitleConfig) {
        *self.cfg.write() = next;
    }

    pub fn status(&self) -> String {
        self.last_status.read().clone()
    }

    pub fn cues(&self) -> Vec<SubtitleCue> {
        self.cues.read().iter().cloned().collect()
    }

    pub fn push_manual_cue(&self, text: &str, start_ms: u64, end_ms: u64) {
        let clean = text.trim();
        if clean.is_empty() {
            return;
        }
        let mut q = self.cues.write();
        if q.len() >= 200 {
            q.pop_front();
        }
        q.push_back(SubtitleCue {
            start_ms,
            end_ms: end_ms.max(start_ms + 500),
            text: clean.to_string(),
        });
    }

    pub fn clear(&self) {
        self.cues.write().clear();
    }

    pub fn export_transcripts(&self, base_no_ext: &Path) -> Result<(PathBuf, PathBuf)> {
        let cues = self.cues();
        export_transcript_files(&cues, base_no_ext)
    }

    pub fn overlay_batch(&self, visibility: LayerVisibility) -> PluginOverlayBatch {
        let cfg = self.cfg.read();
        let cues = self.cues.read();
        let mut commands = Vec::new();
        if !cfg.overlay_enabled {
            return PluginOverlayBatch {
                plugin_id: "module.auto-subtitle".to_string(),
                visibility,
                commands,
            };
        }

        if let Some(latest) = cues.back() {
            let line: String = latest.text.chars().take(78).collect();
            let y = cfg.y_norm.clamp(0.05, 0.90);
            commands.push(OverlayCommand::Rect {
                x: 0.14,
                y,
                w: 0.72,
                h: 0.085,
                color: [8, 12, 20, 210],
                radius: 8.0,
            });
            commands.push(OverlayCommand::Text {
                x: 0.17,
                y: y + 0.024,
                text: line,
                size: cfg.font_size.clamp(14.0, 32.0),
                color: [248, 250, 252, 255],
                bg: None,
            });
        }

        PluginOverlayBatch {
            plugin_id: "module.auto-subtitle".to_string(),
            visibility,
            commands,
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AutoSubtitleService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_subtitle_worker(
    rx: mpsc::Receiver<Vec<f32>>,
    cfg: Arc<RwLock<SubtitleConfig>>,
    cues: Arc<RwLock<VecDeque<SubtitleCue>>>,
    last_status: Arc<RwLock<String>>,
    stop: Arc<AtomicBool>,
    runtime_dir: PathBuf,
) {
    let started = Instant::now();
    let mut utterance = Vec::<f32>::new();
    let mut utt_start_ms = 0u64;
    let mut silence_ms = 0u64;

    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(chunk) => {
                let chunk_rms =
                    (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len().max(1) as f32).sqrt();
                let chunk_ms = ((chunk.len() as u64) * 1000) / SUBTITLE_SAMPLE_RATE as u64;
                if chunk_rms >= 0.015 {
                    if utterance.is_empty() {
                        utt_start_ms = started.elapsed().as_millis() as u64;
                    }
                    utterance.extend_from_slice(&chunk);
                    silence_ms = 0;
                } else if !utterance.is_empty() {
                    utterance.extend_from_slice(&chunk);
                    silence_ms += chunk_ms.max(10);
                }

                // Flush utterance after 550ms silence or max 4.5s duration (72,000 samples).
                let ready = !utterance.is_empty()
                    && (silence_ms >= 550 || utterance.len() >= SUBTITLE_SAMPLE_RATE * 4 + 8_000);
                if ready {
                    let end_ms = started.elapsed().as_millis() as u64;
                    let pcm = std::mem::take(&mut utterance);
                    silence_ms = 0;
                    if pcm.len() >= SUBTITLE_SAMPLE_RATE / 2 {
                        let wav = encode_wav_16k_mono(&pcm);
                        let cfg_snap = cfg.read().clone();
                        if cfg_snap.api_key.trim().is_empty()
                            && cfg_snap.backend != SubtitleBackend::LocalWhisperCli
                        {
                            *last_status.write() =
                                "Speech detected — enter Cloud API Key or install Local Whisper"
                                    .to_string();
                        } else {
                            *last_status.write() = "Transcribing utterance...".to_string();
                            match transcribe_wav(&cfg_snap, &wav, &runtime_dir) {
                                Ok(txt) if !txt.trim().is_empty() => {
                                    let mut q = cues.write();
                                    if q.len() >= 200 {
                                        q.pop_front();
                                    }
                                    q.push_back(SubtitleCue {
                                        start_ms: utt_start_ms,
                                        end_ms: end_ms.max(utt_start_ms + 400),
                                        text: txt.trim().to_string(),
                                    });
                                    *last_status.write() = "Live".to_string();
                                }
                                Ok(_) => {
                                    *last_status.write() = "Listening...".to_string();
                                }
                                Err(err) => {
                                    warn!("Subtitle transcribe error: {err}");
                                    *last_status.write() = format!("STT Error: {err}");
                                }
                            }
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Encodes 16 kHz mono f32 audio into standard PCM-16 WAV bytes.
pub fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM header len
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&(SUBTITLE_SAMPLE_RATE as u32).to_le_bytes());
    out.extend_from_slice(&((SUBTITLE_SAMPLE_RATE as u32) * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    out
}

pub fn transcribe_wav(
    cfg: &SubtitleConfig,
    wav_bytes: &[u8],
    runtime_dir: &Path,
) -> Result<String> {
    let key = cfg.api_key.trim();
    let lang = if cfg.language.trim().is_empty() {
        "id"
    } else {
        cfg.language.trim()
    };
    match cfg.backend {
        SubtitleBackend::OpenAiWhisper => {
            if key.is_empty() {
                return Err(anyhow!("OpenAI API key required"));
            }
            let url = if cfg.custom_endpoint.trim().is_empty() {
                "https://api.openai.com/v1/audio/transcriptions".to_string()
            } else {
                cfg.custom_endpoint.trim().to_string()
            };
            let boundary = "----KansoWhisperBoundary987654";
            let mut body = Vec::new();
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n\
                     --{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}\r\n\
                     --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend_from_slice(wav_bytes);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

            let resp = ureq::post(&url)
                .header(
                    "Content-Type",
                    &format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Authorization", &format!("Bearer {key}"))
                .send(&body)
                .map_err(|e| anyhow!("Whisper API HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp)?;
            Ok(v.get("text")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string())
        }
        SubtitleBackend::Deepgram => {
            if key.is_empty() {
                return Err(anyhow!("Deepgram API key required"));
            }
            let url = if cfg.custom_endpoint.trim().is_empty() {
                format!("https://api.deepgram.com/v1/listen?model=nova-2&language={lang}")
            } else {
                cfg.custom_endpoint.trim().to_string()
            };
            let resp = ureq::post(&url)
                .header("Content-Type", "audio/wav")
                .header("Authorization", &format!("Token {key}"))
                .send(wav_bytes)
                .map_err(|e| anyhow!("Deepgram HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp)?;
            Ok(v.pointer("/results/channels/0/alternatives/0/transcript")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string())
        }
        SubtitleBackend::GeminiAudio => {
            if key.is_empty() {
                return Err(anyhow!("Gemini API key required"));
            }
            let base = if cfg.custom_endpoint.trim().is_empty() {
                "https://generativelanguage.googleapis.com".to_string()
            } else {
                cfg.custom_endpoint.trim_end_matches('/').to_string()
            };
            let url = format!("{base}/v1beta/models/gemini-2.5-flash:generateContent?key={key}");
            let b64 = base64::engine::general_purpose::STANDARD.encode(wav_bytes);
            let body = serde_json::json!({
                "contents": [{
                    "parts": [
                        { "text": format!("Transcribe accurately in {lang}. Return ONLY the spoken text.") },
                        { "inlineData": { "mimeType": "audio/wav", "data": b64 } }
                    ]
                }]
            })
            .to_string();
            let resp = ureq::post(&url)
                .header("Content-Type", "application/json")
                .send(body.as_bytes())
                .map_err(|e| anyhow!("Gemini Audio HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp)?;
            Ok(v.pointer("/candidates/0/content/parts/0/text")
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string())
        }
        SubtitleBackend::LocalWhisperCli => {
            let model_name = if cfg.local_model_filename.trim().is_empty() {
                "ggml-tiny.bin"
            } else {
                cfg.local_model_filename.trim()
            };
            let model_path = runtime_dir.join(model_name);
            if !model_path.exists() {
                return Err(anyhow!(
                    "Offline Whisper model '{}' not downloaded yet (install via Discover -> Download).",
                    model_name
                ));
            }
            #[cfg(windows)]
            let whisper_names = ["whisper-cli.exe", "main.exe"];
            #[cfg(not(windows))]
            let whisper_names = ["whisper-cli", "main"];
            #[cfg(windows)]
            let fallback_bin = "whisper-cli.exe";
            #[cfg(not(windows))]
            let fallback_bin = "whisper-cli";
            let whisper_bin = whisper_names
                .iter()
                .map(|n| runtime_dir.join(n))
                .find(|p| p.exists())
                .unwrap_or_else(|| PathBuf::from(fallback_bin));
            let tmp_wav = std::env::temp_dir().join(format!("kanso_stt_{}.wav", uuid::Uuid::new_v4()));
            fs::write(&tmp_wav, wav_bytes)?;
            let mut cmd = Command::new(&whisper_bin);
            cmd.args([
                "-m",
                &model_path.to_string_lossy(),
                "-l",
                lang,
                "-f",
                &tmp_wav.to_string_lossy(),
                "--no-timestamps",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
            hide_console_window(&mut cmd);
            let out = cmd.output();
            let _ = fs::remove_file(&tmp_wav);
            let out = out.map_err(|e| anyhow!("{fallback_bin} launch error: {e}"))?;
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        }
    }
}

pub fn format_srt_timestamp(ms: u64) -> String {
    let hrs = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    let secs = (ms % 60_000) / 1000;
    let millis = ms % 1000;
    format!("{hrs:02}:{mins:02}:{secs:02},{millis:03}")
}

pub fn format_vtt_timestamp(ms: u64) -> String {
    let hrs = ms / 3_600_000;
    let mins = (ms % 3_600_000) / 60_000;
    let secs = (ms % 60_000) / 1000;
    let millis = ms % 1000;
    format!("{hrs:02}:{mins:02}:{secs:02}.{millis:03}")
}

pub fn format_srt(cues: &[SubtitleCue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            format_srt_timestamp(c.start_ms),
            format_srt_timestamp(c.end_ms),
            c.text
        ));
    }
    out
}

pub fn format_vtt(cues: &[SubtitleCue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for c in cues {
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_vtt_timestamp(c.start_ms),
            format_vtt_timestamp(c.end_ms),
            c.text
        ));
    }
    out
}

pub fn export_transcript_files(
    cues: &[SubtitleCue],
    base_no_ext: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let srt = base_no_ext.with_extension("srt");
    let vtt = base_no_ext.with_extension("vtt");
    if let Some(p) = srt.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(&srt, format_srt(cues))?;
    fs::write(&vtt, format_vtt(cues))?;
    Ok((srt, vtt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn wav_encoder_srt_vtt_and_mock_stt_work() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5, 0.25]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);

        let cues = vec![SubtitleCue {
            start_ms: 1_250,
            end_ms: 3_500,
            text: "Halo teman-teman!".to_string(),
        }];
        let srt = format_srt(&cues);
        assert!(srt.contains("00:00:01,250 --> 00:00:03,500"));
        assert!(srt.contains("Halo teman-teman!"));
        let vtt = format_vtt(&cues);
        assert!(vtt.starts_with("WEBVTT"));
        assert!(vtt.contains("00:00:01.250 --> 00:00:03.500"));

        // Mock HTTP POST endpoint (Deepgram binary WAV & OpenAI multipart).
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        let h = thread::spawn(move || {
            for i in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut req_data = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut content_len = 0usize;
                    while let Ok(k) = stream.read(&mut tmp) {
                        if k == 0 {
                            break;
                        }
                        req_data.extend_from_slice(&tmp[..k]);
                        if header_end.is_none() {
                            if let Some(pos) = req_data.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let hdr = String::from_utf8_lossy(&req_data[..pos + 4]);
                                content_len = hdr
                                    .lines()
                                    .find_map(|l| {
                                        l.to_ascii_lowercase()
                                            .strip_prefix("content-length:")
                                            .and_then(|v| v.trim().parse::<usize>().ok())
                                    })
                                    .unwrap_or(0);
                            }
                        }
                        if let Some(end) = header_end {
                            if req_data.len() >= end + content_len {
                                break;
                            }
                        }
                    }
                    let json = if i == 0 {
                        r#"{"text":"Selamat datang di live!"}"#
                    } else {
                        r#"{"results":{"channels":[{"alternatives":[{"transcript":"Deepgram mantap"}]}]}}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        json.len(),
                        json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            }
        });

        let rt = std::env::temp_dir().join(format!("kanso_stt_rt_{}", uuid::Uuid::new_v4()));
        let mut cfg = SubtitleConfig {
            backend: SubtitleBackend::OpenAiWhisper,
            language: "id".into(),
            api_key: "test-key".into(),
            custom_endpoint: format!("http://127.0.0.1:{port}/whisper"),
            ..Default::default()
        };
        let t1 = transcribe_wav(&cfg, &wav, &rt).expect("openai mock");
        assert_eq!(t1, "Selamat datang di live!");

        cfg.backend = SubtitleBackend::Deepgram;
        cfg.custom_endpoint = format!("http://127.0.0.1:{port}/dg");
        let t2 = transcribe_wav(&cfg, &wav, &rt).expect("deepgram mock");
        assert_eq!(t2, "Deepgram mantap");

        let _ = h.join();
    }
}
