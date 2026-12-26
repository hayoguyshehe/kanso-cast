use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use core_types::{
    CustomOverlayPack, LayerVisibility, OverlayCommand, OverlayWidget, OverlayWidgetKind,
    PluginOverlayBatch,
};
use tracing::{info, warn};

use crate::ai_seo::{call_ai_text, extract_json_slice, AiByokConfig};

/// Metadata describing an interactive HTML Broadcast Studio overlay template (or user duplicate).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlOverlayTemplate {
    pub id: String,
    pub title: String,
    pub category: String,
    pub filename: String,
    pub summary: String,
    pub native_preset_id: String,
    pub accent_rgba: [u8; 4],
    pub bg_rgba: [u8; 4],
    pub is_builtin: bool,
}

struct BuiltinTemplateSpec {
    id: &'static str,
    title: &'static str,
    category: &'static str,
    filename: &'static str,
    summary: &'static str,
    native_preset_id: &'static str,
    accent: [u8; 4],
    bg: [u8; 4],
    cam_label: &'static str,
    goal_title: &'static str,
    goal_progress: f32,
}

const BUILTIN_TEMPLATE_SPECS: &[BuiltinTemplateSpec] = &[
    // --- Horor (3) ---
    BuiltinTemplateSpec {
        id: "tpl-nocturne-seance",
        title: "Nocturne — Gothic Ouija Séance",
        category: "Horor",
        filename: "horror_nocturne_seance_studio.html",
        summary: "Gaya gothic seance dengan papan Ouija & lentera okultis (editable).",
        native_preset_id: "pack-nocturne-seance",
        accent: [217, 119, 6, 255],
        bg: [16, 10, 20, 230],
        cam_label: "SEANCE CAM",
        goal_title: "Summon Goal 66%",
        goal_progress: 0.66,
    },
    BuiltinTemplateSpec {
        id: "tpl-occult-dossier",
        title: "Proyek-77 — Occult Dossier",
        category: "Horor",
        filename: "horror_occult_dossier_studio.html",
        summary: "Arsip dossier rahasia investigasi horor dengan stempel merah.",
        native_preset_id: "pack-occult-dossier",
        accent: [220, 38, 38, 255],
        bg: [20, 18, 16, 230],
        cam_label: "SUBJECT CAM",
        goal_title: "Evidence Goal 77%",
        goal_progress: 0.77,
    },
    BuiltinTemplateSpec {
        id: "tpl-silent-98",
        title: "Silent-98 — PS1 Survival Horror",
        category: "Horor",
        filename: "horror_ps1_silent98_studio.html",
        summary: "HUD CRT survival horror era PS1 1998 bernuansa kabut & fosfor.",
        native_preset_id: "pack-silent-98",
        accent: [163, 230, 53, 255],
        bg: [12, 16, 14, 235],
        cam_label: "SURVIVOR CAM",
        goal_title: "Save Tape Goal 80%",
        goal_progress: 0.80,
    },
    // --- Anti-Mainstream (7) ---
    BuiltinTemplateSpec {
        id: "tpl-rec-94-vhs",
        title: "REC-94 — Analog CCTV & VHS",
        category: "Anti-Mainstream",
        filename: "analog_vhs_cctv_broadcast_studio.html",
        summary: "Timecode camcorder 1994, CCTV nightvision, dan tape snow stinger.",
        native_preset_id: "pack-rec-94-vhs",
        accent: [52, 211, 153, 255],
        bg: [10, 16, 12, 230],
        cam_label: "CCTV FEED",
        goal_title: "Tape Runtime 72%",
        goal_progress: 0.72,
    },
    BuiltinTemplateSpec {
        id: "tpl-jihanki-24h",
        title: "Jihanki 24H — Japanese Vending",
        category: "Anti-Mainstream",
        filename: "diegetic_jihanki_broadcast_studio.html",
        summary: "Antarmuka mesin penjual otomatis Jepang 24 jam yang diegetik.",
        native_preset_id: "pack-jihanki-24h",
        accent: [56, 189, 248, 255],
        bg: [14, 22, 34, 230],
        cam_label: "COUNTER CAM",
        goal_title: "Refreshment Goal 70%",
        goal_progress: 0.70,
    },
    BuiltinTemplateSpec {
        id: "tpl-editorial-riso",
        title: "Japanese Editorial & Risograph",
        category: "Anti-Mainstream",
        filename: "editorial_risograph_broadcast_studio.html",
        summary: "Tipografi majalah cetak risograph Jepang beraksen oranye-tinta.",
        native_preset_id: "pack-editorial-riso",
        accent: [249, 115, 22, 255],
        bg: [28, 25, 23, 230],
        cam_label: "EDITORIAL CAM",
        goal_title: "Readers Goal 60%",
        goal_progress: 0.60,
    },
    BuiltinTemplateSpec {
        id: "tpl-atelier-desk",
        title: "Atelier Desk — Isometric Diorama",
        category: "Anti-Mainstream",
        filename: "isometric_desk_broadcast_studio.html",
        summary: "Diorama meja isometrik hangat untuk co-working & Just Chatting.",
        native_preset_id: "pack-atelier-desk",
        accent: [245, 158, 11, 255],
        bg: [26, 22, 20, 225],
        cam_label: "DESK CAM",
        goal_title: "Project Focus 80%",
        goal_progress: 0.80,
    },
    BuiltinTemplateSpec {
        id: "tpl-kinetic-manga",
        title: "Kinetic Diagonal & Manga Panel",
        category: "Anti-Mainstream",
        filename: "kinetic_manga_broadcast_studio.html",
        summary: "Panel komik manga diagonal kinetik dengan aksen kontras tinggi.",
        native_preset_id: "pack-kinetic-manga",
        accent: [244, 63, 94, 255],
        bg: [18, 18, 22, 235],
        cam_label: "HERO PANEL",
        goal_title: "Hype Meter 85%",
        goal_progress: 0.85,
    },
    BuiltinTemplateSpec {
        id: "tpl-solari-07",
        title: "Solari-07 — Split-Flap Airport",
        category: "Anti-Mainstream",
        filename: "solari_airport_broadcast_studio.html",
        summary: "Papan jadwal bandara mekanik split-flap (Haneda Amber / Zurich).",
        native_preset_id: "pack-solari-07",
        accent: [251, 191, 36, 255],
        bg: [18, 20, 24, 235],
        cam_label: "TERMINAL CAM",
        goal_title: "Boarding Gate 75%",
        goal_progress: 0.75,
    },
    BuiltinTemplateSpec {
        id: "tpl-sumie-liquid",
        title: "Sumi-e Liquid Brush Masking",
        category: "Anti-Mainstream",
        filename: "sumie_liquid_broadcast_studio.html",
        summary: "Sapuan tinta cair sumi-e organik bernuansa zen & artistik.",
        native_preset_id: "pack-sumie-liquid",
        accent: [192, 132, 252, 255],
        bg: [16, 16, 20, 230],
        cam_label: "INK FRAME",
        goal_title: "Brush Goal 65%",
        goal_progress: 0.65,
    },
    BuiltinTemplateSpec {
        id: "tpl-sakuga-vfx",
        title: "Sakuga-20 — Anime Action & Manga Impact",
        category: "Anti-Mainstream",
        filename: "sakuga_anime_vfx_broadcast_studio.html",
        summary: "HUD anime cel-shaded dengan efek kanvas Sakuga (impact burst, 3D Yutapon cubes, Itano contrails & katakana SFX).",
        native_preset_id: "pack-sakuga-vfx",
        accent: [210, 42, 118, 255],
        bg: [29, 26, 74, 235],
        cam_label: "SAKUGA CAM",
        goal_title: "Sakuga Hype 80%",
        goal_progress: 0.80,
    },
    // --- Hero & Awal (9) ---
    BuiltinTemplateSpec {
        id: "tpl-cozy-grove",
        title: "Cozy Grove Overlay Studio",
        category: "Hero & Awal",
        filename: "cozy_grove_overlay_studio.html",
        summary: "Studio santai bernuansa alam hijau & pastel untuk chill stream.",
        native_preset_id: "pack-cozy-grove",
        accent: [74, 222, 128, 255],
        bg: [22, 32, 26, 220],
        cam_label: "GROVE CAM",
        goal_title: "Cozy Friends 75%",
        goal_progress: 0.75,
    },
    BuiltinTemplateSpec {
        id: "tpl-cyberpunk-oni",
        title: "Cyberpunk Oni Broadcast Studio",
        category: "Hero & Awal",
        filename: "cyberpunk_oni_broadcast_studio.html",
        summary: "Overlay cyber neon bertema Oni untuk gaming kompetitif & esports.",
        native_preset_id: "pack-cyberpunk-oni",
        accent: [236, 72, 153, 255],
        bg: [14, 12, 28, 230],
        cam_label: "ONI CAM",
        goal_title: "Netrunner Goal 80%",
        goal_progress: 0.80,
    },
    BuiltinTemplateSpec {
        id: "tpl-genshin-celestia",
        title: "Genshin Celestia Studio",
        category: "Hero & Awal",
        filename: "genshin_celestia_broadcast_studio.html",
        summary: "Bingkai fantasi langit Celestia bernuansa emas & astral.",
        native_preset_id: "pack-genshin-celestia",
        accent: [250, 204, 21, 255],
        bg: [15, 23, 42, 220],
        cam_label: "TRAVELER CAM",
        goal_title: "Quest Goal 70%",
        goal_progress: 0.70,
    },
    BuiltinTemplateSpec {
        id: "tpl-kaijuu-defense",
        title: "Kaijuu Defense Studio",
        category: "Hero & Awal",
        filename: "kaijuu_defense_broadcast_studio.html",
        summary: "HUD taktis komando pertahanan kaiju dengan indikator peringatan.",
        native_preset_id: "pack-kaijuu-defense",
        accent: [234, 88, 12, 255],
        bg: [18, 20, 24, 230],
        cam_label: "COMMAND CAM",
        goal_title: "Shield Charge 90%",
        goal_progress: 0.90,
    },
    BuiltinTemplateSpec {
        id: "tpl-master-suite",
        title: "Master Stream Suite Studio",
        category: "Hero & Awal",
        filename: "master_stream_suite_studio.html",
        summary: "Paket siaran lengkap serbaguna untuk showcase, talkshow & turnamen.",
        native_preset_id: "pack-master-suite",
        accent: [59, 130, 246, 255],
        bg: [12, 17, 28, 225],
        cam_label: "MAIN STAGE CAM",
        goal_title: "Follower Target 75%",
        goal_progress: 0.75,
    },
    BuiltinTemplateSpec {
        id: "tpl-neobrutalism",
        title: "Neobrutalism Overlay Studio",
        category: "Hero & Awal",
        filename: "neobrutalism_overlay_studio.html",
        summary: "Blok warna tegas pop-art zine Y2K dengan border brutalist.",
        native_preset_id: "pack-neobrutalism",
        accent: [250, 204, 21, 255],
        bg: [20, 20, 24, 240],
        cam_label: "ZINE STAMP CAM",
        goal_title: "Supporter Block 80%",
        goal_progress: 0.80,
    },
    BuiltinTemplateSpec {
        id: "tpl-retro-os",
        title: "Retro Neobrutal OS Studio",
        category: "Hero & Awal",
        filename: "retro_neobrutal_os_studio.html",
        summary: "Window sistem operasi retro 90-an berpadu garis tegas modern.",
        native_preset_id: "pack-retro-os",
        accent: [45, 212, 191, 255],
        bg: [24, 24, 32, 235],
        cam_label: "WIN CAM",
        goal_title: "Memory Goal 65%",
        goal_progress: 0.65,
    },
    BuiltinTemplateSpec {
        id: "tpl-stream-v1",
        title: "Stream Overlay Studio (V1)",
        category: "Hero & Awal",
        filename: "stream_overlay_studio.html",
        summary: "Desain studio kreator modern bersih untuk pemula maupun pro.",
        native_preset_id: "pack-stream-v1",
        accent: [99, 102, 241, 255],
        bg: [15, 23, 42, 225],
        cam_label: "STREAMER CAM",
        goal_title: "Live Goal 70%",
        goal_progress: 0.70,
    },
    BuiltinTemplateSpec {
        id: "tpl-tri-concept",
        title: "Tri-Concept Overlay Studio",
        category: "Hero & Awal",
        filename: "tri_concept_overlay_studio.html",
        summary: "Studio modular tiga konsep sekaligus yang mudah disesuaikan.",
        native_preset_id: "pack-tri-concept",
        accent: [14, 165, 233, 255],
        bg: [14, 20, 30, 225],
        cam_label: "STUDIO CAM",
        goal_title: "Milestone 75%",
        goal_progress: 0.75,
    },
];

