use std::collections::HashMap;
use serde::{Deserialize, Serialize};

/// Minimum decibel floor shown on audio meters.
pub const DB_FLOOR: f32 = -60.0;

/// Represents a capture source target discovered on Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CaptureTargetKind {
    Monitor {
        index: usize,
        name: String,
        width: u32,
        height: u32,
        #[serde(rename = "isPrimary")]
        is_primary: bool,
    },
    Window {
        hwnd: isize,
        title: String,
    },
}

/// Output canvas aspect and resolution presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CanvasPreset {
    Landscape1080p,
    Landscape720p,
    Portrait1080p,
    DualPreview,
}

impl CanvasPreset {
    /// Returns `(width, height)` in pixels for this canvas preset.
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            CanvasPreset::Landscape1080p => (1920, 1080),
            CanvasPreset::Landscape720p => (1280, 720),
            CanvasPreset::Portrait1080p => (1080, 1920),
            CanvasPreset::DualPreview => (1920, 1080),
        }
    }

    pub fn is_portrait(&self) -> bool {
        matches!(self, CanvasPreset::Portrait1080p)
    }
}

/// Selective Recording visibility mode (Streamlabs-style per-layer routing).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerVisibility {
    Both,
    StreamOnly,
    RecordOnly,
}

/// Per-canvas normalized `[0.0..=1.0]` placement, crop, opacity, and corner radius.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerTransform {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub crop_left: f32,
    pub crop_right: f32,
    pub crop_top: f32,
    pub crop_bottom: f32,
    pub opacity: f32,
    pub corner_radius: f32,
    pub locked: bool,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub rotation_deg: f32,
}

impl Default for LayerTransform {
    fn default() -> Self {
        Self::full_canvas()
    }
}

impl LayerTransform {
    pub fn full_canvas() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            crop_left: 0.0,
            crop_right: 0.0,
            crop_top: 0.0,
            crop_bottom: 0.0,
            opacity: 1.0,
            corner_radius: 0.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        }
    }

    pub fn pip_bottom_right() -> Self {
        Self {
            x: 0.72,
            y: 0.67,
            w: 0.25,
            h: 0.28,
            crop_left: 0.0,
            crop_right: 0.0,
            crop_top: 0.0,
            crop_bottom: 0.0,
            opacity: 1.0,
            corner_radius: 14.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        }
    }

    pub fn portrait_top_webcam() -> Self {
        Self {
            x: 0.04,
            y: 0.04,
            w: 0.92,
            h: 0.34,
            crop_left: 0.1,
            crop_right: 0.1,
            crop_top: 0.0,
            crop_bottom: 0.0,
            opacity: 1.0,
            corner_radius: 16.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        }
    }

    pub fn portrait_bottom_game() -> Self {
        Self {
            x: 0.0,
            y: 0.40,
            w: 1.0,
            h: 0.56,
            crop_left: 0.22,
            crop_right: 0.22,
            crop_top: 0.0,
            crop_bottom: 0.0,
            opacity: 1.0,
            corner_radius: 0.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        }
    }

    pub fn lower_third() -> Self {
        Self {
            x: 0.03,
            y: 0.86,
            w: 0.42,
            h: 0.09,
            crop_left: 0.0,
            crop_right: 0.0,
            crop_top: 0.0,
            crop_bottom: 0.0,
            opacity: 0.96,
            corner_radius: 8.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        }
    }
}

/// GPU webcam beautify/LUT/blur enhancement parameters (`mod.webcam-enhance`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebcamEnhanceConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub exposure: f32,
    #[serde(default)]
    pub temperature: f32,
    #[serde(default)]
    pub tint: f32,
    #[serde(default)]
    pub skin_smooth: f32,
    #[serde(default)]
    pub sharpen: f32,
    #[serde(default)]
    pub lut_preset: u32,
    #[serde(default)]
    pub bg_blur_strength: f32,
    #[serde(default)]
    pub bg_blur_mode: u32,
}

impl Default for WebcamEnhanceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            exposure: 0.0,
            temperature: 0.0,
            tint: 0.0,
            skin_smooth: 0.0,
            sharpen: 0.0,
            lut_preset: 0,
            bg_blur_strength: 0.0,
            bg_blur_mode: 0,
        }
    }
}

/// Regional pixelate / blur zone applied inside a layer's normalized `[0.0..=1.0]` rectangle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyBlurMask {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_privacy_x")]
    pub x: f32,
    #[serde(default = "default_privacy_y")]
    pub y: f32,
    #[serde(default = "default_privacy_w")]
    pub w: f32,
    #[serde(default = "default_privacy_h")]
    pub h: f32,
    /// Blur / mosaic strength `[0.0..=1.0]`.
    #[serde(default = "default_privacy_strength")]
    pub strength: f32,
    /// `true` = coarse pixel mosaic, `false` = smooth frosted blur.
    #[serde(default = "default_true")]
    pub pixelate: bool,
}

fn default_privacy_x() -> f32 {
    0.05
}
fn default_privacy_y() -> f32 {
    0.05
}
fn default_privacy_w() -> f32 {
    0.28
}
fn default_privacy_h() -> f32 {
    0.16
}
fn default_privacy_strength() -> f32 {
    0.75
}

impl Default for PrivacyBlurMask {
    fn default() -> Self {
        Self {
            enabled: false,
            x: default_privacy_x(),
            y: default_privacy_y(),
            w: default_privacy_w(),
            h: default_privacy_h(),
            strength: default_privacy_strength(),
            pixelate: true,
        }
    }
}

/// GPU shader filter parameters applied per layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerFilter {
    pub chroma_key_enabled: bool,
    pub chroma_key_color: [u8; 3],
    pub chroma_similarity: f32,
    pub chroma_smoothness: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    #[serde(default)]
    pub enhance: WebcamEnhanceConfig,
    #[serde(default)]
    pub privacy_blur: PrivacyBlurMask,
}

impl Default for LayerFilter {
    fn default() -> Self {
        Self {
            chroma_key_enabled: false,
            chroma_key_color: [0, 255, 0],
            chroma_similarity: 0.35,
            chroma_smoothness: 0.12,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            enhance: WebcamEnhanceConfig::default(),
            privacy_blur: PrivacyBlurMask::default(),
        }
    }
}

/// Transition animation style when switching scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    Cut,
    Fade,
    SlideLeft,
    MoveMorph,
}

/// Scene transition configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionConfig {
    pub kind: TransitionKind,
    pub duration_ms: u32,
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Fade,
            duration_ms: 300,
        }
    }
}

/// Discovered webcam / capture device metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebcamDeviceInfo {
    pub index: usize,
    pub name: String,
    pub description: String,
}

/// Kind of layer inside a scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SourceKind {
    DisplayCapture,
    WindowCapture,
    Webcam {
        device_index: usize,
        device_name: String,
    },
    Image {
        path: String,
    },
    MediaVideo {
        path: String,
        #[serde(default = "default_true")]
        looping: bool,
        #[serde(default = "default_true")]
        playing: bool,
    },
    Text {
        content: String,
        font_size: f32,
        color: [u8; 4],
        bg_color: Option<[u8; 4]>,
    },
    ColorBackdrop {
        color_a: [u8; 4],
        color_b: [u8; 4],
    },
    AlertOverlay,
    ChatOverlay,
    ModuleFeed {
        module_id: String,
        feed_id: String,
    },
}

/// A single layer within a Scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneLayer {
    pub id: String,
    pub name: String,
    pub source_kind: SourceKind,
    pub enabled: bool,
    pub visibility: LayerVisibility,
    pub landscape: LayerTransform,
    pub portrait: LayerTransform,
    pub filter: LayerFilter,
}

impl SceneLayer {
    pub fn transform_for(&self, is_portrait: bool) -> &LayerTransform {
        if is_portrait {
            &self.portrait
        } else {
            &self.landscape
        }
    }

    pub fn transform_for_mut(&mut self, is_portrait: bool) -> &mut LayerTransform {
        if is_portrait {
            &mut self.portrait
        } else {
            &mut self.landscape
        }
    }
}

fn default_theme_name() -> String {
    "Sakura Pastel (Anime)".to_string()
}

