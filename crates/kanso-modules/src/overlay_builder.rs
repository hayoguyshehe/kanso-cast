use std::fs;
use std::path::Path;

use anyhow::{anyhow, Result};
use core_types::{
    CustomOverlayPack, LayerVisibility, OverlayCommand, OverlayWidget, OverlayWidgetKind,
    PluginOverlayBatch,
};

use crate::ai_seo::{call_ai_text, extract_json_slice, AiByokConfig};

pub fn builtin_overlay_presets() -> Vec<CustomOverlayPack> {
    vec![
        CustomOverlayPack {
            id: "pack-cyber-neon".to_string(),
            name: "Cyber Neon Stream Pack".to_string(),
            author: "KansoCast".to_string(),
            widgets: vec![
                OverlayWidget {
                    id: "w-lower".to_string(),
                    label: "Creator Lower Third".to_string(),
                    kind: OverlayWidgetKind::LowerThird,
                    x: 0.03,
                    y: 0.85,
                    w: 0.34,
                    h: 0.10,
                    bg_rgba: [13, 18, 30, 220],
                    accent_rgba: [34, 211, 238, 255],
                    text_rgba: [241, 245, 249, 255],
                    title: "KANSOCAST CREATOR LIVE".to_string(),
                    subtitle: "@yourhandle • Gaming & Talk".to_string(),
                    progress: 1.0,
                    visible: true,
                },
                OverlayWidget {
                    id: "w-goal".to_string(),
                    label: "Follower Goal Bar".to_string(),
                    kind: OverlayWidgetKind::GoalBar,
                    x: 0.03,
                    y: 0.04,
                    w: 0.28,
                    h: 0.055,
                    bg_rgba: [15, 23, 42, 210],
                    accent_rgba: [99, 102, 241, 255],
                    text_rgba: [248, 250, 252, 255],
                    title: "Follower Goal 65 / 100".to_string(),
                    subtitle: String::new(),
                    progress: 0.65,
                    visible: true,
                },
            ],
        },
        CustomOverlayPack {
            id: "pack-vtuber-pastel".to_string(),
            name: "Sakura Pastel VTuber".to_string(),
            author: "KansoCast".to_string(),
            widgets: vec![
                OverlayWidget {
                    id: "w-ticker".to_string(),
                    label: "Announcement Ticker".to_string(),
                    kind: OverlayWidgetKind::Ticker,
                    x: 0.12,
                    y: 0.91,
                    w: 0.76,
                    h: 0.055,
                    bg_rgba: [30, 16, 40, 220],
                    accent_rgba: [244, 114, 182, 255],
                    text_rgba: [250, 245, 255, 255],
                    title: "Selamat datang di stream! Subscribe & ramaikan chat~".to_string(),
                    subtitle: String::new(),
                    progress: 1.0,
                    visible: true,
                },
                OverlayWidget {
                    id: "w-badge".to_string(),
                    label: "Live Clock Badge".to_string(),
                    kind: OverlayWidgetKind::Clock,
                    x: 0.80,
                    y: 0.04,
                    w: 0.17,
                    h: 0.06,
                    bg_rgba: [30, 16, 40, 210],
                    accent_rgba: [244, 114, 182, 255],
                    text_rgba: [250, 245, 255, 255],
                    title: "LIVE".to_string(),
                    subtitle: "Just Chatting".to_string(),
                    progress: 1.0,
                    visible: true,
                },
            ],
        },
        CustomOverlayPack {
            id: "pack-minimal-pro".to_string(),
            name: "Minimal Broadcast Pro".to_string(),
            author: "KansoCast".to_string(),
            widgets: vec![OverlayWidget {
                id: "w-frame".to_string(),
                label: "Cam Frame Accent".to_string(),
                kind: OverlayWidgetKind::WebcamFrame,
                x: 0.72,
                y: 0.66,
                w: 0.25,
                h: 0.28,
                bg_rgba: [15, 23, 42, 0],
                accent_rgba: [52, 211, 153, 255],
                text_rgba: [241, 245, 249, 255],
                title: "FACECAM".to_string(),
                subtitle: String::new(),
                progress: 1.0,
                visible: true,
            }],
        },
    ]
}

