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

#[cfg(not(windows))]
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