/// Color palette theme for KansoCast UI (`.kansotheme`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KansoTheme {
    pub name: String,
    pub bg_root: [u8; 3],
    pub bg_panel: [u8; 3],
    pub bg_card: [u8; 3],
    pub bg_control: [u8; 3],
    pub border: [u8; 3],
    pub accent_primary: [u8; 3],
    pub accent_secondary: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_muted: [u8; 3],
}

/// Built-in creator themes selectable in the UI or exported as `.kansotheme`.
pub fn builtin_themes() -> Vec<KansoTheme> {
    vec![
        // 60:30:10 Flagship Pro Themes (Obsidian Craft, Alabaster Studio, Field Console, Graphite Deck)
        // plus curated Anime, Retro, and Neo-Brutalism skins.
        KansoTheme {
            name: "Obsidian Craft (Craft)".to_string(),
            bg_root: [13, 15, 19],
            bg_panel: [18, 21, 27],
            bg_card: [24, 28, 36],
            bg_control: [33, 38, 49],
            border: [46, 53, 68],
            accent_primary: [110, 142, 255],
            accent_secondary: [72, 206, 174],
            text_primary: [236, 240, 246],
            text_muted: [142, 152, 170],
        },
        KansoTheme {
            name: "Alabaster Studio (Craft)".to_string(),
            bg_root: [244, 245, 247],
            bg_panel: [250, 251, 252],
            bg_card: [255, 255, 255],
            bg_control: [236, 238, 242],
            border: [214, 219, 226],
            accent_primary: [79, 70, 229],
            accent_secondary: [13, 148, 136],
            text_primary: [24, 27, 34],
            text_muted: [92, 100, 114],
        },
        KansoTheme {
            name: "Field Console (Console)".to_string(),
            bg_root: [232, 231, 226],
            bg_panel: [240, 239, 235],
            bg_card: [248, 247, 244],
            bg_control: [222, 220, 213],
            border: [186, 183, 174],
            accent_primary: [214, 66, 18],
            accent_secondary: [44, 104, 152],
            text_primary: [26, 27, 29],
            text_muted: [88, 90, 94],
        },
        KansoTheme {
            name: "Graphite Deck (Console)".to_string(),
            bg_root: [20, 21, 24],
            bg_panel: [27, 29, 33],
            bg_card: [34, 36, 41],
            bg_control: [45, 48, 55],
            border: [64, 68, 78],
            accent_primary: [255, 114, 46],
            accent_secondary: [234, 179, 54],
            text_primary: [238, 240, 242],
            text_muted: [148, 153, 162],
        },
        KansoTheme {
            name: "Sakura Pastel (Anime)".to_string(),
            bg_root: [250, 242, 240],
            bg_panel: [255, 249, 247],
            bg_card: [255, 253, 252],
            bg_control: [246, 231, 234],
            border: [228, 200, 209],
            accent_primary: [184, 72, 108],
            accent_secondary: [122, 108, 184],
            text_primary: [62, 50, 65],
            text_muted: [112, 96, 110],
        },
        KansoTheme {
            name: "Matcha Washi (Anime)".to_string(),
            bg_root: [241, 244, 235],
            bg_panel: [248, 250, 244],
            bg_card: [253, 254, 251],
            bg_control: [227, 235, 220],
            border: [196, 210, 188],
            accent_primary: [62, 118, 82],
            accent_secondary: [176, 104, 68],
            text_primary: [46, 54, 44],
            text_muted: [96, 106, 92],
        },
        KansoTheme {
            name: "Sora Pastel (Anime)".to_string(),
            bg_root: [237, 244, 250],
            bg_panel: [247, 250, 254],
            bg_card: [253, 254, 255],
            bg_control: [222, 234, 247],
            border: [188, 208, 228],
            accent_primary: [54, 114, 174],
            accent_secondary: [188, 92, 112],
            text_primary: [40, 52, 68],
            text_muted: [92, 106, 124],
        },
        KansoTheme {
            name: "Yozakura Malam (Anime)".to_string(),
            bg_root: [31, 28, 41],
            bg_panel: [40, 36, 52],
            bg_card: [35, 32, 46],
            bg_control: [54, 48, 70],
            border: [78, 69, 98],
            accent_primary: [242, 162, 187],
            accent_secondary: [182, 168, 236],
            text_primary: [244, 237, 242],
            text_muted: [175, 166, 188],
        },
        KansoTheme {
            name: "Sakuga Paper (Sakuga Anime)".to_string(),
            bg_root: [244, 242, 255],
            bg_panel: [252, 251, 255],
            bg_card: [255, 255, 255],
            bg_control: [236, 234, 255],
            border: [29, 26, 74],
            accent_primary: [210, 42, 118],
            accent_secondary: [90, 79, 216],
            text_primary: [29, 26, 74],
            text_muted: [92, 86, 138],
        },
        KansoTheme {
            name: "Sakuga Manga Ink (Sakuga Anime)".to_string(),
            bg_root: [242, 243, 247],
            bg_panel: [250, 251, 253],
            bg_card: [255, 255, 255],
            bg_control: [232, 234, 241],
            border: [17, 17, 24],
            accent_primary: [210, 42, 118],
            accent_secondary: [40, 42, 58],
            text_primary: [17, 17, 24],
            text_muted: [86, 89, 104],
        },
        KansoTheme {
            name: "Showa Kissaten (Retro)".to_string(),
            bg_root: [233, 225, 204],
            bg_panel: [244, 238, 220],
            bg_card: [251, 247, 233],
            bg_control: [223, 213, 188],
            border: [62, 58, 76],
            accent_primary: [186, 68, 48],
            accent_secondary: [48, 94, 124],
            text_primary: [44, 40, 54],
            text_muted: [96, 89, 76],
        },
        KansoTheme {
            name: "Famicom Malam (Retro)".to_string(),
            bg_root: [29, 31, 46],
            bg_panel: [38, 41, 60],
            bg_card: [33, 36, 53],
            bg_control: [53, 58, 84],
            border: [122, 130, 174],
            accent_primary: [248, 194, 96],
            accent_secondary: [124, 202, 192],
            text_primary: [238, 234, 218],
            text_muted: [164, 166, 184],
        },
        KansoTheme {
            name: "Tokyo Zine (Neo-Brutalism)".to_string(),
            bg_root: [244, 238, 222],
            bg_panel: [255, 252, 242],
            bg_card: [255, 255, 255],
            bg_control: [238, 232, 214],
            border: [20, 20, 20],
            accent_primary: [217, 45, 86],
            accent_secondary: [42, 75, 215],
            text_primary: [20, 20, 20],
            text_muted: [74, 74, 82],
        },
        KansoTheme {
            name: "Matcha Pop (Neo-Brutalism)".to_string(),
            bg_root: [228, 245, 224],
            bg_panel: [247, 253, 245],
            bg_card: [255, 255, 255],
            bg_control: [232, 240, 230],
            border: [18, 22, 20],
            accent_primary: [124, 58, 237],
            accent_secondary: [204, 62, 34],
            text_primary: [18, 22, 20],
            text_muted: [66, 78, 70],
        },
        KansoTheme {
            name: "Midnight Ink (Neo-Brutalism)".to_string(),
            bg_root: [22, 22, 26],
            bg_panel: [30, 30, 36],
            bg_card: [36, 36, 44],
            bg_control: [44, 45, 54],
            border: [244, 239, 224],
            accent_primary: [255, 224, 71],
            accent_secondary: [255, 112, 166],
            text_primary: [248, 245, 236],
            text_muted: [184, 180, 196],
        },
    ]
}

/// Master output bus ceiling limiter, broadcast loudness target (`-14 LUFS`), and live health flags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterBusConfig {
    #[serde(default = "default_true")]
    pub limiter_enabled: bool,
    #[serde(default = "default_master_ceiling_db")]
    pub ceiling_db: f32,
    #[serde(default = "default_target_lufs")]
    pub target_lufs: f32,
    #[serde(default = "default_true")]
    pub mute_mic_warning_enabled: bool,
    #[serde(default = "default_true")]
    pub frozen_source_warning_enabled: bool,
}

fn default_master_ceiling_db() -> f32 {
    -1.0
}
fn default_target_lufs() -> f32 {
    -14.0
}

impl Default for MasterBusConfig {
    fn default() -> Self {
        Self {
            limiter_enabled: true,
            ceiling_db: default_master_ceiling_db(),
            target_lufs: default_target_lufs(),
            mute_mic_warning_enabled: true,
            frozen_source_warning_enabled: true,
        }
    }
}

