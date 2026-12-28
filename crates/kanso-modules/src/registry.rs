use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use core_types::{
    ModuleCategory, ModuleDescriptor, ModuleInstallState, RuntimeAssetDescriptor,
};
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RegistryStateFile {
    installed: BTreeSet<String>,
}

/// Manages zero-bloat On-Demand optional feature modules under `%APPDATA%\KansoCast\modules\`.
/// When a module is not installed, zero threads, sockets, shaders, or models are loaded.
pub struct ModuleManager {
    root_dir: PathBuf,
    installed: BTreeSet<String>,
}

impl ModuleManager {
    pub fn open_default() -> Self {
        let root_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("KansoCast")
            .join("modules");
        Self::open_at(root_dir)
    }

    pub fn open_at(root_dir: PathBuf) -> Self {
        let registry_path = root_dir.join("registry.json");
        let state: RegistryStateFile = fs::read_to_string(&registry_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            root_dir,
            installed: state.installed,
        }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn module_dir(&self, id: &str) -> PathBuf {
        self.root_dir.join(id)
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.contains(id)
    }

    pub fn installed_ids(&self) -> Vec<String> {
        self.installed.iter().cloned().collect()
    }

    pub fn sync_from_list(&mut self, ids: &[String]) {
        for id in ids {
            if builtin_module_catalog().iter().any(|m| m.id == *id) {
                self.installed.insert(id.clone());
            }
        }
        let _ = self.save_state();
    }

    pub fn install_module(&mut self, id: &str) -> Result<ModuleDescriptor> {
        if !builtin_module_catalog().iter().any(|m| m.id == id) {
            return Err(anyhow!("Unknown module id '{id}'"));
        }
        let dir = self.module_dir(id);
        fs::create_dir_all(&dir)?;
        let marker = serde_json::json!({
            "id": id,
            "installedAt": chrono::Utc::now().to_rfc3339(),
        });
        fs::write(
            dir.join("module.json"),
            serde_json::to_string_pretty(&marker)?,
        )?;
        self.installed.insert(id.to_string());
        self.save_state()?;
        self.list_modules()
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| anyhow!("Failed to locate module '{id}' after install"))
    }