pub fn save_overlay_pack(pack: &CustomOverlayPack, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(pack)?)?;
    Ok(())
}

pub fn load_overlay_pack(path: &Path) -> Result<CustomOverlayPack> {
    let raw = fs::read_to_string(path)?;
    let parsed: CustomOverlayPack = serde_json::from_str(&raw)?;
    Ok(parsed)
}

/// Compiles declarative overlay widgets into normalized `OverlayCommand` primitives
/// rendered natively by KansoCast's compositor and preview stage.
pub fn compile_to_overlay_batch(
    pack: &CustomOverlayPack,
    visibility: LayerVisibility,
    elapsed_secs: f64,
) -> PluginOverlayBatch {
    let mut commands = Vec::new();
    for w in pack.widgets.iter().filter(|w| w.visible) {
        match w.kind {
            OverlayWidgetKind::LowerThird | OverlayWidgetKind::AlertBox => {
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y,
                    w: w.w,
                    h: w.h,
                    color: w.bg_rgba,
                    radius: 8.0,
                });
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y,
                    w: 0.008,
                    h: w.h,
                    color: w.accent_rgba,
                    radius: 4.0,
                });
                commands.push(OverlayCommand::Text {
                    x: w.x + 0.018,
                    y: w.y + 0.014,
                    text: w.title.clone(),
                    size: 16.0,
                    color: w.text_rgba,
                    bg: None,
                });
                if !w.subtitle.is_empty() {
                    commands.push(OverlayCommand::Text {
                        x: w.x + 0.018,
                        y: w.y + (w.h * 0.54).max(0.036),
                        text: w.subtitle.clone(),
                        size: 12.0,
                        color: w.accent_rgba,
                        bg: None,
                    });
                }
            }
            OverlayWidgetKind::GoalBar => {
                commands.push(OverlayCommand::Bar {
                    x: w.x,
                    y: w.y,
                    w: w.w,
                    h: w.h,
                    label: w.title.clone(),
                    progress: w.progress.clamp(0.0, 1.0),
                    fill: w.accent_rgba,
                    bg: w.bg_rgba,
                });
            }
            OverlayWidgetKind::Badge => {
                commands.push(OverlayCommand::Badge {
                    x: w.x,
                    y: w.y,
                    title: w.title.clone(),
                    subtitle: w.subtitle.clone(),
                    accent: w.accent_rgba,
                });
            }
            OverlayWidgetKind::Clock => {
                let total_s = elapsed_secs as u64;
                let mins = total_s / 60;
                let secs = total_s % 60;
                commands.push(OverlayCommand::Badge {
                    x: w.x,
                    y: w.y,
                    title: format!("{} {:02}:{:02}", w.title, mins, secs),
                    subtitle: w.subtitle.clone(),
                    accent: w.accent_rgba,
                });
            }
            OverlayWidgetKind::Ticker => {
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y,
                    w: w.w,
                    h: w.h,
                    color: w.bg_rgba,
                    radius: 6.0,
                });
                commands.push(OverlayCommand::Text {
                    x: w.x + 0.015,
                    y: w.y + 0.012,
                    text: w.title.clone(),
                    size: 14.0,
                    color: w.text_rgba,
                    bg: None,
                });
            }
            OverlayWidgetKind::WebcamFrame => {
                let t = 0.006;
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y,
                    w: w.w,
                    h: t,
                    color: w.accent_rgba,
                    radius: 2.0,
                });
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y + w.h - t,
                    w: w.w,
                    h: t,
                    color: w.accent_rgba,
                    radius: 2.0,
                });
                commands.push(OverlayCommand::Rect {
                    x: w.x,
                    y: w.y,
                    w: t,
                    h: w.h,
                    color: w.accent_rgba,
                    radius: 2.0,
                });
                commands.push(OverlayCommand::Rect {
                    x: w.x + w.w - t,
                    y: w.y,
                    w: t,
                    h: w.h,
                    color: w.accent_rgba,
                    radius: 2.0,
                });
            }
        }
    }

    PluginOverlayBatch {
        plugin_id: format!("module.overlay-builder.{}", pack.id),
        visibility,
        commands,
    }
}

