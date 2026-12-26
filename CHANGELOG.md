# Changelog

## [Unreleased] (`v2.3.1` Cross-Platform, Creator Features & CI Polish)

### New Capabilities & Beginner Toolkit
- **Cross-Platform macOS Apple Silicon (`arm64`):** Native ScreenCaptureKit display/window/system-audio capture, VideoToolbox hardware encoding (`h264_videotoolbox` / `hevc_videotoolbox`), Metal `wgpu` rendering, macOS Keychain secret storage, and `.app` + `.dmg` CI packaging with bundled static `ffmpeg`.
- **Auto Bitrate & Auto Stream Size (Live ON/OFF):** Added independent ON/OFF switches (`MatchCanvas`, `1080p`, `720p`, `540p`, `480p`) adjustable live during an active broadcast without tearing down ingest targets, paired with anti-reconnect hysteresis (`>= 12` clean windows) to prevent RTMP reconnect loops.
- **Mobile Phone as Webcam (Wired USB & Wireless Wi-Fi):** Added wired USB webcam support via `adb reverse` (`127.0.0.1` browser secure context) and Android 12+ `scrcpy --video-source=camera`, responsive mobile camera page (front/rear auto-mirror, live resolution/FPS switching), Wi-Fi QR & DroidCam/IP LAN pull, and 1-click PiP canvas layer insertion.
- **Beginner Streamer Toolkit & 20 Free Broadcast Overlays:** Added 15-second Pre-Flight Check, zero-alloc local 4-second Mic Loopback Test (isolated from stream/record tracks), 1-click Auto-Balance Audio + Echo Risk detection, 1-click 5-Scene Starter Packs (`Ctrl+Z` undo-safe), Local Donation Alert Wizard + test simulator (Saweria, Trakteer, Sociabuzz, Bagibagi, StreamElements), Post-Session Recap -> 9:16 Clip Trimmer handoff, and 20 editable Broadcast Overlay Studios (including **`Sakuga-20 — Anime Action & Manga Impact`**).
- **Sakuga Anime UI/UX Suite (Opsi D — Inspired by MIT `finktheartist/sakuga-vfx`):**
  - Added 2 new WCAG-verified Sakuga Anime themes (`Sakuga Paper` & `Sakuga Manga Ink`, 15 built-in themes total) with `SkinStyle::Sakuga` cel-shaded borders/offset shadows and an **ON/OFF** Pure Rust `sakuga_vfx` micro-FX engine (`ドン!`, `ズバァン!!`, `シュンッ!`, `バシッ!`, `キラッ!`, `カチッ!`).
  - Added **Overlay Studio #20 (`sakuga_anime_vfx_broadcast_studio.html` / `pack-sakuga-vfx`)** featuring transparent Browser Source mode (`?mode=overlay`), live 2D Canvas Yutapon debris cubes, Itano contrails, crescent slash stingers, and Paper/Ink customization.
  - Upgraded **Touch Stream Deck HP** HTML interface with switchable **Sakuga Paper / Manga Ink / Studio Dark** skins, toggleable Canvas VFX, and a 650ms *Hold-to-Confirm* safety guard on `GO LIVE`; added MIT attribution in `THIRD_PARTY_NOTICES.md`.
- **Kanso Island Assistant (`mod.kanso-island`):** Added optional ON/OFF dynamic notch / in-app creator co-pilot with Stream-Safe stealth capture exclusion, quick health fixes, checklist notes, timer, and offline/BYOK chat assistant.

### Performance Optimizations
- **Microsoft `mimalloc` Global Allocator (`purpleprotocol/mimalloc_rust`):** Reduces multi-threaded heap contention and RSS fragmentation across capture, GPU compositor, encoder, and GPUI threads.
- **Wait-Free Frame Handoff (`vorner/arc-swap`) & Zero-Clone Frame Clock:** Replaced mutex-locked frame/preview slots (`LatestFrameSlot`, preview buffers, and `last_raw_primary`/`portrait`) with wait-free `ArcSwapOption` and moved end-of-tick buffers instead of cloning full 1080p frames every tick.
- **SIMD Image Scaling & BT.709 NV12 (`Cykooz/fast_image_resize` + `awxkee/yuvutils-rs`):** Upgraded `SoftwareCompositor`, `downscale_rgba`, preview JPEG encoding, and CPU fallback `rgba_to_nv12_bt709` to runtime-dispatched AVX2/SSE4.1 SIMD kernels.
- **Lock-Free Real-Time Audio Queues (`agerasev/ringbuf`) & Sub-ms Pacing (`alexheretic/spin-sleep`):** Eliminated mutex locks and allocations inside WASAPI/CPAL audio capture and monitoring callbacks, and replaced coarse OS thread sleeps in the 60fps frame clock and 10ms audio mixer with sub-millisecond hybrid timing.
- **Release Profile (`[profile.release]`):** Enabled `opt-level = 3`, ThinLTO (`lto = "thin"`), `codegen-units = 1`, and symbol stripping.

