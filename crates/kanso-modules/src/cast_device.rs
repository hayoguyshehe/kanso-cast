use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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
    #[serde(default)]
    pub wired_adb_reverse_active: bool,
    #[serde(default)]
    pub wired_scrcpy_camera_active: bool,
    #[serde(default)]
    pub usb_webcam_url: String,
    #[serde(default)]
    pub webcam_lan_url: String,
}

/// Receives live camera/screen casts & mobile webcam feeds from phones/tablets:
/// 1) Wireless Browser Webcam / Screen Cast (HTTP+WebSocket+QR — zero mobile app install),
/// 2) Wired Android USB Webcam via `adb reverse` (`127.0.0.1` secure context) or `scrcpy --video-source=camera`,
/// 3) LAN IP Webcam / DroidCam / SRT / RTSP / MJPEG stream pull via bundled FFmpeg,
/// 4) Optional wired Android USB screen mirroring via on-demand `adb`/`scrcpy`.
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
    scrcpy_child: Mutex<Option<Child>>,
    wired_adb_serial: Option<String>,
    wired_adb_reverse_active: Arc<AtomicBool>,
    wired_scrcpy_camera_active: Arc<AtomicBool>,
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
            scrcpy_child: Mutex::new(None),
            wired_adb_serial: None,
            wired_adb_reverse_active: Arc::new(AtomicBool::new(false)),
            wired_scrcpy_camera_active: Arc::new(AtomicBool::new(false)),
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

    pub fn webcam_lan_url(&self) -> String {
        format!(
            "http://{}:{}/?token={}&mode=webcam",
            self.lan_ip, self.port, self.pair_token
        )
    }

    pub fn webcam_usb_url(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}&mode=webcam", self.port, self.pair_token)
    }

    pub fn qr_matrix(&self) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.lan_url())
    }

    pub fn webcam_qr_matrix(&self) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.webcam_lan_url())
    }

    pub fn stats(&self) -> CastStats {
        if let Ok(mut ch_guard) = self.scrcpy_child.lock() {
            if let Some(ref mut child) = *ch_guard {
                if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                    *ch_guard = None;
                    self.wired_scrcpy_camera_active.store(false, Ordering::Relaxed);
                }
            }
        }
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
            wired_adb_reverse_active: self.wired_adb_reverse_active.load(Ordering::Relaxed),
            wired_scrcpy_camera_active: self.wired_scrcpy_camera_active.load(Ordering::Relaxed),
            usb_webcam_url: self.webcam_usb_url(),
            webcam_lan_url: self.webcam_lan_url(),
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
        if let Ok(mut g) = self.scrcpy_child.lock() {
            if let Some(mut old) = g.take() {
                let _ = old.kill();
                let _ = old.wait();
            }
        }
        let mut cmd = Command::new(scrcpy);
        if let Some(s) = serial.filter(|s| !s.trim().is_empty()) {
            cmd.args(["-s", s.trim()]);
        }
        cmd.args(["--window-title", "KansoCast Android", "--max-size", "1280"]);
        let child = cmd.spawn()?;
        if let Ok(mut g) = self.scrcpy_child.lock() {
            *g = Some(child);
        }
        self.wired_scrcpy_camera_active.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Enables wired Android USB Webcam via `adb reverse` (`127.0.0.1` Secure Context — zero mobile app needed).
    pub fn start_android_usb_webcam(
        &mut self,
        serial: Option<&str>,
        open_browser: bool,
    ) -> Result<String> {
        let adb = find_tool(&self.module_runtime_dir, ADB_BIN).ok_or_else(|| {
            anyhow!(
                "Alat {ADB_BIN} tidak ditemukan di {:?} atau PATH. Letakkan adb.exe + scrcpy di folder tools modul.",
                self.module_runtime_dir
            )
        })?;
        let target_serial = match serial.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => s.to_string(),
            None => self.detect_android_adb_devices().into_iter().next().ok_or_else(|| {
                anyhow!("Belum ada HP Android USB terdeteksi. Sambungkan kabel USB & aktifkan USB Debugging di Developer Options.")
            })?,
        };

        let fwd = format!("tcp:{}", self.port);
        let mut rev_cmd = Command::new(&adb);
        rev_cmd.args(["-s", &target_serial, "reverse", &fwd, &fwd]);
        hide_console_window(&mut rev_cmd);
        let status = rev_cmd.status()?;
        if !status.success() {
            anyhow::bail!("adb reverse gagal untuk perangkat {target_serial}");
        }

        let usb_url = self.webcam_usb_url();
        if open_browser {
            let mut open_cmd = Command::new(&adb);
            open_cmd.args([
                "-s",
                &target_serial,
                "shell",
                "am",
                "start",
                "-a",
                "android.intent.action.VIEW",
                "-d",
                &usb_url,
            ]);
            hide_console_window(&mut open_cmd);
            let _ = open_cmd.status();
        }
        self.wired_adb_serial = Some(target_serial);
        self.wired_adb_reverse_active.store(true, Ordering::Relaxed);
        Ok(usb_url)
    }

    pub fn stop_android_usb_webcam(&mut self) {
        let serial = self.wired_adb_serial.take();
        if self.wired_adb_reverse_active.swap(false, Ordering::SeqCst) {
            if let Some(adb) = find_tool(&self.module_runtime_dir, ADB_BIN) {
                let fwd = format!("tcp:{}", self.port);
                let mut cmd = Command::new(adb);
                if let Some(ref s) = serial {
                    cmd.args(["-s", s, "reverse", "--remove", &fwd]);
                } else {
                    cmd.args(["reverse", "--remove", &fwd]);
                }
                hide_console_window(&mut cmd);
                let _ = cmd.status();
            }
        }
    }

    /// Launches native Android 12+ camera mirroring via `scrcpy --video-source=camera`.
    pub fn launch_android_usb_camera_scrcpy(
        &mut self,
        serial: Option<&str>,
        facing_front: bool,
    ) -> Result<()> {
        let scrcpy = find_tool(&self.module_runtime_dir, SCRCPY_BIN).ok_or_else(|| {
            anyhow!(
                "Alat opsional {SCRCPY_BIN} belum terpasang di {:?} atau PATH",
                self.module_runtime_dir
            )
        })?;
        if let Ok(mut g) = self.scrcpy_child.lock() {
            if let Some(mut old) = g.take() {
                let _ = old.kill();
                let _ = old.wait();
            }
        }
        let mut cmd = Command::new(scrcpy);
        if let Some(s) = serial.filter(|s| !s.trim().is_empty()) {
            cmd.args(["-s", s.trim()]);
        }
        let facing = if facing_front { "front" } else { "back" };
        cmd.args([
            "--video-source=camera",
            &format!("--camera-facing={facing}"),
            "--camera-size=1280x720",
            "--window-title",
            "KansoCast Phone Webcam",
        ]);
        let child = cmd.spawn()?;
        if let Ok(mut g) = self.scrcpy_child.lock() {
            *g = Some(child);
        }
        self.wired_scrcpy_camera_active.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.stop_network_pull();
        self.stop_android_usb_webcam();
        if let Ok(mut g) = self.scrcpy_child.lock() {
            if let Some(mut ch) = g.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
        self.wired_scrcpy_camera_active.store(false, Ordering::Relaxed);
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
<html lang="id">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>KansoCast — Mobile Webcam &amp; Cast</title>
<style>
  body {{ margin:0; font-family:system-ui,sans-serif; background:#0b0e14; color:#f1f5f9; padding:16px; text-align:center; }}
  .card {{ max-width:520px; margin:0 auto; background:#111827; border:1px solid #263147; border-radius:14px; padding:14px; }}
  .row {{ display:flex; flex-wrap:wrap; gap:8px; justify-content:center; margin:8px 0; }}
  button, select {{ padding:9px 12px; border-radius:10px; border:1px solid #22d3ee; background:#111622; color:#22d3ee; font-weight:700; font-size:13px; }}
  button.primary {{ background:#22d3ee; color:#09101a; }}
  button.danger {{ border-color:#ef4444; color:#fca5a5; }}
  .warn {{ display:none; text-align:left; background:#2b1c0e; border:1px solid #f59e0b; color:#fde68a; border-radius:10px; padding:10px; font-size:12px; line-height:1.45; margin-top:10px; }}
  video {{ width:100%; max-width:480px; border-radius:12px; border:1px solid #263147; margin-top:10px; background:#000; }}
  video.mirror {{ transform:scaleX(-1); }}
</style>
</head>
<body>
<div class="card">
  <h3 style="margin:4px 0 6px">KansoCast — Mobile Webcam &amp; Wireless Cast</h3>
  <p id="status" style="color:#94a3b8;font-size:13px;margin:4px 0 10px">Siap dipasangkan</p>
  <div class="row">
    <button id="btnCam" class="primary" onclick="startCam()">Mulai Webcam</button>
    <button onclick="flipFacing()">Ganti Depan/Belakang</button>
    <button onclick="toggleMirror()">Mirror</button>
    <button onclick="startScreen()">Cast Layar</button>
    <button class="danger" onclick="stopAll()">Stop</button>
  </div>
  <div class="row">
    <select id="resSel" onchange="if (stream) startCam()">
      <option value="1280x720" selected>720p HD (Stabil)</option>
      <option value="1920x1080">1080p Full HD</option>
      <option value="854x480">480p Hemat</option>
    </select>
    <select id="fpsSel" onchange="if (stream) pump()">
      <option value="24">24 FPS</option>
      <option value="30" selected>30 FPS</option>
      <option value="15">15 FPS (Hemat)</option>
    </select>
    <label style="padding:9px 12px;border-radius:10px;border:1px solid #6366f1;color:#c7d2fe;font-weight:700;font-size:13px;">
      Kirim Foto <input type="file" accept="image/*" capture="environment" style="display:none" onchange="sendFile(this.files[0])"/>
    </label>
  </div>
  <div id="secWarn" class="warn">
    <strong>Info Browser HP (HTTP LAN):</strong> Browser modern mengunci kamera web pada alamat <code>http://</code> LAN non-localhost.<br/>
    &bull; <b>Kabel USB (Tercepat):</b> Klik <i>Mulai Webcam USB (ADB)</i> di KansoCast (membuka <code>http://127.0.0.1</code> yang dipercaya penuh).<br/>
    &bull; <b>Wi-Fi tanpa kabel:</b> Aktifkan flag Chrome Android <code>chrome://flags/#unsafely-treat-insecure-origin-as-secure</code> untuk URL ini, atau pakai app <i>DroidCam / IP Webcam</i> + tombol <b>Pull Stream LAN</b> di KansoCast.
  </div>
  <video id="vid" class="mirror" autoplay playsinline muted></video>
  <canvas id="cv" style="display:none"></canvas>
</div>
<script>
const pairToken = {tok_json};
const st = document.getElementById('status');
const vid = document.getElementById('vid');
const cv = document.getElementById('cv');
const secWarn = document.getElementById('secWarn');
let ws = null, timer = null, stream = null, facing = 'user', mirrored = true, sentFrames = 0;

if (!window.isSecureContext) {{
  secWarn.style.display = 'block';
}}

function ensureWs() {{
  if (ws && (ws.readyState === 0 || ws.readyState === 1)) return;
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(`${{proto}}//${{location.host}}/ws?token=${{encodeURIComponent(pairToken)}}`);
  ws.onopen = () => st.textContent = 'Terhubung! Mengirim video langsung ke KansoCast';
  ws.onerror = () => st.textContent = 'Koneksi WebSocket bermasalah — mencoba ulang...';
  ws.onclose = () => {{ if (stream) setTimeout(ensureWs, 1200); }};
}}

function stopStreamOnly() {{
  if (timer) {{ clearInterval(timer); timer = null; }}
  if (stream) {{ stream.getTracks().forEach(t => t.stop()); stream = null; }}
  vid.srcObject = null;
}}

function stopAll() {{
  stopStreamOnly();
  if (ws) {{ try {{ ws.close(); }} catch (_) {{}} ws = null; }}
  st.textContent = 'Kamera dihentikan';
}}

function pump() {{
  if (timer) clearInterval(timer);
  const fps = Math.max(5, Math.min(30, parseInt(document.getElementById('fpsSel').value || '24', 10)));
  const parts = (document.getElementById('resSel').value || '1280x720').split('x');
  const maxW = parseInt(parts[0] || '1280', 10);
  timer = setInterval(() => {{
    if (!vid.videoWidth || !ws || ws.readyState !== 1) return;
    const scale = Math.min(1, maxW / vid.videoWidth);
    cv.width = Math.round(vid.videoWidth * scale);
    cv.height = Math.round(vid.videoHeight * scale);
    const ctx = cv.getContext('2d');
    ctx.save();
    if (mirrored) {{
      ctx.translate(cv.width, 0);
      ctx.scale(-1, 1);
    }}
    ctx.drawImage(vid, 0, 0, cv.width, cv.height);
    ctx.restore();
    cv.toBlob(b => {{
      if (b && ws && ws.readyState === 1) {{
        ws.send(b);
        sentFrames += 1;
        if (sentFrames % 15 === 0) {{
          st.textContent = `Live Webcam (${{cv.width}}x${{cv.height}} • ${{facing === 'user' ? 'Depan' : 'Belakang'}}) — ${{sentFrames}} frame`;
        }}
      }}
    }}, 'image/jpeg', 0.76);
  }}, Math.round(1000 / fps));
}}

function toggleMirror() {{
  mirrored = !mirrored;
  vid.classList.toggle('mirror', mirrored);
}}

async function flipFacing() {{
  facing = facing === 'user' ? 'environment' : 'user';
  mirrored = (facing === 'user');
  vid.classList.toggle('mirror', mirrored);
  if (stream) await startCam();
}}

async function startCam() {{
  try {{
    ensureWs();
    stopStreamOnly();
    const parts = (document.getElementById('resSel').value || '1280x720').split('x');
    const w = parseInt(parts[0] || '1280', 10);
    const h = parseInt(parts[1] || '720', 10);
    stream = await navigator.mediaDevices.getUserMedia({{
      video: {{ width: {{ ideal: w }}, height: {{ ideal: h }}, facingMode: facing }},
      audio: false
    }});
    vid.srcObject = stream;
    pump();
  }} catch (err) {{
    secWarn.style.display = 'block';
    st.textContent = 'Gagal akses kamera: ' + err.message;
  }}
}}

async function startScreen() {{
  try {{
    ensureWs();
    stopStreamOnly();
    mirrored = false;
    vid.classList.remove('mirror');
    stream = await navigator.mediaDevices.getDisplayMedia({{ video: true, audio: false }});
    vid.srcObject = stream;
    pump();
  }} catch (err) {{
    st.textContent = 'Gagal cast layar: ' + err.message;
  }}
}}

async function sendFile(f) {{
  if (!f) return;
  const buf = await f.arrayBuffer();
  await fetch('/frame?token=' + encodeURIComponent(pairToken), {{ method: 'POST', body: buf }});
  st.textContent = 'Foto berhasil dikirim ke KansoCast!';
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
        assert!(srv.webcam_lan_url().contains("mode=webcam"));
        assert!(srv.webcam_usb_url().starts_with("http://127.0.0.1:"));
        let html = render_cast_html(&tok);
        assert!(html.contains("facingMode"));
        assert!(html.contains("isSecureContext"));
        assert!(html.contains("toggleMirror"));
        assert!(html.contains("onchange=\"if (stream) startCam()\""));
        assert!(html.contains("mirrored = (facing === 'user')"));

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
