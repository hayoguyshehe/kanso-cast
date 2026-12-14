use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Result};
use capture_win::{CapturedFrame, LatestFrameSlot};
use core_types::hide_console_window;
use encoder_output::find_ffmpeg;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use tungstenite::Message;

use crate::net_auth::{authorize_or_401, new_pair_token};
use crate::registry::{detect_local_lan_ip, qr_matrix};

const SCRCPY_BIN: &str = if cfg!(windows) { "scrcpy.exe" } else { "scrcpy" };
const ADB_BIN: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastStats {
    pub wireless_port: u16,
    pub wireless_frames: u64,
    pub wireless_resolution: String,
    pub network_pull_active: bool,
    pub network_frames: u64,
    pub adb_devices: Vec<String>,
    pub scrcpy_available: bool,
}

/// Receives live camera/screen casts from external devices:
/// 1) Wireless Browser Cast (HTTP+WebSocket+QR — zero mobile app install),
/// 2) LAN SRT/RTSP/MJPEG stream pull via bundled FFmpeg,
/// 3) Optional wired Android USB mirroring via on-demand `adb`/`scrcpy`.
pub struct CastDeviceService {
    port: u16,
    lan_ip: String,
    pair_token: String,
    wireless_slot: LatestFrameSlot,
    network_slot: LatestFrameSlot,
    wireless_frames: Arc<AtomicU64>,
    network_frames: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    server_handle: Option<JoinHandle<()>>,
    pull_stop: Arc<AtomicBool>,
    pull_handle: Option<JoinHandle<()>>,
    scrcpy_child: Option<Child>,
    module_runtime_dir: PathBuf,
}