/// Persisted studio profile stored under `%APPDATA%\KansoCast\profile.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProfile {
    pub version: u32,
    pub scenes: Vec<Scene>,
    pub active_scene_id: String,
    pub transition: TransitionConfig,
    pub config: RecordingConfig,
    #[serde(default)]
    pub stream: StreamConfig,
    #[serde(default)]
    pub replay: ReplayBufferConfig,
    #[serde(default)]
    pub channel_dsp: HashMap<String, AudioDspConfig>,
    #[serde(default)]
    pub hotkeys: HotkeyConfig,
    #[serde(default = "default_theme_name")]
    pub theme_name: String,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub installed_modules: Vec<String>,
    #[serde(default)]
    pub master_bus: MasterBusConfig,
}

/// A named collection of scene layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub layers: Vec<SceneLayer>,
}

/// Configures a child `Command` to suppress spawning a console window on Windows (no-op on Unix).
#[inline]
pub fn hide_console_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Video encoder backend supported by KansoCast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VideoEncoderKind {
    NvencH264,
    NvencHevc,
    AmfH264,
    QsvH264,
    VideoToolboxH264,
    VideoToolboxHevc,
    VaapiH264,
    X264,
}

impl VideoEncoderKind {
    /// Exact encoder name passed to FFmpeg's `-c:v`.
    pub fn ffmpeg_name(&self) -> &'static str {
        match self {
            VideoEncoderKind::NvencH264 => "h264_nvenc",
            VideoEncoderKind::NvencHevc => "hevc_nvenc",
            VideoEncoderKind::AmfH264 => "h264_amf",
            VideoEncoderKind::QsvH264 => "h264_qsv",
            VideoEncoderKind::VideoToolboxH264 => "h264_videotoolbox",
            VideoEncoderKind::VideoToolboxHevc => "hevc_videotoolbox",
            VideoEncoderKind::VaapiH264 => "h264_vaapi",
            VideoEncoderKind::X264 => "libx264",
        }
    }

    /// Human-friendly label for UI display.
    pub fn display_name(&self) -> &'static str {
        match self {
            VideoEncoderKind::NvencH264 => "NVIDIA NVENC H.264",
            VideoEncoderKind::NvencHevc => "NVIDIA NVENC HEVC",
            VideoEncoderKind::AmfH264 => "AMD AMF H.264",
            VideoEncoderKind::QsvH264 => "Intel QSV H.264",
            VideoEncoderKind::VideoToolboxH264 => "Apple VideoToolbox H.264",
            VideoEncoderKind::VideoToolboxHevc => "Apple VideoToolbox HEVC",
            VideoEncoderKind::VaapiH264 => "Linux VA-API H.264",
            VideoEncoderKind::X264 => "x264 (Software CPU)",
        }
    }

    pub fn is_hardware(&self) -> bool {
        !matches!(self, VideoEncoderKind::X264)
    }
}

/// Video rate control strategy passed to the encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RateControlMode {
    #[default]
    Vbr,
    Cbr,
    Cqp,
}

impl RateControlMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            RateControlMode::Vbr => "VBR",
            RateControlMode::Cbr => "CBR",
            RateControlMode::Cqp => "CQP",
        }
    }
}

/// Output container file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputContainer {
    Mkv,
    Mp4,
}

impl OutputContainer {
    pub fn extension(&self) -> &'static str {
        match self {
            OutputContainer::Mkv => "mkv",
            OutputContainer::Mp4 => "mp4",
        }
    }
}

/// Pixel format supplied into FFmpeg's video input pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputPixelFormat {
    #[default]
    Rgba,
    Nv12,
}

impl InputPixelFormat {
    pub fn ffmpeg_pix_fmt(&self) -> &'static str {
        match self {
            InputPixelFormat::Rgba => "rgba",
            InputPixelFormat::Nv12 => "nv12",
        }
    }
}

/// Live broadcast ingest protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamProtocol {
    #[default]
    Rtmp,
    Rtmps,
    Srt,
    Whip,
}

impl StreamProtocol {
    pub fn ffmpeg_muxer(&self) -> &'static str {
        match self {
            StreamProtocol::Rtmp | StreamProtocol::Rtmps => "flv",
            StreamProtocol::Srt => "mpegts",
            StreamProtocol::Whip => "whip",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            StreamProtocol::Rtmp => "RTMP",
            StreamProtocol::Rtmps => "RTMPS",
            StreamProtocol::Srt => "SRT",
            StreamProtocol::Whip => "WHIP (WebRTC)",
        }
    }
}

/// Canvas orientation routed to a streaming target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamCanvasTarget {
    #[default]
    Primary16x9,
    Portrait9x16,
}

/// Single RTMP / RTMPS / SRT / WHIP streaming destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamTarget {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub protocol: StreamProtocol,
    pub ingest_url: String,
    pub stream_key: String,
    pub enabled: bool,
    #[serde(default)]
    pub canvas_target: StreamCanvasTarget,
    #[serde(default)]
    pub video_bitrate_kbps: Option<u32>,
}

impl StreamTarget {
    /// Joins ingest base URL and stream key without duplicate slashes.
    pub fn full_endpoint_url(&self) -> String {
        let base = self.ingest_url.trim();
        let key = self.stream_key.trim().trim_start_matches('/');
        if key.is_empty() {
            return base.to_string();
        }
        match self.protocol {
            StreamProtocol::Rtmp | StreamProtocol::Rtmps => {
                let clean_base = base.trim_end_matches('/');
                format!("{clean_base}/{key}")
            }
            StreamProtocol::Srt => {
                if base.contains("streamid=") {
                    base.to_string()
                } else if base.contains('?') {
                    format!("{base}&streamid={key}")
                } else {
                    format!("{base}?streamid={key}")
                }
            }
            StreamProtocol::Whip => base.to_string(),
        }
    }
}

fn default_stream_bitrate_floor() -> u32 {
    1500
}

fn default_reconnect_delay() -> u32 {
    3
}

/// Target stream output resolution preset (either locked or ceiling for Auto Stream Size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamOutputSize {
    #[default]
    MatchCanvas,
    P1080,
    P720,
    P540,
    P480,
}

impl StreamOutputSize {
    pub fn label(self) -> &'static str {
        match self {
            StreamOutputSize::MatchCanvas => "Ikuti Kanvas",
            StreamOutputSize::P1080 => "1080p",
            StreamOutputSize::P720 => "720p",
            StreamOutputSize::P540 => "540p",
            StreamOutputSize::P480 => "480p",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            StreamOutputSize::MatchCanvas => StreamOutputSize::P1080,
            StreamOutputSize::P1080 => StreamOutputSize::P720,
            StreamOutputSize::P720 => StreamOutputSize::P540,
            StreamOutputSize::P540 => StreamOutputSize::P480,
            StreamOutputSize::P480 => StreamOutputSize::MatchCanvas,
        }
    }

    /// Computes even dimensions `(w, h)` preserving orientation and never upscaling beyond `(src_w, src_h)`.
    pub fn dimensions_for(self, src_w: u32, src_h: u32) -> (u32, u32) {
        let base_w = src_w.max(320) & !1;
        let base_h = src_h.max(240) & !1;
        let portrait = base_h > base_w;
        let (tw, th) = match self {
            StreamOutputSize::MatchCanvas => (base_w, base_h),
            StreamOutputSize::P1080 => {
                if portrait {
                    (1080, 1920)
                } else {
                    (1920, 1080)
                }
            }
            StreamOutputSize::P720 => {
                if portrait {
                    (720, 1280)
                } else {
                    (1280, 720)
                }
            }
            StreamOutputSize::P540 => {
                if portrait {
                    (540, 960)
                } else {
                    (960, 540)
                }
            }
            StreamOutputSize::P480 => {
                if portrait {
                    (480, 856)
                } else {
                    (856, 480)
                }
            }
        };
        (tw.min(base_w).max(320) & !1, th.min(base_h).max(240) & !1)
    }
}

