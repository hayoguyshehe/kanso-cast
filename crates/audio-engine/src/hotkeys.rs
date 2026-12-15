use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use core_types::HotkeyConfig;
use parking_lot::{Mutex, RwLock};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyEvent {
    SaveReplay,
    ToggleRecord,
    ToggleStream,
    TogglePrivacyShield,
    StudioTransition,
    SwitchScene(String),
}

/// Global Windows hotkey watcher (PTT, PTM, Save Replay F9, Record/Stream/Shield/Studio/Scene toggles).
pub struct GlobalHotkeyListener {
    cfg: Arc<RwLock<HotkeyConfig>>,
    ptt_held: Arc<AtomicBool>,
    ptm_held: Arc<AtomicBool>,
    events: Arc<Mutex<VecDeque<HotkeyEvent>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl GlobalHotkeyListener {
    pub fn start(initial_cfg: HotkeyConfig) -> Self {
        let cfg = Arc::new(RwLock::new(initial_cfg));
        let ptt_held = Arc::new(AtomicBool::new(false));
        let ptm_held = Arc::new(AtomicBool::new(false));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let stop = Arc::new(AtomicBool::new(false));

        let c_cfg = cfg.clone();
        let c_ptt = ptt_held.clone();
        let c_ptm = ptm_held.clone();
        let c_events = events.clone();
        let c_stop = stop.clone();

        let thread = thread::Builder::new()
            .name("kanso-hotkeys".to_string())
            .spawn(move || {
                let mut prev_replay = false;
                let mut prev_rec = false;
                let mut prev_stream = false;
                let mut prev_shield = false;
                let mut prev_studio = false;
                let mut prev_scenes: HashSet<String> = HashSet::new();

                while !c_stop.load(Ordering::Relaxed) {
                    let snapshot = c_cfg.read().clone();

                    let ptt_down = snapshot.push_to_talk_vk.is_some_and(is_vk_down);
                    let ptm_down = snapshot.push_to_mute_vk.is_some_and(is_vk_down);
                    c_ptt.store(ptt_down, Ordering::Relaxed);
                    c_ptm.store(ptm_down, Ordering::Relaxed);

                    let replay_down = is_vk_down(snapshot.save_replay_vk);
                    if replay_down && !prev_replay {
                        c_events.lock().push_back(HotkeyEvent::SaveReplay);
                    }
                    prev_replay = replay_down;

                    let rec_down = snapshot.toggle_record_vk.is_some_and(is_vk_down);
                    if rec_down && !prev_rec {
                        c_events.lock().push_back(HotkeyEvent::ToggleRecord);
                    }
                    prev_rec = rec_down;

                    let stream_down = snapshot.toggle_stream_vk.is_some_and(is_vk_down);
                    if stream_down && !prev_stream {
                        c_events.lock().push_back(HotkeyEvent::ToggleStream);
                    }
                    prev_stream = stream_down;

                    let shield_down = snapshot.privacy_shield_vk.is_some_and(is_vk_down);
                    if shield_down && !prev_shield {
                        c_events.lock().push_back(HotkeyEvent::TogglePrivacyShield);
                    }
                    prev_shield = shield_down;

                    let studio_down = snapshot.studio_transition_vk.is_some_and(is_vk_down);
                    if studio_down && !prev_studio {
                        c_events.lock().push_back(HotkeyEvent::StudioTransition);
                    }
                    prev_studio = studio_down;

                    for (scene_id, vk) in &snapshot.scene_hotkeys {
                        let down = is_vk_down(*vk);
                        if down && !prev_scenes.contains(scene_id) {
                            c_events
                                .lock()
                                .push_back(HotkeyEvent::SwitchScene(scene_id.clone()));
                            prev_scenes.insert(scene_id.clone());
                        } else if !down {
                            prev_scenes.remove(scene_id);
                        }
                    }

                    thread::sleep(Duration::from_millis(20));
                }
            })
            .ok();

        Self {
            cfg,
            ptt_held,
            ptm_held,
            events,
            stop,
            thread,
        }
    }

    pub fn update_config(&self, next: HotkeyConfig) {
        *self.cfg.write() = next;
    }

    pub fn ptt_state(&self) -> (bool, bool, bool) {
        let configured = self.cfg.read().push_to_talk_vk.is_some();
        (
            configured,
            self.ptt_held.load(Ordering::Relaxed),
            self.ptm_held.load(Ordering::Relaxed),
        )
    }

    pub fn drain_events(&self) -> Vec<HotkeyEvent> {
        let mut q = self.events.lock();
        q.drain(..).collect()
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for GlobalHotkeyListener {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn is_vk_down(vk: u32) -> bool {
    if vk == 0 {
        return false;
    }
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

/// Translates common Windows Virtual-Key (`VK_*`) codes to macOS CoreGraphics hardware keycodes (`kVK_*`).
pub fn win_vk_to_macos_keycode(vk: u32) -> Option<u16> {
    let code = match vk {
        // Letters A..Z (ANSI US layout virtual keycodes)
        0x41 => 0x00, // A
        0x42 => 0x0B, // B
        0x43 => 0x08, // C
        0x44 => 0x02, // D
        0x45 => 0x0E, // E
        0x46 => 0x03, // F
        0x47 => 0x05, // G
        0x48 => 0x04, // H
        0x49 => 0x22, // I
        0x4A => 0x26, // J
        0x4B => 0x28, // K
        0x4C => 0x25, // L
        0x4D => 0x2E, // M
        0x4E => 0x2D, // N
        0x4F => 0x1F, // O
        0x50 => 0x23, // P
        0x51 => 0x0C, // Q
        0x52 => 0x0F, // R
        0x53 => 0x01, // S
        0x54 => 0x11, // T
        0x55 => 0x20, // U
        0x56 => 0x09, // V
        0x57 => 0x0D, // W
        0x58 => 0x07, // X
        0x59 => 0x10, // Y
        0x5A => 0x06, // Z
        // Top-row digits 0..9
        0x30 => 0x1D, // 0
        0x31 => 0x12, // 1
        0x32 => 0x13, // 2
        0x33 => 0x14, // 3
        0x34 => 0x15, // 4
        0x35 => 0x17, // 5
        0x36 => 0x16, // 6
        0x37 => 0x1A, // 7
        0x38 => 0x1C, // 8
        0x39 => 0x19, // 9
        // Function keys F1..F12
        0x70 => 0x7A, // F1
        0x71 => 0x78, // F2
        0x72 => 0x63, // F3
        0x73 => 0x76, // F4
        0x74 => 0x60, // F5
        0x75 => 0x61, // F6
        0x76 => 0x62, // F7
        0x77 => 0x64, // F8
        0x78 => 0x65, // F9
        0x79 => 0x6D, // F10
        0x7A => 0x67, // F11
        0x7B => 0x6F, // F12
        // Numpad 0..9
        0x60 => 0x52,
        0x61 => 0x53,
        0x62 => 0x54,
        0x63 => 0x55,
        0x64 => 0x56,
        0x65 => 0x57,
        0x66 => 0x58,
        0x67 => 0x59,
        0x68 => 0x5B,
        0x69 => 0x5C,
        // Control, whitespace & arrows
        0x09 => 0x30, // Tab
        0x0D => 0x24, // Return
        0x1B => 0x35, // Escape
        0x20 => 0x31, // Space
        0x25 => 0x7B, // Left Arrow
        0x26 => 0x7E, // Up Arrow
        0x27 => 0x7C, // Right Arrow
        0x28 => 0x7D, // Down Arrow
        0xC0 => 0x32, // Grave (`~)
        0xDC => 0x2A, // Backslash (\|)
        // Modifiers (Shift, Control, Option/Alt, Command)
        0x10 | 0xA0 => 0x38, // Shift / LShift
        0xA1 => 0x3C,        // RShift
        0x11 | 0xA2 => 0x3B, // Ctrl / LCtrl
        0xA3 => 0x3E,        // RCtrl
        0x12 | 0xA4 => 0x3A, // Alt / LOption
        0xA5 => 0x3D,        // ROption
        0x5B => 0x37,        // LWin / LCmd
        0x5C => 0x36,        // RWin / RCmd
        _ => return None,
    };
    Some(code)
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
}

#[cfg(target_os = "macos")]
fn is_vk_down(vk: u32) -> bool {
    // kCGEventSourceStateHIDSystemState = 1
    const K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE: i32 = 1;
    let Some(mac_code) = win_vk_to_macos_keycode(vk) else {
        return false;
    };
    unsafe { CGEventSourceKeyState(K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE, mac_code) }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn is_vk_down(_vk: u32) -> bool {
    false
}

/// Human label for common Windows Virtual Key codes shown in UI.
pub fn vk_label(vk: Option<u32>) -> &'static str {
    match vk {
        None => "None",
        Some(0x78) => "F9",
        Some(0x79) => "F10",
        Some(0x7A) => "F11",
        Some(0x7B) => "F12",
        Some(0xA4) => "Left Alt",
        Some(0xA2) => "Left Ctrl",
        Some(0x05) => "Mouse X1",
        Some(0x06) => "Mouse X2",
        Some(0xDC) => "Backslash (\\)",
        Some(_) => "Custom VK",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_win_vks_to_macos_keycodes() {
        assert_eq!(win_vk_to_macos_keycode(0x78), Some(0x65)); // F9
        assert_eq!(win_vk_to_macos_keycode(0x79), Some(0x6D)); // F10
        assert_eq!(win_vk_to_macos_keycode(0x7A), Some(0x67)); // F11
        assert_eq!(win_vk_to_macos_keycode(0x7B), Some(0x6F)); // F12
        assert_eq!(win_vk_to_macos_keycode(0xA2), Some(0x3B)); // Left Ctrl
        assert_eq!(win_vk_to_macos_keycode(0xA4), Some(0x3A)); // Left Alt
        assert_eq!(win_vk_to_macos_keycode(0xDC), Some(0x2A)); // Backslash
        assert_eq!(win_vk_to_macos_keycode(0x20), Some(0x31)); // Space
        assert_eq!(win_vk_to_macos_keycode(0), None);
    }
}
