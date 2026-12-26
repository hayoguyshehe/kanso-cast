#[cfg(windows)]
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

use anyhow::{anyhow, Result};
use core_types::{DeckAction, DeckButton};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use tungstenite::Message;
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, RegisterRawInputDevices,
    HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RIDI_DEVICENAME, RID_INPUT, RIM_TYPEKEYBOARD,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassW, SetWindowLongPtrW,
    TranslateMessage, GWLP_USERDATA, HWND_MESSAGE, MSG, WM_DESTROY, WM_INPUT, WM_NCDESTROY,
    WNDCLASSW,
};

use crate::net_auth::{authorize_or_401, new_pair_token};
use crate::registry::{detect_local_lan_ip, qr_matrix};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidKeyboardInfo {
    pub handle_id: usize,
    pub device_path: String,
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WsDeckMsg {
    Trigger { button_id: String },
}

pub fn default_deck_buttons() -> Vec<DeckButton> {
    vec![
        DeckButton {
            id: "deck-rec".to_string(),
            label: "REC Toggle".to_string(),
            color: [244, 63, 94],
            action: DeckAction::ToggleRecord,
            secondary_vk: Some(0x70), // F1
        },
        DeckButton {
            id: "deck-live".to_string(),
            label: "GO LIVE".to_string(),
            color: [34, 211, 238],
            action: DeckAction::ToggleStream,
            secondary_vk: Some(0x71), // F2
        },
        DeckButton {
            id: "deck-replay".to_string(),
            label: "Save Clip".to_string(),
            color: [251, 191, 36],
            action: DeckAction::SaveReplay,
            secondary_vk: Some(0x72), // F3
        },
        DeckButton {
            id: "deck-mute-mic".to_string(),
            label: "Mute Mic".to_string(),
            color: [168, 85, 247],
            action: DeckAction::ToggleMute("mic".to_string()),
            secondary_vk: Some(0x73), // F4
        },
        DeckButton {
            id: "deck-scene-1".to_string(),
            label: "Scene 1".to_string(),
            color: [52, 211, 153],
            action: DeckAction::SwitchScene("gaming-main".to_string()),
            secondary_vk: Some(0x74), // F5
        },
        DeckButton {
            id: "deck-scene-2".to_string(),
            label: "Just Chat".to_string(),
            color: [56, 189, 248],
            action: DeckAction::SwitchScene("just-chatting".to_string()),
            secondary_vk: Some(0x75), // F6
        },
        DeckButton {
            id: "deck-hype".to_string(),
            label: "Hype SFX".to_string(),
            color: [251, 146, 60],
            action: DeckAction::PlaySfx("alert".to_string()),
            secondary_vk: Some(0x76), // F7
        },
        DeckButton {
            id: "deck-joy".to_string(),
            label: "VTuber Joy".to_string(),
            color: [244, 114, 182],
            action: DeckAction::TriggerVtuberExpression("Joy".to_string()),
            secondary_vk: Some(0x77), // F8
        },
    ]
}

/// Companion HTTP + WebSocket server exposing a mobile/tablet/2nd-screen touch Stream Deck.
pub struct StreamDeckService {
    port: u16,
    lan_ip: String,
    pair_token: String,
    buttons: Arc<RwLock<Vec<DeckButton>>>,
    stop_flag: Arc<AtomicBool>,
    server_handle: Option<JoinHandle<()>>,
    action_rx: Receiver<DeckAction>,
    action_tx: Sender<DeckAction>,
    kbd_listener: Option<MultiKeyboardListener>,
}

impl StreamDeckService {
    pub fn start(port: u16, initial_buttons: Vec<DeckButton>) -> Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))
            .map_err(|e| anyhow!("Failed binding Stream Deck server on port {port}: {e}"))?;
        let bound_port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;

        let buttons = Arc::new(RwLock::new(initial_buttons));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (action_tx, action_rx) = mpsc::channel();
        let lan_ip = detect_local_lan_ip();
        let pair_token = new_pair_token(16);

        let srv_buttons = buttons.clone();
        let srv_stop = stop_flag.clone();
        let srv_tx = action_tx.clone();
        let srv_tok = pair_token.clone();
        let server_handle = thread::Builder::new()
            .name("kanso-stream-deck".to_string())
            .spawn(move || {
                run_deck_server(listener, srv_buttons, srv_tx, srv_tok, srv_stop);
            })?;

        info!("Extended Stream Deck companion server listening on port {bound_port} (token pairing active)");
        Ok(Self {
            port: bound_port,
            lan_ip,
            pair_token,
            buttons,
            stop_flag,
            server_handle: Some(server_handle),
            action_rx,
            action_tx,
            kbd_listener: None,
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

    pub fn localhost_url(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.port, self.pair_token)
    }

    pub fn qr_matrix(&self) -> Result<(usize, Vec<bool>)> {
        qr_matrix(&self.lan_url())
    }

    pub fn buttons(&self) -> Vec<DeckButton> {
        self.buttons.read().clone()
    }

    pub fn set_buttons(&self, next: Vec<DeckButton>) {
        *self.buttons.write() = next;
        if let Some(ref kbd) = self.kbd_listener {
            kbd.update_buttons(self.buttons.read().clone());
        }
    }

    pub fn poll_actions(&self) -> Vec<DeckAction> {
        let mut out = Vec::new();
        while let Ok(act) = self.action_rx.try_recv() {
            out.push(act);
        }
        out
    }

    pub fn start_secondary_keyboard(&mut self, handle_id: usize) -> Result<()> {
        self.stop_secondary_keyboard();
        let kbd = MultiKeyboardListener::start(
            handle_id,
            self.buttons.read().clone(),
            self.action_tx.clone(),
        )?;
        self.kbd_listener = Some(kbd);
        Ok(())
    }

    pub fn stop_secondary_keyboard(&mut self) {
        if let Some(mut kbd) = self.kbd_listener.take() {
            kbd.stop();
        }
    }

    pub fn secondary_keyboard_active(&self) -> Option<usize> {
        self.kbd_listener.as_ref().map(|k| k.handle_id)
    }

    pub fn stop(&mut self) {
        self.stop_secondary_keyboard();
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.server_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for StreamDeckService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_deck_server(
    listener: TcpListener,
    buttons: Arc<RwLock<Vec<DeckButton>>>,
    action_tx: Sender<DeckAction>,
    pair_token: String,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _addr)) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let btns = buttons.clone();
                let tx = action_tx.clone();
                let tok = pair_token.clone();
                let st = stop.clone();
                thread::spawn(move || handle_client(stream, btns, tx, &tok, st));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                if !stop.load(Ordering::Relaxed) {
                    warn!("StreamDeck accept error: {e}");
                }
                break;
            }
        }
    }
}