/// Live streaming & free native multistream configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamConfig {
    pub targets: Vec<StreamTarget>,
    #[serde(default = "default_true")]
    pub auto_reconnect: bool,
    #[serde(default = "default_reconnect_delay")]
    pub reconnect_delay_secs: u32,
    #[serde(default = "default_true")]
    pub dynamic_bitrate: bool,
    #[serde(default = "default_stream_bitrate_floor")]
    pub min_bitrate_kbps: u32,
    #[serde(default)]
    pub max_bitrate_kbps: u32,
    #[serde(default = "default_true")]
    pub auto_stream_size: bool,
    #[serde(default)]
    pub stream_output_size: StreamOutputSize,
    #[serde(default)]
    pub stream_delay_secs: u32,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            targets: vec![
                StreamTarget {
                    id: "yt-main".to_string(),
                    name: "YouTube Live (16:9)".to_string(),
                    platform: "YouTube".to_string(),
                    protocol: StreamProtocol::Rtmp,
                    ingest_url: "rtmp://a.rtmp.youtube.com/live2".to_string(),
                    stream_key: String::new(),
                    enabled: false,
                    canvas_target: StreamCanvasTarget::Primary16x9,
                    video_bitrate_kbps: None,
                },
                StreamTarget {
                    id: "twitch-main".to_string(),
                    name: "Twitch (16:9)".to_string(),
                    platform: "Twitch".to_string(),
                    protocol: StreamProtocol::Rtmps,
                    ingest_url: "rtmps://live.twitch.tv/app".to_string(),
                    stream_key: String::new(),
                    enabled: false,
                    canvas_target: StreamCanvasTarget::Primary16x9,
                    video_bitrate_kbps: None,
                },
                StreamTarget {
                    id: "tiktok-vertical".to_string(),
                    name: "TikTok Live (9:16)".to_string(),
                    platform: "TikTok".to_string(),
                    protocol: StreamProtocol::Rtmp,
                    ingest_url: "rtmp://push.tiktokcdn.com/live".to_string(),
                    stream_key: String::new(),
                    enabled: false,
                    canvas_target: StreamCanvasTarget::Portrait9x16,
                    video_bitrate_kbps: None,
                },
            ],
            auto_reconnect: true,
            reconnect_delay_secs: 3,
            dynamic_bitrate: true,
            min_bitrate_kbps: 1500,
            max_bitrate_kbps: 0,
            auto_stream_size: true,
            stream_output_size: StreamOutputSize::MatchCanvas,
            stream_delay_secs: 0,
        }
    }
}

/// Live connection & drop status for a single streaming target.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamTargetStatus {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub reconnecting: bool,
    pub reconnect_attempts: u32,
    pub dropped_frames: u64,
    pub current_bitrate_kbps: u32,
    #[serde(default)]
    pub current_output_width: u32,
    #[serde(default)]
    pub current_output_height: u32,
    pub last_error: Option<String>,
}

/// Aggregate live streaming telemetry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub is_streaming: bool,
    pub elapsed_secs: f64,
    pub frames_sent: u64,
    pub frames_dropped: u64,
    pub current_fps: f32,
    pub active_bitrate_kbps: u32,
    #[serde(default)]
    pub active_output_width: u32,
    #[serde(default)]
    pub active_output_height: u32,
    #[serde(default)]
    pub auto_scaled_down: bool,
    pub target_statuses: Vec<StreamTargetStatus>,
    pub last_error: Option<String>,
}

impl Default for StreamStats {
    fn default() -> Self {
        Self {
            is_streaming: false,
            elapsed_secs: 0.0,
            frames_sent: 0,
            frames_dropped: 0,
            current_fps: 0.0,
            active_bitrate_kbps: 0,
            active_output_width: 0,
            active_output_height: 0,
            auto_scaled_down: false,
            target_statuses: Vec::new(),
            last_error: None,
        }
    }
}

fn default_replay_secs() -> u32 {
    30
}

fn default_replay_hotkey() -> String {
    "F9".to_string()
}

/// RAM Replay Buffer configuration for instant highlights clipping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayBufferConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_replay_secs")]
    pub duration_secs: u32,
    #[serde(default = "default_replay_hotkey")]
    pub hotkey_label: String,
}

impl Default for ReplayBufferConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            duration_secs: 30,
            hotkey_label: "F9".to_string(),
        }
    }
}

/// Live RAM Replay Buffer telemetry.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayBufferStats {
    pub is_running: bool,
    pub buffered_secs: f32,
    pub buffered_bytes: u64,
    pub last_saved_path: Option<String>,
    pub clips_saved: u32,
}

fn default_record_tracks() -> Vec<usize> {
    vec![0]
}

fn default_keyframe_secs() -> u32 {
    2
}

/// User-configurable recording parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingConfig {
    pub output_dir: String,
    pub container: OutputContainer,
    pub encoder: VideoEncoderKind,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub capture_cursor: bool,
    pub draw_border: bool,
    pub include_desktop_audio: bool,
    pub include_mic_audio: bool,
    pub canvas_mode: CanvasPreset,
    #[serde(default = "default_record_tracks")]
    pub audio_tracks: Vec<usize>,
    #[serde(default)]
    pub rate_control: RateControlMode,
    #[serde(default = "default_keyframe_secs")]
    pub keyframe_interval_secs: u32,
    #[serde(default)]
    pub auto_remux_mkv: bool,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            output_dir: String::new(),
            container: OutputContainer::Mkv,
            encoder: VideoEncoderKind::X264,
            width: 1920,
            height: 1080,
            fps: 60,
            video_bitrate_kbps: 8000,
            audio_bitrate_kbps: 192,
            capture_cursor: true,
            draw_border: false,
            include_desktop_audio: true,
            include_mic_audio: true,
            canvas_mode: CanvasPreset::Landscape1080p,
            audio_tracks: vec![0],
            rate_control: RateControlMode::Vbr,
            keyframe_interval_secs: 2,
            auto_remux_mkv: false,
        }
    }
}

/// Origin type of an audio mixer channel.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AudioSourceKind {
    #[default]
    DesktopLoopback,
    Microphone,
    ProcessLoopback {
        pid: u32,
        process_name: String,
    },
}

/// Running Windows process metadata for Per-Application WASAPI Loopback capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioProcessInfo {
    pub pid: u32,
    pub name: String,
}

fn default_gate_thresh() -> f32 {
    -45.0
}
fn default_comp_thresh() -> f32 {
    -18.0
}
fn default_comp_ratio() -> f32 {
    4.0
}
fn default_limiter_ceil() -> f32 {
    -1.0
}
fn default_track_matrix() -> [bool; 6] {
    [true, true, false, false, false, false]
}

/// Pro audio voice enhancement FX (`mod.audio-enhance`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEnhanceConfig {
    #[serde(default = "default_audio_preset")]
    pub preset: String,
    #[serde(default)]
    pub deesser_enabled: bool,
    #[serde(default = "default_deesser_thresh")]
    pub deesser_threshold_db: f32,
    #[serde(default = "default_deesser_amount")]
    pub deesser_amount: f32,
    #[serde(default)]
    pub auto_duck_enabled: bool,
    #[serde(default = "default_auto_duck_db")]
    pub auto_duck_db: f32,
    #[serde(default)]
    pub pitch_semitones: f32,
}

fn default_audio_preset() -> String {
    "Neutral".to_string()
}
fn default_deesser_thresh() -> f32 {
    -24.0
}
fn default_deesser_amount() -> f32 {
    0.55
}
fn default_auto_duck_db() -> f32 {
    -10.0
}

impl Default for AudioEnhanceConfig {
    fn default() -> Self {
        Self {
            preset: default_audio_preset(),
            deesser_enabled: false,
            deesser_threshold_db: default_deesser_thresh(),
            deesser_amount: default_deesser_amount(),
            auto_duck_enabled: false,
            auto_duck_db: default_auto_duck_db(),
            pitch_semitones: 0.0,
        }
    }
}

/// Per-channel broadcast DSP chain, monitoring, sync offset, and 6-track routing matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDspConfig {
    #[serde(default)]
    pub noise_suppression: bool,
    #[serde(default)]
    pub noise_gate_enabled: bool,
    #[serde(default = "default_gate_thresh")]
    pub noise_gate_threshold_db: f32,
    #[serde(default)]
    pub compressor_enabled: bool,
    #[serde(default = "default_comp_thresh")]
    pub compressor_threshold_db: f32,
    #[serde(default = "default_comp_ratio")]
    pub compressor_ratio: f32,
    #[serde(default = "default_true")]
    pub limiter_enabled: bool,
    #[serde(default = "default_limiter_ceil")]
    pub limiter_ceiling_db: f32,
    #[serde(default)]
    pub eq_low_db: f32,
    #[serde(default)]
    pub eq_mid_db: f32,
    #[serde(default)]
    pub eq_high_db: f32,
    #[serde(default)]
    pub sync_offset_ms: i32,
    #[serde(default)]
    pub monitor_enabled: bool,
    #[serde(default = "default_track_matrix")]
    pub tracks: [bool; 6],
    #[serde(default)]
    pub enhance: AudioEnhanceConfig,
}