/// Returns all 20 free built-in Broadcast Studio HTML overlay templates.
pub fn builtin_html_overlay_templates() -> Vec<HtmlOverlayTemplate> {
    BUILTIN_TEMPLATE_SPECS
        .iter()
        .map(|s| HtmlOverlayTemplate {
            id: s.id.to_string(),
            title: s.title.to_string(),
            category: s.category.to_string(),
            filename: s.filename.to_string(),
            summary: s.summary.to_string(),
            native_preset_id: s.native_preset_id.to_string(),
            accent_rgba: s.accent,
            bg_rgba: s.bg,
            is_builtin: true,
        })
        .collect()
}

fn make_template_pack(spec: &BuiltinTemplateSpec) -> CustomOverlayPack {
    let text_rgba = [248, 250, 252, 255];
    CustomOverlayPack {
        id: spec.native_preset_id.to_string(),
        name: spec.title.to_string(),
        author: "KansoCast Community Pack".to_string(),
        widgets: vec![
            OverlayWidget {
                id: format!("{}-lower", spec.id),
                label: "Lower Third".to_string(),
                kind: OverlayWidgetKind::LowerThird,
                x: 0.03,
                y: 0.85,
                w: 0.36,
                h: 0.10,
                bg_rgba: spec.bg,
                accent_rgba: spec.accent,
                text_rgba,
                title: spec.title.to_ascii_uppercase(),
                subtitle: format!("{} • @yourhandle", spec.category),
                progress: 1.0,
                visible: true,
            },
            OverlayWidget {
                id: format!("{}-goal", spec.id),
                label: "Goal Bar".to_string(),
                kind: OverlayWidgetKind::GoalBar,
                x: 0.03,
                y: 0.04,
                w: 0.28,
                h: 0.055,
                bg_rgba: spec.bg,
                accent_rgba: spec.accent,
                text_rgba,
                title: spec.goal_title.to_string(),
                subtitle: String::new(),
                progress: spec.goal_progress,
                visible: true,
            },
            OverlayWidget {
                id: format!("{}-clock", spec.id),
                label: "Live Clock".to_string(),
                kind: OverlayWidgetKind::Clock,
                x: 0.78,
                y: 0.04,
                w: 0.19,
                h: 0.06,
                bg_rgba: spec.bg,
                accent_rgba: spec.accent,
                text_rgba,
                title: "ON AIR".to_string(),
                subtitle: spec.category.to_string(),
                progress: 1.0,
                visible: true,
            },
            OverlayWidget {
                id: format!("{}-cam", spec.id),
                label: "Webcam Frame".to_string(),
                kind: OverlayWidgetKind::WebcamFrame,
                x: 0.72,
                y: 0.66,
                w: 0.25,
                h: 0.28,
                bg_rgba: [spec.bg[0], spec.bg[1], spec.bg[2], 0],
                accent_rgba: spec.accent,
                text_rgba,
                title: spec.cam_label.to_string(),
                subtitle: String::new(),
                progress: 1.0,
                visible: true,
            },
        ],
    }
}