### UI/UX, Packaging & CI Fixes
- Trimmed Windows/macOS distribution footprint (~78% smaller via Phosphor font subsetting, Essentials FFmpeg runtime without standalone `ffprobe`, and LZMA NSIS compression).
- Audited UI/UX and icons: added `with_tooltip` coverage to all 40/40 icon-only buttons, responsive viewport clamping for Pre-Flight/Recap modals, overflow truncation in narrow `320px–336px` panels, and `undo()`/`redo()` active/preview scene revalidation.
- Added `templates/broadcast-overlays/** linguist-vendored` to `.gitattributes`, upgraded GitHub Actions workflows to Node 24-native actions, stabilized macOS ARM64 runner CI, and untracked machine-local `.cargo/config.toml`.
- **Live Desktop E2E QA & Bug Fixes (`05f86c7`):**
  - Fixed `MicLoopbackState::default()` initializing `peak_db` to `0.0` instead of `DB_FLOOR` (`-60.0`), added `MicLoopbackOutcome` (`Idle`, `CompletedAudible`, `CompletedSilent`, `NoMicDetected`) with explicit Pre-Flight & Audio dock labels/toasts.
  - Fixed Command Palette click-to-open focus loss (`cx.stop_propagation()` on Top Bar search pill & Shortcuts modal button so clicks do not bubble to root `inputs.blur()`).
  - Aligned Onboarding modal (`v2.3 (GPUI)`) and Command Palette footer (`KansoCast v2.3`) version labels.
  - Verified **131/131** workspace tests passing with 0 compiler warnings plus live Windows desktop E2E testing across Pre-Flight Check, 5-Scene Starter Packs, Donation Alert simulator, Auto Bitrate/Size toggles, icon tooltips, Output popover, Mobile Webcam QR/USB dock, Stage Undo, and Command Palette.

## v2.3.0-beta.1 — First Public Beta Release (`KansoCast`)

### Highlights
- **Full Rebrand to KansoCast (`hayoguyshehe/kanso-cast`):** Clean Pure Rust identity, `kansocast.exe` binary, `.kansoplugin` / `.kansobackup` / `.kansotheme` formats, and MIT Open-Source documentation suite (`LICENSE`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`).
- **4-Tier Adaptive GPUI Interface:** Automatic responsive layout classification across `Ultrawide 21:9` (3-column + optional Dual Right Dock), `Portrait Vertikal`, `HalfScreen` (50% snap with merged `Adegan|Layar` deck & slide-over drawer), and `Standard` (`760×580` minimum window size) with automatic layout persistence (`%APPDATA%\KansoCast\layout_v2.json`).
- **Direct Canvas Manipulation & Multi-Window Popouts:** Interactive layer move/corner-resize overlay with `0% / 33.3% / 50% / 66.7% / 100%` magnetic snap guides, native detached **Live Feed Monitor 2** window, and aspect-locked **Program Projector** window.
- **UX Polish & Anti-Blunder Safety Guards:** Native hover tooltips with shortcut keycaps, 2-click armed guard (3.5s) on critical destructive actions (`Stop Live`, delete scene, delete layer) + inline `Urungkan (Ctrl+Z)` toast action, double-click audio fader unity (`100%`) reset, and `?`/`F1` Shortcuts Cheatsheet modal.
- **Security Hardening:** Windows DPAPI (`CryptProtectData`) encryption at rest for stream keys in `profile.json`, automatic secret redaction in `.kansobackup` and diagnostic bundles, random pairing tokens for LAN Stream Deck / Cast Device / Guest Collab endpoints, loopback-only (`127.0.0.1`) Virtual Camera binding, FFmpeg `stderr` key redaction, and HTTPS-enforced update checks.

### Verification
- Verified workspace test suite (`cargo test --workspace`) passing with zero compiler warnings before release packaging.