impl Default for AudioDspConfig {
    fn default() -> Self {
        Self {
            noise_suppression: false,
            noise_gate_enabled: false,
            noise_gate_threshold_db: -45.0,
            compressor_enabled: false,
            compressor_threshold_db: -18.0,
            compressor_ratio: 4.0,
            limiter_enabled: true,
            limiter_ceiling_db: -1.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            sync_offset_ms: 0,
            monitor_enabled: false,
            tracks: [true, true, false, false, false, false],
            enhance: AudioEnhanceConfig::default(),
        }
    }
}

/// Active recording track selection (e.g., `[0]` single-track or `[0, 1, 2]` VOD/edit split).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrackConfig {
    #[serde(default = "default_record_tracks")]
    pub record_tracks: Vec<usize>,
}

impl Default for AudioTrackConfig {
    fn default() -> Self {
        Self {
            record_tracks: vec![0],
        }
    }
}

fn default_replay_vk() -> u32 {
    0x78 // VK_F9
}

/// Global Windows virtual-key hotkeys (PTT, PTM, Replay, Record, Stream, Shield, Studio Transition, Scenes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    #[serde(default)]
    pub push_to_talk_vk: Option<u32>,
    #[serde(default)]
    pub push_to_mute_vk: Option<u32>,
    #[serde(default = "default_replay_vk")]
    pub save_replay_vk: u32,
    #[serde(default)]
    pub toggle_record_vk: Option<u32>,
    #[serde(default)]
    pub toggle_stream_vk: Option<u32>,
    #[serde(default)]
    pub privacy_shield_vk: Option<u32>,
    #[serde(default)]
    pub studio_transition_vk: Option<u32>,
    #[serde(default)]
    pub scene_hotkeys: HashMap<String, u32>,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            push_to_talk_vk: None,
            push_to_mute_vk: None,
            save_replay_vk: 0x78,
            toggle_record_vk: None,
            toggle_stream_vk: None,
            privacy_shield_vk: None,
            studio_transition_vk: None,
            scene_hotkeys: HashMap::new(),
        }
    }
}

/// Live audio mixer channel state and meter readings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioChannelState {
    pub id: String,
    pub label: String,
    pub device_name: String,
    pub volume: f32,
    pub muted: bool,
    pub peak_db: f32,
    pub rms_db: f32,
    pub active: bool,
    #[serde(default)]
    pub source_kind: AudioSourceKind,
    #[serde(default)]
    pub dsp: AudioDspConfig,
    #[serde(default)]
    pub vad_speech_prob: f32,
    #[serde(default)]
    pub gain_reduction_db: f32,
}

/// Detected GPU adapter metadata from `wgpu`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
}

/// System hardware capabilities and Auto-Optimizer output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCapabilities {
    pub gpu: Option<GpuInfo>,
    pub available_encoders: Vec<VideoEncoderKind>,
    pub ffmpeg_path: Option<String>,
    pub recommended_config: RecordingConfig,
}

/// Live recording statistics emitted to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStats {
    pub is_recording: bool,
    #[serde(default)]
    pub is_paused: bool,
    pub output_path: Option<String>,
    #[serde(default)]
    pub remuxed_mp4_path: Option<String>,
    pub elapsed_secs: f64,
    pub frames_captured: u64,
    pub frames_encoded: u64,
    pub frames_dropped: u64,
    pub current_fps: f32,
    pub output_bytes: u64,
    pub encoder_label: String,
    pub last_error: Option<String>,
}

impl Default for RecordingStats {
    fn default() -> Self {
        Self {
            is_recording: false,
            is_paused: false,
            output_path: None,
            remuxed_mp4_path: None,
            elapsed_secs: 0.0,
            frames_captured: 0,
            frames_encoded: 0,
            frames_dropped: 0,
            current_fps: 0.0,
            output_bytes: 0,
            encoder_label: "Idle".to_string(),
            last_error: None,
        }
    }
}

/// Complete studio state returned on startup or full refresh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshot {
    pub capabilities: SystemCapabilities,
    pub capture_targets: Vec<CaptureTargetKind>,
    pub selected_target: Option<CaptureTargetKind>,
    pub active_scene_id: String,
    pub scenes: Vec<Scene>,
    pub audio_channels: Vec<AudioChannelState>,
    pub config: RecordingConfig,
    pub recording_stats: RecordingStats,
}

/// Plugin runtime backend kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginRuntimeKind {
    Rhai,
    Wasm,
}

fn default_plugin_runtime() -> PluginRuntimeKind {
    PluginRuntimeKind::Rhai
}

fn default_plugin_entry() -> String {
    "main.rhai".to_string()
}

fn default_true() -> bool {
    true
}

fn default_visibility_both() -> LayerVisibility {
    LayerVisibility::Both
}

/// Live lifecycle status of a discovered plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginStatus {
    Active,
    Disabled,
    Error(String),
}

/// Plugin manifest parsed from `plugins/<name>/plugin.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_plugin_runtime")]
    pub runtime: PluginRuntimeKind,
    #[serde(default = "default_plugin_entry")]
    pub entry: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_visibility_both")]
    pub visibility: LayerVisibility,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// Pending runtime permission request surfaced to the creator consent modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPermissionPrompt {
    pub plugin_id: String,
    pub plugin_name: String,
    pub permission: String,
}

/// Entry shown in the in-app Discover Plugins catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginCatalogEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub runtime: PluginRuntimeKind,
    pub category: String,
    pub installed: bool,
}

/// Runtime descriptor exposed to the Studio UI for a loaded plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub manifest: PluginManifest,
    pub dir_path: String,
    pub status: PluginStatus,
    pub enabled: bool,
    pub visibility: LayerVisibility,
}

/// Normalized `[0.0..=1.0]` overlay primitive emitted by plugins for the stage and recorder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OverlayCommand {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [u8; 4],
        radius: f32,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        size: f32,
        color: [u8; 4],
        bg: Option<[u8; 4]>,
    },
    Badge {
        x: f32,
        y: f32,
        title: String,
        subtitle: String,
        accent: [u8; 4],
    },
    Bar {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: String,
        progress: f32,
        fill: [u8; 4],
        bg: [u8; 4],
    },
}

/// Batch of overlay primitives produced by a single plugin with its Selective Recording visibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginOverlayBatch {
    pub plugin_id: String,
    pub visibility: LayerVisibility,
    pub commands: Vec<OverlayCommand>,
}

/// Declarative widget item returned by a plugin's `on_ui(state, ctx)` hook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PluginUiItem {
    Heading(String),
    Label(String),
    KeyValue {
        key: String,
        value: String,
    },
    Button {
        action_id: String,
        label: String,
    },
    Toggle {
        key: String,
        label: String,
        value: bool,
    },
    TextInputAction {
        action_id: String,
        placeholder: String,
        button_label: String,
    },
    Separator,
}

/// Read-only studio state snapshot passed into plugin hooks each tick/render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StudioRuntimeContext {
    pub is_recording: bool,
    pub elapsed_secs: f64,
    pub fps: f32,
    pub encoder_label: String,
    pub canvas_mode: String,
    pub active_scene: String,
    pub desktop_peak_db: f32,
    pub mic_peak_db: f32,
    pub frames_encoded: u64,
    pub frames_dropped: u64,
    #[serde(default)]
    pub is_streaming: bool,
    #[serde(default)]
    pub replay_active: bool,
    #[serde(default)]
    pub stream_dropped_frames: u64,
}

