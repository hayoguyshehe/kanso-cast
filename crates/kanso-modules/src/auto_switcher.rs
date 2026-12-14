use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneSwitchRule {
    pub id: String,
    pub pattern: String,
    pub match_process: bool,
    pub target_scene_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForegroundWindowInfo {
    pub title: String,
    pub process_name: String,
    pub pid: u32,
}

pub fn evaluate_switch_rules(
    rules: &[SceneSwitchRule],
    fg: &ForegroundWindowInfo,
) -> Option<String> {
    let proc_lower = fg.process_name.to_ascii_lowercase();
    let title_lower = fg.title.to_ascii_lowercase();
    for r in rules {
        if !r.enabled {
            continue;
        }
        let pat = r.pattern.trim().to_ascii_lowercase();
        if pat.is_empty() {
            continue;
        }
        let hit = if r.match_process {
            proc_lower.contains(&pat)
        } else {
            title_lower.contains(&pat)
        };
        if hit {
            return Some(r.target_scene_id.clone());
        }
    }
    None
}

#[cfg(windows)]
pub fn query_foreground_window() -> Option<ForegroundWindowInfo> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut title_buf = [0u16; 512];
        let t_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = if t_len > 0 {
            String::from_utf16_lossy(&title_buf[..t_len as usize])
        } else {
            String::new()
        };

        let mut pid = 0u32;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut process_name = String::new();
        if pid != 0 {
            if let Ok(proc_handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path_buf = [0u16; 512];
                let mut cap = path_buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    proc_handle,
                    PROCESS_NAME_FORMAT(0),
                    PWSTR(path_buf.as_mut_ptr()),
                    &mut cap,
                );
                let _ = CloseHandle(proc_handle);
                if ok.is_ok() && cap > 0 {
                    let full = String::from_utf16_lossy(&path_buf[..cap as usize]);
                    process_name = PathBuf::from(full)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
        }

        Some(ForegroundWindowInfo {
            title,
            process_name,
            pid,
        })
    }
}

#[cfg(not(windows))]
pub fn query_foreground_window() -> Option<ForegroundWindowInfo> {
    None
}

/// Zero-bloat Automatic Scene Switcher driven by Win32 foreground window/process rules.
pub struct AutoSceneSwitcherService {
    rules_path: PathBuf,
    rules: Arc<Mutex<Vec<SceneSwitchRule>>>,
    enabled: Arc<AtomicBool>,
    last_fg: Arc<Mutex<ForegroundWindowInfo>>,
    pending_scene: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl AutoSceneSwitcherService {
    pub fn start(module_dir: PathBuf) -> Self {
        let rules_path = module_dir.join("switcher_rules.json");
        let initial_rules = fs::read_to_string(&rules_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<SceneSwitchRule>>(&s).ok())
            .unwrap_or_else(|| {
                vec![SceneSwitchRule {
                    id: "rule-demo".to_string(),
                    pattern: "explorer".to_string(),
                    match_process: true,
                    target_scene_id: "just-chatting".to_string(),
                    enabled: false,
                }]
            });

        let rules = Arc::new(Mutex::new(initial_rules));
        let enabled = Arc::new(AtomicBool::new(false));
        let last_fg = Arc::new(Mutex::new(ForegroundWindowInfo::default()));
        let pending_scene = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));

        let r_ref = rules.clone();
        let en_ref = enabled.clone();
        let fg_ref = last_fg.clone();
        let pend_ref = pending_scene.clone();
        let stop_ref = stop.clone();

        let handle = thread::Builder::new()
            .name("kanso-auto-switcher".to_string())
            .spawn(move || {
                let mut last_matched_scene: Option<String> = None;
                while !stop_ref.load(Ordering::Relaxed) {
                    if let Some(fg) = query_foreground_window() {
                        *fg_ref.lock() = fg.clone();
                        if en_ref.load(Ordering::Relaxed) {
                            let matched = {
                                let guard = r_ref.lock();
                                evaluate_switch_rules(&guard, &fg)
                            };
                            if let Some(target) = matched {
                                if last_matched_scene.as_deref() != Some(target.as_str()) {
                                    last_matched_scene = Some(target.clone());
                                    *pend_ref.lock() = Some(target);
                                }
                            } else {
                                last_matched_scene = None;
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(400));
                }
            })
            .ok();

        Self {
            rules_path,
            rules,
            enabled,
            last_fg,
            pending_scene,
            stop,
            handle,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, val: bool) {
        self.enabled.store(val, Ordering::Relaxed);
    }

    pub fn rules(&self) -> Vec<SceneSwitchRule> {
        self.rules.lock().clone()
    }

    pub fn set_rules(&self, next: Vec<SceneSwitchRule>) {
        if let Some(parent) = self.rules_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&next) {
            let _ = fs::write(&self.rules_path, json);
        }
        *self.rules.lock() = next;
    }

    pub fn last_foreground(&self) -> ForegroundWindowInfo {
        self.last_fg.lock().clone()
    }

    pub fn take_pending_scene_switch(&self) -> Option<String> {
        self.pending_scene.lock().take()
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AutoSceneSwitcherService {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_process_and_title_rules_and_queries_foreground_window() {
        let fg = ForegroundWindowInfo {
            title: "VALORANT - Competitive".to_string(),
            process_name: "VALORANT-Win64-Shipping.exe".to_string(),
            pid: 4242,
        };
        let rules = vec![
            SceneSwitchRule {
                id: "1".to_string(),
                pattern: "notepad".to_string(),
                match_process: true,
                target_scene_id: "brb-screen".to_string(),
                enabled: true,
            },
            SceneSwitchRule {
                id: "2".to_string(),
                pattern: "valorant".to_string(),
                match_process: true,
                target_scene_id: "gaming-main".to_string(),
                enabled: true,
            },
            SceneSwitchRule {
                id: "3".to_string(),
                pattern: "competitive".to_string(),
                match_process: false,
                target_scene_id: "just-chatting".to_string(),
                enabled: false,
            },
        ];
        assert_eq!(evaluate_switch_rules(&rules, &fg), Some("gaming-main".to_string()));

        // Disabled rule must not fire; title rule fires when enabled
        let title_rules = vec![SceneSwitchRule {
            id: "4".to_string(),
            pattern: "Competitive".to_string(),
            match_process: false,
            target_scene_id: "just-chatting".to_string(),
            enabled: true,
        }];
        assert_eq!(
            evaluate_switch_rules(&title_rules, &fg),
            Some("just-chatting".to_string())
        );

        // Smoke call to Win32 foreground API must never panic (may return None on headless CI)
        let _ = query_foreground_window();
    }
}