fn handle_client(
    mut stream: TcpStream,
    buttons: Arc<RwLock<Vec<DeckButton>>>,
    action_tx: Sender<DeckAction>,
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
    let head_lower = head.to_ascii_lowercase();

    if head_lower.contains("upgrade: websocket") {
        let mut ws = match tungstenite::accept(stream) {
            Ok(ws) => ws,
            Err(err) => {
                warn!("StreamDeck WebSocket handshake failed: {err}");
                return;
            }
        };
        let _ = ws.get_mut().set_read_timeout(Some(Duration::from_millis(250)));
        let btns_snapshot = buttons.read().clone();
        if let Ok(init_payload) = serde_json::to_string(&serde_json::json!({
            "type": "layout",
            "buttons": btns_snapshot,
        })) {
            let _ = ws.send(Message::Text(init_payload.into()));
        }

        while !stop.load(Ordering::Relaxed) {
            match ws.read() {
                Ok(Message::Text(txt)) => {
                    if let Ok(WsDeckMsg::Trigger { button_id }) =
                        serde_json::from_str::<WsDeckMsg>(txt.as_str())
                    {
                        if let Some(btn) = buttons.read().iter().find(|b| b.id == button_id).cloned()
                        {
                            let _ = action_tx.send(btn.action);
                            let ack = serde_json::json!({"type":"ack","buttonId":button_id})
                                .to_string();
                            let _ = ws.send(Message::Text(ack.into()));
                        }
                    }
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

    let mut req_buf = [0u8; 4096];
    let _ = stream.read(&mut req_buf);
    let first_line = head.lines().next().unwrap_or("");
    if first_line.starts_with("GET /api/buttons") {
        let body = serde_json::to_string(&buttons.read().clone()).unwrap_or_else(|_| "[]".into());
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    if first_line.starts_with("POST /api/trigger/") {
        let id = first_line
            .trim_start_matches("POST /api/trigger/")
            .split([' ', '\t', '?'])
            .next()
            .unwrap_or("")
            .trim();
        let found = buttons.read().iter().find(|b| b.id == id).cloned();
        let (code, body) = if let Some(btn) = found {
            let _ = action_tx.send(btn.action);
            ("200 OK", r#"{"ok":true}"#)
        } else {
            ("404 Not Found", r#"{"ok":false}"#)
        };
        let resp = format!(
            "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let html = render_deck_html(&buttons.read(), pair_token);
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn render_deck_html(buttons: &[DeckButton], pair_token: &str) -> String {
    let btns_json = serde_json::to_string(buttons).unwrap_or_else(|_| "[]".to_string());
    let tok_json = serde_json::to_string(pair_token).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no"/>
<title>KansoCast — Extended Stream Deck</title>
<style>
  :root {{
    color-scheme: light;
    --sd-bg: #f4f2ff;
    --sd-card: #ffffff;
    --sd-ink: #1d1a4a;
    --sd-muted: #666094;
    --sd-soft: #b8b3ff;
    --sd-acc: #ff5fa8;
    --sd-bw: 3px;
    --sd-r: 15px;
    --sd-sh: 5px 6px 0 var(--sd-soft);
  }}
  body.th-ink {{
    --sd-bg: #f2f3f7;
    --sd-card: #ffffff;
    --sd-ink: #111118;
    --sd-muted: #666875;
    --sd-soft: #cfd2dc;
    --sd-acc: #ff5fa8;
  }}
  body.th-dark {{
    color-scheme: dark;
    --sd-bg: #0b0e14;
    --sd-card: #131826;
    --sd-ink: #f1f5f9;
    --sd-muted: #94a3b8;
    --sd-soft: rgba(0, 0, 0, 0.45);
    --sd-acc: #22d3ee;
    --sd-bw: 2px;
    --sd-r: 14px;
    --sd-sh: 0 4px 16px rgba(0, 0, 0, 0.4);
  }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0; font-family: system-ui, -apple-system, sans-serif;
    background: var(--sd-bg); color: var(--sd-ink); padding: 16px;
    user-select: none; -webkit-tap-highlight-color: transparent;
  }}
  header {{ display:flex; flex-wrap:wrap; justify-content:space-between; align-items:center; gap:8px; margin-bottom:14px; }}
  .hdr-ctrl {{ display:flex; align-items:center; gap:6px; flex-wrap:wrap; }}
  .badge, button.ctrl-pill {{
    font-size:12px; font-weight:800; padding:5px 11px; border-radius:999px;
    background:var(--sd-card); border:2px solid var(--sd-ink); color:var(--sd-ink);
    box-shadow: 2px 3px 0 var(--sd-soft); cursor:pointer;
  }}
  button.ctrl-pill.on {{ background:var(--sd-acc); color:#fff; }}
  .grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(135px,1fr)); gap:14px; }}
  button.pad {{
    position:relative; aspect-ratio:1/0.86; border-radius:var(--sd-r);
    border:var(--sd-bw) solid var(--sd-ink); background:var(--sd-card); color:var(--sd-ink);
    font-weight:800; font-size:15px; cursor:pointer;
    box-shadow:var(--sd-sh); transition:transform .09s cubic-bezier(.34,1.56,.64,1);
    overflow:hidden; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:6px;
  }}
  button.pad .accent-dot {{
    width:28px; height:6px; border-radius:999px; background:var(--c, var(--sd-acc));
    border:1.5px solid var(--sd-ink);
  }}
  button.pad .hold-hint {{ font-size:10px; font-weight:700; color:var(--sd-muted); }}
  button.pad .hold-bar {{
    position:absolute; left:0; right:0; bottom:0; height:6px; background:var(--sd-acc);
    transform-origin:left center; transform:scaleX(0); transition:none;
  }}
  button.pad.pop {{ transform:scale(0.92); }}
  button.pad.holding {{ transform:scale(0.95); }}
  canvas.sakuga-fx {{ position:fixed; inset:0; width:100vw; height:100vh; pointer-events:none; z-index:9999; }}
</style>
</head>
<body>
<header>
  <strong>KANSOCAST STREAM DECK</strong>
  <div class="hdr-ctrl">
    <button class="ctrl-pill" id="btn-theme" type="button">Sakuga Paper</button>
    <button class="ctrl-pill on" id="btn-vfx" type="button">VFX: ON</button>
    <span class="badge" id="status">Connecting...</span>
  </div>
</header>
<div class="grid" id="grid"></div>
<canvas class="sakuga-fx" id="sakugaFx"></canvas>
<script>
const initialButtons = {btns_json};
const pairToken = {tok_json};
let ws = null;
const statusEl = document.getElementById('status');
const gridEl = document.getElementById('grid');
const themeBtn = document.getElementById('btn-theme');
const vfxBtn = document.getElementById('btn-vfx');
const fxCanvas = document.getElementById('sakugaFx');
const fxCtx = fxCanvas.getContext('2d');
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;

const THEMES = [
  {{ id: 'paper', cls: '', label: 'Sakuga Paper' }},
  {{ id: 'ink', cls: 'th-ink', label: 'Manga Ink' }},
  {{ id: 'dark', cls: 'th-dark', label: 'Studio Dark' }},
];
let themeIdx = Math.max(0, THEMES.findIndex(t => t.id === (localStorage.getItem('kanso.deck.theme') || 'paper')));
let vfxEnabled = !reduceMotion && localStorage.getItem('kanso.deck.vfx') !== '0';

function applyDeckTheme() {{
  const t = THEMES[themeIdx] || THEMES[0];
  document.body.className = t.cls;
  themeBtn.textContent = t.label;
  localStorage.setItem('kanso.deck.theme', t.id);
  vfxBtn.textContent = vfxEnabled ? 'VFX: ON' : 'VFX: OFF';
  vfxBtn.classList.toggle('on', vfxEnabled);
  localStorage.setItem('kanso.deck.vfx', vfxEnabled ? '1' : '0');
}}
themeBtn.onclick = () => {{ themeIdx = (themeIdx + 1) % THEMES.length; applyDeckTheme(); }};
vfxBtn.onclick = () => {{ vfxEnabled = !vfxEnabled; applyDeckTheme(); }};
applyDeckTheme();

function resizeFx() {{
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  fxCanvas.width = innerWidth * dpr; fxCanvas.height = innerHeight * dpr;
  fxCtx.setTransform(dpr, 0, 0, dpr, 0, 0);
}}
resizeFx(); addEventListener('resize', resizeFx);

const bursts = [];
function sfxFor(id) {{
  if (id === 'deck-live') return 'ズバァン!!';
  if (id === 'deck-rec' || id === 'deck-replay') return 'ドン!';
  if (id.includes('scene')) return 'シュンッ!';
  if (id.includes('joy')) return 'キラッ!';
  return 'カチッ!';
}}
function spawnSakuga(el, labelText, mega) {{
  if (!vfxEnabled) return;
  const r = el.getBoundingClientRect();
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  const cs = getComputedStyle(document.body);
  const ink = cs.getPropertyValue('--sd-ink').trim() || '#1d1a4a';
  const shade = cs.getPropertyValue('--sd-soft').trim() || '#b8b3ff';
  const acc = cs.getPropertyValue('--sd-acc').trim() || '#ff5fa8';
  const card = cs.getPropertyValue('--sd-card').trim() || '#ffffff';
  const t0 = performance.now();
  const parts = [];
  const cnt = mega ? 12 : 7;
  for (let i = 0; i < cnt; i++) {{
    const a = (Math.PI * 2 * i) / cnt + Math.random() * 0.4;
    const sp = (mega ? 160 : 105) + Math.random() * 80;
    parts.push({{ vx: Math.cos(a) * sp, vy: Math.sin(a) * sp, s: 6 + Math.random() * 7, pink: i % 2 === 1 }});
  }}
  bursts.push({{ cx, cy, t0, dur: mega ? 560 : 420, labelText, parts, ink, shade, acc, card }});
}}
(function loop(ts) {{
  requestAnimationFrame(loop);
  fxCtx.clearRect(0, 0, innerWidth, innerHeight);
  for (let i = bursts.length - 1; i >= 0; i--) {{
    const b = bursts[i], u = (ts - b.t0) / b.dur;
    if (u >= 1) {{ bursts.splice(i, 1); continue; }}
    const e = 1 - Math.pow(1 - u, 3);
    const al = u < 0.65 ? 1 : Math.max(0, (1 - u) / 0.35);
    fxCtx.save(); fxCtx.globalAlpha = al;
    fxCtx.lineWidth = Math.max(1.5, 3 * (1 - u));
    fxCtx.strokeStyle = b.ink;
    fxCtx.beginPath(); fxCtx.arc(b.cx, b.cy, 12 + e * 64, 0, Math.PI * 2); fxCtx.stroke();
    for (const p of b.parts) {{
      const px = b.cx + p.vx * e * 0.42, py = b.cy + p.vy * e * 0.42;
      const sz = p.s * (1 - u * 0.5);
      fxCtx.fillStyle = p.pink ? b.acc : b.card;
      fxCtx.strokeStyle = b.ink; fxCtx.lineWidth = 1.8;
      fxCtx.fillRect(px - sz/2, py - sz/2, sz, sz);
      fxCtx.strokeRect(px - sz/2, py - sz/2, sz, sz);
    }}
    fxCtx.font = '900 18px system-ui, sans-serif'; fxCtx.textAlign = 'center';
    fxCtx.lineWidth = 5; fxCtx.strokeStyle = b.ink; fxCtx.strokeText(b.labelText, b.cx, b.cy - 18 - e * 24);
    fxCtx.fillStyle = b.card; fxCtx.fillText(b.labelText, b.cx, b.cy - 18 - e * 24);
    fxCtx.restore();
  }}
}})();

function fireAction(id) {{
  if (ws && ws.readyState === 1) {{
    ws.send(JSON.stringify({{ type: 'trigger', button_id: id }}));
  }} else {{
    fetch('/api/trigger/' + encodeURIComponent(id) + '?token=' + encodeURIComponent(pairToken), {{ method: 'POST' }});
  }}
}}

function render(btns) {{
  gridEl.innerHTML = '';
  for (const b of btns) {{
    const isHoldLive = b.id === 'deck-live';
    const btn = document.createElement('button');
    btn.className = 'pad';
    btn.type = 'button';
    btn.style.setProperty('--c', `rgb(${{b.color[0]}},${{b.color[1]}},${{b.color[2]}})`);

    const dot = document.createElement('span'); dot.className = 'accent-dot';
    const txt = document.createElement('span'); txt.textContent = b.label;
    btn.appendChild(dot); btn.appendChild(txt);

    if (isHoldLive) {{
      const hint = document.createElement('span'); hint.className = 'hold-hint';
      hint.textContent = 'Tahan 0.65d (ギギギ...)';
      const bar = document.createElement('span'); bar.className = 'hold-bar';
      btn.appendChild(hint); btn.appendChild(bar);
      let holdTimer = null, rafId = 0, downAt = 0;
      const cancelHold = () => {{
        clearTimeout(holdTimer); holdTimer = null; cancelAnimationFrame(rafId);
        btn.classList.remove('holding'); bar.style.transform = 'scaleX(0)';
        hint.textContent = 'Tahan 0.65d (ギギギ...)';
      }};
      const stepHold = () => {{
        if (!holdTimer) return;
        const f = Math.min(1, (performance.now() - downAt) / 650);
        bar.style.transform = `scaleX(${{f}})`;
        hint.textContent = f > 0.5 ? 'ギギギ...' : 'Tahan...';
        if (f < 1) rafId = requestAnimationFrame(stepHold);
      }};
      btn.onpointerdown = (ev) => {{
        ev.preventDefault();
        downAt = performance.now();
        btn.classList.add('holding');
        holdTimer = setTimeout(() => {{
          holdTimer = null;
          cancelHold();
          spawnSakuga(btn, sfxFor(b.id), true);
          fireAction(b.id);
        }}, 650);
        stepHold();
      }};
      btn.onpointerup = cancelHold;
      btn.onpointerleave = cancelHold;
      btn.onpointercancel = cancelHold;
    }} else {{
      btn.onclick = () => {{
        btn.classList.add('pop');
        setTimeout(() => btn.classList.remove('pop'), 110);
        spawnSakuga(btn, sfxFor(b.id), b.id === 'deck-rec' || b.id === 'deck-replay');
        fireAction(b.id);
      }};
    }}
    gridEl.appendChild(btn);
  }}
}}

function connect() {{
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  ws = new WebSocket(`${{proto}}//${{location.host}}/ws?token=${{encodeURIComponent(pairToken)}}`);
  ws.onopen = () => {{ statusEl.textContent = 'Connected (Live)'; statusEl.style.color = '#34d399'; }};
  ws.onclose = () => {{ statusEl.textContent = 'Reconnecting...'; statusEl.style.color = '#fbbf24'; setTimeout(connect, 1500); }};
  ws.onmessage = (ev) => {{
    try {{
      const msg = JSON.parse(ev.data);
      if (msg.type === 'layout' && Array.isArray(msg.buttons)) render(msg.buttons);
    }} catch (_) {{}}
  }};
}}

render(initialButtons);
connect();
</script>
</body>
</html>"#
    )
}

/// Enumerates connected HID keyboards via Win32 `GetRawInputDeviceList` so the user
/// can bind a dedicated 2nd keyboard exclusively as a macro deck without affecting keyboard #1.
#[cfg(windows)]
pub fn list_hid_keyboards() -> Vec<HidKeyboardInfo> {
    let mut count = 0u32;
    let header_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let first = unsafe { GetRawInputDeviceList(None, &mut count, header_size) };
    if first == u32::MAX || count == 0 {
        return Vec::new();
    }

    let mut list = vec![
        RAWINPUTDEVICELIST {
            hDevice: HANDLE::default(),
            dwType: RIM_TYPEKEYBOARD,
        };
        count as usize
    ];
    let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, header_size) };
    if got == u32::MAX {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut kbd_idx = 1usize;
    for entry in list.into_iter().take(got as usize) {
        if entry.dwType != RIM_TYPEKEYBOARD {
            continue;
        }
        let mut char_count = 0u32;
        unsafe {
            GetRawInputDeviceInfoW(entry.hDevice, RIDI_DEVICENAME, None, &mut char_count);
        }
        let mut path = String::new();
        if char_count > 0 {
            let mut buf = vec![0u16; char_count as usize];
            let res = unsafe {
                GetRawInputDeviceInfoW(
                    entry.hDevice,
                    RIDI_DEVICENAME,
                    Some(buf.as_mut_ptr() as *mut _),
                    &mut char_count,
                )
            };
            if res != u32::MAX {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                path = String::from_utf16_lossy(&buf[..end]);
            }
        }
        let short = extract_usb_tag(&path);
        out.push(HidKeyboardInfo {
            handle_id: entry.hDevice.0 as usize,
            label: format!("Keyboard #{kbd_idx} ({short})"),
            device_path: path,
        });
        kbd_idx += 1;
    }
    out
}

#[cfg(windows)]
fn extract_usb_tag(path: &str) -> String {
    if let Some(vid_pos) = path.find("VID_") {
        let end = (vid_pos + 17).min(path.len());
        return path[vid_pos..end].replace('#', " ");
    }
    if path.is_empty() {
        "HID".to_string()
    } else {
        path.chars().rev().take(18).collect::<String>().chars().rev().collect()
    }
}

#[cfg(windows)]
struct RawInputCtx {
    target_handle: usize,
    vk_map: Arc<RwLock<HashMap<u32, DeckAction>>>,
    action_tx: Sender<DeckAction>,
    last_trigger: HashMap<u32, Instant>,
}

/// Captures WM_INPUT events exclusively from one chosen `hDevice` handle (2nd keyboard).
#[cfg(windows)]
pub struct MultiKeyboardListener {
    pub handle_id: usize,
    vk_map: Arc<RwLock<HashMap<u32, DeckAction>>>,
    hwnd_raw: Arc<RwLock<usize>>,
    join_handle: Option<JoinHandle<()>>,
}

#[cfg(windows)]
impl MultiKeyboardListener {
    pub fn start(
        handle_id: usize,
        buttons: Vec<DeckButton>,
        action_tx: Sender<DeckAction>,
    ) -> Result<Self> {
        let vk_map = Arc::new(RwLock::new(build_vk_map(&buttons)));
        let hwnd_raw = Arc::new(RwLock::new(0usize));

        let thread_map = vk_map.clone();
        let thread_hwnd = hwnd_raw.clone();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();

        let join_handle = thread::Builder::new()
            .name("kanso-rawinput-kbd".to_string())
            .spawn(move || unsafe {
                let hinstance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
                let class_name: Vec<u16> = "KansoRawInputDeckCls\0".encode_utf16().collect();
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(raw_input_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: PCWSTR(class_name.as_ptr()),
                    ..Default::default()
                };
                RegisterClassW(&wc);

                let hwnd = match CreateWindowExW(
                    Default::default(),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR::null(),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    HINSTANCE::from(hinstance),
                    None,
                ) {
                    Ok(h) => h,
                    Err(err) => {
                        let _ = ready_tx.send(Err(anyhow!("CreateWindowExW failed: {err}")));
                        return;
                    }
                };

                let ctx = Box::new(RawInputCtx {
                    target_handle: handle_id,
                    vk_map: thread_map,
                    action_tx,
                    last_trigger: HashMap::new(),
                });
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(ctx) as isize);

                let rid = RAWINPUTDEVICE {
                    usUsagePage: 0x01,
                    usUsage: 0x06,
                    dwFlags: RIDEV_INPUTSINK,
                    hwndTarget: hwnd,
                };
                if let Err(err) = RegisterRawInputDevices(
                    &[rid],
                    std::mem::size_of::<RAWINPUTDEVICE>() as u32,
                ) {
                    let _ = DestroyWindow(hwnd);
                    let _ = ready_tx.send(Err(anyhow!("RegisterRawInputDevices failed: {err}")));
                    return;
                }

                *thread_hwnd.write() = hwnd.0 as usize;
                let _ = ready_tx.send(Ok(()));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })?;

        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                handle_id,
                vk_map,
                hwnd_raw,
                join_handle: Some(join_handle),
            }),
            Ok(Err(e)) => {
                let _ = join_handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = join_handle.join();
                Err(anyhow!("Timed out initializing Raw Input listener"))
            }
        }
    }

    pub fn update_buttons(&self, buttons: Vec<DeckButton>) {
        *self.vk_map.write() = build_vk_map(&buttons);
    }

    pub fn stop(&mut self) {
        let raw = *self.hwnd_raw.read();
        if raw != 0 {
            let hwnd = HWND(raw as *mut _);
            unsafe {
                let _ = PostMessageW(hwnd, WM_DESTROY, WPARAM(0), LPARAM(0));
            }
            *self.hwnd_raw.write() = 0;
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
impl Drop for MultiKeyboardListener {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn build_vk_map(buttons: &[DeckButton]) -> HashMap<u32, DeckAction> {
    let mut map = HashMap::new();
    for b in buttons {
        if let Some(vk) = b.secondary_vk {
            map.insert(vk, b.action.clone());
        }
    }
    map
}

#[cfg(windows)]
unsafe extern "system" fn raw_input_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RawInputCtx;
            if !ptr.is_null() {
                let ctx = &mut *ptr;
                let mut size = 0u32;
                let hdr_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
                GetRawInputData(
                    HRAWINPUT(lparam.0 as *mut _),
                    RID_INPUT,
                    None,
                    &mut size,
                    hdr_size,
                );
                if size > 0 && size <= 1024 {
                    let mut buf = vec![0u8; size as usize];
                    let copied = GetRawInputData(
                        HRAWINPUT(lparam.0 as *mut _),
                        RID_INPUT,
                        Some(buf.as_mut_ptr() as *mut _),
                        &mut size,
                        hdr_size,
                    );
                    if copied != u32::MAX && (copied as usize) >= std::mem::size_of::<RAWINPUT>() {
                        let raw = &*(buf.as_ptr() as *const RAWINPUT);
                        let dev_handle = raw.header.hDevice.0 as usize;
                        if raw.header.dwType == RIM_TYPEKEYBOARD.0 && dev_handle == ctx.target_handle
                        {
                            let kbd = raw.data.keyboard;
                            let is_keydown = (kbd.Flags & 0x01) == 0;
                            if is_keydown {
                                let vk = kbd.VKey as u32;
                                if let Some(action) = ctx.vk_map.read().get(&vk).cloned() {
                                    let now = Instant::now();
                                    let allow = match ctx.last_trigger.get(&vk) {
                                        Some(prev) => now.duration_since(*prev) >= Duration::from_millis(180),
                                        None => true,
                                    };
                                    if allow {
                                        ctx.last_trigger.insert(vk, now);
                                        let _ = ctx.action_tx.send(action);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RawInputCtx;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(not(windows))]
pub fn list_hid_keyboards() -> Vec<HidKeyboardInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub struct MultiKeyboardListener {
    pub handle_id: usize,
}

#[cfg(not(windows))]
impl MultiKeyboardListener {
    pub fn start(
        _handle_id: usize,
        _buttons: Vec<DeckButton>,
        _action_tx: Sender<DeckAction>,
    ) -> Result<Self> {
        Err(anyhow!(
            "2nd physical keyboard raw-input capture is Windows-only for now; use WebSocket/QR Stream Deck on macOS/Linux"
        ))
    }

    pub fn update_buttons(&self, _buttons: Vec<DeckButton>) {}

    pub fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_http_and_websocket_trigger_actions() {
        let srv = StreamDeckService::start(0, default_deck_buttons()).expect("start deck");
        let port = srv.port();
        let tok = srv.pair_token().to_string();
        assert!(port > 0);
        assert_eq!(tok.len(), 16);
        let (qw, cells) = srv.qr_matrix().expect("qr");
        assert!(qw >= 21 && cells.len() == qw * qw);

        // Unauthenticated HTTP & WebSocket must be rejected
        assert!(ureq::get(&format!("http://127.0.0.1:{port}/")).call().is_err());
        assert!(tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).is_err());

        let html = ureq::get(&format!("http://127.0.0.1:{port}/?token={tok}"))
            .call()
            .expect("GET / with token")
            .into_body()
            .read_to_string()
            .expect("read html");
        assert!(html.contains("KANSOCAST STREAM DECK"));
        assert!(html.contains("Sakuga Paper"));
        assert!(html.contains("Manga Ink"));
        assert!(html.contains("Studio Dark"));
        assert!(html.contains("sakuga-fx"));
        assert!(html.contains("Tahan 0.65d"));

        let (mut ws, _resp) =
            tungstenite::connect(format!("ws://127.0.0.1:{port}/ws?token={tok}"))
                .expect("ws connect with token");
        let first = ws.read().expect("layout msg");
        assert!(first.to_text().unwrap().contains("deck-rec"));

        ws.send(Message::Text(
            r#"{"type":"trigger","button_id":"deck-replay"}"#.into(),
        ))
        .expect("send trigger");
        let ack = ws.read().expect("ack msg");
        assert!(ack.to_text().unwrap().contains("ack"));

        thread::sleep(Duration::from_millis(60));
        let actions = srv.poll_actions();
        assert_eq!(actions, vec![DeckAction::SaveReplay]);

        let _ = list_hid_keyboards();
    }
}
