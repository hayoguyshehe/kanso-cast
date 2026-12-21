use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::Local;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::island_assistant::IslandSuggestedAction;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IslandConfig {
    pub enabled: bool,
    pub floating_desktop: bool,
    pub stream_safe_stealth: bool,
    pub auto_hide_fullscreen: bool,
    pub proactive_alerts: bool,
    pub hydration_interval_mins: u32,
}

impl Default for IslandConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            floating_desktop: true,
            stream_safe_stealth: true,
            auto_hide_fullscreen: true,
            proactive_alerts: true,
            hydration_interval_mins: 45,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandNoteItem {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IslandTimerState {
    pub label: String,
    pub total_secs: u64,
    pub remaining_secs: u64,
    pub running: bool,
    pub started_at_unix: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandChatEntry {
    pub role: String,
    pub text: String,
    pub source: String,
    pub actions: Vec<IslandSuggestedAction>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IslandDiskState {
    config: IslandConfig,
    notes: Vec<IslandNoteItem>,
}

pub struct IslandService {
    state_path: PathBuf,
    config: RwLock<IslandConfig>,
    notes: RwLock<Vec<IslandNoteItem>>,
    timer: RwLock<IslandTimerState>,
    history: RwLock<Vec<IslandChatEntry>>,
    last_hydration_unix: AtomicI64,
}

impl IslandService {
    pub fn open(module_dir: &Path) -> Self {
        let _ = fs::create_dir_all(module_dir);
        let state_path = module_dir.join("island.json");
        let loaded = fs::read_to_string(&state_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<IslandDiskState>(&raw).ok())
            .unwrap_or_default();

        let now = chrono::Utc::now().timestamp();
        Self {
            state_path,
            config: RwLock::new(loaded.config),
            notes: RwLock::new(loaded.notes),
            timer: RwLock::new(IslandTimerState::default()),
            history: RwLock::new(Vec::new()),
            last_hydration_unix: AtomicI64::new(now),
        }
    }

    fn persist_disk(&self) {
        let snap = IslandDiskState {
            config: self.config.read().clone(),
            notes: self.notes.read().clone(),
        };
        if let Some(parent) = self.state_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = fs::write(&self.state_path, json);
        }
    }

    pub fn config(&self) -> IslandConfig {
        self.config.read().clone()
    }

    pub fn set_config(&self, cfg: IslandConfig) {
        *self.config.write() = cfg;
        self.persist_disk();
    }

    pub fn notes(&self) -> Vec<IslandNoteItem> {
        self.notes.read().clone()
    }

    pub fn add_note(&self, text: &str) {
        let clean = text.trim();
        if clean.is_empty() {
            return;
        }
        let mut notes = self.notes.write();
        notes.push(IslandNoteItem {
            id: Uuid::new_v4().to_string(),
            text: clean.to_string(),
            done: false,
        });
        drop(notes);
        self.persist_disk();
    }

    pub fn toggle_note(&self, id: &str) {
        {
            let mut notes = self.notes.write();
            if let Some(item) = notes.iter_mut().find(|n| n.id == id) {
                item.done = !item.done;
            }
        }
        self.persist_disk();
    }

    pub fn delete_note(&self, id: &str) {
        self.notes.write().retain(|n| n.id != id);
        self.persist_disk();
    }

    pub fn timer(&self) -> IslandTimerState {
        self.timer.read().clone()
    }

    pub fn start_timer(&self, label: &str, secs: u64) {
        let clean_secs = secs.max(1);
        let now = chrono::Utc::now().timestamp();
        *self.timer.write() = IslandTimerState {
            label: if label.trim().is_empty() {
                "Timer".to_string()
            } else {
                label.trim().to_string()
            },
            total_secs: clean_secs,
            remaining_secs: clean_secs,
            running: true,
            started_at_unix: Some(now),
        };
    }

    pub fn stop_timer(&self) {
        let mut t = self.timer.write();
        t.running = false;
        t.remaining_secs = 0;
        t.started_at_unix = None;
    }

    pub fn tick_timer(&self) -> Option<String> {
        let now = chrono::Utc::now().timestamp();
        let mut t = self.timer.write();
        if !t.running {
            return None;
        }
        let started = t.started_at_unix.unwrap_or(now);
        let elapsed = (now - started).max(0) as u64;
        if elapsed >= t.total_secs {
            let finished_label = t.label.clone();
            t.running = false;
            t.remaining_secs = 0;
            t.started_at_unix = None;
            return Some(format!("Timer '{finished_label}' selesai!"));
        }
        t.remaining_secs = t.total_secs.saturating_sub(elapsed);
        None
    }

    pub fn check_hydration_nudge(&self) -> Option<String> {
        let mins = self.config.read().hydration_interval_mins;
        if mins == 0 {
            return None;
        }
        let interval_secs = i64::from(mins) * 60;
        let now = chrono::Utc::now().timestamp();
        let prev = self.last_hydration_unix.load(Ordering::Relaxed);
        if now - prev >= interval_secs
            && self
                .last_hydration_unix
                .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
        {
            return Some(format!(
                "Pengingat Streamer ({mins}m): Jangan lupa minum air & regangkan bahu!"
            ));
        }
        None
    }

    pub fn history(&self) -> Vec<IslandChatEntry> {
        self.history.read().clone()
    }

    pub fn push_history(&self, entry: IslandChatEntry) {
        let mut hist = self.history.write();
        hist.push(entry);
        if hist.len() > 24 {
            let drain = hist.len() - 24;
            hist.drain(0..drain);
        }
    }

    pub fn clear_history(&self) {
        self.history.write().clear();
    }

    pub fn now_hhmm() -> String {
        Local::now().format("%H:%M").to_string()
    }
}

/// Applies always-on-top tool-window styling without stealing focus, plus optional
/// `WDA_EXCLUDEFROMCAPTURE` Stream-Safe Stealth so viewers never see the Island on Display Capture.
#[cfg(windows)]
pub fn apply_island_window_stealth(hwnd_raw: isize, exclude_from_capture: bool) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
        GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WDA_EXCLUDEFROMCAPTURE,
        WDA_NONE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = cur_ex | (WS_EX_TOOLWINDOW.0 as isize) | (WS_EX_TOPMOST.0 as isize);
        if cur_ex != desired {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let affinity = if exclude_from_capture {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }
}

#[cfg(not(windows))]
pub fn apply_island_window_stealth(_hwnd_raw: isize, _exclude_from_capture: bool) {}

/// Repositions and resizes the floating Island at top-center of the primary display without stealing focus.
#[cfg(windows)]
pub fn position_island_window_top_center(
    hwnd_raw: isize,
    logical_w: f32,
    logical_h: f32,
    scale_factor: f32,
) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SetWindowPos, HWND_TOPMOST, SM_CXSCREEN, SWP_NOACTIVATE,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let scale = scale_factor.max(0.5);
    unsafe {
        let screen_w = GetSystemMetrics(SM_CXSCREEN).max(640);
        let w_px = (logical_w * scale).round().max(80.0) as i32;
        let h_px = (logical_h * scale).round().max(6.0) as i32;
        let x_px = ((screen_w - w_px) / 2).max(0);
        let y_px = (8.0 * scale).round() as i32;
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x_px, y_px, w_px, h_px, SWP_NOACTIVATE);
    }
}

