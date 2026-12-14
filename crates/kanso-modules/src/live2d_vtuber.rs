use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use libloading::Library;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tungstenite::Message;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VtsHotkeyInfo {
    pub hotkey_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model3Summary {
    pub moc3_path: PathBuf,
    pub texture_paths: Vec<PathBuf>,
    pub expression_count: usize,
    pub has_physics: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CubismSdkProbeResult {
    pub dll_found: bool,
    pub dll_path: PathBuf,
    pub core_version: Option<String>,
    pub symbols_verified: bool,
    pub message: String,
}

/// Hybrid Live2D bridge (`mod.live2d-vtuber`):
/// - Path A (0 proprietary deps, ready now): VTube Studio Plugin WebSocket API (`ws://127.0.0.1:8001`).
/// - Path B (Optional BYO-SDK): Inspects `.model3.json` & probes user-supplied `Live2DCubismCore.dll`.
pub struct Live2dHybridService {
    module_dir: PathBuf,
    vts_url: Arc<RwLock<String>>,
    vts_token: Arc<RwLock<String>>,
    hotkeys: Arc<RwLock<Vec<VtsHotkeyInfo>>>,
    vts_status: Arc<RwLock<String>>,
}

impl Live2dHybridService {
    pub fn new(module_dir: PathBuf) -> Self {
        let token_path = module_dir.join("vts_token.json");
        let saved_token = fs::read_to_string(token_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("token").and_then(|t| t.as_str()).map(str::to_string))
            .unwrap_or_default();

        Self {
            module_dir,
            vts_url: Arc::new(RwLock::new("ws://127.0.0.1:8001".to_string())),
            vts_token: Arc::new(RwLock::new(saved_token)),
            hotkeys: Arc::new(RwLock::new(Vec::new())),
            vts_status: Arc::new(RwLock::new("Ready (VTube Studio WS)".to_string())),
        }
    }

    pub fn vts_url(&self) -> String {
        self.vts_url.read().clone()
    }

    pub fn set_vts_url(&self, url: &str) {
        *self.vts_url.write() = url.trim().to_string();
    }

    pub fn vts_status(&self) -> String {
        self.vts_status.read().clone()
    }

    pub fn hotkeys(&self) -> Vec<VtsHotkeyInfo> {
        self.hotkeys.read().clone()
    }

    /// Authenticates with VTube Studio over WebSocket and refreshes current model hotkeys.
    pub fn sync_vts_hotkeys(&self) -> Result<Vec<VtsHotkeyInfo>> {
        let url = self.vts_url();
        let (mut ws, _) = tungstenite::connect(&url)
            .map_err(|e| anyhow!("Cannot reach VTube Studio WebSocket at '{url}': {e}"))?;

        let mut token = self.vts_token.read().clone();
        if token.is_empty() {
            let tok_req = serde_json::json!({
                "apiName": "VTubeStudioPublicAPI",
                "apiVersion": "1.0",
                "requestID": "kanso-tok",
                "messageType": "AuthenticationTokenRequest",
                "data": {
                    "pluginName": "KansoCast",
                    "pluginDeveloper": "KansoCast Team"
                }
            })
            .to_string();
            ws.send(Message::Text(tok_req.into()))?;
            if let Message::Text(resp) = ws.read()? {
                let v: Value = serde_json::from_str(resp.as_str())?;
                if let Some(t) = v.pointer("/data/authenticationToken").and_then(|x| x.as_str()) {
                    token = t.to_string();
                    *self.vts_token.write() = token.clone();
                    let _ = fs::create_dir_all(&self.module_dir);
                    let _ = fs::write(
                        self.module_dir.join("vts_token.json"),
                        serde_json::json!({ "token": token }).to_string(),
                    );
                }
            }
        }

        if token.is_empty() {
            return Err(anyhow!("Approve KansoCast plugin prompt inside VTube Studio"));
        }

        let auth_req = serde_json::json!({
            "apiName": "VTubeStudioPublicAPI",
            "apiVersion": "1.0",
            "requestID": "kanso-auth",
            "messageType": "AuthenticationRequest",
            "data": {
                "pluginName": "KansoCast",
                "pluginDeveloper": "KansoCast Team",
                "authenticationToken": token
            }
        })
        .to_string();
        ws.send(Message::Text(auth_req.into()))?;
        let auth_resp = ws.read()?;
        let auth_json: Value = serde_json::from_str(auth_resp.to_text()?)?;
        let authed = auth_json
            .pointer("/data/authenticated")
            .and_then(|b| b.as_bool())
            .unwrap_or(false);
        if !authed {
            *self.vts_token.write() = String::new();
            *self.vts_status.write() = "Auth denied — retry & approve in VTS".to_string();
            return Err(anyhow!("VTube Studio authentication rejected"));
        }

        let hk_req = serde_json::json!({
            "apiName": "VTubeStudioPublicAPI",
            "apiVersion": "1.0",
            "requestID": "kanso-hk",
            "messageType": "HotkeysInCurrentModelRequest"
        })
        .to_string();
        ws.send(Message::Text(hk_req.into()))?;
        let hk_resp = ws.read()?;
        let hk_json: Value = serde_json::from_str(hk_resp.to_text()?)?;

        let mut list = Vec::new();
        if let Some(arr) = hk_json
            .pointer("/data/availableHotkeys")
            .and_then(|a| a.as_array())
        {
            for item in arr {
                let id = item
                    .get("hotkeyID")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string();
                let name = item
                    .get("name")
                    .and_then(|s| s.as_str())
                    .unwrap_or(&id)
                    .to_string();
                if !id.is_empty() {
                    list.push(VtsHotkeyInfo {
                        hotkey_id: id,
                        name,
                    });
                }
            }
        }
        *self.hotkeys.write() = list.clone();
        *self.vts_status.write() = format!("Connected ({} hotkeys)", list.len());
        let _ = ws.close(None);
        Ok(list)
    }

    pub fn trigger_vts_hotkey(&self, hotkey_id_or_name: &str) -> Result<()> {
        let token = self.vts_token.read().clone();
        if token.is_empty() {
            return Err(anyhow!("Authenticate VTube Studio first"));
        }
        let target_id = self
            .hotkeys
            .read()
            .iter()
            .find(|h| h.hotkey_id == hotkey_id_or_name || h.name.eq_ignore_ascii_case(hotkey_id_or_name))
            .map(|h| h.hotkey_id.clone())
            .unwrap_or_else(|| hotkey_id_or_name.to_string());

        let url = self.vts_url();
        let (mut ws, _) = tungstenite::connect(&url)?;
        let auth_req = serde_json::json!({
            "apiName": "VTubeStudioPublicAPI",
            "apiVersion": "1.0",
            "requestID": "kanso-auth-trig",
            "messageType": "AuthenticationRequest",
            "data": {
                "pluginName": "KansoCast",
                "pluginDeveloper": "KansoCast Team",
                "authenticationToken": token
            }
        })
        .to_string();
        ws.send(Message::Text(auth_req.into()))?;
        let _ = ws.read()?;

        let trig = serde_json::json!({
            "apiName": "VTubeStudioPublicAPI",
            "apiVersion": "1.0",
            "requestID": "kanso-trig",
            "messageType": "HotkeyTriggerRequest",
            "data": { "hotkeyID": target_id }
        })
        .to_string();
        ws.send(Message::Text(trig.into()))?;
        let _ = ws.read()?;
        let _ = ws.close(None);
        Ok(())
    }

    pub fn probe_cubism_sdk(&self) -> CubismSdkProbeResult {
        let candidates = [
            self.module_dir.join("runtime").join("Live2DCubismCore.dll"),
            self.module_dir.join("sdk").join("Live2DCubismCore.dll"),
        ];
        let path = candidates
            .iter()
            .find(|p| p.exists())
            .cloned()
            .unwrap_or_else(|| candidates[0].clone());
        probe_cubism_core_dll(&path)
    }
}

/// Parses a `.model3.json` Live2D manifest without linking proprietary binaries.
pub fn parse_model3_json(path: &Path) -> Result<Model3Summary> {
    let raw = fs::read_to_string(path)?;
    let v: Value = serde_json::from_str(&raw)?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let moc_rel = v
        .pointer("/FileReferences/Moc")
        .and_then(|s| s.as_str())
        .ok_or_else(|| anyhow!("Missing FileReferences.Moc in {:?}", path))?;
    let tex_paths = v
        .pointer("/FileReferences/Textures")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|r| base_dir.join(r)))
                .collect()
        })
        .unwrap_or_default();
    let expr_count = v
        .pointer("/FileReferences/Expressions")
        .and_then(|a| a.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let has_physics = v
        .pointer("/FileReferences/Physics")
        .and_then(|x| x.as_str())
        .is_some();

    Ok(Model3Summary {
        moc3_path: base_dir.join(moc_rel),
        texture_paths: tex_paths,
        expression_count: expr_count,
        has_physics,
    })
}

