<div align="center">

# KansoCast

### Zero-Bloat, 100% Pure Rust Live Streaming & Recording Studio

**Native GPUI + wgpu UI • Dual `16:9` + `9:16` Canvases • 15 WCAG Themes (incl. Sakuga Anime) • 20 Free Editable Overlay Studios • Zero Telemetry**

[![Latest Release](https://img.shields.io/github/v/release/hayoguyshehe/kanso-cast?include_prereleases&style=flat-square&color=22d3ee)](https://github.com/hayoguyshehe/kanso-cast/releases)
[![Website & Source Hub](https://img.shields.io/badge/Website%20%26%20Source%20Hub-Cloudflare%20Workers-c8143c?style=flat-square)](https://kansocast.ngodingbarengasik.workers.dev)
[![Release CI](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/release.yml/badge.svg)](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/release.yml)
[![Compatibility CI](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/ci-compat.yml/badge.svg)](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/ci-compat.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981?style=flat-square)](LICENSE)
[![Stack: Pure Rust GPUI + wgpu](https://img.shields.io/badge/Stack-Pure%20Rust%20%E2%80%A2%20GPUI%20%2B%20wgpu-f97316?style=flat-square)](Cargo.toml)
[![Platform: Windows x64 • macOS Apple Silicon](https://img.shields.io/badge/Platform-Windows%20x64%20%E2%80%A2%20macOS%20Apple%20Silicon-3b82f6?style=flat-square)](https://github.com/hayoguyshehe/kanso-cast/releases)
[![GitHub Discussions](https://img.shields.io/github/discussions/hayoguyshehe/kanso-cast?style=flat-square&color=a855f7)](https://github.com/hayoguyshehe/kanso-cast/discussions)
[![Good First Issues](https://img.shields.io/github/issues/hayoguyshehe/kanso-cast/good%20first%20issue?style=flat-square&color=7057ff&label=good%20first%20issues)](https://github.com/hayoguyshehe/kanso-cast/labels/good%20first%20issue)
[![Support on Trakteer](https://img.shields.io/badge/Trakteer-Support%20Creator-be1e2d?style=flat-square)](https://trakteer.id/ngodingbareng/gift)

[Live Website & Source Hub](https://kansocast.ngodingbarengasik.workers.dev) •
[Download Beta](#download--verify-windows-64-bit--macos-apple-silicon) •
[UI Showcase (12 Screens)](#visual-showcase-gallery-12-native-gpui-screens) •
[KansoCast vs OBS](#kansocast-vs-obs-studio-vs-streamlabs-desktop) •
[Performance](#key-capabilities--zero-lock-rust-performance) •
[Build from Source](#build-from-source-100-pure-rust) •
[Komunitas ID](#komunitas-kreator-anti-toxic-indonesia--global)

<br />

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/v23_01_ultrawide_2560x1080.png" alt="KansoCast Ultrawide 2560x1080 Obsidian Craft Studio" />
      <br /><sub><strong>Obsidian Craft</strong> — Ultrawide 21:9 3-Column + Dual Right Dock</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/v23_07_sakuga_paper_vfx_1380x860.png" alt="KansoCast Sakuga Paper Anime Skin with Pure Rust Sakuga VFX" />
      <br /><sub><strong>Sakuga Paper (Anime)</strong> — Cel-Shaded UI + Corner Action Stamp (<code>ズバァン!!</code>)</sub>
    </td>
  </tr>
</table>

</div>

---

Named after the Japanese aesthetic principle *Kanso* (簡素 — clarity, simplicity, elimination of clutter), **KansoCast** is a free, open-source live streaming & screen recording studio **inspired by [OBS Studio](https://obsproject.com/)** (and creator workflows popularized by Streamlabs), built from scratch in **100% Pure Rust** with zero telemetry, zero ads, and zero paywalls.

## What is KansoCast?

**KansoCast** is a native desktop **live streaming software and screen recorder** inspired by **OBS Studio** and built cleanly from the ground up in **100% Pure Rust** using hardware-accelerated **GPUI** and **wgpu** shaders (DX12/Vulkan on Windows, Metal + ScreenCaptureKit + VideoToolbox on macOS Apple Silicon) rather than Qt or an Electron browser wrapper. It pairs OBS-style multi-layer scene compositing with simultaneous **16:9 Landscape + 9:16 Portrait** canvas output, built-in **RNNoise** audio denoising, **15 WCAG-verified UI skins** (including **Sakuga Paper** & **Sakuga Manga Ink** with optional corner Manga Action Stamps and full HTML5 Canvas 2D Sakuga VFX inside Broadcast Overlay #20 & Touch Stream Deck), and **18 zero-bloat opt-in creator modules** (Kanso Island Assistant, PNGTuber, VRM 3D VTuber, Live2D bridge, Unified Live Chat, Auto Subtitles, Mobile Webcam Wired/Wireless & Cast, Touch Stream Deck), plus a 15-second beginner Pre-Flight Check and ON/OFF Auto Bitrate + Auto Stream Size that consume zero disk or RAM unless explicitly enabled. Stream keys are encrypted locally at rest (**Windows DPAPI** `CryptProtectData` on Windows, **macOS Keychain** on Apple Silicon), and all features remain 100% free under the **MIT License**.

---

## Visual Showcase Gallery (12 Native GPUI Screens)

### 1. Flagship Workspaces & Sakuga Anime Skins

| Ultrawide 21:9 (`2560×1080`) — 3-Column + Dual Dock | Standard Desktop (`1380×860`) — Direct Canvas Edit & 1/3 Snap |
|---|---|
| ![KansoCast Ultrawide 2560x1080](docs/screenshots/v23_01_ultrawide_2560x1080.png) | ![KansoCast Canvas Edit 1380x860](docs/screenshots/v23_05_standard_1380x860_canvas_edit.png) |

| `Sakuga Paper (Anime)` — Clean Canvas + Corner Action Stamp (`ズバァン!!`) | `Sakuga Manga Ink` — 15-Theme 60:30:10 Picker & Calm Default (`OFF`) |
|---|---|
| ![KansoCast Sakuga Paper VFX 1380x860](docs/screenshots/v23_07_sakuga_paper_vfx_1380x860.png) | ![KansoCast Sakuga Manga Ink Theme Picker 1380x860](docs/screenshots/v23_08_sakuga_manga_ink_theme_menu_1380x860.png) |

### 2. Beginner Toolkit, 20 Overlay Studios, Mobile Webcam & `Ctrl+K`

| 15-Second Pre-Flight Check, Mic Loopback & Auto-Balance | 20 Free Broadcast Overlay Studios (incl. `Sakuga-20`) |
|---|---|
| ![KansoCast Beginner Pre-Flight Check 1380x860](docs/screenshots/v23_09_preflight_beginner_toolkit_1380x860.png) | ![KansoCast 20 Free Overlay Studios 1380x860](docs/screenshots/v23_10_overlay_gallery_20_templates_1380x860.png) |

| Mobile Webcam (Wired USB ADB / `scrcpy` + Wi-Fi QR) | `Ctrl+K` Command Palette + Live Auto Bitrate/Size Controls |
|---|---|
| ![KansoCast Mobile Webcam Wired Wireless QR 1380x860](docs/screenshots/v23_11_mobile_webcam_qr_usb_1380x860.png) | ![KansoCast Command Palette Ctrl+K 1380x860](docs/screenshots/v23_12_command_palette_ctrl_k_1380x860.png) |

### 3. Responsive Multi-Screen, Half-Snap & Monitor-2 Popouts

| Vertical Monitor (`1080×1920`) On-Air | Laptop (`1280×720`) `Field Console` On-Air |
|---|---|
| ![KansoCast Portrait 1080x1920](docs/screenshots/v23_02_portrait_1080x1920.png) | ![KansoCast Laptop 1280x720 On-Air](docs/screenshots/v23_04_laptop_1280x720_onair.png) |

| Half-Screen Windows Snap (`960×1040`) Merged Deck | Detached Monitor-2 Live Feed Popout (`420×760`) |
|---|---|
| ![KansoCast Half-Screen 960x1040](docs/screenshots/v23_03_halfscreen_960x1040.png) | ![KansoCast Live Feed Popout 420x760](docs/screenshots/v23_06_popout_live_feed_420x760.png) |

---

## KansoCast vs OBS Studio vs Streamlabs Desktop

| Feature / Criteria | **KansoCast (Pure Rust)** | **OBS Studio** | **Streamlabs Desktop** |
|---|---|---|---|
| **UI & Compositor Stack** | **100% Pure Rust (`GPUI` + `wgpu`)** | C++ / Qt | Electron / Chromium + libobs |
| **License & Pricing** | **100% Free & Open Source (`MIT`)** — zero paywalls | **100% Free & Open Source (`GPLv2`)** | Freemium (*Ultra* paid subscription for key features) |
| **Dual 16:9 + 9:16 Output** | **Built-in** simultaneous Landscape + Portrait canvas | Requires third-party plugin (Aitum Vertical, etc.) | Built-in Dual Output (higher tiers / subscriptions) |
| **Creator Tools (VTuber, Chat, Stream Deck, Overlays)** | **18 Zero-Bloat Opt-In Modules** (zero footprint until enabled) | Via external apps & community plugins | Heavily bundled (cloud-connected) |
| **Telemetry & Account Login** | **Zero telemetry, zero ads, no account login** | Zero telemetry, no account required | Account sign-in & cloud services |
| **Stream Key Storage Security** | **Encrypted at rest via Windows DPAPI / macOS Keychain** | Plaintext JSON in local profile files | Cloud-synced / account-backed |
| **Plugin Extensibility** | Hot-reloading **Rhai** scripts + fuel-metered **WASM** (`.kansoplugin`) | Native C/C++ DLLs, Lua, Python | Limited app store ecosystem |
| **Platform Availability** | **Windows 10/11 x64 & macOS Apple Silicon (`.dmg`)** (Linux Phase 4 on [roadmap](https://github.com/hayoguyshehe/kanso-cast/issues/5)) | Mature Windows, macOS, Linux | Windows & macOS |

---

## Key Capabilities & Zero-Lock Rust Performance

- **GPU Compositor & Hardware Encoders (`wgpu` + `ffmpeg`):**
  - Multi-layer GPU scene composition with Chroma Key, Privacy Blur, Webcam Enhancement, LUTs, rounded corners, crop, flip/rotate, and Studio Mode transitions (`Cut`, `Fade`, `Slide`, `MoveMorph`).
  - Simultaneous **16:9 Landscape + 9:16 Portrait** rendering/output, Lossless MKV -> MP4 remux, RAM Replay Buffer, **NVIDIA NVENC** / **AMD AMF** / **Intel QSV** auto-detection, plus **`x264` CPU fallback** (also tested cleanly on headless Windows CI).
- **Zero-Lock Real-Time Pipeline (Open-Source Rust Crates):**
  - Global **`mimalloc`** allocator (`purpleprotocol/mimalloc_rust`) to cut multi-threaded allocation contention across capture, GPU compositor, encoder, and UI threads.
  - Wait-free **`arc-swap`** frame & preview slot handoff (`vorner/arc-swap`) with zero-clone end-of-tick buffer moves.
  - Lock-free SPSC **`ringbuf`** audio capture & monitoring queues (`agerasev/ringbuf`) and sub-millisecond **`spin_sleep`** frame/mixer pacing (`alexheretic/spin-sleep`).
  - **Measured Release Benchmarks (`1920×1080`, `--release`):**
    - **`yuv`** SIMD BT.709 NV12 conversion (`awxkee/yuvutils-rs`): **1.303 ms/frame** vs **15.276 ms/frame** scalar (**11.72× faster**).
    - **`fast_image_resize`** Bilinear SIMD preview downscaling (`Cykooz/fast_image_resize`): **2.263 ms/frame** anti-aliased `1080p -> 540p` scaling.
- **Audio Engine + RNNoise AI Denoise:**
  - Low-latency mixer with horizontal 25-segment LED VU meters & faders (double-click any fader to reset to 100% Unity), per-channel DSP (**RNNoise**, Gate, Compressor, De-esser, Limiter), 6-track VOD separation, Per-App WASAPI Process Loopback capture, and global hotkeys.
- **4-Tier Responsive GPUI Layout + 15 WCAG Themes & Optional Sakuga Anime UI/UX:**
  - Adapts automatically across **Ultrawide (21:9)**, **Standard (16:9 / 16:10)**, **Half-Screen 50% Windows Snap (`960×1040` / `760×580` min)**, and **Vertical Portrait (`1080×1920`)** with persistent splitter sizing (`layout_v2.json`).
  - Choose across 15 WCAG-verified skins (`Craft`, `Console`, `Anime`, `Sakuga`, `Retro`, `Neo-Brutalism`) including **`Sakuga Paper`** & **`Sakuga Manga Ink`** inspired by MIT-licensed `sakuga-vfx`, with a clean studio canvas by default (`OFF`), an optional bottom-right Manga Action Stamp (`ドン!`, `ズバァン!!`, `シュンッ!`, `キラッ!`), and full HTML5 Canvas 2D explosion/particle VFX inside **Broadcast Overlay #20** & **Touch Stream Deck**.
  - Direct canvas layer drag/resize with magnetic alignment snap guides (`0% / 33.3% / 50% / 66.7% / 100%`), 2-click armed destructive safety guards, `Ctrl+K` Command Palette, native shortcuts modal (`?` / `F1`), and detached **Live Feed** + **Program Projector** popout windows.
- **Live Adaptive Streaming & Beginner Streamer Toolkit:**
  - Independent live **ON/OFF Auto Bitrate** + **ON/OFF Auto Stream Size** (`MatchCanvas`, `1080p`, `720p`, `540p`, `480p`) toggleable mid-stream without stopping broadcast, with anti-reconnect hysteresis (`>= 12` clean windows) to prevent RTMP spam drops.
  - **15-Second Pre-Flight Check**, zero-alloc local **4-second Mic Loopback Test** with explicit `MicLoopbackOutcome` diagnostics (measured dB peak, silent `-60 dB` warning, or no-mic alert — isolated from live stream/record tracks), **1-Click Auto-Balance Audio + Echo Warning**, **1-Click 5-Scene Starter Packs** (`Ctrl+Z` undo-safe), **Local Donation Alert Wizard** (Saweria, Trakteer, Sociabuzz, Bagibagi, StreamElements + test chime simulator), and **Post-Session Recap -> 9:16 Clip Trimmer**.
- **18 Zero-Bloat Opt-In Modules, Kanso Island & Sandboxed Plugins:**
  - Features install and run **only when you use them**: **Kanso Island Assistant** (ON/OFF dynamic notch / in-app co-pilot with Stream-Safe stealth), **Mobile Phone as Webcam** (Wired USB `adb reverse` strictly over `127.0.0.1` loopback / Android `scrcpy --video-source=camera` + Wireless Wi-Fi QR local LAN server & DroidCam/IP LAN pull, 1-click PiP — note Wireless Wi-Fi triggers a standard Windows Firewall prompt on first enable), PNGTuber, Live2D (VTube Studio + native model probe), VRM 3D VTuber (`wgpu` MToon + VMC/OSC), Auto Subtitle, AI SEO Assistant (BYOK), Unified Live Chat Pro (YouTube/Twitch/TikTok), **Extended Touch Stream Deck** (mobile browser QR with **Sakuga Paper / Manga Ink / Studio Dark** modes, optional Canvas VFX, and 650ms *Hold-to-Confirm* `GO LIVE` safety lock + secondary HID keyboard), Multi-Guest Collab, Virtual Camera, Clip Trimmer, Soundboard + TTS, Auto Scene Switcher, and **20 Free Editable Broadcast Overlay Studios** (including **`Sakuga-20 — Anime Action & Manga Impact HUD`** — Horor, Anti-Mainstream, Hero & Awal, editable both in HTML Studios and natively in-app).
  - Extensible via hot-reloading **Rhai** scripts and fuel-metered **WebAssembly (`.kansoplugin`)** plugins — see [PLUGIN_SDK.md](PLUGIN_SDK.md).
- **Security-First Design ([SECURITY.md](SECURITY.md) & [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)):**
  - Stream keys encrypted at rest via **Windows DPAPI** (`CryptProtectData`) & **macOS Keychain**, automatically scrubbed when exporting `.kansobackup` or diagnostic ZIP archives.
  - Randomized per-session **LAN pairing tokens** embedded in QR URLs for Stream Deck, Cast Device, and Guest Collab (`401 Unauthorized` without valid token); Virtual Camera and Wired USB ADB bind strictly to `127.0.0.1`.
  - Automated RTMP/RTMPS/SRT secret redaction in FFmpeg error logs and HTTPS-enforced release update checks.
  - **Code Signing Policy:** Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) (see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)).

---

## Frequently Asked Questions (FAQ)

<details>
<summary><strong>1. Is KansoCast really 100% free with no paywalls or subscriptions?</strong></summary>

Yes. KansoCast is licensed under the permissive **MIT License** ([LICENSE](LICENSE)). Dual 16:9 + 9:16 output, multistreaming, RNNoise AI denoise, Replay Buffer, VTuber/PNGTuber modules, 20 Broadcast Overlay Studios, and plugin support are all built in for **$0**—no "Pro/Ultra" tier exists.

</details>

<details>
<summary><strong>2. How is KansoCast different from OBS Studio and Streamlabs Desktop?</strong></summary>

Unlike Streamlabs Desktop (which bundles Chromium/Electron and puts features like multistream behind paid tiers), KansoCast runs natively in **Pure Rust (`GPUI` + `wgpu`)** with zero telemetry and zero account login. Unlike vanilla OBS Studio (where vertical output, chat overlay, or VTuber/Stream Deck tools require stacking separate third-party plugins and external programs), KansoCast includes **18 optional modules** (plus **Auto Bitrate + Auto Stream Size ON/OFF**, **Wired USB & Wireless Wi-Fi Mobile Webcam**, and **15-Second Pre-Flight Check with Local Mic Loopback**) that stay completely unloaded (`0 bytes` used) unless you turn them on.

</details>

<details>
<summary><strong>3. Does KansoCast work on AMD Radeon, Intel Arc/QuickSync, or low-spec laptops without NVIDIA?</strong></summary>

Yes. KansoCast automatically probes **NVIDIA NVENC**, **AMD AMF**, **Intel QSV**, and **CPU `x264`** fallback (`probe_encoders`) plus WARP software fallback when no dedicated GPU is present. Help us expand verified presets by submitting a 2-minute [Hardware Test Report](https://github.com/hayoguyshehe/kanso-cast/issues/new?template=hardware_test_report.yml).

</details>

<details>
<summary><strong>4. Why does Windows SmartScreen warn on the first beta download, and is it safe?</strong></summary>

Early `v2.3.x` beta binaries are unsigned while our open-source code signing application with **SignPath Foundation** is under review ([CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)). All beta releases are open source, include verifiable `SHA256SUMS.txt` hashes, collect **zero telemetry**, encrypt stream keys locally via Windows DPAPI, and can also be compiled directly from source in one command.

</details>

<details>
<summary><strong>5. Will the 18 creator modules (VRM 3D, Live Chat, Subtitles, Stream Deck) slow down my PC if I only want basic recording?</strong></summary>

No. KansoCast follows a strict **Zero-Bloat Opt-In** architecture (`ModuleManager`): unused modules do not download runtimes, allocate GPU/RAM buffers, or spawn background servers until you explicitly click **Install / Enable** inside the Modular Add-ons panel.

</details>

<details>
<summary><strong>6. Can users build and share their own plugins and UI themes?</strong></summary>

Yes. Creators and developers can author hot-reloading **Rhai** scripts, sandboxed fuel-metered **WebAssembly (`.kansoplugin`)** overlays, and WCAG-checked **`.kansotheme`** skins. Check [PLUGIN_SDK.md](PLUGIN_SDK.md) and our starter [`good first issue`](https://github.com/hayoguyshehe/kanso-cast/labels/good%20first%20issue) tickets.

</details>

<details>
<summary><strong>7. How can I join the Public Beta or help KansoCast grow?</strong></summary>

Download the latest release, test it on your PC/GPU, and open a [Hardware Test Report](https://github.com/hayoguyshehe/kanso-cast/issues/new?template=hardware_test_report.yml) or introduce your setup in [GitHub Discussions](https://github.com/hayoguyshehe/kanso-cast/discussions). Contributors can also pick any open [`good first issue`](https://github.com/hayoguyshehe/kanso-cast/labels/good%20first%20issue) or [track our Public Roadmap](https://github.com/hayoguyshehe/kanso-cast/labels/roadmap).

</details>

---

## Public Roadmap & How to Contribute

We track active development publicly via GitHub Issues & Milestones so both creators and Rust developers can see exactly what is shipping next:

- **[Active Roadmap Issues](https://github.com/hayoguyshehe/kanso-cast/labels/roadmap)** — v2.3.x Public Beta stabilization, SignPath Foundation signing, and v2.4 Linux/macOS capture crates.
- **[Good First Issues](https://github.com/hayoguyshehe/kanso-cast/labels/good%20first%20issue)** — Add `.kansotheme` UI skins, Rhai/WASM `.kansoplugin` starter plugins, or CI/docs improvements.
- **[Hardware Testing Needed (`AMD AMF` / `Intel QSV` / `iGPU`)](https://github.com/hayoguyshehe/kanso-cast/labels/hardware-testing)** — Run `kansocast.exe` on non-NVIDIA GPUs or low-spec laptops and share your results.
- **[Milestones](https://github.com/hayoguyshehe/kanso-cast/milestones)** — Clear release goals for `v2.3.x` and `v2.4`.

---

## Download & Verify (Windows 64-bit & macOS Apple Silicon)

### Windows 10/11 (x64 Public Beta)

1. Download **`KansoCast-v2.3.0-win64-portable.zip`** (or the CI installer) from [**GitHub Releases**](https://github.com/hayoguyshehe/kanso-cast/releases) / [Actions artifacts](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/release.yml).
2. Verify file integrity in PowerShell against **`SHA256SUMS.txt`**:
   ```powershell
   Get-FileHash .\KansoCast-v2.3.0-win64-portable.zip -Algorithm SHA256
   ```
3. Extract anywhere and launch **`kansocast.exe`**.

> [!NOTE]
> **Windows SmartScreen Notice (Early Beta) & SignPath Code Signing:** Early beta binaries are unsigned while SignPath Foundation open-source code signing onboarding is being finalized (see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md)). Windows may show *"Windows protected your PC"*. You can click *More info -> Run anyway*, verify the `SHA256SUMS.txt` digest, or compile `kansocast.exe` yourself from source in 1 command below!

### macOS Apple Silicon (`arm64` — macOS 13+)

1. Download **`KansoCast-v2.3.0-macos-arm64.dmg`** (`kansocast-macos-arm64` artifact on [**Release CI**](https://github.com/hayoguyshehe/kanso-cast/actions/workflows/release.yml) or [**GitHub Releases**](https://github.com/hayoguyshehe/kanso-cast/releases)), which bundles `KansoCast.app`, ScreenCaptureKit + VideoToolbox + Metal native backends, and zero-dependency static `ffmpeg` (`ffprobe` is omitted from end-user bundles to keep downloads lightweight).
2. Verify file integrity in Terminal against **`SHA256SUMS-macos-arm64.txt`**:
   ```bash
   shasum -a 256 ./KansoCast-v2.3.0-macos-arm64.dmg
   ```
3. Open the `.dmg`, drag **`KansoCast.app`** into **Applications**, and grant Screen & System Audio Recording / Camera / Microphone permissions when prompted.
   - *Ad-hoc beta Gatekeeper note:* Early beta builds are ad-hoc signed before Apple Developer ID notarization is configured. If macOS says the developer cannot be verified, open **System Settings -> Privacy & Security -> Open Anyway**, or run:
     ```bash
     xattr -cr /Applications/KansoCast.app
     ```

---

## Build From Source (100% Pure Rust)

### Windows 10/11 (x64)

Requirements: Rust stable toolchain, Windows 10/11 SDK + MSVC Build Tools, and `ffmpeg.exe` on `PATH` (or `$env:KANSO_FFMPEG_PATH`).

```powershell
git clone https://github.com/hayoguyshehe/kanso-cast.git
cd kanso-cast
. .\scripts\env.ps1
cargo test --workspace -- --test-threads=1
cargo run --release -p kansocast
```

> [!TIP]
> Running `. .\scripts\env.ps1` (or opening Visual Studio **x64 Native Tools Command Prompt / `vcvars64.bat`** if Build Tools live in another folder) puts `cl.exe` on `PATH` for `vswhom-sys`. Currently **131/131** workspace tests pass with **0 compiler warnings**.

### macOS Apple Silicon (`arm64`)

Requirements: Rust stable toolchain, Xcode Command Line Tools, and macOS 13+. `scripts/package-macos.sh` automatically fetches SHA-256-verified static `ffmpeg` (`9.1`, omitting `ffprobe` from end-user `.app`/`.dmg` bundles to keep downloads lightweight) and produces `dist/KansoCast.app` + `dist/KansoCast-v2.3.0-macos-arm64.dmg`:

```bash
git clone https://github.com/hayoguyshehe/kanso-cast.git
cd kanso-cast
bash scripts/package-macos.sh
```

---

## Komunitas Kreator Anti-Toxic (Indonesia & Global)

Mencari **aplikasi live streaming & screen recorder ringan gratis alternatif OBS / Streamlabs** yang tidak memaksa *upgrade berbayar* dan ramah untuk PC kentang? KansoCast dibuat agar sesama streamer bisa saling bantu meningkatkan kualitas siaran secara **100% gratis tanpa paywall**:
- Punya laptop/PC spek menengah, GPU AMD, Intel QSV, atau NVIDIA dan ingin ikut uji coba beta? Kirim laporan singkat lewat [Hardware Test Report](https://github.com/hayoguyshehe/kanso-cast/issues/new?template=hardware_test_report.yml) atau bergabung di [**GitHub Discussions**](https://github.com/hayoguyshehe/kanso-cast/discussions) untuk saling berbagi preset, setting bitrate, dan tips audio tanpa drama.
- Silakan baca [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) dan [CONTRIBUTING.md](CONTRIBUTING.md).

---

## License & Voluntary Support

- **License:** [MIT License](LICENSE) — free forever for personal, creator, and community use. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for Rust crates, Sakuga UI/VFX inspiration, and FFmpeg runtime notices.
- **Inspiration & Acknowledgments:** KansoCast is **inspired by [OBS Studio](https://obsproject.com/)** and its pioneering open-source scene/source broadcasting architecture, with optional Sakuga anime micro-interaction themes & effects inspired by [`finktheartist/sakuga-vfx`](https://github.com/finktheartist/sakuga-vfx) (MIT). KansoCast is written independently in Pure Rust and is not affiliated with, sponsored by, or endorsed by the OBS Project.
- **Support Development (100% Optional):** KansoCast never locks features behind subscriptions or paywalls. If this tool helps your stream, starring the repository or leaving voluntary community support via [**Trakteer**](https://trakteer.id/ngodingbareng/gift) / **GitHub Sponsors** (`.github/FUNDING.yml`) helps fund hardware and cross-OS testing.
