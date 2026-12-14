use std::borrow::Cow;
use std::sync::OnceLock;

use gpui::{App, Div, Hsla, SharedString, div, prelude::*, px};

static PHOSPHOR_TTF: &[u8] = include_bytes!("../assets/Phosphor.ttf");
static PHOSPHOR_FAMILY: OnceLock<SharedString> = OnceLock::new();

// Exact Phosphor Regular Unicode codepoints verified from egui-phosphor 0.9.0
pub const ARROW_CLOCKWISE: &str = "\u{E036}";
pub const ARROW_COUNTER_CLOCKWISE: &str = "\u{E038}";
pub const ARROW_RIGHT: &str = "\u{E06C}";
pub const ARROW_SQUARE_OUT: &str = "\u{E5DE}";
pub const ARROWS_CLOCKWISE: &str = "\u{E094}";
pub const ARROWS_COUNTER_CLOCKWISE: &str = "\u{E096}";
pub const ARROWS_OUT_CARDINAL: &str = "\u{E0A4}";
pub const BELL: &str = "\u{E0CE}";
pub const BOOKMARK: &str = "\u{E0E8}";
pub const BROADCAST: &str = "\u{E0F2}";
pub const CAMERA: &str = "\u{E10E}";
pub const CARET_DOWN: &str = "\u{E136}";
pub const CARET_UP: &str = "\u{E13C}";
pub const CHAT: &str = "\u{E15C}";
pub const CHECK: &str = "\u{E182}";
pub const CHECK_CIRCLE: &str = "\u{E184}";
pub const COMMAND: &str = "\u{E1C4}";
pub const COPY: &str = "\u{E1CA}";
pub const CORNERS_IN: &str = "\u{E1CE}";
pub const CORNERS_OUT: &str = "\u{E1D0}";
pub const CROSSHAIR: &str = "\u{E1D6}";
pub const EYE: &str = "\u{E220}";
pub const EYE_SLASH: &str = "\u{E224}";
pub const FILM_SLATE: &str = "\u{E8C2}";
pub const FILM_STRIP: &str = "\u{E792}";
pub const FIRST_AID: &str = "\u{E56E}";
pub const FLIP_HORIZONTAL: &str = "\u{ED6A}";
pub const FLIP_VERTICAL: &str = "\u{ED6C}";
pub const FLOPPY_DISK: &str = "\u{E248}";
pub const FOLDER_OPEN: &str = "\u{E256}";
pub const GAME_CONTROLLER: &str = "\u{E26E}";
pub const GEAR: &str = "\u{E270}";
pub const GLOBE: &str = "\u{E288}";
pub const IMAGE: &str = "\u{E2CA}";
pub const KEY: &str = "\u{E2D6}";
pub const KEYBOARD: &str = "\u{E2D8}";
pub const LIGHTNING: &str = "\u{E2DE}";
pub const LIST: &str = "\u{E2F0}";
pub const LOCK: &str = "\u{E2FA}";
pub const LOCK_OPEN: &str = "\u{E306}";
pub const MAGIC_WAND: &str = "\u{E6B6}";
pub const MAGNET: &str = "\u{E680}";
pub const MAGNIFYING_GLASS: &str = "\u{E30C}";
pub const MICROPHONE: &str = "\u{E326}";
pub const MONITOR: &str = "\u{E32E}";
pub const PALETTE: &str = "\u{E6C8}";
pub const PAUSE: &str = "\u{E39E}";
pub const PENCIL_SIMPLE: &str = "\u{E3B4}";
pub const PLAY: &str = "\u{E3D0}";
pub const PLUS: &str = "\u{E3D4}";
pub const PLUS_CIRCLE: &str = "\u{E3D6}";
pub const PUZZLE_PIECE: &str = "\u{E596}";
pub const QUESTION: &str = "\u{E3E8}";
pub const RECORD: &str = "\u{E3EE}";
pub const SHIELD_CHECK: &str = "\u{E40C}";
pub const SHIELD_WARNING: &str = "\u{E412}";
pub const SIDEBAR_SIMPLE: &str = "\u{EC24}";
pub const SLIDERS: &str = "\u{E432}";
pub const SPARKLE: &str = "\u{E6A2}";
pub const SPEAKER_HIGH: &str = "\u{E44A}";
pub const SPEAKER_SLASH: &str = "\u{E45A}";
pub const SPLIT_HORIZONTAL: &str = "\u{E872}";
pub const SQUARES_FOUR: &str = "\u{E464}";
pub const STACK: &str = "\u{E466}";
pub const STOP: &str = "\u{E46C}";
pub const TRASH: &str = "\u{E4A6}";
pub const USERS: &str = "\u{E4D6}";
pub const VIDEO: &str = "\u{E740}";
pub const VIDEO_CAMERA: &str = "\u{E4DA}";
pub const WARNING: &str = "\u{E4E0}";
pub const WAVEFORM: &str = "\u{E802}";
pub const WRENCH: &str = "\u{E5D4}";
pub const X: &str = "\u{E4F6}";

pub fn phosphor_font_family() -> SharedString {
    PHOSPHOR_FAMILY
        .get()
        .cloned()
        .unwrap_or_else(|| SharedString::from("Phosphor"))
}

pub fn register_studio_fonts(cx: &App) -> SharedString {
    if let Some(existing) = PHOSPHOR_FAMILY.get() {
        return existing.clone();
    }
    if let Err(err) = cx.text_system().add_fonts(vec![Cow::Borrowed(PHOSPHOR_TTF)]) {
        tracing::warn!("Failed to register Phosphor.ttf in GPUI text system: {err}");
    }
    let resolved = cx
        .text_system()
        .all_font_names()
        .into_iter()
        .find(|n| n.to_lowercase().contains("phosphor"))
        .unwrap_or_else(|| "Phosphor".to_string());
    let shared = SharedString::from(resolved);
    let _ = PHOSPHOR_FAMILY.set(shared.clone());
    shared
}

pub fn ph_icon(glyph: &'static str, size_px: f32, color: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .font_family(phosphor_font_family())
        .text_size(px(size_px))
        .line_height(px(size_px))
        .text_color(color)
        .child(glyph)
}