// ---------------------------------------------------------------------------
// Zero-Bloat On-Demand Module System & Creator Feature Types (v1.1+)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModuleCategory {
    Remote,
    CreatorAi,
    MediaAudio,
    Vtuber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModuleInstallState {
    NotInstalled,
    Installed,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAssetDescriptor {
    pub id: String,
    pub label: String,
    pub description: String,
    pub download_url: String,
    pub filename: String,
    pub approx_size: String,
    pub sha256: Option<String>,
    pub required: bool,
    #[serde(default)]
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleDescriptor {
    pub id: String,
    pub name: String,
    pub category: ModuleCategory,
    pub summary: String,
    pub install_state: ModuleInstallState,
    #[serde(default)]
    pub disk_bytes: u64,
    #[serde(default)]
    pub runtime_assets: Vec<RuntimeAssetDescriptor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum DeckAction {
    SwitchScene(String),
    ToggleRecord,
    ToggleStream,
    SaveReplay,
    ToggleMute(String),
    TriggerPluginAction {
        plugin_id: String,
        action: String,
    },
    TriggerVtuberExpression(String),
    PlaySfx(String),
    TogglePrivacyShield,
    TakeSnapshot,
    DropMarker(String),
    PlaySoundPad(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckButton {
    pub id: String,
    pub label: String,
    pub color: [u8; 3],
    pub action: DeckAction,
    #[serde(default)]
    pub secondary_vk: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AiProviderKind {
    Gemini,
    OpenAi,
    DeepSeek,
    Anthropic,
    OpenRouter,
    CustomOpenAi,
}

impl AiProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gemini => "Google Gemini",
            Self::OpenAi => "OpenAI",
            Self::DeepSeek => "DeepSeek",
            Self::Anthropic => "Anthropic Claude",
            Self::OpenRouter => "OpenRouter",
            Self::CustomOpenAi => "Custom OpenAI-Compatible",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Gemini => "gemini-2.5-flash",
            Self::OpenAi => "gpt-4o-mini",
            Self::DeepSeek => "deepseek-chat",
            Self::Anthropic => "claude-3-5-sonnet-latest",
            Self::OpenRouter => "google/gemini-2.5-flash",
            Self::CustomOpenAi => "gpt-4o-mini",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiSeoRequest {
    pub topic: String,
    pub game_or_category: String,
    pub language: String,
    pub tone: String,
    pub target_platform: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiSeoResult {
    pub titles: Vec<String>,
    pub description: String,
    pub tags: Vec<String>,
    pub hashtags: Vec<String>,
    pub chapters: Vec<String>,
    pub thumbnail_ideas: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayWidgetKind {
    LowerThird,
    WebcamFrame,
    GoalBar,
    AlertBox,
    Ticker,
    Clock,
    Badge,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayWidget {
    pub id: String,
    pub label: String,
    pub kind: OverlayWidgetKind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub bg_rgba: [u8; 4],
    pub accent_rgba: [u8; 4],
    pub text_rgba: [u8; 4],
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub progress: f32,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomOverlayPack {
    pub id: String,
    pub name: String,
    pub author: String,
    pub widgets: Vec<OverlayWidget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatPlatform {
    YouTube,
    Twitch,
    TikTok,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUiTheme {
    pub style: String,
    pub bg_rgba: [u8; 4],
    pub accent_rgba: [u8; 4],
    pub text_rgba: [u8; 4],
    pub font_size: f32,
    pub max_messages: usize,
    pub show_badges: bool,
    pub show_timestamps: bool,
    #[serde(default)]
    pub blocked_words: Vec<String>,
}

impl Default for ChatUiTheme {
    fn default() -> Self {
        Self {
            style: "Neon Card".to_string(),
            bg_rgba: [15, 23, 42, 210],
            accent_rgba: [34, 211, 238, 255],
            text_rgba: [241, 245, 249, 255],
            font_size: 14.0,
            max_messages: 6,
            show_badges: true,
            show_timestamps: false,
            blocked_words: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedChatMessage {
    pub id: String,
    pub platform: ChatPlatform,
    pub author: String,
    pub badge: String,
    pub text: String,
    pub timestamp: String,
    pub is_donation: bool,
    #[serde(default)]
    pub donation_label: String,
}

// ---------------------------------------------------------------------------
// Phase 11 Anti-Blunder & Pro Workflow Types (v1.2+)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HealthAlertKind {
    MicMutedWhileSpeaking,
    SourceFrozen,
    BlackScreen,
    AudioClipping,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthAlert {
    pub kind: HealthAlertKind,
    pub message: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightMarker {
    pub id: String,
    pub timestamp_secs: u64,
    pub label: String,
    pub created_at: String,
}

/// Converts a normalized linear sample amplitude `[0.0..=1.0+]` to decibels clamped to `[-60.0..=0.0]`.
pub fn linear_to_db(amplitude: f32) -> f32 {
    if !amplitude.is_finite() || amplitude <= 0.001 {
        return DB_FLOOR;
    }
    let db = 20.0 * amplitude.log10();
    db.clamp(DB_FLOOR, 0.0)
}

/// Returns the default initial scenes for a fresh KansoCast workspace.
pub fn default_scenes() -> Vec<Scene> {
    vec![
        Scene {
            id: "gaming-main".to_string(),
            name: "Gaming Main".to_string(),
            layers: vec![
                SceneLayer {
                    id: "layer-backdrop".to_string(),
                    name: "Studio Gradient Backdrop".to_string(),
                    source_kind: SourceKind::ColorBackdrop {
                        color_a: [11, 16, 28, 255],
                        color_b: [22, 32, 56, 255],
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                },
                SceneLayer {
                    id: "layer-display".to_string(),
                    name: "Primary Display / Game".to_string(),
                    source_kind: SourceKind::DisplayCapture,
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::portrait_bottom_game(),
                    filter: LayerFilter::default(),
                },
                SceneLayer {
                    id: "layer-title-text".to_string(),
                    name: "Creator Title Banner".to_string(),
                    source_kind: SourceKind::Text {
                        content: "LIVE ON KANSOCAST".to_string(),
                        font_size: 28.0,
                        color: [241, 245, 249, 255],
                        bg_color: Some([14, 116, 144, 200]),
                    },
                    enabled: false,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::lower_third(),
                    portrait: LayerTransform {
                        x: 0.06,
                        y: 0.03,
                        w: 0.88,
                        h: 0.06,
                        ..LayerTransform::lower_third()
                    },
                    filter: LayerFilter::default(),
                },
            ],
        },
        Scene {
            id: "just-chatting".to_string(),
            name: "Just Chatting".to_string(),
            layers: vec![
                SceneLayer {
                    id: "layer-jc-backdrop".to_string(),
                    name: "KansoCast Neon Gradient".to_string(),
                    source_kind: SourceKind::ColorBackdrop {
                        color_a: [15, 23, 42, 255],
                        color_b: [49, 46, 129, 255],
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                },
                SceneLayer {
                    id: "layer-jc-window".to_string(),
                    name: "Window / Screen".to_string(),
                    source_kind: SourceKind::WindowCapture,
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform {
                        x: 0.04,
                        y: 0.06,
                        w: 0.92,
                        h: 0.88,
                        corner_radius: 14.0,
                        ..LayerTransform::full_canvas()
                    },
                    portrait: LayerTransform::portrait_bottom_game(),
                    filter: LayerFilter::default(),
                },
            ],
        },
        Scene {
            id: "brb-screen".to_string(),
            name: "BRB Screen".to_string(),
            layers: vec![
                SceneLayer {
                    id: "layer-brb-backdrop".to_string(),
                    name: "KansoCast Animated Backdrop".to_string(),
                    source_kind: SourceKind::ColorBackdrop {
                        color_a: [12, 18, 34, 255],
                        color_b: [14, 116, 144, 255],
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                },
                SceneLayer {
                    id: "layer-brb-text".to_string(),
                    name: "BRB Banner Text".to_string(),
                    source_kind: SourceKind::Text {
                        content: "BE RIGHT BACK • KANSOCAST".to_string(),
                        font_size: 42.0,
                        color: [248, 250, 252, 255],
                        bg_color: Some([15, 23, 42, 210]),
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform {
                        x: 0.16,
                        y: 0.42,
                        w: 0.68,
                        h: 0.14,
                        corner_radius: 12.0,
                        ..LayerTransform::full_canvas()
                    },
                    portrait: LayerTransform {
                        x: 0.06,
                        y: 0.44,
                        w: 0.88,
                        h: 0.10,
                        corner_radius: 12.0,
                        ..LayerTransform::full_canvas()
                    },
                    filter: LayerFilter::default(),
                },
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_dimensions_match_presets() {
        assert_eq!(CanvasPreset::Landscape1080p.dimensions(), (1920, 1080));
        assert_eq!(CanvasPreset::Landscape720p.dimensions(), (1280, 720));
        assert_eq!(CanvasPreset::Portrait1080p.dimensions(), (1080, 1920));
        assert_eq!(CanvasPreset::DualPreview.dimensions(), (1920, 1080));
        assert!(CanvasPreset::Portrait1080p.is_portrait());
        assert!(!CanvasPreset::Landscape1080p.is_portrait());
    }

    #[test]
    fn linear_to_db_clamps_properly() {
        assert_eq!(linear_to_db(0.0), -60.0);
        assert_eq!(linear_to_db(-0.5), -60.0);
        assert_eq!(linear_to_db(f32::NAN), -60.0);
        assert_eq!(linear_to_db(1.0), 0.0);
        assert_eq!(linear_to_db(2.5), 0.0);
        let half = linear_to_db(0.5);
        assert!((half - (-6.0206)).abs() < 0.01);
    }

    #[test]
    fn encoder_and_container_helpers() {
        assert_eq!(VideoEncoderKind::NvencH264.ffmpeg_name(), "h264_nvenc");
        assert_eq!(VideoEncoderKind::NvencHevc.ffmpeg_name(), "hevc_nvenc");
        assert_eq!(VideoEncoderKind::AmfH264.ffmpeg_name(), "h264_amf");
        assert_eq!(VideoEncoderKind::QsvH264.ffmpeg_name(), "h264_qsv");
        assert_eq!(
            VideoEncoderKind::VideoToolboxH264.ffmpeg_name(),
            "h264_videotoolbox"
        );
        assert_eq!(
            VideoEncoderKind::VideoToolboxHevc.ffmpeg_name(),
            "hevc_videotoolbox"
        );
        assert_eq!(VideoEncoderKind::VaapiH264.ffmpeg_name(), "h264_vaapi");
        assert_eq!(VideoEncoderKind::X264.ffmpeg_name(), "libx264");
        assert_eq!(OutputContainer::Mkv.extension(), "mkv");
        assert_eq!(OutputContainer::Mp4.extension(), "mp4");
    }

    #[test]
    fn json_round_trip_snapshot() {
        let snapshot = StudioSnapshot {
            capabilities: SystemCapabilities {
                gpu: Some(GpuInfo {
                    name: "NVIDIA GeForce GTX 1650".to_string(),
                    backend: "Dx12".to_string(),
                    device_type: "DiscreteGpu".to_string(),
                    driver: "32.0.16.1088".to_string(),
                    driver_info: "NVIDIA".to_string(),
                }),
                available_encoders: vec![VideoEncoderKind::NvencH264, VideoEncoderKind::X264],
                ffmpeg_path: Some("C:\\ffmpeg\\bin\\ffmpeg.exe".to_string()),
                recommended_config: RecordingConfig::default(),
            },
            capture_targets: vec![
                CaptureTargetKind::Monitor {
                    index: 0,
                    name: "Monitor 1".to_string(),
                    width: 1920,
                    height: 1080,
                    is_primary: true,
                },
                CaptureTargetKind::Window {
                    hwnd: 123456,
                    title: "Game Window".to_string(),
                },
            ],
            selected_target: None,
            active_scene_id: "gaming-main".to_string(),
            scenes: default_scenes(),
            audio_channels: vec![AudioChannelState {
                id: "desktop".to_string(),
                label: "Desktop Audio".to_string(),
                device_name: "Speakers".to_string(),
                volume: 1.0,
                muted: false,
                peak_db: -12.0,
                rms_db: -18.0,
                active: true,
                source_kind: AudioSourceKind::DesktopLoopback,
                dsp: AudioDspConfig::default(),
                vad_speech_prob: 0.0,
                gain_reduction_db: 0.0,
            }],
            config: RecordingConfig::default(),
            recording_stats: RecordingStats::default(),
        };

        let json = serde_json::to_string(&snapshot).expect("serialize snapshot");
        let parsed: StudioSnapshot = serde_json::from_str(&json).expect("deserialize snapshot");
        assert_eq!(snapshot, parsed);
    }

    #[test]
    fn plugin_manifest_and_overlay_round_trip() {
        let manifest = PluginManifest {
            id: "kanso.sample".to_string(),
            name: "Sample Plugin".to_string(),
            version: "0.1.0".to_string(),
            author: "Tester".to_string(),
            description: "Sample".to_string(),
            runtime: PluginRuntimeKind::Rhai,
            entry: "main.rhai".to_string(),
            enabled: true,
            visibility: LayerVisibility::StreamOnly,
            capabilities: vec!["overlay".to_string(), "dock_panel".to_string()],
            permissions: vec!["net:https://www.googleapis.com/*".to_string()],
        };
        let batch = PluginOverlayBatch {
            plugin_id: manifest.id.clone(),
            visibility: manifest.visibility,
            commands: vec![
                OverlayCommand::Rect {
                    x: 0.05,
                    y: 0.1,
                    w: 0.2,
                    h: 0.08,
                    color: [20, 30, 50, 200],
                    radius: 8.0,
                },
                OverlayCommand::Badge {
                    x: 0.5,
                    y: 0.12,
                    title: "Follow".to_string(),
                    subtitle: "User123".to_string(),
                    accent: [34, 211, 238, 255],
                },
            ],
        };

        let m_json = serde_json::to_string(&manifest).expect("serialize manifest");
        let m_parsed: PluginManifest = serde_json::from_str(&m_json).expect("deserialize manifest");
        assert_eq!(manifest, m_parsed);

        let b_json = serde_json::to_string(&batch).expect("serialize batch");
        let b_parsed: PluginOverlayBatch = serde_json::from_str(&b_json).expect("deserialize batch");
        assert_eq!(batch, b_parsed);
    }

    #[test]
    fn studio_profile_and_layer_transforms_round_trip() {
        let mut layer = default_scenes()[0].layers[1].clone();
        assert_eq!(layer.transform_for(false).w, 1.0);
        assert!(layer.transform_for(true).y > 0.3);
        layer.transform_for_mut(true).opacity = 0.75;
        assert_eq!(layer.portrait.opacity, 0.75);
        assert_eq!(layer.landscape.opacity, 1.0);

        let profile = StudioProfile {
            version: 2,
            scenes: default_scenes(),
            active_scene_id: "gaming-main".to_string(),
            transition: TransitionConfig::default(),
            config: RecordingConfig::default(),
            stream: StreamConfig::default(),
            replay: ReplayBufferConfig::default(),
            channel_dsp: HashMap::new(),
            hotkeys: HotkeyConfig::default(),
            theme_name: "Kanso Cyber".to_string(),
            onboarding_completed: true,
            installed_modules: vec!["mod.stream-deck".to_string()],
            master_bus: MasterBusConfig::default(),
        };
        let json = serde_json::to_string(&profile).expect("serialize profile");
        let parsed: StudioProfile = serde_json::from_str(&json).expect("deserialize profile");
        assert_eq!(profile, parsed);

        // Verify legacy v1.0 profile JSON without `installedModules` deserializes cleanly.
        let legacy_json = json.replace(",\"installedModules\":[\"mod.stream-deck\"]", "");
        let legacy_parsed: StudioProfile =
            serde_json::from_str(&legacy_json).expect("legacy profile parse");
        assert!(legacy_parsed.installed_modules.is_empty());

        let mut dsp = AudioDspConfig::default();
        dsp.noise_suppression = true;
        dsp.tracks = [true, false, true, false, false, false];
        let d_json = serde_json::to_string(&dsp).expect("serialize AudioDspConfig");
        let d_parsed: AudioDspConfig =
            serde_json::from_str(&d_json).expect("deserialize AudioDspConfig");
        assert_eq!(dsp, d_parsed);
    }

    #[test]
    fn stream_config_and_endpoint_urls_round_trip() {
        let target = StreamTarget {
            id: "yt".to_string(),
            name: "YouTube".to_string(),
            platform: "YouTube".to_string(),
            protocol: StreamProtocol::Rtmp,
            ingest_url: "rtmp://a.rtmp.youtube.com/live2/".to_string(),
            stream_key: "/abcd-1234".to_string(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: Some(6000),
        };
        assert_eq!(
            target.full_endpoint_url(),
            "rtmp://a.rtmp.youtube.com/live2/abcd-1234"
        );
        assert_eq!(target.protocol.ffmpeg_muxer(), "flv");

        let srt = StreamTarget {
            protocol: StreamProtocol::Srt,
            ingest_url: "srt://ingest.example.com:9000".to_string(),
            stream_key: "live-key".to_string(),
            ..target.clone()
        };
        assert_eq!(
            srt.full_endpoint_url(),
            "srt://ingest.example.com:9000?streamid=live-key"
        );
        assert_eq!(srt.protocol.ffmpeg_muxer(), "mpegts");

        let cfg = StreamConfig::default();
        let json = serde_json::to_string(&cfg).expect("serialize StreamConfig");
        let parsed: StreamConfig = serde_json::from_str(&json).expect("deserialize StreamConfig");
        assert_eq!(cfg, parsed);

        let rcfg = ReplayBufferConfig::default();
        assert_eq!(rcfg.duration_secs, 30);
        let rjson = serde_json::to_string(&rcfg).expect("serialize ReplayBufferConfig");
        let rparsed: ReplayBufferConfig =
            serde_json::from_str(&rjson).expect("deserialize ReplayBufferConfig");
        assert_eq!(rcfg, rparsed);
    }

    #[test]
    fn modular_v11_types_round_trip() {
        let deck_btn = DeckButton {
            id: "btn-1".to_string(),
            label: "REC".to_string(),
            color: [244, 63, 94],
            action: DeckAction::ToggleRecord,
            secondary_vk: Some(0x70),
        };
        let btn_json = serde_json::to_string(&deck_btn).expect("serialize DeckButton");
        let btn_parsed: DeckButton =
            serde_json::from_str(&btn_json).expect("deserialize DeckButton");
        assert_eq!(deck_btn, btn_parsed);

        let mute_btn = DeckButton {
            id: "btn-mute".to_string(),
            label: "Mute".to_string(),
            color: [168, 85, 247],
            action: DeckAction::ToggleMute("mic".to_string()),
            secondary_vk: None,
        };
        let mute_json = serde_json::to_string(&mute_btn).expect("serialize ToggleMute DeckButton");
        let mute_parsed: DeckButton =
            serde_json::from_str(&mute_json).expect("deserialize ToggleMute DeckButton");
        assert_eq!(mute_btn, mute_parsed);

        let pack = CustomOverlayPack {
            id: "pack-cyber".to_string(),
            name: "Cyber Neon".to_string(),
            author: "KansoCast".to_string(),
            widgets: vec![OverlayWidget {
                id: "w1".to_string(),
                label: "Lower Third".to_string(),
                kind: OverlayWidgetKind::LowerThird,
                x: 0.04,
                y: 0.82,
                w: 0.35,
                h: 0.1,
                bg_rgba: [15, 23, 42, 220],
                accent_rgba: [34, 211, 238, 255],
                text_rgba: [248, 250, 252, 255],
                title: "LIVE STREAM".to_string(),
                subtitle: "KansoCast".to_string(),
                progress: 0.65,
                visible: true,
            }],
        };
        let p_json = serde_json::to_string(&pack).expect("serialize CustomOverlayPack");
        let p_parsed: CustomOverlayPack =
            serde_json::from_str(&p_json).expect("deserialize CustomOverlayPack");
        assert_eq!(pack, p_parsed);

        let mod_layer = SourceKind::ModuleFeed {
            module_id: "mod.pngtuber".to_string(),
            feed_id: "avatar".to_string(),
        };
        let ml_json = serde_json::to_string(&mod_layer).expect("serialize ModuleFeed");
        let ml_parsed: SourceKind = serde_json::from_str(&ml_json).expect("deserialize ModuleFeed");
        assert_eq!(mod_layer, ml_parsed);
    }

    #[test]
    fn phase11_types_and_legacy_v11_profile_round_trip() {
        let mut filter = LayerFilter::default();
        filter.privacy_blur = PrivacyBlurMask {
            enabled: true,
            x: 0.1,
            y: 0.2,
            w: 0.3,
            h: 0.15,
            strength: 0.85,
            pixelate: false,
        };
        let f_json = serde_json::to_string(&filter).expect("serialize LayerFilter");
        let f_parsed: LayerFilter = serde_json::from_str(&f_json).expect("deserialize LayerFilter");
        assert_eq!(filter, f_parsed);

        let profile = StudioProfile {
            version: 3,
            scenes: default_scenes(),
            active_scene_id: "gaming-main".to_string(),
            transition: TransitionConfig {
                kind: TransitionKind::MoveMorph,
                duration_ms: 420,
            },
            config: RecordingConfig::default(),
            stream: StreamConfig::default(),
            replay: ReplayBufferConfig::default(),
            channel_dsp: HashMap::new(),
            hotkeys: HotkeyConfig::default(),
            theme_name: "Kanso Cyber".to_string(),
            onboarding_completed: true,
            installed_modules: vec![],
            master_bus: MasterBusConfig {
                limiter_enabled: true,
                ceiling_db: -0.5,
                target_lufs: -14.0,
                mute_mic_warning_enabled: true,
                frozen_source_warning_enabled: true,
            },
        };
        let p_json = serde_json::to_string(&profile).expect("serialize v1.2 profile");
        let v11_json = p_json.replace(
            ",\"masterBus\":{\"limiterEnabled\":true,\"ceilingDb\":-0.5,\"targetLufs\":-14.0,\"muteMicWarningEnabled\":true,\"frozenSourceWarningEnabled\":true}",
            "",
        );
        let legacy: StudioProfile = serde_json::from_str(&v11_json).expect("legacy v1.1 profile");
        assert_eq!(legacy.master_bus, MasterBusConfig::default());

        let actions = [
            DeckAction::TogglePrivacyShield,
            DeckAction::TakeSnapshot,
            DeckAction::DropMarker("Clutch!".to_string()),
            DeckAction::PlaySoundPad("airhorn".to_string()),
        ];
        for action in actions {
            let btn = DeckButton {
                id: "b".to_string(),
                label: "Act".to_string(),
                color: [255, 100, 50],
                action: action.clone(),
                secondary_vk: None,
            };
            let json = serde_json::to_string(&btn).expect("serialize phase11 DeckAction");
            let parsed: DeckButton =
                serde_json::from_str(&json).expect("deserialize phase11 DeckAction");
            assert_eq!(parsed.action, action);
        }

        let alert = HealthAlert {
            kind: HealthAlertKind::MicMutedWhileSpeaking,
            message: "Mic is muted while speaking".to_string(),
            active: true,
        };
        let a_json = serde_json::to_string(&alert).expect("serialize HealthAlert");
        let a_parsed: HealthAlert =
            serde_json::from_str(&a_json).expect("deserialize HealthAlert");
        assert_eq!(alert, a_parsed);

        let marker = HighlightMarker {
            id: "mk-1".to_string(),
            timestamp_secs: 125,
            label: "Ace Round".to_string(),
            created_at: "2026-12-09T12:00:00Z".to_string(),
        };
        let m_json = serde_json::to_string(&marker).expect("serialize HighlightMarker");
        let m_parsed: HighlightMarker =
            serde_json::from_str(&m_json).expect("deserialize HighlightMarker");
        assert_eq!(marker, m_parsed);
    }

    #[test]
    fn stream_output_size_and_legacy_stream_config_round_trip() {
        assert_eq!(StreamOutputSize::P720.dimensions_for(1920, 1080), (1280, 720));
        assert_eq!(StreamOutputSize::P720.dimensions_for(1080, 1920), (720, 1280));
        // Never upscales smaller source canvas
        assert_eq!(StreamOutputSize::P1080.dimensions_for(1280, 720), (1280, 720));
        assert_eq!(StreamOutputSize::P480.dimensions_for(854, 480), (854, 480));

        let legacy_json = r#"{"targets":[],"autoReconnect":true,"reconnectDelaySecs":3,"dynamicBitrate":false,"minBitrateKbps":1800}"#;
        let parsed: StreamConfig = serde_json::from_str(legacy_json).expect("legacy stream config");
        assert!(!parsed.dynamic_bitrate);
        assert!(parsed.auto_stream_size);
        assert_eq!(parsed.stream_output_size, StreamOutputSize::MatchCanvas);
        assert_eq!(parsed.max_bitrate_kbps, 0);
        assert_eq!(parsed.min_bitrate_kbps, 1800);
    }
}