/// Uses BYOK AI key if present, or deterministically builds a styled pack from the prompt when offline.
pub fn generate_pack_with_ai(cfg: &AiByokConfig, prompt: &str) -> Result<CustomOverlayPack> {
    if cfg.api_key.trim().is_empty() {
        return Ok(offline_pack_from_prompt(prompt));
    }

    let full_prompt = format!(
        "Design a clean stream overlay JSON matching exact schema:\n\
         {{\"id\":\"pack-ai\",\"name\":\"...\",\"author\":\"AI Designer\",\"widgets\":[\n\
         {{\"id\":\"w1\",\"label\":\"...\",\"kind\":\"lowerThird|webcamFrame|goalBar|alertBox|ticker|clock|badge\",\n\
         \"x\":0.03,\"y\":0.85,\"w\":0.34,\"h\":0.10,\"bgRgba\":[15,23,42,220],\"accentRgba\":[34,211,238,255],\n\
         \"textRgba\":[248,250,252,255],\"title\":\"...\",\"subtitle\":\"...\",\"progress\":0.7,\"visible\":true}}\n\
         ]}}\n\
         Normalized coordinates 0.0..1.0 without blocking center gameplay. Prompt: {prompt}"
    );

    let raw = call_ai_text(cfg, &full_prompt)?;
    let slice = extract_json_slice(&raw);
    let pack: CustomOverlayPack = serde_json::from_str(slice)
        .map_err(|e| anyhow!("AI overlay JSON invalid ({e}): {slice}"))?;
    Ok(pack)
}

pub fn offline_pack_from_prompt(prompt: &str) -> CustomOverlayPack {
    let low = prompt.to_ascii_lowercase();
    let (accent, bg) = if low.contains("sakura") || low.contains("pink") || low.contains("cute") {
        ([244, 114, 182, 255], [30, 14, 38, 220])
    } else if low.contains("emerald") || low.contains("green") {
        ([52, 211, 153, 255], [10, 26, 22, 220])
    } else if low.contains("gold") || low.contains("amber") {
        ([251, 191, 36, 255], [24, 18, 12, 220])
    } else {
        ([34, 211, 238, 255], [12, 18, 30, 220])
    };

    CustomOverlayPack {
        id: format!("pack-{}", uuid::Uuid::new_v4().simple()),
        name: format!("Custom: {}", prompt.trim().chars().take(28).collect::<String>()),
        author: "Offline Template Builder".to_string(),
        widgets: vec![
            OverlayWidget {
                id: "w-custom-lower".to_string(),
                label: "Lower Third".to_string(),
                kind: OverlayWidgetKind::LowerThird,
                x: 0.03,
                y: 0.85,
                w: 0.35,
                h: 0.10,
                bg_rgba: bg,
                accent_rgba: accent,
                text_rgba: [248, 250, 252, 255],
                title: if prompt.trim().is_empty() {
                    "CUSTOM STREAM OVERLAY".to_string()
                } else {
                    prompt.trim().chars().take(36).collect()
                },
                subtitle: "KansoCast Live".to_string(),
                progress: 1.0,
                visible: true,
            },
            OverlayWidget {
                id: "w-custom-goal".to_string(),
                label: "Goal Bar".to_string(),
                kind: OverlayWidgetKind::GoalBar,
                x: 0.03,
                y: 0.04,
                w: 0.28,
                h: 0.055,
                bg_rgba: bg,
                accent_rgba: accent,
                text_rgba: [248, 250, 252, 255],
                title: "Stream Goal 75%".to_string(),
                subtitle: String::new(),
                progress: 0.75,
                visible: true,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_pack_saves_loads_and_compiles_commands() {
        let dir = std::env::temp_dir().join(format!("kanso_ov_test_{}", uuid::Uuid::new_v4()));
        let pack = offline_pack_from_prompt("Sakura pink VTuber frame");
        assert_eq!(pack.widgets[0].accent_rgba, [244, 114, 182, 255]);

        let file = dir.join("sakura.kansooverlay");
        save_overlay_pack(&pack, &file).expect("save pack");
        let loaded = load_overlay_pack(&file).expect("load pack");
        assert_eq!(loaded, pack);

        let batch = compile_to_overlay_batch(&loaded, LayerVisibility::Both, 75.0);
        assert!(batch.commands.len() >= 4);

        let _ = fs::remove_dir_all(dir);
    }
}