pub fn builtin_overlay_presets() -> Vec<CustomOverlayPack> {
    let mut presets = vec![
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
    ];
    for spec in BUILTIN_TEMPLATE_SPECS {
        presets.push(make_template_pack(spec));
    }
    presets
}

fn probe_templates_bundle(templates_root: &Path) -> Option<PathBuf> {
    let dir = templates_root.join("broadcast-overlays");
    if dir.is_dir() {
        return Some(dir);
    }
    let archive = templates_root.join("broadcast-overlays.zip");
    if archive.is_file() {
        return Some(archive);
    }
    None
}

pub fn resolve_bundled_templates_dir_with(
    env_dir: Option<PathBuf>,
    cwd: Option<PathBuf>,
    exe_path: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(p) = env_dir {
        if let Some(found) = probe_templates_bundle(&p) {
            return Some(found);
        }
        if p.exists() {
            return Some(p);
        }
    }
    if let Some(c) = cwd {
        if let Some(found) = probe_templates_bundle(&c.join("templates")) {
            return Some(found);
        }
    }
    if let Some(exe) = exe_path {
        if let Some(exe_dir) = exe.parent() {
            if let Some(found) = probe_templates_bundle(&exe_dir.join("templates")) {
                return Some(found);
            }
            if let Some(contents_dir) = exe_dir.parent() {
                if let Some(found) =
                    probe_templates_bundle(&contents_dir.join("Resources").join("templates"))
                {
                    return Some(found);
                }
                if let Some(ws_root) = contents_dir.parent() {
                    if let Some(found) = probe_templates_bundle(&ws_root.join("templates")) {
                        return Some(found);
                    }
                }
            }
        }
    }
    None
}

