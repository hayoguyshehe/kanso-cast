use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::Local;
use core_types::{
    ChatPlatform, ChatUiTheme, LayerVisibility, OverlayCommand, PluginOverlayBatch,
    UnifiedChatMessage,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{info, warn};
use tungstenite::Message;

const MAX_CHAT_HISTORY: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatConnectorStatus {
    pub twitch_status: String,
    pub youtube_status: String,
    pub tiktok_status: String,
    pub total_messages: usize,
}

/// Multi-platform live chat aggregator supporting:
/// - Twitch anonymous read-only IRC over WebSocket (`wss://irc-ws.chat.twitch.tv:443`)
/// - YouTube Live Chat API v3 polling (liveChatId auto-resolved from Video ID/URL + API key)
/// - TikTok Live local/remote bridge WebSocket (`ws://127.0.0.1:21213` TikFinity/EulerStream JSON)
/// Plus custom UI theme formatting and canvas overlay batch emission.
pub struct LiveChatProService {
    messages: Arc<RwLock<VecDeque<UnifiedChatMessage>>>,
    theme: Arc<RwLock<ChatUiTheme>>,
    status: Arc<RwLock<ChatConnectorStatus>>,
    twitch_stop: Arc<AtomicBool>,
    twitch_handle: Option<JoinHandle<()>>,
    yt_stop: Arc<AtomicBool>,
    yt_handle: Option<JoinHandle<()>>,
    tt_stop: Arc<AtomicBool>,
    tt_handle: Option<JoinHandle<()>>,
}

impl LiveChatProService {
    pub fn new() -> Self {
        Self {
            messages: Arc::new(RwLock::new(VecDeque::with_capacity(MAX_CHAT_HISTORY))),
            theme: Arc::new(RwLock::new(ChatUiTheme::default())),
            status: Arc::new(RwLock::new(ChatConnectorStatus {
                twitch_status: "Disconnected".to_string(),
                youtube_status: "Disconnected".to_string(),
                tiktok_status: "Disconnected".to_string(),
                total_messages: 0,
            })),
            twitch_stop: Arc::new(AtomicBool::new(false)),
            twitch_handle: None,
            yt_stop: Arc::new(AtomicBool::new(false)),
            yt_handle: None,
            tt_stop: Arc::new(AtomicBool::new(false)),
            tt_handle: None,
        }
    }

    pub fn theme(&self) -> ChatUiTheme {
        self.theme.read().clone()
    }

    pub fn set_theme(&self, next: ChatUiTheme) {
        *self.theme.write() = next;
    }

    pub fn status(&self) -> ChatConnectorStatus {
        let mut st = self.status.read().clone();
        st.total_messages = self.messages.read().len();
        st
    }

    pub fn messages(&self) -> Vec<UnifiedChatMessage> {
        self.messages.read().iter().cloned().collect()
    }

    pub fn push_message(&self, msg: UnifiedChatMessage) {
        push_filtered_message(&self.messages, &self.theme.read(), msg);
    }

    pub fn clear_messages(&self) {
        self.messages.write().clear();
    }

    pub fn connect_twitch(&mut self, channel: &str) -> Result<()> {
        self.stop_twitch();
        let ch = normalize_channel_handle(channel);
        if ch.is_empty() {
            return Err(anyhow!("Enter a Twitch channel name"));
        }
        self.twitch_stop.store(false, Ordering::SeqCst);
        self.status.write().twitch_status = format!("Connecting #{ch}...");

        let stop = self.twitch_stop.clone();
        let msgs = self.messages.clone();
        let theme = self.theme.clone();
        let st = self.status.clone();
        let handle = thread::Builder::new()
            .name("kanso-chat-twitch".to_string())
            .spawn(move || run_twitch_loop(ch, msgs, theme, st, stop))?;
        self.twitch_handle = Some(handle);
        Ok(())
    }

    pub fn connect_youtube(&mut self, video_or_url: &str, api_key: &str) -> Result<()> {
        self.stop_youtube();
        let vid = parse_youtube_video_id(video_or_url)
            .ok_or_else(|| anyhow!("Enter a valid YouTube Live video URL or 11-char ID"))?;
        let key = api_key.trim().to_string();
        if key.is_empty() {
            return Err(anyhow!(
                "Enter your YouTube Data API v3 key to poll official liveChatMessages"
            ));
        }

        self.yt_stop.store(false, Ordering::SeqCst);
        self.status.write().youtube_status = format!("Resolving liveChatId ({vid})...");

        let stop = self.yt_stop.clone();
        let msgs = self.messages.clone();
        let theme = self.theme.clone();
        let st = self.status.clone();
        let handle = thread::Builder::new()
            .name("kanso-chat-youtube".to_string())
            .spawn(move || run_youtube_loop(vid, key, msgs, theme, st, stop))?;
        self.yt_handle = Some(handle);
        Ok(())
    }

    pub fn connect_tiktok_bridge(&mut self, ws_url: &str, handle_label: &str) -> Result<()> {
        self.stop_tiktok();
        let url = ws_url.trim().to_string();
        if !url.starts_with("ws://") && !url.starts_with("wss://") {
            return Err(anyhow!("TikTok bridge URL must start with ws:// or wss://"));
        }
        let label = handle_label.trim().to_string();
        self.tt_stop.store(false, Ordering::SeqCst);
        self.status.write().tiktok_status = format!("Connecting bridge {url}...");

        let stop = self.tt_stop.clone();
        let msgs = self.messages.clone();
        let theme = self.theme.clone();
        let st = self.status.clone();
        let handle = thread::Builder::new()
            .name("kanso-chat-tiktok".to_string())
            .spawn(move || run_tiktok_bridge_loop(url, label, msgs, theme, st, stop))?;
        self.tt_handle = Some(handle);
        Ok(())
    }

    pub fn overlay_batch(&self, visibility: LayerVisibility) -> PluginOverlayBatch {
        let msgs = self.messages.read();
        let theme = self.theme.read();
        render_chat_overlay_batch(&msgs, &theme, visibility)
    }

    pub fn stop_twitch(&mut self) {
        self.twitch_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.twitch_handle.take() {
            let _ = h.join();
        }
        self.status.write().twitch_status = "Disconnected".to_string();
    }

    pub fn stop_youtube(&mut self) {
        self.yt_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.yt_handle.take() {
            let _ = h.join();
        }
        self.status.write().youtube_status = "Disconnected".to_string();
    }

    pub fn stop_tiktok(&mut self) {
        self.tt_stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.tt_handle.take() {
            let _ = h.join();
        }
        self.status.write().tiktok_status = "Disconnected".to_string();
    }

    pub fn stop_all(&mut self) {
        self.stop_twitch();
        self.stop_youtube();
        self.stop_tiktok();
    }
}

impl Default for LiveChatProService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for LiveChatProService {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn push_filtered_message(
    queue: &RwLock<VecDeque<UnifiedChatMessage>>,
    theme: &ChatUiTheme,
    msg: UnifiedChatMessage,
) {
    let lower = msg.text.to_ascii_lowercase();
    if theme
        .blocked_words
        .iter()
        .any(|w| !w.trim().is_empty() && lower.contains(&w.trim().to_ascii_lowercase()))
    {
        return;
    }
    let mut q = queue.write();
    if q.len() >= MAX_CHAT_HISTORY {
        q.pop_front();
    }
    q.push_back(msg);
}

pub fn normalize_channel_handle(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.twitch.tv/")
        .trim_start_matches("twitch.tv/")
        .trim_start_matches('@')
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

pub fn parse_youtube_video_id(input: &str) -> Option<String> {
    let s = input.trim();
    if s.len() == 11 && !s.contains('/') && !s.contains('?') {
        return Some(s.to_string());
    }
    if let Some(idx) = s.find("v=") {
        let rest = &s[idx + 2..];
        let id: String = rest.chars().take_while(|&c| c != '&' && c != '#').collect();
        if id.len() >= 10 {
            return Some(id);
        }
    }
    for marker in ["youtu.be/", "/live/"] {
        if let Some(idx) = s.find(marker) {
            let rest = &s[idx + marker.len()..];
            let id: String = rest
                .chars()
                .take_while(|&c| c != '?' && c != '&' && c != '/')
                .collect();
            if id.len() >= 10 {
                return Some(id);
            }
        }
    }
    None
}

pub fn parse_twitch_irc_line(line: &str) -> Option<UnifiedChatMessage> {
    let trimmed = line.trim();
    if !trimmed.contains("PRIVMSG #") {
        return None;
    }
    let mut display_name = None;
    let mut badges = String::new();
    let rest = if let Some(after_at) = trimmed.strip_prefix('@') {
        let (tags, body) = after_at.split_once(' ')?;
        for kv in tags.split(';') {
            if let Some(v) = kv.strip_prefix("display-name=") {
                if !v.is_empty() {
                    display_name = Some(v.to_string());
                }
            } else if let Some(v) = kv.strip_prefix("badges=") {
                if v.contains("broadcaster") {
                    badges = "HOST".to_string();
                } else if v.contains("moderator") {
                    badges = "MOD".to_string();
                } else if v.contains("subscriber") {
                    badges = "SUB".to_string();
                }
            }
        }
        body
    } else {
        trimmed
    };

    let prefix_nick = rest
        .strip_prefix(':')
        .and_then(|s| s.split('!').next())
        .unwrap_or("viewer");
    let author = display_name.unwrap_or_else(|| prefix_nick.to_string());
    let (_, text) = rest.split_once("PRIVMSG ")?;
    let (_, msg_body) = text.split_once(" :")?;

    Some(UnifiedChatMessage {
        id: uuid::Uuid::new_v4().to_string(),
        platform: ChatPlatform::Twitch,
        author,
        badge: badges,
        text: msg_body.trim().to_string(),
        timestamp: Local::now().format("%H:%M").to_string(),
        is_donation: false,
        donation_label: String::new(),
    })
}

pub fn parse_tiktok_bridge_json(raw: &str) -> Option<UnifiedChatMessage> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let ev = v
        .get("event")
        .or_else(|| v.get("type"))
        .and_then(|x| x.as_str())
        .unwrap_or("chat")
        .to_ascii_lowercase();
    let data = v.get("data").unwrap_or(&v);
    let author = data
        .get("nickname")
        .or_else(|| data.get("uniqueId"))
        .or_else(|| data.get("user"))
        .or_else(|| data.get("author"))
        .and_then(|x| x.as_str())
        .unwrap_or("TikTokViewer")
        .to_string();

    if ev == "gift" {
        let gift_name = data
            .get("giftName")
            .and_then(|x| x.as_str())
            .unwrap_or("Gift");
        let count = data.get("repeatCount").and_then(|x| x.as_u64()).unwrap_or(1);
        return Some(UnifiedChatMessage {
            id: uuid::Uuid::new_v4().to_string(),
            platform: ChatPlatform::TikTok,
            author,
            badge: "GIFT".to_string(),
            text: format!("Sent {count}x {gift_name}!"),
            timestamp: Local::now().format("%H:%M").to_string(),
            is_donation: true,
            donation_label: format!("{count}x {gift_name}"),
        });
    }

    let text = data
        .get("comment")
        .or_else(|| data.get("text"))
        .or_else(|| data.get("message"))
        .and_then(|x| x.as_str())?
        .to_string();

    Some(UnifiedChatMessage {
        id: uuid::Uuid::new_v4().to_string(),
        platform: ChatPlatform::TikTok,
        author,
        badge: "TT".to_string(),
        text,
        timestamp: Local::now().format("%H:%M").to_string(),
        is_donation: false,
        donation_label: String::new(),
    })
}

fn run_twitch_loop(
    channel: String,
    msgs: Arc<RwLock<VecDeque<UnifiedChatMessage>>>,
    theme: Arc<RwLock<ChatUiTheme>>,
    status: Arc<RwLock<ChatConnectorStatus>>,
    stop: Arc<AtomicBool>,
) {
    let Ok((mut ws, _)) = tungstenite::connect("wss://irc-ws.chat.twitch.tv:443") else {
        status.write().twitch_status = "Connect failed".to_string();
        return;
    };
    let _ = ws.send(Message::Text("CAP REQ :twitch.tv/tags twitch.tv/commands".into()));
    let _ = ws.send(Message::Text("PASS SCHMOOPIIE".into()));
    let _ = ws.send(Message::Text(format!("NICK justinfan{}", std::process::id() % 89999 + 10000).into()));
    let _ = ws.send(Message::Text(format!("JOIN #{channel}").into()));

    if let tungstenite::stream::MaybeTlsStream::Plain(ref s) = ws.get_ref() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    } else if let tungstenite::stream::MaybeTlsStream::NativeTls(ref tls) = ws.get_ref() {
        let _ = tls.get_ref().set_read_timeout(Some(Duration::from_millis(250)));
    }
    status.write().twitch_status = format!("Connected #{channel}");
    info!("Twitch IRC chat active on #{channel}");

    while !stop.load(Ordering::Relaxed) {
        match ws.read() {
            Ok(Message::Text(txt)) => {
                for line in txt.as_str().lines() {
                    if line.starts_with("PING") {
                        let _ = ws.send(Message::Text(line.replace("PING", "PONG").into()));
                    } else if let Some(msg) = parse_twitch_irc_line(line) {
                        push_filtered_message(&msgs, &theme.read(), msg);
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref io_err))
                if io_err.kind() == std::io::ErrorKind::WouldBlock
                    || io_err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => {
                warn!("Twitch IRC read ended: {err}");
                break;
            }
        }
    }
}

fn run_youtube_loop(
    video_id: String,
    api_key: String,
    msgs: Arc<RwLock<VecDeque<UnifiedChatMessage>>>,
    theme: Arc<RwLock<ChatUiTheme>>,
    status: Arc<RwLock<ChatConnectorStatus>>,
    stop: Arc<AtomicBool>,
) {
    let resolve_url = format!(
        "https://www.googleapis.com/youtube/v3/videos?part=liveStreamingDetails&id={video_id}&key={api_key}"
    );
    let Ok(resp) = ureq::get(&resolve_url).call() else {
        status.write().youtube_status = "API lookup failed".to_string();
        return;
    };
    let Ok(body) = resp.into_body().read_to_string() else {
        status.write().youtube_status = "Empty API body".to_string();
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&body) else {
        status.write().youtube_status = "Invalid API JSON".to_string();
        return;
    };
    let Some(live_chat_id) = v
        .pointer("/items/0/liveStreamingDetails/activeLiveChatId")
        .and_then(|s| s.as_str())
        .map(|s| s.to_string())
    else {
        status.write().youtube_status = "Video has no activeLiveChatId".to_string();
        return;
    };

    status.write().youtube_status = format!("Polling YT ({video_id})");
    let mut page_token = String::new();
    while !stop.load(Ordering::Relaxed) {
        let mut poll_url = format!(
            "https://www.googleapis.com/youtube/v3/liveChat/messages?liveChatId={live_chat_id}&part=snippet,authorDetails&key={api_key}"
        );
        if !page_token.is_empty() {
            poll_url.push_str(&format!("&pageToken={page_token}"));
        }
        let mut wait_ms = 4000u64;
        if let Ok(r) = ureq::get(&poll_url).call() {
            if let Ok(txt) = r.into_body().read_to_string() {
                if let Ok(json) = serde_json::from_str::<Value>(&txt) {
                    if let Some(tok) = json.get("nextPageToken").and_then(|t| t.as_str()) {
                        page_token = tok.to_string();
                    }
                    if let Some(ms) = json.get("pollingIntervalMillis").and_then(|n| n.as_u64()) {
                        wait_ms = ms.clamp(2000, 15000);
                    }
                    if let Some(items) = json.get("items").and_then(|i| i.as_array()) {
                        for item in items {
                            let author = item
                                .pointer("/authorDetails/displayName")
                                .and_then(|x| x.as_str())
                                .unwrap_or("YT Viewer")
                                .to_string();
                            let msg_txt = item
                                .pointer("/snippet/displayMessage")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            if !msg_txt.is_empty() {
                                push_filtered_message(
                                    &msgs,
                                    &theme.read(),
                                    UnifiedChatMessage {
                                        id: item
                                            .get("id")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("")
                                            .to_string(),
                                        platform: ChatPlatform::YouTube,
                                        author,
                                        badge: "YT".to_string(),
                                        text: msg_txt,
                                        timestamp: Local::now().format("%H:%M").to_string(),
                                        is_donation: false,
                                        donation_label: String::new(),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
        let steps = (wait_ms / 250).max(1);
        for _ in 0..steps {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}

fn run_tiktok_bridge_loop(
    ws_url: String,
    label: String,
    msgs: Arc<RwLock<VecDeque<UnifiedChatMessage>>>,
    theme: Arc<RwLock<ChatUiTheme>>,
    status: Arc<RwLock<ChatConnectorStatus>>,
    stop: Arc<AtomicBool>,
) {
    let Ok((mut ws, _)) = tungstenite::connect(&ws_url) else {
        status.write().tiktok_status = "Bridge unreachable".to_string();
        return;
    };
    if let tungstenite::stream::MaybeTlsStream::Plain(ref s) = ws.get_ref() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    }
    status.write().tiktok_status = if label.is_empty() {
        "Bridge Connected".to_string()
    } else {
        format!("Bridge @{label}")
    };

    while !stop.load(Ordering::Relaxed) {
        match ws.read() {
            Ok(Message::Text(txt)) => {
                if let Some(msg) = parse_tiktok_bridge_json(txt.as_str()) {
                    push_filtered_message(&msgs, &theme.read(), msg);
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
}

/// Formats recent unified chat messages into custom-themed `OverlayCommand` cards for canvas render.
pub fn render_chat_overlay_batch(
    messages: &VecDeque<UnifiedChatMessage>,
    theme: &ChatUiTheme,
    visibility: LayerVisibility,
) -> PluginOverlayBatch {
    let mut commands = Vec::new();
    let max_n = theme.max_messages.clamp(1, 12);
    let visible: Vec<&UnifiedChatMessage> = messages.iter().rev().take(max_n).collect();
    if visible.is_empty() {
        return PluginOverlayBatch {
            plugin_id: "module.live-chat-pro".to_string(),
            visibility,
            commands,
        };
    }

    let box_x = 0.67;
    let box_w = 0.30;
    let row_h = 0.056;
    let start_y = 0.78 - ((visible.len() as f32) * row_h);

    commands.push(OverlayCommand::Rect {
        x: box_x,
        y: (start_y - 0.015).max(0.05),
        w: box_w,
        h: (visible.len() as f32) * row_h + 0.03,
        color: theme.bg_rgba,
        radius: 10.0,
    });

    for (i, msg) in visible.iter().rev().enumerate() {
        let y = (start_y + i as f32 * row_h).max(0.06);
        let plat_tag = match msg.platform {
            ChatPlatform::YouTube => "YT",
            ChatPlatform::Twitch => "TW",
            ChatPlatform::TikTok => "TT",
        };
        let badge = if theme.show_badges && !msg.badge.is_empty() {
            format!("[{}:{}] ", plat_tag, msg.badge)
        } else if theme.show_badges {
            format!("[{plat_tag}] ")
        } else {
            String::new()
        };
        let ts = if theme.show_timestamps {
            format!("{} ", msg.timestamp)
        } else {
            String::new()
        };
        let line: String = format!("{ts}{badge}{}: {}", msg.author, msg.text)
            .chars()
            .take(54)
            .collect();
        let line_color = if msg.is_donation {
            theme.accent_rgba
        } else {
            theme.text_rgba
        };
        commands.push(OverlayCommand::Text {
            x: box_x + 0.014,
            y,
            text: line,
            size: theme.font_size.clamp(10.0, 24.0),
            color: line_color,
            bg: None,
        });
    }

    PluginOverlayBatch {
        plugin_id: "module.live-chat-pro".to_string(),
        visibility,
        commands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parses_twitch_irc_tiktok_json_and_renders_filtered_overlay() {
        let irc = "@badges=moderator/1;display-name=BudiStreamer :budistreamer!budi@budi.tmi.twitch.tv PRIVMSG #kansochannel :Halo semua!";
        let tw = parse_twitch_irc_line(irc).expect("parse twitch");
        assert_eq!(tw.platform, ChatPlatform::Twitch);
        assert_eq!(tw.author, "BudiStreamer");
        assert_eq!(tw.badge, "MOD");
        assert_eq!(tw.text, "Halo semua!");

        let tt_json = r#"{"event":"gift","data":{"nickname":"Ani","giftName":"Rose","repeatCount":5}}"#;
        let tt = parse_tiktok_bridge_json(tt_json).expect("parse tiktok");
        assert_eq!(tt.platform, ChatPlatform::TikTok);
        assert!(tt.is_donation);
        assert!(tt.text.contains("Rose"));

        assert_eq!(
            parse_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );

        let mut svc = LiveChatProService::new();
        let mut theme = ChatUiTheme::default();
        theme.blocked_words = vec!["spamlink".to_string()];
        svc.set_theme(theme);

        // Localhost mock TikTok bridge WebSocket server.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ws");
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                if let Ok(mut ws) = tungstenite::accept(stream) {
                    let _ = ws.send(Message::Text(
                        r#"{"event":"chat","data":{"nickname":"Citra","comment":"Keren banget!"}}"#
                            .into(),
                    ));
                    let _ = ws.send(Message::Text(
                        r#"{"event":"chat","data":{"nickname":"Bot","comment":"visit spamlink now"}}"#
                            .into(),
                    ));
                    thread::sleep(Duration::from_millis(120));
                }
            }
        });

        svc.connect_tiktok_bridge(&format!("ws://127.0.0.1:{port}"), "citra_live")
            .expect("connect mock bridge");
        thread::sleep(Duration::from_millis(180));

        let msgs = svc.messages();
        assert_eq!(msgs.len(), 1); // filtered out spamlink!
        assert_eq!(msgs[0].author, "Citra");

        let batch = svc.overlay_batch(LayerVisibility::StreamOnly);
        assert_eq!(batch.commands.len(), 2); // 1 background rect + 1 message text

        svc.stop_all();
        let _ = server.join();
    }
}
