# KansoCast — Implementation Plan Menuju Public Launch v1.2

Dokumen ini merangkum roadmap pengembangan **KansoCast v1.2.0** (`100% Pure Rust`: `eframe` + `egui` + `wgpu` + WGC + WASAPI + RNNoise + NVENC + Rhai/WASM Plugin Sandbox + Zero-Bloat On-Demand Modules) hingga rilis **v1.2.0**.

---

## Ringkasan Fase

| Fase | Nama Milestone | Status | Fokus Utama |
| :--- | :--- | :--- | :--- |
| **Fase 1** | Pure Rust Core & Plugin Sandbox | **SELESAI** | WGC capture, WASAPI mixer, NVENC MKV/MP4 recorder, `eframe`/`wgpu` UI, Rhai plugin host (`stream-alerts`, `live-hud`, `multi-chat`) |
| **Fase 2** | GPU Multi-Source Canvas & Dual Output | **SELESAI** | `wgpu` shader compositor, Webcam/Image/Text/Gradient, drag-resize editor, Chroma Key, Scene Transitions, Dual 16:9 + 9:16 NVENC recording, Profile JSON |
| **Fase 3** | Live Streaming, Multistream & Replay Buffer | **SELESAI** | RTMP/RTMPS/SRT/WHIP, multistream gratis 1x-encode `-f tee` fan-out, Selective Recording 2-pass penuh, RAM Replay Buffer (< 1s), Auto-Reconnect & Dynamic Bitrate |
| **Fase 4** | Pro Audio Broadcast Engine | **SELESAI** | WASAPI Per-App Process Loopback, 6-Track VOD matrix + multi-track MKV/MP4, Pure Rust DSP (RNNoise `nnnoiseless`, Gate, Compressor, Limiter, 3-Band EQ, Sync Offset), Monitoring & Global Hotkeys |
| **Fase 5** | Creator Suite, Live Plugins & WASM SDK | **SELESAI** | Permissioned HTTP/WebSocket bridge (`YouTube Live`, `Twitch IRC`, `ID Donations` Saweria/Trakteer/Sociabuzz), `wasmi 2.0` WASM SDK (`wasm-ticker`), Event Bus + SFX synthesizer, `.kansoplugin` (SHA-256) & `.kansotheme` |
| **Fase 6** | GPU NV12 Pipeline, Hardening & Packaging v1.0 | **SELESAI** | WGSL Compute `rgba_to_nv12.wgsl` (BT.709 NV12), bundled `runtime/ffmpeg.exe` resolver, Onboarding Wizard, Safe Mode (`startup.lock` & `--safe-mode`), Crash Reporter + Diagnostics `.zip`, Semver Auto-Updater, NSIS Installer + Portable ZIP + GitHub Actions CI + Accelerated Soak Benchmark |
| **Fase 7** | Zero-Bloat Module System, Remote, AI, Chat & Overlay | **SELESAI** | `ModuleManager` On-Demand (`NotInstalled` = 0 MB / 0 threads), Extended Stream Deck (HTTP+WS+QR + Win32 Raw Input Keyboard #2), Cast Device (Wireless Browser QR + SRT/RTSP Pull + Android ADB/scrcpy), AI Stream SEO (BYOK Gemini/OpenAI/DeepSeek/Claude/OpenRouter + Offline), Custom Overlay Builder (Manual + AI), Live Chat Pro (YT API v3 + Twitch IRC + TikTok WS Bridge) |
| **Fase 8** | Pro Media Enhancement & Live Auto-Subtitles | **SELESAI** | `Audio Enhance` (5 presets, De-Esser, Sidechain Auto-Ducking, Pure Rust Pitch FX), `Webcam Enhance` WGSL GPU shaders (bilateral skin smooth, sharpen, exposure/WB, 4 LUT presets, portrait bokeh blur), `Auto Subtitle` (OpenAI/Deepgram/Gemini/Local Whisper CLI + `.srt`/`.vtt` export) |
| **Fase 9** | Modular VTuber Suite (PNGTuber, VRM 3D & Live2D Hybrid) | **SELESAI** | `PNGTuber` (reactive bounce, blink, scream, custom sprites), `VRM 3D VTuber` (lazy offscreen `wgpu` MToon cel-shading, `gltf` `.vrm`/`.glb` loader, VMC OSC UDP port `39539`), `Live2D Hybrid` (VTube Studio WS API + optional BYO `Live2DCubismCore.dll` prober & `.model3.json` inspector) |
| **Fase 10** | Endurance Soak Harness, Compatibility CI & v1.1.0 | **SELESAI** | CLI endurance soak harness `kanso_soak` (GPU NV12 + NVENC + Multistream auto-reconnect + Replay + RSS memory telemetry + `ffprobe`), Matrix Compatibility Suite (AMD AMF / Intel QSV / CPU `libx264` fallback + SoftwareCompositor), GitHub CI non-NVIDIA `.github/workflows/ci-compat.yml`, serta paket `v1.1.0` |
| **Fase 11** | Core Anti-Blunder & Pro Workflow Ergonomics | **SELESAI** | Live Health Guard (muted-mic while speaking, frozen source, black screen, hot mix alert banner + quick fix), GPU WGSL Regional Privacy Blur/Mosaic, 1-Click Privacy Panic Shield (instant BRB + mute), Native `MoveMorph` interpolated scene transition, Undo/Redo (`Ctrl+Z`/`Ctrl+Y`, 30-step) + Clean PNG Snapshot, Master Bus `-14 LUFS` Meter + Brickwall Limiter, `.kansobackup` Export/Import dengan proteksi anti Zip-Slip |
| **Fase 12** | 6 Modul On-Demand Baru (Total 17 Modul Zero-Bloat) | **SELESAI** | `mod.clip-trimmer` (FFmpeg lossless trim & 9:16 crop + Highlight Markers), `mod.soundboard-tts` (6 pad sintetis 48kHz stereo + offline Windows SAPI TTS), `mod.auto-switcher` (Win32 foreground process/title auto-switch rules), `mod.virtual-camera` (LAN MJPEG cam server + DShow driver probe), `mod.browser-source` (System Edge/Chrome headless + HTTP widget card), `mod.guest-collab` (4-slot Browser QR/WS + SRT guest room & Windows ASIO driver probe) |
| **Fase 13** | Release Packaging & Verification Gates v1.2.0 | **SELESAI (Verifikasi Lokal)** | Bump versi workspace `1.2.0`, verifikasi penuh unit & integrasi test semua 8 crate (`67 passed`), 15s `kanso_soak` benchmark, pemaketan portabel `KansoCast-v1.2.0-win64-portable.zip` + `SHA256SUMS.txt`, serta live packaged smoke test (`startup.lock` bersih & 0 modul aktif default) |

---

## Status Gerbang Rilis v1.2.0

### Terverifikasi Lokal Secara Otomatis (`100% Pure Rust`)
- Seluruh test workspace (`core-types`, `capture-win`, `audio-engine`, `compositor-gpu`, `encoder-output`, `plugin-runtime`, `kanso-modules`, `studio-app`).
- Fitur inti anti-blunder (`v1.2.0`): Live Health Guard banner, native `MoveMorph` scene transitions, Privacy Blur/Mosaic WGSL shader, 1-Click Privacy Panic Shield, Undo/Redo stack (`Ctrl+Z`/`Ctrl+Y`), Clean PNG Snapshot, Master Bus `-14 LUFS` & Ceiling Limiter, serta `.kansobackup` Export/Restore (Zip-Slip protected).
- Verifikasi **17 modul *Zero-Bloat On-Demand*** (`NotInstalled` = 0 thread, 0 socket, 0 disk byte): Stream Deck, Cast Device, AI SEO, Overlay Builder, Live Chat Pro, Audio Enhance Pro, Webcam Enhance WGSL, Auto Subtitle, PNGTuber, VRM 3D `wgpu`, Live2D Hybrid, Clip Trimmer & 9:16 Exporter, Soundboard & SAPI TTS, Auto Scene Switcher, Virtual Camera MJPEG, Browser Source, serta Guest Collab & ASIO Prober.
- Endurance Soak Harness `kanso_soak` memverifikasi RSS stabil, GPU NV12 render time, auto-reconnect stream, replay clip, dan integritas `ffprobe` MKV.
- Compatibility Matrix Test memverifikasi pemilihan encoder NVIDIA/AMD/Intel/CPU, perekaman fallback CPU `libx264`, dan `SoftwareCompositor` GPU-free.
- Paket rilis portabel ter-bundel `dist/KansoCast-v1.2.0-win64-portable.zip` + `dist/SHA256SUMS.txt`.

### Gerbang Eksternal Pra-Distribusi Publik Massal (Operasional / Manusia)
1. **Penandatanganan Authenticode Komersial (EV/OV Certificate):** Menjalankan `package-release.ps1` dengan `KANSO_SIGN_PFX` agar SmartScreen Windows mempercayai binary secara global.
2. **Burn-In Endurance Soak Test 12 Jam:** Pengujian live stream jangka panjang (12 jam nonstop) oleh operator manusia pada PC dengan target streaming riil (YouTube/Twitch) untuk validasi stabilitas thermal & jaringan ISP jangka panjang.
3. **Public Beta Kreator (20–50 Tester Eksternal):** Uji lapangan di variasi hardware AMD AMF, Intel QSV, serta NVIDIA GPU seri berbeda untuk mengumpulkan umpan balik sebelum pengumuman launch v1.0 ke publik luas.
