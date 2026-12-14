use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::Message;

use crate::permissions::PermissionStore;

struct WsConnection {
    outbound: Sender<String>,
    inbound: Arc<Mutex<VecDeque<String>>>,
    stop: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
}

/// Non-blocking HTTP + WebSocket bridge callable by plugins under explicit permission control.
pub struct PluginNetBridge {
    agent: ureq::Agent,
    perms: Arc<Mutex<PermissionStore>>,
    manifest_lookup: Arc<Mutex<HashMap<String, (String, Vec<String>)>>>,
    completed_http: Arc<Mutex<HashMap<(String, String), String>>>,
    pending_http: Arc<Mutex<HashMap<(String, String), ()>>>,
    websockets: Arc<Mutex<HashMap<(String, String), WsConnection>>>,
}

impl PluginNetBridge {
    pub fn new(perms: Arc<Mutex<PermissionStore>>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .build();
        Self {
            agent: config.into(),
            perms,
            manifest_lookup: Arc::new(Mutex::new(HashMap::new())),
            completed_http: Arc::new(Mutex::new(HashMap::new())),
            pending_http: Arc::new(Mutex::new(HashMap::new())),
            websockets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn set_plugin_metadata(&self, entries: Vec<(String, String, Vec<String>)>) {
        let mut map = self.manifest_lookup.lock();
        map.clear();
        for (id, name, perms) in entries {
            map.insert(id, (name, perms));
        }
    }

    fn verify_permission(&self, plugin_id: &str, url: &str) -> Result<(), String> {
        let (plugin_name, declared) = {
            let guard = self.manifest_lookup.lock();
            guard
                .get(plugin_id)
                .cloned()
                .unwrap_or_else(|| (plugin_id.to_string(), Vec::new()))
        };
        self.perms
            .lock()
            .check_or_request(plugin_id, &plugin_name, &declared, url)
    }

    /// Enqueues a background HTTP GET request without blocking caller threads.
    pub fn http_get(&self, plugin_id: &str, req_id: &str, url: &str) -> String {
        if let Err(err) = self.verify_permission(plugin_id, url) {
            return err;
        }
        let key = (plugin_id.to_string(), req_id.to_string());
        {
            let mut pend = self.pending_http.lock();
            if pend.contains_key(&key) {
                return "IN_FLIGHT".to_string();
            }
            pend.insert(key.clone(), ());
        }

        let agent = self.agent.clone();
        let url_owned = url.to_string();
        let completed = self.completed_http.clone();
        let pending = self.pending_http.clone();
        let _ = thread::Builder::new()
            .name("kanso-plugin-http".to_string())
            .spawn(move || {
                let res = match agent.get(&url_owned).call() {
                    Ok(mut resp) => match resp.body_mut().read_to_string() {
                        Ok(body) => format!("OK:{body}"),
                        Err(e) => format!("ERR:{e}"),
                    },
                    Err(e) => format!("ERR:{e}"),
                };
                completed.lock().insert(key.clone(), res);
                pending.lock().remove(&key);
            });
        "QUEUED".to_string()
    }

    /// Pops a completed HTTP response (`"OK:<body>"` / `"ERR:<msg>"`), or `""` if not ready.
    pub fn http_poll(&self, plugin_id: &str, req_id: &str) -> String {
        self.completed_http
            .lock()
            .remove(&(plugin_id.to_string(), req_id.to_string()))
            .unwrap_or_default()
    }

    /// Opens a background WebSocket connection after explicit permission approval.
    pub fn ws_connect(&self, plugin_id: &str, conn_id: &str, url: &str) -> String {
        if let Err(err) = self.verify_permission(plugin_id, url) {
            return err;
        }
        let key = (plugin_id.to_string(), conn_id.to_string());
        {
            let mut map = self.websockets.lock();
            if let Some(conn) = map.get(&key) {
                if !conn.closed.load(Ordering::Acquire) {
                    return "CONNECTED".to_string();
                }
            }
            map.remove(&key);
        }

        let (tx, rx) = mpsc::channel::<String>();
        let inbound = Arc::new(Mutex::new(VecDeque::with_capacity(64)));
        let stop = Arc::new(AtomicBool::new(false));
        let closed = Arc::new(AtomicBool::new(false));
        let in_clone = inbound.clone();
        let stop_clone = stop.clone();
        let closed_clone = closed.clone();
        let url_owned = url.to_string();

        self.websockets.lock().insert(
            key,
            WsConnection {
                outbound: tx,
                inbound,
                stop,
                closed,
            },
        );

        let _ = thread::Builder::new()
            .name("kanso-plugin-ws".to_string())
            .spawn(move || {
                let Ok((mut socket, _resp)) = tungstenite::connect(&url_owned) else {
                    in_clone
                        .lock()
                        .push_back(format!("ERR:Failed to connect to {url_owned}"));
                    closed_clone.store(true, Ordering::Release);
                    return;
                };

                match socket.get_ref() {
                    MaybeTlsStream::Plain(tcp) => {
                        let _ = tcp.set_read_timeout(Some(Duration::from_millis(60)));
                    }
                    MaybeTlsStream::NativeTls(tls) => {
                        let _ = tls
                            .get_ref()
                            .set_read_timeout(Some(Duration::from_millis(60)));
                    }
                    _ => {}
                }

                in_clone.lock().push_back("EVENT:CONNECTED".to_string());

                while !stop_clone.load(Ordering::Relaxed) {
                    while let Ok(msg) = rx.try_recv() {
                        if socket.send(Message::Text(msg.into())).is_err() {
                            stop_clone.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }

                    match socket.read() {
                        Ok(Message::Text(txt)) => {
                            let mut q = in_clone.lock();
                            if q.len() >= 64 {
                                q.pop_front();
                            }
                            q.push_back(txt.to_string());
                        }
                        Ok(Message::Ping(p)) => {
                            let _ = socket.send(Message::Pong(p));
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(ref e))
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(_) => break,
                    }
                }

                let _ = socket.close(None);
                closed_clone.store(true, Ordering::Release);
            });

        "CONNECTING".to_string()
    }

    pub fn ws_send(&self, plugin_id: &str, conn_id: &str, text: &str) -> bool {
        if let Some(conn) = self
            .websockets
            .lock()
            .get(&(plugin_id.to_string(), conn_id.to_string()))
        {
            if !conn.closed.load(Ordering::Acquire) {
                return conn.outbound.send(text.to_string()).is_ok();
            }
        }
        false
    }

    pub fn ws_poll(&self, plugin_id: &str, conn_id: &str) -> Vec<String> {
        let key = (plugin_id.to_string(), conn_id.to_string());
        let mut map = self.websockets.lock();
        if let Some(conn) = map.get(&key) {
            let msgs: Vec<String> = conn.inbound.lock().drain(..).collect();
            if conn.closed.load(Ordering::Acquire) {
                map.remove(&key);
            }
            return msgs;
        }
        Vec::new()
    }

    pub fn ws_close(&self, plugin_id: &str, conn_id: &str) {
        if let Some(conn) = self
            .websockets
            .lock()
            .remove(&(plugin_id.to_string(), conn_id.to_string()))
        {
            conn.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn close_all(&self) {
        let mut guard = self.websockets.lock();
        for (_, conn) in guard.drain() {
            conn.stop.store(true, Ordering::Relaxed);
        }
    }
}
