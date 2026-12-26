# KansoCast Architecture & Workspace Overview (100% Pure Rust)

**KansoCast** is a **100% Pure Rust** live streaming and screen recording studio built on **GPUI + wgpu** (DX12/Vulkan on Windows x64, Metal on macOS Apple Silicon) with zero Electron, zero Chromium shell, and zero telemetry. It combines OBS-style multi-layer scene compositing, simultaneous **16:9 Landscape + 9:16 Portrait** canvases, **18 zero-bloat opt-in creator modules**, and sandboxed **Rhai + WebAssembly (`.kansoplugin`)** extensibility.

## Core Design Principles

1. **Zero-Lock Real-Time Media Pipeline (`mimalloc`, `arc-swap`, `ringbuf`, `spin_sleep`):**
   - **Capture (`capture-win`)** captures displays and windows natively via **Windows Graphics Capture (WGC)** on Windows and **ScreenCaptureKit** on macOS Apple Silicon into wait-free `ArcSwapOption` slots (`LatestFrameSlot`).
   - **Audio (`audio-engine`)** captures Desktop/System Audio (WASAPI Loopback & Per-App Process Loopback on Windows, ScreenCaptureKit Audio on macOS) + Microphone via `cpal`, using lock-free SPSC `ringbuf` queues, 10 ms `spin_sleep` pacing, **RNNoise** (`nnnoiseless`) + per-channel DSP, 6-track VOD routing, and zero-alloc local Mic Loopback testing with `MicLoopbackOutcome` (`Idle`, `CompletedAudible`, `CompletedSilent`, `NoMicDetected`).
   - **Compositor (`compositor-gpu`)** uses `wgpu` shaders + AVX2/SSE4.1 SIMD (`fast_image_resize` + `yuv`) to render Dual `16:9` + `9:16` scenes, Chroma Key, Privacy Blur, Webcam Enhance, rounded corners, and Studio Mode morphs, with clean software fallback on headless/non-dGPU environments.
   - **Encoder (`encoder-output`)** auto-probes `h264_nvenc`, `hevc_nvenc`, `h264_amf`, `h264_qsv`, `h264_videotoolbox`, `hevc_videotoolbox`, and `libx264` CPU fallback, driving bundled `ffmpeg` over dual pipes with `StreamSupervisor` adaptive Auto Bitrate + Auto Stream Size (ON/OFF).
2. **Primary GPUI Studio UI & Modular Zero-Bloat Extensions:**
   - **Primary UI (`studio-gpui` / `kansocast`):** Native 4-tier responsive GPUI interface (`Ultrawide`, `Standard`, `HalfScreen`, `Portrait`), multi-window popouts (`Live Feed`, `Program Projector`, floating `Kanso Island`), `Ctrl+K` Command Palette, and Pre-Flight/Starter Toolkit modals.
   - **Legacy UI (`studio-app` / `kansocast-classic`):** Retained `eframe`/`egui` desktop frontend sharing `studio-core`.
   - **Opt-In Modules (`kanso-modules`) & Plugins (`plugin-runtime`):** Modules stay unloaded (`0 bytes` RAM/GPU) until explicitly installed/enabled, while hot-reloading **Rhai** scripts and fuel-metered **`wasmi` WebAssembly** plugins run inside strict sandboxes with DPAPI/Keychain-isolated secrets.

## 10-Crate Workspace Architecture

| Crate | Binary / Role | Responsibility |
| :--- | :--- | :--- |
| `core-types` | Lib | Shared state, Scene/Layer model, `StreamConfig` / `StreamOutputSize`, permissions, and Plugin ABI |
| `capture-win` | Lib | Native WGC (Windows) & ScreenCaptureKit (macOS) display/window capture + webcam enumeration |
| `audio-engine` | Lib | WASAPI / CoreAudio / SCK mixer, RNNoise + Gate/Comp/Limiter DSP, Auto-Ducking, 6-track matrix, local Mic Loopback & `MicLoopbackOutcome` |
| `compositor-gpu` | Lib | `wgpu` dual-canvas shader compositor, SIMD `yuv` BT.709 NV12 conversion, `fast_image_resize` & software fallback |
| `encoder-output` | Lib + `kanso_soak` | Hardware encoder probing, dual-pipe MKV/MP4 recorder, RAM Replay Buffer, `StreamSupervisor` (RTMP/RTMPS/SRT/WHIP + adaptive bitrate/size) |
| `plugin-runtime` | Lib | Sandboxed Rhai + fuel-metered `wasmi` WASM engine, `.kansoplugin` SHA-256 verification, consent-gated HTTP/WS bridge |
| `kanso-modules` | Lib | 18 opt-in creator modules (Kanso Island, Mobile Webcam Wired/Wireless, 20 Overlay Studios incl. `Sakuga-20`, PNGTuber, VRM, Live2D, Live Chat, Subtitles, Stream Deck Sakuga mode, etc.) |
| `studio-core` | Lib | `StudioController`, undo/redo scene integrity, DPAPI/Keychain secret encryption, crash/safe-mode guard, Pre-Flight & Starter Packs |
| `studio-gpui` | `kansocast` (Primary) | Native **GPUI + wgpu** broadcast studio, multi-window popouts, Kanso Island window, 15-theme WCAG engine + optional `sakuga_vfx`, and Pre-Flight UI |
| `studio-app` | `kansocast-classic` | Legacy `eframe`/`egui` desktop frontend kept as a lightweight fallback |

## Platform Status

- **Windows 10/11 (`x64`):** Production Beta (`v2.3.x`) — WGC, WASAPI Process Loopback, NVENC/AMF/QSV/`x264`, DPAPI encryption, NSIS & portable ZIP packaging; verified **131/131** workspace unit & integration tests (0 warnings) plus live Windows desktop E2E QA.
- **macOS Apple Silicon (`arm64`):** Beta (`v2.3.x`) — ScreenCaptureKit, VideoToolbox, Metal `wgpu`, Keychain encryption, `.app` + `.dmg` packaging.
- **Linux (`x64`):** Planned for **Phase 4** (PipeWire / XDG Desktop Portal + VAAPI/NVENC + secret-service keyring — tracked on [roadmap](https://github.com/hayoguyshehe/kanso-cast/issues/5)).
