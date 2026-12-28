use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResponsiveTier {
    Portrait,
    HalfScreen,
    Standard,
    Ultrawide,
}

impl ResponsiveTier {
    pub fn label(self) -> &'static str {
        match self {
            ResponsiveTier::Portrait => "Portrait Vertikal",
            ResponsiveTier::HalfScreen => "Split / Kompak",
            ResponsiveTier::Standard => "Standard",
            ResponsiveTier::Ultrawide => "Ultrawide 21:9",
        }
    }
}

pub fn classify_tier(vp_w: f32, vp_h: f32) -> ResponsiveTier {
    let h = vp_h.max(1.0);
    if h >= vp_w.max(1.0) * 1.25 {
        ResponsiveTier::Portrait
    } else if vp_w < 1120.0 {
        ResponsiveTier::HalfScreen
    } else if vp_w >= 1760.0 && (vp_w / h) >= 1.75 {
        ResponsiveTier::Ultrawide
    } else {
        ResponsiveTier::Standard
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedLayout {
    pub workspace_mode_on_air: bool,
    pub layout_preset_key: String,
    pub simple_mode: bool,
    pub auto_on_air_mode: bool,
    pub auto_focus_on_air: bool,
    pub standard_dock_w: f32,
    pub standard_deck_h: f32,
    pub ultrawide_left_w: f32,
    pub ultrawide_dock_w: f32,
    pub ultrawide_deck_h: f32,
    pub ultrawide_dual_dock: bool,
    pub portrait_chat_h: f32,
    pub show_safe_zone: bool,
    pub show_canvas_handles: bool,
    pub snap_enabled: bool,
    pub sakuga_vfx_enabled: bool,
    pub language_code: String,
}

impl Default for PersistedLayout {
    fn default() -> Self {
        Self {
            workspace_mode_on_air: false,
            layout_preset_key: "creator".to_string(),
            simple_mode: true,
            auto_on_air_mode: true,
            auto_focus_on_air: false,
            standard_dock_w: 336.0,
            standard_deck_h: 232.0,
            ultrawide_left_w: 264.0,
            ultrawide_dock_w: 360.0,
            ultrawide_deck_h: 168.0,
            ultrawide_dual_dock: true,
            portrait_chat_h: 340.0,
            show_safe_zone: true,
            show_canvas_handles: true,
            snap_enabled: true,
            sakuga_vfx_enabled: false,
            language_code: "id".to_string(),
        }
    }
}

pub fn layout_file_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("KansoCast").join("layout_v2.json")
}

pub fn load_layout_from(path: &Path) -> PersistedLayout {
    let Ok(raw) = fs::read_to_string(path) else {
        return PersistedLayout::default();
    };
    serde_json::from_str::<PersistedLayout>(&raw).unwrap_or_default()
}

pub fn save_layout_to(path: &Path, layout: &PersistedLayout) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(layout)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_layout() -> PersistedLayout {
    load_layout_from(&layout_file_path())
}

pub fn save_layout(layout: &PersistedLayout) {
    let _ = save_layout_to(&layout_file_path(), layout);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputedGeometry {
    pub tier: ResponsiveTier,
    pub left_sidebar_w: f32,
    pub right_dock_w: f32,
    pub dual_right_dock: bool,
    pub dock_as_drawer: bool,
    pub deck_h: f32,
    pub portrait_dock_h: f32,
    pub center_col_w: f32,
    pub merge_scenes_layers: bool,
    pub stage_box_w: f32,
    pub stage_box_h: f32,
}

pub fn compute_geometry(
    vp_w: f32,
    vp_h: f32,
    dock_visible: bool,
    banner_h: f32,
    layout: &PersistedLayout,
) -> ComputedGeometry {
    let tier = classify_tier(vp_w, vp_h);
    let inner_h = (vp_h - 48.0 - 24.0 - banner_h).max(320.0);

    match tier {
        ResponsiveTier::Portrait => {
            let deck_h = (inner_h * 0.19).clamp(184.0, 224.0);
            let portrait_dock_h = if dock_visible {
                layout.portrait_chat_h.clamp(220.0, (inner_h * 0.40).max(240.0))
            } else {
                0.0
            };
            let split_space = if dock_visible { 12.0 } else { 6.0 };
            let stage_box_w = (vp_w - 16.0).max(220.0);
            let stage_box_h = (inner_h - deck_h - portrait_dock_h - split_space - 16.0).max(160.0);
            ComputedGeometry {
                tier,
                left_sidebar_w: 0.0,
                right_dock_w: 0.0,
                dual_right_dock: false,
                dock_as_drawer: false,
                deck_h,
                portrait_dock_h,
                center_col_w: vp_w,
                merge_scenes_layers: true,
                stage_box_w,
                stage_box_h,
            }
        }
        ResponsiveTier::HalfScreen => {
            let deck_h = layout
                .standard_deck_h
                .clamp(182.0, (inner_h * 0.31).max(196.0));
            let right_dock_w = if dock_visible {
                layout
                    .standard_dock_w
                    .clamp(280.0, (vp_w * 0.46).max(300.0))
                    .min((vp_w - 48.0).max(260.0))
            } else {
                0.0
            };
            ComputedGeometry {
                tier,
                left_sidebar_w: 0.0,
                right_dock_w,
                dual_right_dock: false,
                dock_as_drawer: dock_visible,
                deck_h,
                portrait_dock_h: 0.0,
                center_col_w: vp_w,
                merge_scenes_layers: true,
                stage_box_w: (vp_w - 16.0).max(220.0),
                stage_box_h: (inner_h - deck_h - 6.0 - 16.0).max(160.0),
            }
        }
        ResponsiveTier::Ultrawide => {
            let left_sidebar_w = layout.ultrawide_left_w.clamp(224.0, 340.0);
            let dual_right_dock = dock_visible && layout.ultrawide_dual_dock && vp_w >= 2240.0;
            let right_dock_w = if !dock_visible {
                0.0
            } else if dual_right_dock {
                656.0
            } else {
                layout
                    .ultrawide_dock_w
                    .clamp(300.0, (vp_w * 0.28).max(360.0))
            };
            let right_taken = if dock_visible { right_dock_w + 6.0 } else { 0.0 };
            let center_col_w = (vp_w - left_sidebar_w - 6.0 - right_taken).max(620.0);
            let deck_h = layout
                .ultrawide_deck_h
                .clamp(150.0, (inner_h * 0.28).max(176.0));
            ComputedGeometry {
                tier,
                left_sidebar_w,
                right_dock_w,
                dual_right_dock,
                dock_as_drawer: false,
                deck_h,
                portrait_dock_h: 0.0,
                center_col_w,
                merge_scenes_layers: false,
                stage_box_w: (center_col_w - 16.0).max(320.0),
                stage_box_h: (inner_h - deck_h - 6.0 - 16.0).max(220.0),
            }
        }
        ResponsiveTier::Standard => {
            let right_dock_w = if dock_visible {
                layout
                    .standard_dock_w
                    .clamp(264.0, (vp_w * 0.35).max(300.0))
            } else {
                0.0
            };
            let right_taken = if dock_visible { right_dock_w + 6.0 } else { 0.0 };
            let center_col_w = (vp_w - right_taken).max(480.0);
            let deck_h = layout
                .standard_deck_h
                .clamp(176.0, (inner_h * 0.35).max(210.0));
            let merge_scenes_layers = center_col_w < 840.0;
            ComputedGeometry {
                tier,
                left_sidebar_w: 0.0,
                right_dock_w,
                dual_right_dock: false,
                dock_as_drawer: false,
                deck_h,
                portrait_dock_h: 0.0,
                center_col_w,
                merge_scenes_layers,
                stage_box_w: (center_col_w - 16.0).max(240.0),
                stage_box_h: (inner_h - deck_h - 6.0 - 16.0).max(160.0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_modern_display_ratios() {
        assert_eq!(classify_tier(1080.0, 1920.0), ResponsiveTier::Portrait);
        assert_eq!(classify_tier(960.0, 1040.0), ResponsiveTier::HalfScreen);
        assert_eq!(classify_tier(760.0, 580.0), ResponsiveTier::HalfScreen);
        assert_eq!(classify_tier(1280.0, 720.0), ResponsiveTier::Standard);
        assert_eq!(classify_tier(1380.0, 860.0), ResponsiveTier::Standard);
        assert_eq!(classify_tier(1920.0, 1200.0), ResponsiveTier::Standard);
        assert_eq!(classify_tier(2560.0, 1080.0), ResponsiveTier::Ultrawide);
        assert_eq!(classify_tier(3440.0, 1440.0), ResponsiveTier::Ultrawide);
    }

    #[test]
    fn geometry_fits_all_extremes_without_overflow() {
        let layout = PersistedLayout::default();

        let g_snap = compute_geometry(760.0, 580.0, true, 0.0, &layout);
        assert_eq!(g_snap.tier, ResponsiveTier::HalfScreen);
        assert!(g_snap.dock_as_drawer);
        assert!(g_snap.merge_scenes_layers);
        assert_eq!(g_snap.center_col_w, 760.0);
        assert!(g_snap.stage_box_h >= 160.0);

        let g_960 = compute_geometry(960.0, 1040.0, true, 24.0, &layout);
        assert_eq!(g_960.tier, ResponsiveTier::HalfScreen);
        assert!(g_960.merge_scenes_layers);
        assert!(g_960.stage_box_w >= 900.0);

        let g_port = compute_geometry(1080.0, 1920.0, true, 0.0, &layout);
        assert_eq!(g_port.tier, ResponsiveTier::Portrait);
        assert!(g_port.portrait_dock_h >= 220.0);
        assert!(g_port.merge_scenes_layers);
        assert!(g_port.stage_box_h >= 900.0);

        let g_uw = compute_geometry(2560.0, 1080.0, true, 0.0, &layout);
        assert_eq!(g_uw.tier, ResponsiveTier::Ultrawide);
        assert!(g_uw.dual_right_dock);
        assert!(g_uw.left_sidebar_w >= 224.0);
        assert!(g_uw.center_col_w >= 1400.0);
    }

    #[test]
    fn persisted_layout_round_trips_json() {
        assert!(!PersistedLayout::default().sakuga_vfx_enabled);
        assert_eq!(PersistedLayout::default().language_code, "id");
        let orig = PersistedLayout {
            workspace_mode_on_air: true,
            standard_dock_w: 380.0,
            ultrawide_dual_dock: false,
            snap_enabled: false,
            sakuga_vfx_enabled: true,
            language_code: "en".to_string(),
            ..PersistedLayout::default()
        };
        let tmp = std::env::temp_dir().join("kanso_test_layout_v2.json");
        save_layout_to(&tmp, &orig).unwrap();
        let loaded = load_layout_from(&tmp);
        assert_eq!(loaded, orig);
        let _ = fs::remove_file(tmp);
    }
}