impl CastDeviceService {
    pub fn start(
        port: u16,
        wireless_slot: LatestFrameSlot,
        network_slot: LatestFrameSlot,
        module_runtime_dir: PathBuf,
    ) -> Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))
            .map_err(|e| anyhow!("Failed binding Cast Device server on port {port}: {e}"))?;
        let bound_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let wireless_frames = Arc::new(AtomicU64::new(0));
        let network_frames = Arc::new(AtomicU64::new(0));
        let pair_token = new_pair_token(16);

        let srv_stop = stop_flag.clone();
        let srv_slot = wireless_slot.clone();
        let srv_frames = wireless_frames.clone();
        let srv_tok = pair_token.clone();
        let server_handle = thread::Builder::new()
            .name("kanso-cast-wireless".to_string())
            .spawn(move || {
                run_cast_server(listener, srv_slot, srv_frames, srv_tok, srv_stop);
            })?;

        info!("Wireless Cast Device server listening on port {bound_port} (token pairing active)");
        Ok(Self {
            port: bound_port,
            lan_ip: detect_local_lan_ip(),
            pair_token,
            wireless_slot,
            network_slot,
            wireless_frames,
            network_frames,
            stop_flag,
            server_handle: Some(server_handle),
            pull_stop: Arc::new(AtomicBool::new(false)),
            pull_handle: None,
            scrcpy_child: None,
            module_runtime_dir,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn pair_token(&self) -> &str {
        &self.pair_token
    }

    pub fn lan_url(&self) -> String {
        format!("http://{}:{}/?token={}", self.lan_ip, self.port, self.pair_token)
    }

    pub fn qr_matrix(&self) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.lan_url())
    }

    pub fn stats(&self) -> CastStats {
        let res = self
            .wireless_slot
            .latest()
            .map(|f| format!("{}x{}", f.width, f.height))
            .unwrap_or_else(|| "Idle".to_string());
        let scrcpy_available = find_tool(&self.module_runtime_dir, SCRCPY_BIN).is_some();
        let adb_devices = self.detect_android_adb_devices();
        CastStats {
            wireless_port: self.port,
            wireless_frames: self.wireless_frames.load(Ordering::Relaxed),
            wireless_resolution: res,
            network_pull_active: self.pull_handle.is_some(),
            network_frames: self.network_frames.load(Ordering::Relaxed),
            adb_devices,
            scrcpy_available,
        }
    }

    pub fn start_network_pull(&mut self, stream_url: &str, width: u32, height: u32) -> Result<()> {
        self.stop_network_pull();
        let url = stream_url.trim().to_string();
        if url.is_empty() {
            return Err(anyhow!("Enter an SRT, RTSP, or HTTP MJPEG stream URL"));
        }
        let ffmpeg = find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg binary not found"))?;
        let w = width.max(320) & !1;
        let h = height.max(240) & !1;
        let frame_bytes = (w as usize) * (h as usize) * 4;

        let mut cmd = Command::new(&ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-fflags",
            "nobuffer",
            "-i",
            &url,
            "-vf",
            &format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"),
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        hide_console_window(&mut cmd);
        let mut child = cmd.spawn()?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Failed capturing FFmpeg cast pull stdout"))?;

        self.pull_stop.store(false, Ordering::SeqCst);
        let stop = self.pull_stop.clone();
        let slot = self.network_slot.clone();
        let counter = self.network_frames.clone();
        let handle = thread::Builder::new()
            .name("kanso-cast-netpull".to_string())
            .spawn(move || {
                let mut buf = vec![0u8; frame_bytes];
                while !stop.load(Ordering::Relaxed) {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    slot.store(CapturedFrame {
                        width: w,
                        height: h,
                        rgba: buf.clone(),
                        seq: counter.fetch_add(1, Ordering::Relaxed) + 1,
                    });
                }
                let _ = child.kill();
                let _ = child.wait();
            })?;

        self.pull_handle = Some(handle);
        Ok(())
    }

    pub fn stop_network_pull(&mut self) {
        self.pull_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.pull_handle.take() {
            let _ = h.join();
        }
    }

    pub fn detect_android_adb_devices(&self) -> Vec<String> {
        let Some(adb) = find_tool(&self.module_runtime_dir, ADB_BIN) else {
            return Vec::new();
        };
        let mut cmd = Command::new(adb);
        cmd.arg("devices");
        hide_console_window(&mut cmd);
        let Ok(out) = cmd.output() else {
            return Vec::new();
        };
        let txt = String::from_utf8_lossy(&out.stdout);
        txt.lines()
            .skip(1)
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let serial = parts.next()?;
                let status = parts.next()?;
                if status == "device" {
                    Some(serial.to_string())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn launch_android_usb_scrcpy(&mut self, serial: Option<&str>) -> Result<()> {
        let scrcpy = find_tool(&self.module_runtime_dir, SCRCPY_BIN).ok_or_else(|| {
            anyhow!(
                "Optional {SCRCPY_BIN} not found in {:?} or PATH",
                self.module_runtime_dir
            )
        })?;
        if let Some(mut old) = self.scrcpy_child.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let mut cmd = Command::new(scrcpy);
        if let Some(s) = serial.filter(|s| !s.trim().is_empty()) {
            cmd.args(["-s", s.trim()]);
        }
        cmd.args(["--window-title", "KansoCast Android", "--max-size", "1280"]);
        let child = cmd.spawn()?;
        self.scrcpy_child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.stop_network_pull();
        if let Some(mut ch) = self.scrcpy_child.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.server_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for CastDeviceService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn find_tool(runtime_dir: &PathBuf, name: &str) -> Option<PathBuf> {
    let direct = runtime_dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let tools = runtime_dir.join("tools").join(name);
    if tools.exists() {
        return Some(tools);
    }
    #[cfg(windows)]
    let which_cmd = "where.exe";
    #[cfg(not(windows))]
    let which_cmd = "which";
    let mut cmd = Command::new(which_cmd);
    cmd.arg(name);
    hide_console_window(&mut cmd);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
            {
                let p = PathBuf::from(line);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn run_cast_server(
    listener: TcpListener,
    slot: LatestFrameSlot,
    frames: Arc<AtomicU64>,
    pair_token: String,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let sl = slot.clone();
                let cnt = frames.clone();
                let tok = pair_token.clone();
                let st = stop.clone();
                thread::spawn(move || handle_cast_conn(stream, sl, cnt, &tok, st));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                if !stop.load(Ordering::Relaxed) {
                    warn!("CastDevice accept error: {e}");
                }
                break;
            }
        }
    }
}

fn decode_and_push_image(bytes: &[u8], slot: &LatestFrameSlot, frames: &AtomicU64) -> Result<()> {
    let img = image::load_from_memory(bytes)?.to_rgba8();
    let (w, h) = img.dimensions();
    let seq = frames.fetch_add(1, Ordering::Relaxed) + 1;
    slot.store(CapturedFrame {
        width: w,
        height: h,
        rgba: img.into_raw(),
        seq,
    });
    Ok(())
}

fn handle_cast_conn(
    mut stream: TcpStream,
    slot: LatestFrameSlot,
    frames: Arc<AtomicU64>,
    pair_token: &str,
    stop: Arc<AtomicBool>,
) {
    let mut peek_buf = [0u8; 2048];
    let n = match stream.peek(&mut peek_buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let head = String::from_utf8_lossy(&peek_buf[..n]).to_string();
    if !authorize_or_401(&mut stream, &head, "token", pair_token) {
        return;
    }
    if head.to_ascii_lowercase().contains("upgrade: websocket") {
        let mut ws = match tungstenite::accept(stream) {
            Ok(w) => w,
            Err(_) => return,
        };
        let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(250)));
        while !stop.load(Ordering::Relaxed) {
            match ws.read() {
                Ok(Message::Binary(bin)) => {
                    let _ = decode_and_push_image(&bin, &slot, &frames);
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(ref io_err))
                    if io_err.kind() == std::io::ErrorKind::WouldBlock
                        || io_err.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => break,
            }
        }
        return;
    }

    // Read headers until \r\n\r\n, then read Content-Length body if present.
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => return,
            Ok(k) => {
                buf.extend_from_slice(&tmp[..k]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
                if buf.len() > 64 * 1024 {
                    return;
                }
            }
        }
    }
    let first_line: String;
    let content_len: usize;
    {
        let header_str = String::from_utf8_lossy(&buf[..header_end]);
        first_line = header_str.lines().next().unwrap_or("").to_string();
        content_len = header_str
            .lines()
            .find_map(|l| {
                let low = l.to_ascii_lowercase();
                low.strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap_or(0)
            .min(8 * 1024 * 1024);
    }

    while buf.len() < header_end + content_len {
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(k) => buf.extend_from_slice(&tmp[..k]),
        }
    }

    if first_line.starts_with("POST /frame") {
        let body = &buf[header_end..(header_end + content_len).min(buf.len())];
        let (code, msg) = match decode_and_push_image(body, &slot, &frames) {
            Ok(()) => ("200 OK", r#"{"ok":true}"#),
            Err(_) => ("400 Bad Request", r#"{"ok":false}"#),
        };
        let resp = format!(
            "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            msg.len(),
            msg
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let html = render_cast_html(pair_token);
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn render_cast_html(pair_token: &str) -> String {
    let tok_json = serde_json::to_string(pair_token).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>KansoCast Wireless Cast</title>
<style>
  body {{ margin:0; font-family:system-ui,sans-serif; background:#0b0e14; color:#f1f5f9; padding:16px; text-align:center; }}
  button {{ padding:10px 14px; margin:6px; border-radius:10px; border:1px solid #22d3ee; background:#111622; color:#22d3ee; font-weight:700; }}
  video {{ width:100%; max-width:480px; border-radius:12px; border:1px solid #263147; margin-top:12px; background:#000; }}
</style>
</head>
<body>
  <h3>KansoCast — Wireless Device Cast</h3>
  <div>
    <button onclick="startCam()">Cast Camera</button>
    <button onclick="startScreen()">Cast Screen</button>
    <label style="display:inline-block;padding:10px 14px;border-radius:10px;border:1px solid #6366f1;color:#c7d2fe;">
      Send Photo <input type="file" accept="image/*" capture="environment" style="display:none" onchange="sendFile(this.files[0])"/>
    </label>
  </div>
  <p id="status" style="color:#94a3b8;font-size:13px;">Ready to pair</p>
  <video id="vid" autoplay playsinline muted></video>
  <canvas id="cv" style="display:none"></canvas>
<script>
const pairToken = {tok_json};
const st = document.getElementById('status');
const vid = document.getElementById('vid');
const cv = document.getElementById('cv');
let ws = null, timer = null;

function ensureWs() {{
  if (ws && ws.readyState === 1) return;
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(`${{proto}}//${{location.host}}/ws?token=${{encodeURIComponent(pairToken)}}`);
  ws.onopen = () => st.textContent = 'Streaming live frames to KansoCast';
}}

function pump() {{
  if (timer) clearInterval(timer);
  timer = setInterval(() => {{
    if (!vid.videoWidth || !ws || ws.readyState !== 1) return;
    const scale = Math.min(1, 960 / vid.videoWidth);
    cv.width = Math.round(vid.videoWidth * scale);
    cv.height = Math.round(vid.videoHeight * scale);
    cv.getContext('2d').drawImage(vid, 0, 0, cv.width, cv.height);
    cv.toBlob(b => {{ if (b && ws.readyState === 1) ws.send(b); }}, 'image/jpeg', 0.72);
  }}, 50);
}}

async function startCam() {{
  ensureWs();
  const s = await navigator.mediaDevices.getUserMedia({{ video: {{ width: 1280, height: 720 }}, audio: false }});
  vid.srcObject = s;
  pump();
}}

async function startScreen() {{
  ensureWs();
  const s = await navigator.mediaDevices.getDisplayMedia({{ video: true, audio: false }});
  vid.srcObject = s;
  pump();
}}

async function sendFile(f) {{
  if (!f) return;
  const buf = await f.arrayBuffer();
  await fetch('/frame?token=' + encodeURIComponent(pairToken), {{ method: 'POST', body: buf }});
  st.textContent = 'Sent photo frame!';
}}
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn wireless_cast_decodes_post_and_ws_frames_into_slot() {
        let dir = std::env::temp_dir().join(format!("kanso_cast_test_{}", uuid::Uuid::new_v4()));
        let w_slot = LatestFrameSlot::new();
        let n_slot = LatestFrameSlot::new();
        let srv = CastDeviceService::start(0, w_slot.clone(), n_slot, dir.clone())
            .expect("start cast");
        let port = srv.port();
        let tok = srv.pair_token().to_string();
        assert_eq!(tok.len(), 16);

        // Build tiny 4x4 PNG in memory.
        let mut img = image::RgbaImage::new(4, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba([34, 211, 238, 255]);
        }
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .expect("encode png");

        // Unauthenticated POST & WS must be rejected
        assert!(
            ureq::post(&format!("http://127.0.0.1:{port}/frame"))
                .send(&png_bytes)
                .is_err()
        );
        assert!(tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).is_err());

        // Send via authenticated POST /frame?token=...
        let resp = ureq::post(&format!("http://127.0.0.1:{port}/frame?token={tok}"))
            .send(&png_bytes)
            .expect("POST /frame");
        assert_eq!(resp.status(), 200);
        let f = w_slot.latest().expect("frame stored");
        assert_eq!((f.width, f.height), (4, 4));
        assert_eq!(&f.rgba[..4], &[34, 211, 238, 255]);

        // Also verify authenticated WebSocket binary frame ingest.
        let (mut ws, _) =
            tungstenite::connect(format!("ws://127.0.0.1:{port}/ws?token={tok}"))
                .expect("ws connect with token");
        ws.send(Message::Binary(png_bytes.into()))
            .expect("send binary frame");
        thread::sleep(Duration::from_millis(80));
        assert!(srv.stats().wireless_frames >= 2);
    }
}
