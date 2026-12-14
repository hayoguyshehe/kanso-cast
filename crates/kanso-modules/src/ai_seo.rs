use std::fs;
use std::path::Path;

use anyhow::{anyhow, Result};
use core_types::{AiProviderKind, AiSeoRequest, AiSeoResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiByokConfig {
    pub provider: AiProviderKind,
    pub api_key: String,
    pub model: String,
    #[serde(default)]
    pub custom_base_url: String,
}

impl Default for AiByokConfig {
    fn default() -> Self {
        Self {
            provider: AiProviderKind::Gemini,
            api_key: String::new(),
            model: AiProviderKind::Gemini.default_model().to_string(),
            custom_base_url: String::new(),
        }
    }
}

pub fn load_ai_config(path: &Path) -> AiByokConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<AiByokConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_ai_config(path: &Path, cfg: &AiByokConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(cfg)?)?;
    Ok(())
}

/// Calls the configured BYOK AI provider (Gemini, OpenAI, DeepSeek, Claude, OpenRouter, or Custom)
/// and returns structured stream SEO metadata.
pub fn generate_seo(cfg: &AiByokConfig, req: &AiSeoRequest) -> Result<AiSeoResult> {
    if cfg.api_key.trim().is_empty() {
        return Err(anyhow!(
            "API key is empty. Enter your BYOK API key or use Offline Template."
        ));
    }

    let prompt = format!(
        "You are an expert livestream SEO growth strategist. Return ONLY valid raw JSON with keys: \
         \"titles\" (array of 5 high-CTR titles), \"description\" (string with hook & CTA), \
         \"tags\" (array of 12 comma-ready keywords), \"hashtags\" (array of 6 hashtags starting with #), \
         \"chapters\" (array of 4 timestamped outline strings like \"00:00 Intro\"), \
         \"thumbnailIdeas\" (array of 3 visual concepts).\n\
         Topic: {}\nGame/Category: {}\nLanguage: {}\nTone: {}\nPlatform: {}",
        req.topic, req.game_or_category, req.language, req.tone, req.target_platform
    );

    let raw_text = call_ai_text(cfg, &prompt)?;
    parse_seo_json(&raw_text)
}

/// Shared BYOK text prompt caller reused by AI SEO and AI Overlay Generator.
pub fn call_ai_text(cfg: &AiByokConfig, prompt: &str) -> Result<String> {
    let model = if cfg.model.trim().is_empty() {
        cfg.provider.default_model()
    } else {
        cfg.model.trim()
    };
    let key = cfg.api_key.trim();

    match cfg.provider {
        AiProviderKind::Gemini => {
            let base = if cfg.custom_base_url.trim().is_empty() {
                "https://generativelanguage.googleapis.com".to_string()
            } else {
                cfg.custom_base_url.trim_end_matches('/').to_string()
            };
            let url = format!("{base}/v1beta/models/{model}:generateContent?key={key}");
            let body = serde_json::json!({
                "contents": [{ "parts": [{ "text": prompt }] }],
                "generationConfig": { "responseMimeType": "application/json", "temperature": 0.7 }
            })
            .to_string();
            let resp_str = ureq::post(&url)
                .header("Content-Type", "application/json")
                .send(body.as_bytes())
                .map_err(|e| anyhow!("Gemini HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp_str)?;
            v.pointer("/candidates/0/content/parts/0/text")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("Unexpected Gemini response format: {resp_str}"))
        }
        AiProviderKind::Anthropic => {
            let base = if cfg.custom_base_url.trim().is_empty() {
                "https://api.anthropic.com".to_string()
            } else {
                cfg.custom_base_url.trim_end_matches('/').to_string()
            };
            let url = format!("{base}/v1/messages");
            let body = serde_json::json!({
                "model": model,
                "max_tokens": 1200,
                "messages": [{ "role": "user", "content": prompt }]
            })
            .to_string();
            let resp_str = ureq::post(&url)
                .header("Content-Type", "application/json")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .send(body.as_bytes())
                .map_err(|e| anyhow!("Anthropic HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp_str)?;
            v.pointer("/content/0/text")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("Unexpected Anthropic response format: {resp_str}"))
        }
        AiProviderKind::OpenAi
        | AiProviderKind::DeepSeek
        | AiProviderKind::OpenRouter
        | AiProviderKind::CustomOpenAi => {
            let default_base = match cfg.provider {
                AiProviderKind::OpenAi => "https://api.openai.com/v1",
                AiProviderKind::DeepSeek => "https://api.deepseek.com/v1",
                AiProviderKind::OpenRouter => "https://openrouter.ai/api/v1",
                _ => "https://api.openai.com/v1",
            };
            let base = if cfg.custom_base_url.trim().is_empty() {
                default_base.to_string()
            } else {
                cfg.custom_base_url.trim_end_matches('/').to_string()
            };
            let url = format!("{base}/chat/completions");
            let body = serde_json::json!({
                "model": model,
                "messages": [
                    { "role": "system", "content": "Respond ONLY with valid JSON." },
                    { "role": "user", "content": prompt }
                ],
                "temperature": 0.7
            })
            .to_string();
            let resp_str = ureq::post(&url)
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {key}"))
                .send(body.as_bytes())
                .map_err(|e| anyhow!("OpenAI-compatible HTTP error: {e}"))?
                .into_body()
                .read_to_string()?;
            let v: Value = serde_json::from_str(&resp_str)?;
            v.pointer("/choices/0/message/content")
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("Unexpected OpenAI response format: {resp_str}"))
        }
    }
}

pub fn extract_json_slice(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end >= start {
                return &trimmed[start..=end];
            }
        }
    }
    trimmed
}