/// Lazily probes a user-supplied official `Live2DCubismCore.dll` without bundling proprietary code.
pub fn probe_cubism_core_dll(dll_path: &Path) -> CubismSdkProbeResult {
    if !dll_path.exists() {
        return CubismSdkProbeResult {
            dll_found: false,
            dll_path: dll_path.to_path_buf(),
            core_version: None,
            symbols_verified: false,
            message: format!(
                "BYO-SDK not placed yet. Copy official Live2DCubismCore.dll into {:?} for native .moc3 probing, or use VTube Studio WebSocket Bridge above.",
                dll_path
            ),
        };
    }

    unsafe {
        let lib = match Library::new(dll_path) {
            Ok(l) => l,
            Err(err) => {
                return CubismSdkProbeResult {
                    dll_found: true,
                    dll_path: dll_path.to_path_buf(),
                    core_version: None,
                    symbols_verified: false,
                    message: format!("Failed loading DLL: {err}"),
                };
            }
        };

        let ver = lib
            .get::<unsafe extern "C" fn() -> u32>(b"csmGetVersion")
            .ok()
            .map(|f| {
                let raw = f();
                format!(
                    "{}.{}.{}",
                    (raw >> 24) & 0xFF,
                    (raw >> 16) & 0xFF,
                    raw & 0xFFFF
                )
            });
        let syms_ok = lib
            .get::<*const ()>(b"csmReviveMocInPlace")
            .is_ok()
            && lib.get::<*const ()>(b"csmInitializeModelInPlace").is_ok()
            && lib.get::<*const ()>(b"csmGetDrawableCount").is_ok();

        CubismSdkProbeResult {
            dll_found: true,
            dll_path: dll_path.to_path_buf(),
            core_version: ver,
            symbols_verified: syms_ok,
            message: if syms_ok {
                "Official Live2D Cubism Core DLL verified".to_string()
            } else {
                "DLL loaded, missing expected Cubism Core C exports".to_string()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn vts_websocket_auth_and_hotkey_handshake() {
        let dir = std::env::temp_dir().join(format!("kanso_l2d_test_{}", uuid::Uuid::new_v4()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock vts");
        let port = listener.local_addr().unwrap().port();

        let srv = thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((stream, _)) = listener.accept() {
                    if let Ok(mut ws) = tungstenite::accept(stream) {
                        while let Ok(Message::Text(txt)) = ws.read() {
                            let v: Value = serde_json::from_str(txt.as_str()).unwrap();
                            let kind = v.get("messageType").and_then(|s| s.as_str()).unwrap_or("");
                            let reply = match kind {
                                "AuthenticationTokenRequest" => serde_json::json!({
                                    "messageType": "AuthenticationTokenResponse",
                                    "data": { "authenticationToken": "tok-abc-123" }
                                }),
                                "AuthenticationRequest" => serde_json::json!({
                                    "messageType": "AuthenticationResponse",
                                    "data": { "authenticated": true }
                                }),
                                "HotkeysInCurrentModelRequest" => serde_json::json!({
                                    "messageType": "HotkeysInCurrentModelResponse",
                                    "data": {
                                        "availableHotkeys": [
                                            { "hotkeyID": "hk-joy", "name": "Joy" }
                                        ]
                                    }
                                }),
                                "HotkeyTriggerRequest" => serde_json::json!({
                                    "messageType": "HotkeyTriggerResponse",
                                    "data": { "hotkeyID": "hk-joy" }
                                }),
                                _ => break,
                            };
                            let _ = ws.send(Message::Text(reply.to_string().into()));
                        }
                    }
                }
            }
        });

        let svc = Live2dHybridService::new(dir.clone());
        svc.set_vts_url(&format!("ws://127.0.0.1:{port}"));
        let hks = svc.sync_vts_hotkeys().expect("sync vts");
        assert_eq!(hks.len(), 1);
        assert_eq!(hks[0].name, "Joy");
        svc.trigger_vts_hotkey("Joy").expect("trigger hotkey");

        let _ = srv.join();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn model3_json_and_missing_cubism_dll_graceful_probe() {
        let dir = std::env::temp_dir().join(format!("kanso_m3_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let m3 = dir.join("avatar.model3.json");
        fs::write(
            &m3,
            r#"{
                "Version": 3,
                "FileReferences": {
                    "Moc": "avatar.moc3",
                    "Textures": ["tex/texture_00.png"],
                    "Physics": "avatar.physics3.json",
                    "Expressions": [{"Name": "Joy", "File": "exp/joy.exp3.json"}]
                }
            }"#,
        )
        .unwrap();

        let parsed = parse_model3_json(&m3).expect("parse model3");
        assert!(parsed.has_physics);
        assert_eq!(parsed.expression_count, 1);
        assert!(parsed.moc3_path.ends_with("avatar.moc3"));

        let svc = Live2dHybridService::new(dir.clone());
        let probe = svc.probe_cubism_sdk();
        assert!(!probe.dll_found);
        assert!(!probe.symbols_verified);

        let _ = fs::remove_dir_all(dir);
    }
}
