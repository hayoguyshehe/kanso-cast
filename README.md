# KansoCast

**Zero-bloat, 100% Pure Rust live streaming & recording studio for Windows (with native GPU UI powered by GPUI + wgpu).**

Named after the Japanese aesthetic principle *Kanso* (簡素 — clarity, simplicity, elimination of clutter), **KansoCast** brings OBS-grade compositor control and Streamlabs-style creator workflows together in one fast, free, open-source binary — **no paywalls, no ads, no telemetry, and no bloated Electron runtime**.

---

## Gallery (Native GPUI v2.3 UI)

| Ultrawide 21:9 (3-Column + Dual Dock) | Standard Desktop (Direct Canvas Edit & 1/3 Snap) |
|---|---|
| ![KansoCast Ultrawide 2560x1080](docs/screenshots/v23_01_ultrawide_2560x1080.png) | ![KansoCast Canvas Edit 1380x860](docs/screenshots/v23_05_standard_1380x860_canvas_edit.png) |

| Vertical Monitor (`1080×1920`) | Detached Monitor-2 Live Feed Popout (`420×760`) |
|---|---|
| ![KansoCast Portrait 1080x1920](docs/screenshots/v23_02_portrait_1080x1920.png) | ![KansoCast Live Feed Popout 420x760](docs/screenshots/v23_06_popout_live_feed_420x760.png) |

---

## Key Capabilities

- **GPU Compositor & Hardware Encoders (`wgpu` + `ffmpeg`):**
  - Multi-layer GPU scene composition with Chroma Key, Privacy Blur, Webcam Enhancement, LUTs, rounded corners, crop, flip/rotate, and Studio Mode transitions (`Cut`, `Fade`, `Slide`, `MoveMorph`).
  - Simultaneous **16:9 Landscape + 9:16 Portrait** rendering/output, Lossless MKV -> MP4 remux, RAM Replay Buffer, NVIDIA NVENC / AMD AMF / Intel QSV auto-detection, and `x264` CPU fallback.
- **Zero-Lock Real-Time Pipeline (Pure Rust Optimizations):**
  - `mimalloc` global allocator, wait-free `arc-swap` capture/preview handoff, SIMD (`AVX2`/`SSE4.1`) preview downscale (`fast_image_resize`) and BT.709 NV12 conversion (`yuv`), lock-free SPSC `ringbuf` audio queues, and sub-millisecond `spin_sleep` frame/audio clock pacing.
- **Audio Engine + RNNoise AI Denoise:**
  - Low-latency mixer with horizontal 25-segment faders (double-click any fader to reset to 100% Unity), per-channel DSP (RNNoise, Gate, Compressor, De-esser, Limiter), 6-track VOD separation, Per-App Audio Capture, and global hotkeys.
- **4-Tier Responsive GPUI Layout + Multi-Monitor Popouts:**
  - Adapts automatically across **Ultrawide (21:9)**, **Standard (16:9 / 16:10)**, **Half-Screen 50% Windows Snap (`960×1040` / `760×580` min)**, and **Vertical Portrait (`1080×1920`)** with persistent splitter sizing (`layout_v2.json`).
  - Direct canvas layer drag/resize with magnetic alignment snap guides (`0% / 33.3% / 50% / 66.7% / 100%`), 2-click armed destructive safety guards, `Ctrl+K` Command Palette, native shortcuts modal (`?` / `F1`), and detached **Live Feed** + **Program Projector** popout windows.
- **17 Zero-Bloat Opt-In Modules & Sandboxed Plugins:**
  - Features install/run **only when you use them**: PNGTuber, Live2D (VTube Studio + native model probe), VRM 3D VTuber (`wgpu` MToon + VMC/OSC), Auto Subtitle, AI SEO Assistant (BYOK), Unified Live Chat Pro (YouTube/Twitch/TikTok), Wireless/USB Phone Cast, Extended Touch Stream Deck (browser QR + secondary HID keyboard), Multi-Guest Collab, Virtual Camera, Clip Trimmer, Soundboard + TTS, Auto Scene Switcher, and Overlay Builder.
  - Extensible via hot-reloading **Rhai** scripts and fuel-metered **WebAssembly (`.kansoplugin`)** plugins — see [PLUGIN_SDK.md](PLUGIN_SDK.md).
- **Security-First Design ([SECURITY.md](SECURITY.md) & [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)):**
  - Stream keys encrypted at rest via **Windows DPAPI** (`CryptProtectData`), automatically scrubbed when exporting `.kansobackup` or diagnostics archives.
  - Randomized per-session **LAN pairing tokens** embedded in QR URLs for Stream Deck, Cast Device, and Guest Collab (`401 Unauthorized` without valid token); Virtual Camera binds strictly to `127.0.0.1`.
  - Automated RTMP/RTMPS/SRT secret redaction in FFmpeg error logs and HTTPS-enforced release update checks.
  - **Code Signing Policy:** Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) (see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)).

---

## Download & Verify (Windows 64-bit Public Beta)

1. Download **`KansoCast-v2.3.0-win64-portable.zip`** (or the CI installer) from [**GitHub Releases**](https://github.com/hayoguyshehe/kanso-cast/releases).
2. Verify file integrity in PowerShell against **`SHA256SUMS.txt`**:
   ```powershell
   Get-FileHash .\KansoCast-v2.3.0-win64-portable.zip -Algorithm SHA256
   ```
3. Extract anywhere and launch **`kansocast.exe`**.

> [!NOTE]
> **Windows SmartScreen Notice (Early Beta) & SignPath Code Signing:** Early beta binaries are unsigned while SignPath Foundation open-source code signing onboarding is being finalized (see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)). Windows may show *"Windows protected your PC"*. You can click *More info -> Run anyway*, verify the `SHA256SUMS.txt` digest, or compile `kansocast.exe` yourself from source in 1 command below!

---

## Build From Source (100% Pure Rust)

Requirements: Rust stable toolchain, Windows 10/11 SDK + MSVC Build Tools, and `ffmpeg.exe` on `PATH` (or `$env:KANSO_FFMPEG_PATH`).

```powershell
git clone https://github.com/hayoguyshehe/kanso-cast.git
cd kanso-cast
. .\scripts\env.ps1
cargo test --workspace -- --test-threads=1
cargo run --release -p kansocast
```

---

## Komunitas Kreator Anti-Toxic (Indonesia & Global)

KansoCast dibuat agar sesama streamer bisa saling bantu meningkatkan kualitas siaran secara **100% gratis tanpa paywall**:
- Punya PC kentang / GPU AMD / Intel QSV / NVIDIA atau butuh preset OBS-style & plugin lokal? Bergabunglah di [**GitHub Discussions**](https://github.com/hayoguyshehe/kanso-cast/discussions) untuk saling berbagi preset, uji coba beta, dan tips audio/bitrate tanpa drama atau saling merendahkan spec PC.
- Silakan baca [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) dan [CONTRIBUTING.md](CONTRIBUTING.md).

---

## License & Voluntary Support

- **License:** [MIT License](LICENSE) — free forever for personal, creator, and community use. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for Rust crates & FFmpeg runtime notices.
- **Support Development (100% Optional):** KansoCast never locks features behind subscriptions or paywalls. If this tool helps your stream, voluntary community support via **GitHub Sponsors** (see `.github/FUNDING.yml`) helps fund hardware/cross-OS testing.
