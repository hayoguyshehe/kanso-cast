use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use capture_win::{CapturedFrame, LatestFrameSlot};
use core_types::hide_console_window;
use encoder_output::find_ffmpeg;
use serde::{Deserialize, Serialize};
use tungstenite::Message;

use crate::net_auth::{authorize_or_401, new_pair_token};
use crate::registry::{detect_local_lan_ip, qr_matrix};

pub const MAX_GUEST_SLOTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AsioDriverInfo {
    pub name: String,
    pub registry_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSlotStatus {
    pub slot_index: usize,
    pub label: String,
    pub frames_received: u64,
    pub resolution: String,
}

/// Safely probes Windows Registry `HKLM\SOFTWARE\ASIO` for installed low-latency ASIO audio interfaces.
#[cfg(windows)]
pub fn probe_asio_drivers() -> Vec<AsioDriverInfo> {
    let mut cmd = Command::new("reg");
    cmd.args(["query", r"HKLM\SOFTWARE\ASIO"]);
    hide_console_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut drivers = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix(r"HKEY_LOCAL_MACHINE\SOFTWARE\ASIO\") {
            if !name.is_empty() && !name.contains('\\') {
                drivers.push(AsioDriverInfo {
                    name: name.to_string(),
                    registry_key: trimmed.to_string(),
                });
            }
        }
    }
    drivers
}

#[cfg(not(windows))]
pub fn probe_asio_drivers() -> Vec<AsioDriverInfo> {
    Vec::new()
}

/// Zero-bloat Multi-Guest Remote Collab Room (up to 4 co-host browser/SRT camera slots) + ASIO Prober.
pub struct GuestCollabService {
    port: u16,
    lan_ip: String,
    room_code: String,
    slots: Vec<LatestFrameSlot>,
    slot_frames: Vec<Arc<AtomicU64>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    srt_stop: Arc<AtomicBool>,
    srt_handle: Option<JoinHandle<()>>,
    asio_drivers: Vec<AsioDriverInfo>,
}

impl GuestCollabService {
    pub fn start(port: u16, slots: Vec<LatestFrameSlot>) -> Result<Self> {
        let mut padded_slots = slots;
        while padded_slots.len() < MAX_GUEST_SLOTS {
            padded_slots.push(LatestFrameSlot::new());
        }
        padded_slots.truncate(MAX_GUEST_SLOTS);

        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let actual_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let lan_ip = detect_local_lan_ip();
        let room_code = new_pair_token(12);
        let slot_frames: Vec<Arc<AtomicU64>> = (0..MAX_GUEST_SLOTS)
            .map(|_| Arc::new(AtomicU64::new(0)))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let asio_drivers = probe_asio_drivers();

        let s_ref = padded_slots.clone();
        let f_ref = slot_frames.clone();
        let r_ref = room_code.clone();
        let stop_ref = stop.clone();

        let handle = thread::Builder::new()
            .name("kanso-guest-collab".to_string())
            .spawn(move || {
                while !stop_ref.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let slots = s_ref.clone();
                            let counts = f_ref.clone();
                            let rc = r_ref.clone();
                            let _ = thread::Builder::new()
                                .name("kanso-guest-conn".to_string())
                                .spawn(move || handle_guest_connection(stream, slots, counts, rc));
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            port: actual_port,
            lan_ip,
            room_code,
            slots: padded_slots,
            slot_frames,
            stop,
            handle: Some(handle),
            srt_stop: Arc::new(AtomicBool::new(false)),
            srt_handle: None,
            asio_drivers,
        })
    }

    pub fn room_code(&self) -> &str {
        &self.room_code
    }

    pub fn invite_url(&self, slot: usize) -> String {
        let s = slot.clamp(1, MAX_GUEST_SLOTS);
        format!(
            "http://{}:{}/guest?room={}&slot={s}",
            self.lan_ip, self.port, self.room_code
        )
    }

    pub fn ws_url(&self, slot: usize) -> String {
        let s = slot.clamp(1, MAX_GUEST_SLOTS);
        format!(
            "ws://127.0.0.1:{}/ws?slot={s}&room={}",
            self.port, self.room_code
        )
    }

