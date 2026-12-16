use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use capture_win::media::render_text_rgba;
use capture_win::{CapturedFrame, LatestFrameSlot};
use core_types::hide_console_window;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSourceConfig {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub refresh_ms: u32,
    pub use_headless_browser: bool,
}

impl Default for BrowserSourceConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            width: 800,
            height: 220,
            refresh_ms: 1500,
            use_headless_browser: false,
        }
    }
}

/// Discovers installed system Edge, Chrome, Brave, or Chromium (zero bundled Chromium download).
pub fn detect_system_edge_or_chrome() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    #[cfg(target_os = "macos")]
    let candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    #[cfg(all(unix, not(target_os = "macos")))]
    let candidates = [
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/microsoft-edge",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Zero-bloat Lightweight Browser Source (`mod.browser-source`):
/// 1) Fetches HTTP/HTML/JSON widgets into crisp RGBA frames, OR
/// 2) Uses system Edge/Chrome `--headless --screenshot` when requested (0 MB bundled Chromium).
pub struct BrowserSourceService {
    cfg: Arc<Mutex<BrowserSourceConfig>>,
    slot: LatestFrameSlot,
    browser_path: Option<PathBuf>,
    last_status: Arc<Mutex<String>>,
    seq: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl BrowserSourceService {
    pub fn start(cfg: BrowserSourceConfig, slot: LatestFrameSlot) -> Self {
        let browser_path = detect_system_edge_or_chrome();
        let cfg_arc = Arc::new(Mutex::new(cfg));
        let last_status = Arc::new(Mutex::new("Idle — Enter URL to render".to_string()));
        let seq = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));

        let c_ref = cfg_arc.clone();
        let s_ref = slot.clone();
        let st_ref = last_status.clone();
        let seq_ref = seq.clone();
        let stop_ref = stop.clone();
        let b_ref = browser_path.clone();

        let handle = thread::Builder::new()
            .name("kanso-browser-source".to_string())
            .spawn(move || {
                while !stop_ref.load(Ordering::Relaxed) {
                    let cur = c_ref.lock().clone();
                    let trimmed = cur.url.trim();
                    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                        let rendered = if cur.use_headless_browser {
                            b_ref
                                .as_ref()
                                .and_then(|bin| render_via_headless_browser(bin, &cur))
                                .or_else(|| render_via_http_card(&cur))
                        } else {
                            render_via_http_card(&cur)
                        };
                        match rendered {
                            Some((frame, msg)) => {
                                let n_seq = seq_ref.fetch_add(1, Ordering::Relaxed) + 1;
                                s_ref.store(CapturedFrame {
                                    seq: n_seq,
                                    ..frame
                                });
                                *st_ref.lock() = msg;
                            }
                            None => {
                                *st_ref.lock() = format!("Waiting / unreachable: {trimmed}");
                            }
                        }
                    } else {
                        let mut f = render_text_rgba(
                            "KANSOCAST BROWSER SOURCE READY",
                            26.0,
                            [241, 245, 249, 255],
                            Some([15, 23, 42, 220]),
                        );
                        f.seq = seq_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        s_ref.store(f);
                    }

                    let sleep_ms = cur.refresh_ms.clamp(250, 10_000) as u64;
                    let mut slept = 0u64;
                    while slept < sleep_ms && !stop_ref.load(Ordering::Relaxed) {
                        let chunk = (sleep_ms - slept).min(100);
                        thread::sleep(Duration::from_millis(chunk));
                        slept += chunk;
                    }
                }
            })
            .ok();

        Self {
            cfg: cfg_arc,
            slot,
            browser_path,
            last_status,
            seq,
            stop,
            handle,
        }
    }

    pub fn config(&self) -> BrowserSourceConfig {
        self.cfg.lock().clone()
    }

    pub fn set_config(&self, next: BrowserSourceConfig) {
        *self.cfg.lock() = next;
    }

    pub fn detected_browser(&self) -> Option<String> {
        self.browser_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
    }

    pub fn status(&self) -> String {
        self.last_status.lock().clone()
    }

    pub fn frame_count(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }

    pub fn latest_frame(&self) -> Option<Arc<CapturedFrame>> {
        self.slot.latest()
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for BrowserSourceService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn render_via_headless_browser(
    bin: &PathBuf,
    cfg: &BrowserSourceConfig,
) -> Option<(CapturedFrame, String)> {
    let w = cfg.width.clamp(320, 1920);
    let h = cfg.height.clamp(120, 1080);
    let tmp_png = std::env::temp_dir().join(format!(
        "kanso_web_{}_{}.png",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let mut cmd = Command::new(bin);
    cmd.args([
        "--headless",
        "--disable-gpu",
        "--hide-scrollbars",
        "--no-first-run",
        "--default-background-color=00000000",
        &format!("--window-size={w},{h}"),
        &format!("--screenshot={}", tmp_png.to_string_lossy()),
        cfg.url.trim(),
    ]);
    hide_console_window(&mut cmd);
    let status = cmd.output().ok()?;
    let bytes = fs::read(&tmp_png).ok();
    let _ = fs::remove_file(&tmp_png);
    if !status.status.success() {
        return None;
    }
    let img = image::load_from_memory(&bytes?).ok()?.to_rgba8();
    let (iw, ih) = img.dimensions();
    Some((
        CapturedFrame {
            width: iw,
            height: ih,
            rgba: img.into_raw(),
            seq: 1,
        },
        format!("Headless Edge/Chrome {iw}x{ih}"),
    ))
}

fn extract_html_summary(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if let (Some(a), Some(b)) = (lower.find("<title>"), lower.find("</title>")) {
        if b > a + 7 {
            let t = raw[a + 7..b].trim();
            if !t.is_empty() {
                return t.chars().take(68).collect();
            }
        }
    }
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(68)
        .collect()
}

fn render_via_http_card(cfg: &BrowserSourceConfig) -> Option<(CapturedFrame, String)> {
    let resp = ureq::get(cfg.url.trim())
        .call()
        .ok()?
        .into_body()
        .read_to_string()
        .ok()?;
    let headline = extract_html_summary(&resp);
    let label = if headline.is_empty() {
        cfg.url.trim().to_string()
    } else {
        headline.clone()
    };
    let frame = render_text_rgba(
        &label,
        28.0,
        [248, 250, 252, 255],
        Some([15, 23, 42, 235]),
    );
    Some((frame, format!("HTTP Widget OK: {label}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn browser_source_fetches_local_http_page_into_frame_slot() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock widget");
        let port = listener.local_addr().unwrap().port();
        let server_handle = thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                if let Ok(mut s) = stream {
                    let mut req = [0u8; 1024];
                    let _ = s.read(&mut req);
                    let html = "<html><head><title>Sub Goal 42/50</title></head><body>Hi</body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        html.len(),
                        html
                    );
                    let _ = s.write_all(resp.as_bytes());
                    let _ = s.flush();
                }
            }
        });

        let slot = LatestFrameSlot::new();
        let mut svc = BrowserSourceService::start(
            BrowserSourceConfig {
                url: format!("http://127.0.0.1:{port}/widget"),
                width: 640,
                height: 160,
                refresh_ms: 250,
                use_headless_browser: false,
            },
            slot.clone(),
        );

        for _ in 0..40 {
            if slot.latest().is_some() && svc.status().contains("Sub Goal 42/50") {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(svc.status().contains("Sub Goal 42/50"));
        assert!(slot.latest().is_some());

        svc.stop();
        let _ = server_handle.join();
    }
}