    pub fn uninstall_module(&mut self, id: &str) -> Result<()> {
        self.installed.remove(id);
        let dir = self.module_dir(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)
                .with_context(|| format!("Failed to clean module directory {:?}", dir))?;
        }
        self.save_state()?;
        Ok(())
    }

    pub fn list_modules(&self) -> Vec<ModuleDescriptor> {
        builtin_module_catalog()
            .into_iter()
            .map(|mut desc| {
                let inst = self.installed.contains(&desc.id);
                desc.install_state = if inst {
                    ModuleInstallState::Installed
                } else {
                    ModuleInstallState::NotInstalled
                };
                let dir = self.module_dir(&desc.id);
                desc.disk_bytes = if inst && dir.exists() {
                    dir_size_bytes(&dir)
                } else {
                    0
                };
                for asset in &mut desc.runtime_assets {
                    let asset_path = self.runtime_asset_path(&desc.id, &asset.filename);
                    asset.installed = asset_path.exists();
                }
                desc
            })
            .collect()
    }

    pub fn runtime_asset_path(&self, module_id: &str, filename: &str) -> PathBuf {
        self.module_dir(module_id).join("runtime").join(filename)
    }

    /// Explicitly downloads an external heavy runtime asset (Whisper GGML model, SDK, etc.) on demand.
    pub fn download_runtime_asset<F>(
        &self,
        module_id: &str,
        asset_id: &str,
        mut progress_cb: F,
    ) -> Result<PathBuf>
    where
        F: FnMut(u64, Option<u64>),
    {
        if !self.is_installed(module_id) {
            return Err(anyhow!("Install module '{module_id}' before downloading runtime assets"));
        }
        let catalog = builtin_module_catalog();
        let desc = catalog
            .iter()
            .find(|m| m.id == module_id)
            .ok_or_else(|| anyhow!("Unknown module '{module_id}'"))?;
        let asset = desc
            .runtime_assets
            .iter()
            .find(|a| a.id == asset_id)
            .ok_or_else(|| anyhow!("Unknown runtime asset '{asset_id}'"))?;
        if asset.download_url.trim().is_empty() {
            return Err(anyhow!(
                "Asset '{}' requires manual import into {:?}",
                asset.label,
                self.runtime_asset_path(module_id, &asset.filename)
            ));
        }
        self.download_url_to_asset(
            module_id,
            &asset.filename,
            &asset.download_url,
            asset.sha256.as_deref(),
            &mut progress_cb,
        )
    }

    pub fn is_allowed_asset_url(url: &str) -> bool {
        let low = url.trim().to_ascii_lowercase();
        low.starts_with("https://")
            || low.starts_with("http://127.0.0.1:")
            || low.starts_with("http://127.0.0.1/")
            || low.starts_with("http://localhost:")
            || low.starts_with("http://localhost/")
    }

    pub(crate) fn verify_sha256_constant_time(expected: &str, actual: &str) -> bool {
        let e = expected.trim().to_ascii_lowercase();
        let a = actual.trim().to_ascii_lowercase();
        if e.len() != 64 || a.len() != 64 {
            return false;
        }
        let mut diff = 0u8;
        for (&eb, &ab) in e.as_bytes().iter().zip(a.as_bytes().iter()) {
            diff |= eb ^ ab;
        }
        diff == 0
    }

    pub fn download_url_to_asset<F>(
        &self,
        module_id: &str,
        filename: &str,
        url: &str,
        expected_sha256: Option<&str>,
        progress_cb: &mut F,
    ) -> Result<PathBuf>
    where
        F: FnMut(u64, Option<u64>),
    {
        if !Self::is_allowed_asset_url(url) {
            return Err(anyhow!(
                "Blocked insecure asset URL '{url}' (HTTPS required)"
            ));
        }

        let dest = self.runtime_asset_path(module_id, filename);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let part_path = dest.with_extension("part");

        let response = ureq::get(url)
            .call()
            .map_err(|e| anyhow!("Failed downloading '{url}': {e}"))?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        let mut reader = response.into_body().into_reader();
        let mut out = File::create(&part_path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 32 * 1024];
        let mut downloaded = 0u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            downloaded += n as u64;
            progress_cb(downloaded, total);
        }
        out.flush()?;
        drop(out);

        if let Some(expected) = expected_sha256 {
            let actual = format!("{:x}", hasher.finalize());
            if !Self::verify_sha256_constant_time(expected, &actual) {
                let _ = fs::remove_file(&part_path);
                return Err(anyhow!(
                    "SHA-256 mismatch for '{}': expected {}, got {}",
                    filename,
                    expected,
                    actual
                ));
            }
        }

        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&part_path, &dest)?;
        Ok(dest)
    }

    fn save_state(&self) -> Result<()> {
        fs::create_dir_all(&self.root_dir)?;
        let state = RegistryStateFile {
            installed: self.installed.clone(),
        };
        let path = self.root_dir.join("registry.json");
        fs::write(path, serde_json::to_string_pretty(&state)?)?;
        Ok(())
    }
}

/// Renders a QR code matrix `(width, dark_modules_row_major)` for LAN pairing UIs.
pub fn qr_matrix(data: &str) -> Result<(usize, Vec<bool>)> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| anyhow!("QR generation error: {e}"))?;
    let w = code.width();
    let mut cells = Vec::with_capacity(w * w);
    for y in 0..w {
        for x in 0..w {
            cells.push(code[(x, y)] == qrcode::Color::Dark);
        }
    }
    Ok((w, cells))
}

