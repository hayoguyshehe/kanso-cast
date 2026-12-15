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

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals)]
pub fn query_foreground_window() -> Option<ForegroundWindowInfo> {
    use std::ffi::{c_void, CStr};
    use std::os::raw::c_char;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        static kCGWindowLayer: *const c_void;
        static kCGWindowOwnerName: *const c_void;
        static kCGWindowName: *const c_void;
        static kCGWindowOwnerPID: *const c_void;
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
        fn CFArrayGetCount(the_array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(the_array: *const c_void, idx: isize) -> *const c_void;
        fn CFDictionaryGetValue(the_dict: *const c_void, key: *const c_void) -> *const c_void;
        fn CFNumberGetValue(number: *const c_void, the_type: isize, value_ptr: *mut c_void) -> bool;
        fn CFStringGetCString(
            the_string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
    }

    struct CfGuard(*const c_void);
    impl Drop for CfGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    unsafe fn cf_string_to_rust(ptr: *const c_void) -> Option<String> {
        const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
        if ptr.is_null() {
            return None;
        }
        let mut buf = [0 as c_char; 512];
        if CFStringGetCString(
            ptr,
            buf.as_mut_ptr(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        ) {
            Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
        } else {
            None
        }
    }

    const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
    const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
    const K_CF_NUMBER_SINT32_TYPE: isize = 3;

    unsafe {
        let list = CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        );
        if list.is_null() {
            return None;
        }
        let _guard = CfGuard(list);
        let count = CFArrayGetCount(list);
        for idx in 0..count {
            let dict = CFArrayGetValueAtIndex(list, idx);
            if dict.is_null() {
                continue;
            }
            let layer_val = CFDictionaryGetValue(dict, kCGWindowLayer);
            if layer_val.is_null() {
                continue;
            }
            let mut layer: i32 = -1;
            if !CFNumberGetValue(
                layer_val,
                K_CF_NUMBER_SINT32_TYPE,
                (&mut layer as *mut i32).cast::<c_void>(),
            ) || layer != 0
            {
                continue;
            }

            let owner_val = CFDictionaryGetValue(dict, kCGWindowOwnerName);
            let Some(process_name) = cf_string_to_rust(owner_val) else {
                continue;
            };
            if process_name.trim().is_empty() {
                continue;
            }

            let title_val = CFDictionaryGetValue(dict, kCGWindowName);
            let title = cf_string_to_rust(title_val).unwrap_or_default();

            let pid_val = CFDictionaryGetValue(dict, kCGWindowOwnerPID);
            let mut pid_i32: i32 = 0;
            let pid = if !pid_val.is_null()
                && CFNumberGetValue(
                    pid_val,
                    K_CF_NUMBER_SINT32_TYPE,
                    (&mut pid_i32 as *mut i32).cast::<c_void>(),
                )
                && pid_i32 > 0
            {
                pid_i32 as u32
            } else {
                0
            };

            return Some(ForegroundWindowInfo {
                title,
                process_name,
                pid,
            });
        }
        None
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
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
