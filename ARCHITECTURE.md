# KansoCast Architecture & Roadmap (100% Pure Rust)

**KansoCast** is a Windows-first, **100% Pure Rust** broadcast and recording studio built with **`eframe` + `egui` + `wgpu`** (DirectX 12 / Vulkan)—zero Node.js, zero `npm`, and zero WebView overhead. It combines OBS Studio's stability and low overhead with Streamlabs-style creator ergonomics, **Selective Recording**, and a **hot-reloadable, crash-isolated plugin architecture** so features can be attached, removed, or authored by users without recompiling the studio.

## Core Design Principles

1. **100% Pure Rust Native Desktop & GPU Pipeline:**
   - **Capture (`capture-win`)** captures displays and windows via Windows Graphics Capture (WGC) on a free-threaded pool into `LatestFrameSlot`.
   - **Audio (`audio-engine`)** captures Desktop Audio (WASAPI Loopback) and Microphone via `cpal` on a dedicated thread, mixing at a drift-compensated 10 ms cadence (`48 kHz` stereo `f32le`) with automatic silence padding.
   - **Compositor (`compositor-gpu`)** detects hardware GPUs via `wgpu`, handles `16:9` (`Contain`) and `9:16` (`Cover`) framing, rasterizes **Selective Recording** overlays directly onto recorded RGBA frames, and provides fast RGBA preview downscaling for direct GPU texture upload in `egui`.
   - **Encoder (`encoder-output`)** auto-probes `h264_nvenc`, `hevc_nvenc`, `h264_amf`, `h264_qsv`, and `libx264`, driving FFmpeg via dual pipes (`pipe:0` for RGBA video, Windows Named Pipe `\\.\pipe\kanso_audio_<uuid>` for PCM audio).
   - **Studio App (`studio-app`)** runs natively on `eframe 0.31` (`Renderer::Wgpu`), rendering live video straight into an `egui::TextureHandle` with zero JPEG/IPC roundtrips.
2. **Modular, Hot-Reloadable Plugin Architecture (`plugin-runtime` + `plugins/`):**
   - Every plugin lives in `plugins/<name>/` (`plugin.toml` + `main.rhai`) and executes inside a sandboxed **Rhai** runtime (`max_operations = 50_000`, bounded call depth & memory limits).
   - **Lepas-Pasang & Crash-Isolated:** Users can toggle plugins on/off, route each plugin's **Selective Recording** visibility (`Both`, `StreamOnly`, `RecordOnly`), drop/delete plugin folders, hot-reload live without restarting, or scaffold new plugins right from the Plugin Dock. A broken or infinite-looping plugin fails gracefully into `PluginStatus::Error` without interrupting recordings or streams.

## Workspace Crates

| Crate | Responsibility |
| :--- | :--- |
| `core-types` | Shared state, Scene/Layer model, Selective Recording visibility, Plugin ABI (`OverlayCommand`, `PluginUiItem`, `PluginManifest`) |
| `capture-win` | Windows Graphics Capture monitor/window enumeration and tightly-packed RGBA frame capture |
| `audio-engine` | WASAPI Loopback + Microphone capture, metering, soft-clipped 48 kHz mixer |
| `compositor-gpu` | `wgpu` GPU detection, canvas scaling, preview RGBA downscaling, Selective Recording overlay rasterization |
| `encoder-output` | FFmpeg discovery, hardware encoder smoke tests, Auto-Optimizer, dual-pipe MKV/MP4 recorder |
| `plugin-runtime` | Sandboxed Rhai engine, `PluginManager`, `plugins_state.json` persistence, hot-reload, starter plugin generator |
| `studio-app` | Pure Rust `eframe`/`egui`/`wgpu` studio UI, native GPU preview, and real-time frame/audio orchestration |

## Roadmap

- **Phase 1 (Current):** Pure Rust `eframe`/`wgpu` studio, WGC capture, WASAPI loopback + mic mixer, dual-pipe NVENC/HEVC/x264 recorder, Auto-Optimizer, Selective Recording, and sandboxed Rhai plugin architecture with 3 starter plugins (`stream-alerts`, `live-hud`, `multi-chat`).
- **Phase 2:** Full `wgpu` compute/render-graph dual-canvas output (simultaneous `16:9` + `9:16` recording/streaming), GPU shader filters & chroma key.
- **Phase 3:** WASAPI Per-App Process Loopback (isolated Game/Discord/Spotify tracks), built-in RNNoise & dynamics, Replay Buffer (Instant Clip), and Multi-RTMP / SRT / WHIP (WebRTC) output.
- **Phase 4:** Live WebSocket plugin bridges for YouTube, Twitch, TikTok, Saweria, and Trakteer driving the `stream-alerts` and `multi-chat` plugins.
- **Phase 5:** Direct D3D11/DX12-to-NVENC zero-copy surface encoding plus native `wasmtime` WASM plugin runtime alongside Rhai scripts.