/// Detects the primary outbound LAN IPv4 address without sending packets over the network.
pub fn detect_local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                let ip = local.ip().to_string();
                if !ip.starts_with("127.") {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Canonical catalog of all 18 Zero-Bloat On-Demand modules.
pub fn builtin_module_catalog() -> Vec<ModuleDescriptor> {
    vec![
        ModuleDescriptor {
            id: "mod.stream-deck".to_string(),
            name: "Extended Stream Deck & Multi-Keyboard".to_string(),
            category: ModuleCategory::Remote,
            summary: "Turn any phone/tablet/2nd screen (HTTP+WS+QR) or dedicated 2nd USB keyboard (Win32 Raw Input) into an instant macro deck.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.cast-device".to_string(),
            name: "Mobile Webcam & Cast Device (Wired USB & Wireless)".to_string(),
            category: ModuleCategory::Remote,
            summary: "Turn any phone into a wired USB (ADB reverse / scrcpy camera) or wireless Wi-Fi webcam/screen cast (QR or DroidCam/IP Webcam pull).".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![RuntimeAssetDescriptor {
                id: "scrcpy-tools".to_string(),
                label: "Android USB Mirroring Tools (scrcpy / adb)".to_string(),
                description: "Optional external tools placed under runtime/tools/ for wired Android USB mirroring.".to_string(),
                download_url: String::new(),
                filename: "scrcpy.exe".to_string(),
                approx_size: "~35 MB (optional)".to_string(),
                sha256: None,
                required: false,
                installed: false,
            }],
        },
        ModuleDescriptor {
            id: "mod.ai-seo".to_string(),
            name: "AI Stream SEO Generator (BYOK)".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Bring your own Gemini, OpenAI, DeepSeek, Claude, or OpenRouter API key to generate SEO titles, descriptions, tags & chapters.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.overlay-builder".to_string(),
            name: "19 Free Broadcast Overlay Studios + Editor".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Includes 19 free editable Broadcast Overlay Studios (Horor, Anti-Mainstream, Hero & Awal), live GPU widget editor, local HTML editor server, and optional AI prompt generator.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.live-chat-pro".to_string(),
            name: "Multi-Platform Live Chat & Custom UI".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Auto-fetch YouTube Live, Twitch IRC, and TikTok Bridge chats with custom chat themes, badges, word filters & canvas overlay.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.audio-enhance".to_string(),
            name: "Enhance Audio Pro FX".to_string(),
            category: ModuleCategory::MediaAudio,
            summary: "Adds 1-click Broadcast/Podcast voice presets, De-Esser, Sidechain Auto-Ducking, Noise Learn, and Pure Rust Voice Pitch FX.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.webcam-enhance".to_string(),
            name: "Enhance Webcam GPU Shader & Bokeh".to_string(),
            category: ModuleCategory::MediaAudio,
            summary: "GPU WGSL exposure, white-balance temperature/tint, skin smoothing, sharpening, cinematic LUT presets & portrait bokeh blur.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![RuntimeAssetDescriptor {
                id: "seg-onnx".to_string(),
                label: "Optional AI Segmentation Model (Selfie ONNX)".to_string(),
                description: "Optional segmentation weights if upgrading beyond built-in zero-download GPU bokeh blur.".to_string(),
                download_url: String::new(),
                filename: "selfie_segmentation.onnx".to_string(),
                approx_size: "~4 MB (optional)".to_string(),
                sha256: None,
                required: false,
                installed: false,
            }],
        },
        ModuleDescriptor {
            id: "mod.auto-subtitle".to_string(),
            name: "Auto Subtitle & Live Transcript (.srt/.vtt)".to_string(),
            category: ModuleCategory::MediaAudio,
            summary: "Real-time live captions (ID/EN/Auto) via Cloud STT API or on-demand local Whisper GGML model + automatic .srt/.vtt transcript export.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![
                RuntimeAssetDescriptor {
                    id: "whisper-tiny".to_string(),
                    label: "Whisper GGML Tiny (Multilingual + ID)".to_string(),
                    description: "Fast CPU offline speech recognition model downloaded only on request.".to_string(),
                    download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin".to_string(),
                    filename: "ggml-tiny.bin".to_string(),
                    approx_size: "~75 MB".to_string(),
                    sha256: Some("be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21".to_string()),
                    required: false,
                    installed: false,
                },
                RuntimeAssetDescriptor {
                    id: "whisper-base".to_string(),
                    label: "Whisper GGML Base (Higher Accuracy)".to_string(),
                    description: "Balanced offline multilingual accuracy downloaded only on request.".to_string(),
                    download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin".to_string(),
                    filename: "ggml-base.bin".to_string(),
                    approx_size: "~142 MB".to_string(),
                    sha256: Some("60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe".to_string()),
                    required: false,
                    installed: false,
                },
            ],
        },
        ModuleDescriptor {
            id: "mod.pngtuber".to_string(),
            name: "PNGTuber Reactive Avatar".to_string(),
            category: ModuleCategory::Vtuber,
            summary: "Pure Rust transparent PNG/WebP VTuber with mic lip-sync bounce, blink cycle, scream state & Deck expression hotkeys.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.vrm-vtuber".to_string(),
            name: "VRM 3D VTuber (VSeeFace / VMC Protocol)".to_string(),
            category: ModuleCategory::Vtuber,
            summary: "Lazy offscreen wgpu MToon 3D renderer for VRM/glTF avatars with Pure Rust VMC UDP (OSC port 39539) face/bone tracking & mic lip-sync.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.live2d-vtuber".to_string(),
            name: "Live2D VTuber (Hybrid VTube Studio + BYO-SDK)".to_string(),
            category: ModuleCategory::Vtuber,
            summary: "VTube Studio WebSocket hotkey/param bridge ready out-of-the-box + optional BYO Live2DCubismCore.dll native .model3.json loader.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![RuntimeAssetDescriptor {
                id: "cubism-core-dll".to_string(),
                label: "Live2DCubismCore.dll (Bring Your Own SDK)".to_string(),
                description: "Proprietary Live2D Cubism Core DLL (download from Live2D website and place here for native .moc3 probing).".to_string(),
                download_url: String::new(),
                filename: "Live2DCubismCore.dll".to_string(),
                approx_size: "~2 MB (user-supplied)".to_string(),
                sha256: None,
                required: false,
                installed: false,
            }],
        },
        ModuleDescriptor {
            id: "mod.clip-trimmer".to_string(),
            name: "Instant Clip Trimmer & 9:16 Exporter".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Trim Replay/MKV highlights (lossless `-c copy`) or crop to 1080x1920 9:16 TikTok/Shorts using bundled FFmpeg.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.soundboard-tts".to_string(),
            name: "Soundboard Pad & Offline SAPI TTS".to_string(),
            category: ModuleCategory::MediaAudio,
            summary: "Zero-download 48kHz stereo soundboard pads (Airhorn, Chime, Fanfare, custom MP3/WAV) + offline Windows SAPI speech synthesizer.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.auto-switcher".to_string(),
            name: "Auto Scene Switcher (Window Rules)".to_string(),
            category: ModuleCategory::Remote,
            summary: "Automatically switch KansoCast scenes when your foreground game or app window/process changes via Win32 tracking.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.virtual-camera".to_string(),
            name: "Virtual Camera Output (MJPEG + DShow Probe)".to_string(),
            category: ModuleCategory::MediaAudio,
            summary: "Stream live composited output over local MJPEG (zero driver install for Zoom/Discord browser/OBS/2nd PC) + DirectShow device probe.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.browser-source".to_string(),
            name: "Lightweight Browser Source (Edge/Chrome)".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Uses your installed Edge/Chrome (zero CEF download) or offline HTTP widget renderer to feed live web overlays into any scene.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.guest-collab".to_string(),
            name: "Remote Guest Collab & ASIO Probe".to_string(),
            category: ModuleCategory::Remote,
            summary: "Invite up to 4 remote co-hosts via browser QR link (`getUserMedia`) or LAN SRT pull + probe installed Windows ASIO audio interfaces.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
        ModuleDescriptor {
            id: "mod.kanso-island".to_string(),
            name: "Kanso Island & AI Co-Pilot (Dynamic Notch)".to_string(),
            category: ModuleCategory::CreatorAi,
            summary: "Floating Stream-Safe Dynamic Island ala Nusa dengan AI Co-Pilot (Offline + BYOK), kontrol cepat, timer BRB, & catatan streamer. Bisa di-ON/OFF kapan saja.".to_string(),
            install_state: ModuleInstallState::NotInstalled,
            disk_bytes: 0,
            runtime_assets: vec![],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn zero_bloat_install_uninstall_and_qr_code() {
        let root = std::env::temp_dir().join(format!("kanso_mod_test_{}", uuid::Uuid::new_v4()));
        let mut mgr = ModuleManager::open_at(root.clone());

        let initial = mgr.list_modules();
        assert_eq!(initial.len(), 18);
        assert!(initial
            .iter()
            .all(|m| m.install_state == ModuleInstallState::NotInstalled && m.disk_bytes == 0));

        let installed = mgr.install_module("mod.stream-deck").expect("install");
        assert_eq!(installed.install_state, ModuleInstallState::Installed);
        assert!(installed.disk_bytes > 0);
        assert!(mgr.is_installed("mod.stream-deck"));

        // Reopen from disk and confirm persistence.
        let mgr_reopened = ModuleManager::open_at(root.clone());
        assert!(mgr_reopened.is_installed("mod.stream-deck"));
        assert!(!mgr_reopened.is_installed("mod.pngtuber"));

        // QR code matrix sanity.
        let (w, cells) = qr_matrix("http://192.168.1.10:39200").expect("qr");
        assert!(w >= 21);
        assert_eq!(cells.len(), w * w);

        // Uninstall deletes module dir completely.
        mgr.uninstall_module("mod.stream-deck").expect("uninstall");
        assert!(!mgr.is_installed("mod.stream-deck"));
        assert!(!mgr.module_dir("mod.stream-deck").exists());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn streaming_asset_download_verifies_sha256_and_writes_atomically() {
        let root = std::env::temp_dir().join(format!("kanso_dl_test_{}", uuid::Uuid::new_v4()));
        let mut mgr = ModuleManager::open_at(root.clone());
        mgr.install_module("mod.auto-subtitle").expect("install");

        let payload = b"GGML_TEST_MODEL_BYTES_1234567890";
        let expected_sha = format!("{:x}", Sha256::digest(payload));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut req_buf = [0u8; 512];
                    let _ = stream.read(&mut req_buf);
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(payload);
                }
            }
        });

        let url = format!("http://127.0.0.1:{port}/model.bin");
        let mut ticks = 0u32;
        let path = mgr
            .download_url_to_asset(
                "mod.auto-subtitle",
                "test-model.bin",
                &url,
                Some(&expected_sha),
                &mut |_got, _total| ticks += 1,
            )
            .expect("valid download");
        assert!(path.exists());
        assert!(ticks >= 1);
        assert_eq!(fs::read(&path).unwrap(), payload);

        // Bad SHA fails cleanly and leaves no .part corruption.
        let bad = mgr.download_url_to_asset(
            "mod.auto-subtitle",
            "bad-model.bin",
            &url,
            Some("0000000000000000000000000000000000000000000000000000000000000000"),
            &mut |_, _| {},
        );
        assert!(bad.is_err());
        assert!(!mgr
            .runtime_asset_path("mod.auto-subtitle", "bad-model.bin")
            .exists());

        let _ = handle.join();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn catalog_downloadable_assets_have_https_and_sha256() {
        for m in builtin_module_catalog() {
            for asset in m.runtime_assets {
                if !asset.download_url.trim().is_empty() {
                    assert!(
                        asset.download_url.starts_with("https://"),
                        "Asset {} in {} must use https://",
                        asset.id,
                        m.id
                    );
                    let sha = asset
                        .sha256
                        .as_deref()
                        .unwrap_or_else(|| panic!("Asset {} missing SHA-256", asset.id));
                    assert_eq!(sha.len(), 64, "Asset {} SHA-256 length invalid", asset.id);
                    assert!(
                        sha.chars().all(|c| c.is_ascii_hexdigit()),
                        "Asset {} SHA-256 must be hex",
                        asset.id
                    );
                }
            }
        }
    }

    #[test]
    fn download_rejects_insecure_remote_http() {
        let root = std::env::temp_dir().join(format!("kanso_http_blk_{}", uuid::Uuid::new_v4()));
        let mgr = ModuleManager::open_at(root.clone());
        let err = mgr
            .download_url_to_asset(
                "mod.auto-subtitle",
                "ggml-tiny.bin",
                "http://example.com/model.bin",
                None,
                &mut |_, _| {},
            )
            .unwrap_err();
        assert!(err.to_string().contains("HTTPS required"));
        let _ = fs::remove_dir_all(root);
    }
}