fn parse_seo_json(raw: &str) -> Result<AiSeoResult> {
    let slice = extract_json_slice(raw);
    let parsed: AiSeoResult = serde_json::from_str(slice)
        .map_err(|e| anyhow!("Failed parsing AI SEO JSON ({e}): {slice}"))?;
    Ok(parsed)
}

/// Offline zero-key template generator for instant drafts without an external API key.
pub fn generate_seo_offline_template(req: &AiSeoRequest) -> AiSeoResult {
    let topic = if req.topic.trim().is_empty() {
        "Live Stream Session"
    } else {
        req.topic.trim()
    };
    let cat = if req.game_or_category.trim().is_empty() {
        "Gaming & Creator"
    } else {
        req.game_or_category.trim()
    };
    let tag_slug = cat.to_lowercase().replace(' ', "");
    AiSeoResult {
        titles: vec![
            format!("[LIVE] {topic} — {cat} Challenge & Mabar!"),
            format!("{topic} Sampai Tamat?! | {cat} Indonesia"),
            format!("POV Pro Play: {topic} ({cat} Live)"),
            format!("Mabar & Ngobrol Santai: {topic} [{cat}]"),
            format!("Tips & Highlight {topic} — {cat} Live Stream"),
        ],
        description: format!(
            "Selamat datang di live stream {cat}!\nHari ini kita bahas & main: {topic}.\n\nJangan lupa Like, Subscribe/Follow, dan ramaikan live chat!\nPowered by KansoCast (Pure Rust)."
        ),
        tags: vec![
            topic.to_string(),
            cat.to_string(),
            format!("{cat} live"),
            "livestream".to_string(),
            "gaming indonesia".to_string(),
            "vtuber indonesia".to_string(),
            "kansocast".to_string(),
            "mabar".to_string(),
        ],
        hashtags: vec![
            format!("#{tag_slug}"),
            "#LiveStream".to_string(),
            "#KansoCast".to_string(),
            "#Mabar".to_string(),
        ],
        chapters: vec![
            "00:00 Starting Soon & Cek Audio".to_string(),
            format!("03:00 Sesi Utama: {topic}"),
            "45:00 Q&A Bareng Live Chat".to_string(),
            "1:30:00 Highlight & Outro".to_string(),
        ],
        thumbnail_ideas: vec![
            format!("Ekspresi kaget/antusias di kiri + teks besar 3 kata '{topic}' kontras cyan-kuning"),
            format!("Screenshot momen klimaks {cat} + panah merah + badge LIVE"),
            "Split screen facecam/VTuber kanan + gameplay gelap blur tipis di kiri".to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn ai_seo_calls_mock_gemini_and_openai_cleanly() {
        let sample_seo = serde_json::to_string(&generate_seo_offline_template(&AiSeoRequest {
            topic: "Valorant Ranked".into(),
            game_or_category: "Valorant".into(),
            language: "Indonesian".into(),
            tone: "Hype".into(),
            target_platform: "YouTube".into(),
        }))
        .unwrap();

        let gemini_body = serde_json::json!({
            "candidates": [{ "content": { "parts": [{ "text": format!("```json\n{sample_seo}\n```") }] } }]
        })
        .to_string();

        let openai_body = serde_json::json!({
            "choices": [{ "message": { "content": sample_seo } }]
        })
        .to_string();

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
                    let payload = if i == 0 { &gemini_body } else { &openai_body };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        payload.len(),
                        payload
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            }
        });

        let req = AiSeoRequest {
            topic: "Valorant Ranked".into(),
            game_or_category: "Valorant".into(),
            language: "Indonesian".into(),
            tone: "Hype".into(),
            target_platform: "YouTube".into(),
        };

        let g_cfg = AiByokConfig {
            provider: AiProviderKind::Gemini,
            api_key: "test-key".into(),
            model: "gemini-2.5-flash".into(),
            custom_base_url: format!("http://127.0.0.1:{port}"),
        };
        let g_res = generate_seo(&g_cfg, &req).expect("gemini mock");
        assert_eq!(g_res.titles.len(), 5);

        let o_cfg = AiByokConfig {
            provider: AiProviderKind::OpenAi,
            api_key: "sk-test".into(),
            model: "gpt-4o-mini".into(),
            custom_base_url: format!("http://127.0.0.1:{port}"),
        };
        let o_res = generate_seo(&o_cfg, &req).expect("openai mock");
        assert!(!o_res.hashtags.is_empty());

        let _ = h.join();
    }
}