pub fn resolve_bundled_templates_dir() -> Option<PathBuf> {
    resolve_bundled_templates_dir_with(
        std::env::var("KANSO_TEMPLATES_DIR").ok().map(PathBuf::from),
        std::env::current_dir().ok(),
        std::env::current_exe().ok(),
    )
}

pub fn default_user_templates_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KansoCast")
        .join("templates")
        .join("broadcast-overlays")
}

fn is_safe_single_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('\0')
}

fn is_html_filename(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

fn is_zip_bundle_path(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

fn safe_zip_template_entry_name(raw_name: &str) -> Option<String> {
    if raw_name.ends_with('/')
        || raw_name.ends_with('\\')
        || raw_name.starts_with('/')
        || raw_name.starts_with('\\')
        || raw_name.contains("..")
        || raw_name.contains(':')
        || raw_name.contains('\0')
    {
        return None;
    }
    let parts: Vec<&str> = raw_name
        .split(['/', '\\'])
        .filter(|seg| !seg.is_empty())
        .collect();
    let fname = match parts.as_slice() {
        [single] => *single,
        [parent, child] if *parent == "broadcast-overlays" => *child,
        _ => return None,
    };
    if is_safe_single_filename(fname) && is_allowed_template_ext(fname) {
        Some(fname.to_string())
    } else {
        None
    }
}

fn read_zip_template_entry(zip_path: &Path, filename: &str) -> Result<Option<Vec<u8>>> {
    if !is_safe_single_filename(filename) || !is_allowed_template_ext(filename) {
        return Ok(None);
    }
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for idx in 0..archive.len() {
        let entry = archive.by_index(idx)?;
        if entry.is_dir() {
            continue;
        }
        let Some(raw_name) = entry.name().ok().map(|s| s.into_owned()) else {
            continue;
        };
        let Some(candidate) = safe_zip_template_entry_name(&raw_name) else {
            continue;
        };
        if candidate == filename {
            const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
            if entry.size() > MAX_ENTRY_BYTES {
                return Err(anyhow!(
                    "Template archive entry '{filename}' exceeds max size limit"
                ));
            }
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry.take(MAX_ENTRY_BYTES).read_to_end(&mut buf)?;
            return Ok(Some(buf));
        }
    }
    Ok(None)
}

/// Copies read-only bundled HTML templates (from a directory or `.zip` bundle) into `user_dir`
/// without overwriting user customizations.
pub fn seed_html_templates(bundled_dir: Option<&Path>, user_dir: &Path) -> Result<usize> {
    fs::create_dir_all(user_dir)?;
    let Some(src_path) = bundled_dir else {
        return Ok(0);
    };
    if !src_path.exists() {
        return Ok(0);
    }
    let mut copied = 0usize;
    if is_zip_bundle_path(src_path) {
        let file = fs::File::open(src_path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        for idx in 0..archive.len() {
            let entry = archive.by_index(idx)?;
            if entry.is_dir() {
                continue;
            }
            let Some(raw_name) = entry.name().ok().map(|s| s.into_owned()) else {
                continue;
            };
            let Some(fname) = safe_zip_template_entry_name(&raw_name) else {
                continue;
            };
            if !is_html_filename(&fname) {
                continue;
            }
            let dst_path = user_dir.join(&fname);
            if !dst_path.exists() {
                const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
                let mut buf = Vec::with_capacity(entry.size().min(MAX_ENTRY_BYTES) as usize);
                entry.take(MAX_ENTRY_BYTES).read_to_end(&mut buf)?;
                fs::write(dst_path, buf)?;
                copied += 1;
            }
        }
        return Ok(copied);
    }
    if !src_path.is_dir() {
        return Ok(0);
    }
    for entry in fs::read_dir(src_path)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy();
        if !is_html_filename(name.as_ref()) {
            continue;
        }
        let dst_path = user_dir.join(&name_os);
        if !dst_path.exists() {
            fs::copy(entry.path(), dst_path)?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Lists all 19 built-in templates plus any user-created / duplicated `.html` templates in `user_dir`.
pub fn list_available_html_templates(user_dir: &Path) -> Vec<HtmlOverlayTemplate> {
    let mut out = builtin_html_overlay_templates();
    let known: HashSet<String> = out.iter().map(|t| t.filename.clone()).collect();

    if let Ok(entries) = fs::read_dir(user_dir) {
        let mut custom_files: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|ft| ft.is_file()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                let is_html = Path::new(name)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
                    });
                is_html && !name.eq_ignore_ascii_case("index.html") && !known.contains(name)
            })
            .collect();
        custom_files.sort();
        for fname in custom_files {
            let clean_title = fname
                .trim_end_matches(".html")
                .trim_end_matches(".htm")
                .replace('_', " ");
            out.push(HtmlOverlayTemplate {
                id: format!("custom-{}", fname),
                title: clean_title,
                category: "Custom".to_string(),
                filename: fname,
                summary: "Template overlay kustom milik pengguna (dapat diedit bebas).".to_string(),
                native_preset_id: "pack-cyber-neon".to_string(),
                accent_rgba: [34, 211, 238, 255],
                bg_rgba: [15, 23, 42, 225],
                is_builtin: false,
            });
        }
    }
    out
}

fn sanitize_slug(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !slug.is_empty() {
            slug.push('_');
            prev_sep = true;
        }
    }
    let trimmed = slug.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "custom_overlay".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

/// Duplicates an editable `.html` template inside `user_dir` so creators can customize freely without altering defaults.
pub fn duplicate_html_template(
    user_dir: &Path,
    source_filename: &str,
    custom_label: &str,
) -> Result<HtmlOverlayTemplate> {
    if !is_safe_single_filename(source_filename) {
        return Err(anyhow!("Invalid source template filename '{source_filename}'"));
    }
    fs::create_dir_all(user_dir)?;
    let src_path = user_dir.join(source_filename);
    if !src_path.is_file() {
        return Err(anyhow!("Source template not found: {:?}", src_path));
    }

    let base_slug = sanitize_slug(if custom_label.trim().is_empty() {
        source_filename
            .trim_end_matches(".html")
            .trim_end_matches(".htm")
    } else {
        custom_label
    });
    let prefix = if base_slug.starts_with("custom_") {
        base_slug
    } else {
        format!("custom_{base_slug}")
    };

    let mut dst_name = format!("{prefix}.html");
    let mut suffix_num = 2u32;
    while user_dir.join(&dst_name).exists() {
        dst_name = format!("{prefix}_{suffix_num}.html");
        suffix_num += 1;
    }

    let mut html = fs::read_to_string(&src_path)?;
    let title_label = if custom_label.trim().is_empty() {
        dst_name.trim_end_matches(".html").replace('_', " ")
    } else {
        custom_label.trim().to_string()
    };
    if let (Some(a), Some(b)) = (html.find("<title>"), html.find("</title>")) {
        if b > a + 7 {
            let safe_title = title_label.replace('<', "").replace('>', "");
            html = format!("{}<title>{safe_title}</title>{}", &html[..a], &html[b + 8..]);
        }
    }
    fs::write(user_dir.join(&dst_name), html)?;

    Ok(HtmlOverlayTemplate {
        id: format!("custom-{dst_name}"),
        title: title_label,
        category: "Custom".to_string(),
        filename: dst_name,
        summary: "Salinan template kustom milik pengguna (dapat diedit bebas).".to_string(),
        native_preset_id: "pack-cyber-neon".to_string(),
        accent_rgba: [34, 211, 238, 255],
        bg_rgba: [15, 23, 42, 225],
        is_builtin: false,
    })
}

/// Restores a built-in `.html` template in `user_dir` back to the factory copy inside `bundled_dir`
/// (supporting both unpacked directories and compressed `.zip` bundles).
pub fn reset_html_template_to_default(
    bundled_dir: &Path,
    user_dir: &Path,
    filename: &str,
) -> Result<()> {
    if !is_safe_single_filename(filename) {
        return Err(anyhow!("Invalid template filename '{filename}'"));
    }
    let is_known_builtin = filename == "index.html"
        || BUILTIN_TEMPLATE_SPECS
            .iter()
            .any(|spec| spec.filename == filename);
    if !is_known_builtin {
        return Err(anyhow!("'{filename}' is not a built-in template"));
    }
    fs::create_dir_all(user_dir)?;
    if is_zip_bundle_path(bundled_dir) {
        let bytes = read_zip_template_entry(bundled_dir, filename)?
            .ok_or_else(|| anyhow!("Bundled template '{filename}' missing in archive {:?}", bundled_dir))?;
        fs::write(user_dir.join(filename), bytes)?;
        return Ok(());
    }
    let src = bundled_dir.join(filename);
    if !src.is_file() {
        return Err(anyhow!("Bundled template source missing: {:?}", src));
    }
    fs::copy(src, user_dir.join(filename))?;
    Ok(())
}

/// Deletes a user-created custom `.html` template inside `user_dir` while protecting built-in templates and `index.html`.
pub fn delete_custom_html_template(user_dir: &Path, filename: &str) -> Result<()> {
    if !is_safe_single_filename(filename) {
        return Err(anyhow!("Nama file template tidak valid: '{filename}'"));
    }
    let is_builtin = filename.eq_ignore_ascii_case("index.html")
        || BUILTIN_TEMPLATE_SPECS
            .iter()
            .any(|spec| spec.filename == filename);
    if is_builtin {
        return Err(anyhow!(
            "Template bawaan '{filename}' dilindungi dan tidak dapat dihapus (gunakan Reset Bawaan)."
        ));
    }
    let target = user_dir.join(filename);
    if !target.is_file() {
        return Err(anyhow!("File template kustom '{filename}' tidak ditemukan"));
    }
    fs::remove_file(&target)?;
    Ok(())
}

/// Returns `true` when `pack_id` belongs to a built-in native overlay pack preset.
pub fn is_builtin_overlay_pack_id(pack_id: &str) -> bool {
    builtin_overlay_presets().iter().any(|p| p.id == pack_id)
}

/// Loads persisted native overlay packs and merges any newly added built-in presets cleanly.
pub fn load_overlay_packs_merged(path: &Path) -> Vec<CustomOverlayPack> {
    let mut packs = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<CustomOverlayPack>>(&s).ok())
        .unwrap_or_else(builtin_overlay_presets);

    for builtin in builtin_overlay_presets() {
        if !packs.iter().any(|p| p.id == builtin.id) {
            packs.push(builtin);
        }
    }
    packs
}