#[cfg(not(windows))]
pub fn position_island_window_top_center(
    _hwnd_raw: isize,
    _logical_w: f32,
    _logical_h: f32,
    _scale_factor: f32,
) {
}

/// Detects whether another (non-desktop, non-Island) foreground window covers the full primary screen.
#[cfg(windows)]
pub fn is_other_app_fullscreen(island_hwnd_raw: isize) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXSCREEN,
        SM_CYSCREEN,
    };

    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || (fg.0 as isize) == island_hwnd_raw {
            return false;
        }
        let mut cls_buf = [0u16; 128];
        let clen = GetClassNameW(fg, &mut cls_buf);
        if clen > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..clen as usize]);
            if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return false;
            }
        }
        let mut rect = RECT::default();
        if GetWindowRect(fg, &mut rect).is_err() {
            return false;
        }
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        sw > 0
            && sh > 0
            && rect.left <= 0
            && rect.top <= 0
            && (rect.right - rect.left) >= sw
            && (rect.bottom - rect.top) >= sh
    }
}

#[cfg(not(windows))]
pub fn is_other_app_fullscreen(_island_hwnd_raw: isize) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_config_and_notes_persist_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "kanso_island_test_{}",
            Uuid::new_v4().simple()
        ));
        let svc = IslandService::open(&dir);
        assert!(svc.config().enabled);
        assert!(svc.config().stream_safe_stealth);

        let mut cfg = svc.config();
        cfg.enabled = false;
        cfg.floating_desktop = false;
        cfg.hydration_interval_mins = 30;
        svc.set_config(cfg.clone());
        svc.add_note("Cek sponsor link di deskripsi");
        let note_id = svc.notes()[0].id.clone();
        svc.toggle_note(&note_id);

        let reopened = IslandService::open(&dir);
        assert_eq!(reopened.config(), cfg);
        assert_eq!(reopened.notes().len(), 1);
        assert!(reopened.notes()[0].done);
        assert_eq!(reopened.notes()[0].text, "Cek sponsor link di deskripsi");

        reopened.delete_note(&note_id);
        assert!(reopened.notes().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn island_timer_counts_down_and_stops_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "kanso_island_timer_{}",
            Uuid::new_v4().simple()
        ));
        let svc = IslandService::open(&dir);
        svc.start_timer("BRB", 300);
        let t = svc.timer();
        assert!(t.running);
        assert_eq!(t.label, "BRB");
        assert_eq!(t.remaining_secs, 300);
        assert!(svc.tick_timer().is_none());

        // Simulate expired start timestamp.
        svc.timer.write().started_at_unix = Some(chrono::Utc::now().timestamp() - 305);
        let done = svc.tick_timer().expect("timer completion banner");
        assert!(done.contains("BRB"));
        assert!(!svc.timer().running);

        svc.start_timer("Countdown", 60);
        svc.stop_timer();
        assert!(!svc.timer().running);
        assert_eq!(svc.timer().remaining_secs, 0);

        let _ = fs::remove_dir_all(&dir);
    }
}