    pub fn qr_matrix(&self, slot: usize) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.invite_url(slot))
    }

    pub fn asio_drivers(&self) -> &[AsioDriverInfo] {
        &self.asio_drivers
    }

    pub fn slot_statuses(&self) -> Vec<GuestSlotStatus> {
        (0..MAX_GUEST_SLOTS)
            .map(|i| {
                let res = self.slots[i]
                    .latest()
                    .map(|f| format!("{}x{}", f.width, f.height))
                    .unwrap_or_else(|| "Waiting".to_string());
                GuestSlotStatus {
                    slot_index: i + 1,
                    label: format!("Guest Cam {}", i + 1),
                    frames_received: self.slot_frames[i].load(Ordering::Relaxed),
                    resolution: res,
                }
            })
            .collect()
    }

    /// Optional SRT/RTSP Guest Video Pull (feeds Guest Slot #1..#4 via FFmpeg pipe).
    pub fn start_srt_guest(&mut self, slot: usize, url: &str) -> Result<()> {
        let trimmed = url.trim().to_string();
        if trimmed.is_empty() {
            return Err(anyhow!("Enter a valid SRT/RTSP/HTTP stream URL"));
        }
        let ffmpeg = find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg binary not found"))?;
        self.stop_srt_guest();

        let idx = slot.clamp(1, MAX_GUEST_SLOTS) - 1;
        let target_slot = self.slots[idx].clone();
        let target_cnt = self.slot_frames[idx].clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.srt_stop = stop.clone();

        let w = 1280u32;
        let h = 720u32;
        let handle = thread::Builder::new()
            .name("kanso-guest-srt".to_string())
            .spawn(move || {
                let mut cmd = Command::new(&ffmpeg);
                cmd.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-i",
                    &trimmed,
                    "-vf",
                    &format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"),
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-r",
                    "30",
                    "pipe:1",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
                hide_console_window(&mut cmd);
                let mut child: Child = match cmd.spawn()
                {
                    Ok(c) => c,
                    Err(_) => return,
                };
                if let Some(mut stdout) = child.stdout.take() {
                    let frame_bytes = (w as usize) * (h as usize) * 4;
                    let mut buf = vec![0u8; frame_bytes];
                    let mut seq = 1u64;
                    while !stop.load(Ordering::Relaxed) {
                        if stdout.read_exact(&mut buf).is_err() {
                            break;
                        }
                        target_slot.store(CapturedFrame {
                            width: w,
                            height: h,
                            rgba: buf.clone(),
                            seq,
                        });
                        target_cnt.fetch_add(1, Ordering::Relaxed);
                        seq += 1;
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            })?;

        self.srt_handle = Some(handle);
        Ok(())
    }

    pub fn stop_srt_guest(&mut self) {
        self.srt_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.srt_handle.take() {
            let _ = h.join();
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.stop_srt_guest();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for GuestCollabService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn parse_slot_query(path: &str) -> usize {
    if let Some(q) = path.split("slot=").nth(1) {
        let digits: String = q.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<usize>() {
            return n.clamp(1, MAX_GUEST_SLOTS) - 1;
        }
    }
    0
}

fn decode_jpeg_into_slot(bytes: &[u8], slot: &LatestFrameSlot, cnt: &AtomicU64) {
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w > 0 && h > 0 {
            let seq = cnt.fetch_add(1, Ordering::Relaxed) + 1;
            slot.store(CapturedFrame {
                width: w,
                height: h,
                rgba: rgba.into_raw(),
                seq,
            });
        }
    }
}

fn handle_guest_connection(
    mut stream: TcpStream,
    slots: Vec<LatestFrameSlot>,
    counts: Vec<Arc<AtomicU64>>,
    room_code: String,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buf = [0u8; 4096];
    let n = match stream.peek(&mut buf) {
        Ok(v) if v > 0 => v,
        _ => return,
    };
    let head = String::from_utf8_lossy(&buf[..n]).to_string();
    if !authorize_or_401(&mut stream, &head, "room", &room_code) {
        return;
    }
    let req_line = head.lines().next().unwrap_or("");
    let path = req_line.split_whitespace().nth(1).unwrap_or("/");
    let slot_idx = parse_slot_query(path);

    if head.to_ascii_lowercase().contains("upgrade: websocket") {
        let Ok(mut ws) = tungstenite::accept(stream) else {
            return;
        };
        while let Ok(msg) = ws.read() {
            match msg {
                Message::Binary(bin) => {
                    decode_jpeg_into_slot(&bin, &slots[slot_idx], &counts[slot_idx]);
                }
                Message::Text(txt) => {
                    let b64_part = txt.split("base64,").last().unwrap_or(&txt);
                    if let Ok(raw) = B64.decode(b64_part.trim()) {
                        decode_jpeg_into_slot(&raw, &slots[slot_idx], &counts[slot_idx]);
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        return;
    }

    let _ = stream.read(&mut buf);
    let slot_num = slot_idx + 1;
    let body = format!(
        r#"<!doctype html><html><head><meta name=viewport content='width=device-width,initial-scale=1'>
<style>body{{background:#0b0e14;color:#f1f5f9;font-family:sans-serif;text-align:center;padding:16px}}
button{{background:#22d3ee;color:#0b0e14;border:0;border-radius:8px;padding:10px 18px;font-weight:700}}
video{{max-width:92vw;border-radius:10px;margin-top:12px;border:1px solid #334155}}</style></head>
<body><h3>KansoCast Guest Cam #{slot_num} (Room {room_code})</h3>
<button id=go>Share Camera Live</button><p id=st>Ready</p><video id=v autoplay playsinline muted></video>
<script>
const wsUrl = (location.protocol==='https:'?'wss://':'ws://') + location.host + '/ws?slot={slot_num}&room={room_code}';
document.getElementById('go').onclick = async () => {{
  const s = await navigator.mediaDevices.getUserMedia({{video:{{width:1280,height:720}}}});
  v.srcObject = s;
  const c = document.createElement('canvas'); c.width = 640; c.height = 360;
  const ctx = c.getContext('2d');
  const ws = new WebSocket(wsUrl);
  ws.onopen = () => {{
    st.textContent = 'Streaming to KansoCast Host!';
    setInterval(() => {{
      if (ws.readyState===1) {{
        ctx.drawImage(v,0,0,c.width,c.height);
        c.toBlob(b => b && b.arrayBuffer().then(a => ws.send(a)), 'image/jpeg', 0.72);
      }}
    }}, 50);
  }};
}};
</script></body></html>"#
    );
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_collab_ingests_ws_frames_into_guest_slot_and_probes_asio() {
        let _asio = probe_asio_drivers();

        let slot1 = LatestFrameSlot::new();
        let slot2 = LatestFrameSlot::new();
        let mut srv = GuestCollabService::start(0, vec![slot1.clone(), slot2]).expect("start guest collab");
        assert_eq!(srv.room_code().len(), 12);
        let unauth_ws = format!("ws://127.0.0.1:{}/ws?slot=1", srv.invite_url(1).split(':').nth(2).unwrap().split('/').next().unwrap());
        assert!(tungstenite::connect(&unauth_ws).is_err());

        let ws_url = srv.ws_url(1);
        let (mut sock, _) = tungstenite::connect(&ws_url).expect("connect guest ws");

        // Build tiny valid 16x16 JPEG payload
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([99, 102, 241, 255]));
        let mut jpg = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut jpg), image::ImageFormat::Jpeg)
            .expect("encode jpeg");
        sock.send(Message::Binary(jpg.into())).expect("send ws frame");

        for _ in 0..40 {
            if let Some(frame) = slot1.latest() {
                assert_eq!(frame.width, 16);
                assert_eq!(frame.height, 16);
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert!(slot1.latest().is_some(), "Guest slot 1 frame was not ingested");
        assert!(srv.slot_statuses()[0].frames_received >= 1);

        let _ = sock.close(None);
        srv.stop();
    }
}