/// Persists customized native overlay packs to JSON inside user config storage.
pub fn save_overlay_packs(packs: &[CustomOverlayPack], path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(packs)?)?;
    Ok(())
}

/// Localhost-only HTTP static server (`127.0.0.1`) serving editable Broadcast Studio templates.
pub struct OverlayTemplateServer {
    port: u16,
    user_dir: PathBuf,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl OverlayTemplateServer {
    pub fn start(port: u16, user_dir: PathBuf, bundled_dir: Option<PathBuf>) -> Result<Self> {
        seed_html_templates(bundled_dir.as_deref(), &user_dir)?;

        let listener = TcpListener::bind(("127.0.0.1", port))
            .with_context(|| format!("Bind OverlayTemplateServer on 127.0.0.1:{port}"))?;
        let actual_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let stop = Arc::new(AtomicBool::new(false));
        let s_ref = stop.clone();
        let u_dir = user_dir.clone();
        let b_dir = bundled_dir;

        let handle = thread::Builder::new()
            .name("kanso-overlay-templates".to_string())
            .spawn(move || {
                while !s_ref.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            serve_template_request(stream, &u_dir, b_dir.as_deref());
                        }
                        Err(ref err) if err.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(15));
                        }
                        Err(err) => {
                            warn!("OverlayTemplateServer accept error: {err}");
                            thread::sleep(Duration::from_millis(40));
                        }
                    }
                }
            })?;

        info!(
            "OverlayTemplateServer listening at http://127.0.0.1:{actual_port} (user dir {:?})",
            user_dir
        );
        Ok(Self {
            port: actual_port,
            user_dir,
            stop,
            handle: Some(handle),
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn hub_url(&self) -> String {
        format!("{}/index.html", self.base_url())
    }

    pub fn template_url(&self, filename: &str) -> String {
        let clean = filename.trim_start_matches('/');
        format!("{}/{}", self.base_url(), clean)
    }

    pub fn user_dir(&self) -> &Path {
        &self.user_dir
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for OverlayTemplateServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn content_type_for_filename(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn is_allowed_template_ext(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "html" | "htm" | "css" | "js" | "svg" | "png" | "json" | "txt"
            )
        })
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn serve_template_request(
    mut stream: TcpStream,
    user_dir: &Path,
    bundled_dir: Option<&Path>,
) {
    // BSD/macOS inherits O_NONBLOCK from the non-blocking listener onto accepted sockets.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    if method != "GET" && method != "HEAD" {
        write_http_response(&mut stream, "405 Method Not Allowed", "text/plain; charset=utf-8", b"Method Not Allowed");
        return;
    }

    let raw_path = target
        .split(['?', '#'])
        .next()
        .unwrap_or("/")
        .trim_start_matches('/');

    if raw_path == "api/templates" {
        let json = serde_json::to_vec(&list_available_html_templates(user_dir))
            .unwrap_or_else(|_| b"[]".to_vec());
        if method == "HEAD" {
            write_http_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[]);
        } else {
            write_http_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
        }
        return;
    }

    let filename = if raw_path.is_empty() { "index.html" } else { raw_path };
    if !is_safe_single_filename(filename) || !is_allowed_template_ext(filename) {
        write_http_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", b"Forbidden");
        return;
    }

    let candidate_user = user_dir.join(filename);
    let body_bytes = if candidate_user.is_file() {
        fs::read(candidate_user).ok()
    } else if let Some(b) = bundled_dir {
        if is_zip_bundle_path(b) {
            read_zip_template_entry(b, filename).ok().flatten()
        } else {
            let p = b.join(filename);
            if p.is_file() { fs::read(p).ok() } else { None }
        }
    } else {
        None
    };

    match body_bytes {
        Some(bytes) => {
            let ct = content_type_for_filename(filename);
            if method == "HEAD" {
                write_http_response(&mut stream, "200 OK", ct, &[]);
            } else {
                write_http_response(&mut stream, "200 OK", ct, &bytes);
            }
        }
        None => {
            write_http_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found");
        }
    }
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

    #[test]
    fn builtin_catalog_covers_all_20_templates_and_matching_native_presets() {
        let html_templates = builtin_html_overlay_templates();
        let native_presets = builtin_overlay_presets();
        assert_eq!(html_templates.len(), 20);
        assert!(native_presets.len() >= 23);
        assert!(html_templates.iter().any(|t| t.id == "tpl-sakuga-vfx"));
        assert!(native_presets.iter().any(|p| p.id == "pack-sakuga-vfx"));

        let mut seen_ids = HashSet::new();
        for tpl in &html_templates {
            assert!(seen_ids.insert(tpl.id.clone()), "Duplicate template id: {}", tpl.id);
            assert!(
                native_presets.iter().any(|p| p.id == tpl.native_preset_id),
                "Missing native preset '{}' for HTML template '{}'",
                tpl.native_preset_id,
                tpl.filename
            );
        }
    }

    #[test]
    fn seeds_duplicates_resets_and_serves_html_templates_over_localhost() {
        let dir = std::env::temp_dir().join(format!("kanso_tpl_srv_{}", uuid::Uuid::new_v4()));
        let bundled = dir.join("bundled");
        let user = dir.join("user");
        fs::create_dir_all(&bundled).unwrap();

        fs::write(bundled.join("index.html"), "<html><title>Hub</title></html>").unwrap();
        fs::write(
            bundled.join("solari_airport_broadcast_studio.html"),
            "<html><head><title>Solari Original</title></head><body>V1</body></html>",
        )
        .unwrap();

        let seeded = seed_html_templates(Some(&bundled), &user).expect("seed");
        assert_eq!(seeded, 2);

        // User edits must survive re-seeding
        fs::write(
            user.join("solari_airport_broadcast_studio.html"),
            "<html><head><title>Solari Edited</title></head><body>CUSTOM</body></html>",
        )
        .unwrap();
        assert_eq!(seed_html_templates(Some(&bundled), &user).unwrap(), 0);
        assert!(
            fs::read_to_string(user.join("solari_airport_broadcast_studio.html"))
                .unwrap()
                .contains("CUSTOM")
        );

        // Duplication creates independent editable custom copy
        let dup = duplicate_html_template(&user, "solari_airport_broadcast_studio.html", "My Airport")
            .expect("duplicate");
        assert!(!dup.is_builtin);
        assert_eq!(dup.category, "Custom");
        assert!(user.join(&dup.filename).exists());
        assert!(
            fs::read_to_string(user.join(&dup.filename))
                .unwrap()
                .contains("<title>My Airport</title>")
        );

        let all = list_available_html_templates(&user);
        assert!(all.iter().any(|t| t.filename == dup.filename && t.category == "Custom"));

        // Reset restores bundled original without deleting custom duplicate
        reset_html_template_to_default(&bundled, &user, "solari_airport_broadcast_studio.html")
            .expect("reset");
        assert!(
            fs::read_to_string(user.join("solari_airport_broadcast_studio.html"))
                .unwrap()
                .contains("Solari Original")
        );
        assert!(user.join(&dup.filename).exists());

        // Merged native pack persistence
        let pack_file = dir.join("overlay_packs.json");
        let mut packs = load_overlay_packs_merged(&pack_file);
        assert!(packs.iter().any(|p| p.id == "pack-solari-07"));
        packs[0].name = "Edited Cyber Name".to_string();
        save_overlay_packs(&packs, &pack_file).expect("save packs");
        let reloaded = load_overlay_packs_merged(&pack_file);
        assert_eq!(reloaded[0].name, "Edited Cyber Name");

        // Localhost HTTP server serves pages + API and blocks path traversal
        let mut srv = OverlayTemplateServer::start(0, user.clone(), Some(bundled.clone()))
            .expect("start server");
        let hub_body = ureq::get(&srv.hub_url())
            .call()
            .expect("GET hub")
            .into_body()
            .read_to_string()
            .expect("read hub");
        assert!(hub_body.contains("Hub"));

        let api_body = ureq::get(&format!("{}/api/templates", srv.base_url()))
            .call()
            .expect("GET api")
            .into_body()
            .read_to_string()
            .expect("read api");
        assert!(api_body.contains(&dup.filename));

        let mut sock = TcpStream::connect(srv.base_url().trim_start_matches("http://")).unwrap();
        sock.write_all(b"GET /../secret.txt HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        let _ = sock.read_to_string(&mut resp);
        assert!(
            resp.starts_with("HTTP/1.1 403") || resp.starts_with("HTTP/1.1 404"),
            "Traversal must be blocked: {resp}"
        );

        srv.stop();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn deletes_custom_html_template_while_protecting_builtins() {
        let dir = std::env::temp_dir().join(format!("kanso_tpl_del_{}", uuid::Uuid::new_v4()));
        let user = dir.join("user");
        fs::create_dir_all(&user).unwrap();
        fs::write(user.join("index.html"), "<html>hub</html>").unwrap();
        fs::write(
            user.join("solari_airport_broadcast_studio.html"),
            "<html><title>Solari</title></html>",
        )
        .unwrap();

        let dup = duplicate_html_template(&user, "solari_airport_broadcast_studio.html", "Airport Edit")
            .expect("duplicate");
        assert!(list_available_html_templates(&user)
            .iter()
            .any(|t| t.filename == dup.filename));

        assert!(delete_custom_html_template(&user, "solari_airport_broadcast_studio.html").is_err());
        assert!(delete_custom_html_template(&user, "index.html").is_err());
        assert!(delete_custom_html_template(&user, "../evil.html").is_err());

        delete_custom_html_template(&user, &dup.filename).expect("delete custom");
        assert!(!user.join(&dup.filename).exists());
        assert!(!list_available_html_templates(&user)
            .iter()
            .any(|t| t.filename == dup.filename));

        assert!(is_builtin_overlay_pack_id("pack-solari-07"));
        assert!(!is_builtin_overlay_pack_id("pack-custom-123"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn seeds_resets_and_serves_html_templates_from_zip_archive() {
        let dir = std::env::temp_dir().join(format!("kanso_tpl_zip_{}", uuid::Uuid::new_v4()));
        let tpl_root = dir.join("templates");
        let user = dir.join("user");
        fs::create_dir_all(&tpl_root).unwrap();
        let zip_path = tpl_root.join("broadcast-overlays.zip");

        {
            let file = fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file("index.html", opts).unwrap();
            writer.write_all(b"<html><title>ZipHub</title></html>").unwrap();
            writer
                .start_file("solari_airport_broadcast_studio.html", opts)
                .unwrap();
            writer
                .write_all(b"<html><title>Solari Zip</title><body>ZIP_ORIG</body></html>")
                .unwrap();
            // Zip-slip / unexpected nesting must be ignored cleanly
            writer.start_file("../evil.html", opts).unwrap();
            writer.write_all(b"bad").unwrap();
            writer.finish().unwrap();
        }

        let resolved = resolve_bundled_templates_dir_with(None, Some(dir.clone()), None)
            .expect("resolve templates/broadcast-overlays.zip");
        assert_eq!(resolved, zip_path);

        let seeded = seed_html_templates(Some(&resolved), &user).expect("seed zip");
        assert_eq!(seeded, 2);
        assert!(user.join("index.html").is_file());
        assert!(user.join("solari_airport_broadcast_studio.html").is_file());
        assert!(!dir.join("evil.html").exists());

        // Edits preserved across re-seed
        fs::write(user.join("solari_airport_broadcast_studio.html"), "USER_EDIT").unwrap();
        assert_eq!(seed_html_templates(Some(&resolved), &user).unwrap(), 0);
        assert_eq!(
            fs::read_to_string(user.join("solari_airport_broadcast_studio.html")).unwrap(),
            "USER_EDIT"
        );

        // Reset restores from zip archive
        reset_html_template_to_default(&resolved, &user, "solari_airport_broadcast_studio.html")
            .expect("reset from zip");
        assert!(fs::read_to_string(user.join("solari_airport_broadcast_studio.html"))
            .unwrap()
            .contains("ZIP_ORIG"));

        // Localhost server falls back to zip entry even when user copy is absent
        fs::remove_file(user.join("index.html")).unwrap();
        let mut srv = OverlayTemplateServer::start(0, user.clone(), Some(resolved.clone()))
            .expect("start server with zip");
        let body = ureq::get(&srv.hub_url())
            .call()
            .expect("GET hub")
            .into_body()
            .read_to_string()
            .unwrap();
        assert!(body.contains("ZipHub"));
        srv.stop();

        let _ = fs::remove_dir_all(dir);
    }
}
