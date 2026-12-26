# Third-Party Notices & Open-Source Compliance — KansoCast

KansoCast itself is licensed under the **MIT License** ([LICENSE](LICENSE)) and is free of charge for creators and contributors.

## Embedded & Linked Libraries (Permissive Licenses)
- **Rust Core Crates:** `gpui` / `wgpu` / `serde` / `tokio` / `windows` / `screencapturekit` / `security-framework` / `rhai` / `wasmi` / `cpal` / `sha2` / `zip` / `ureq` / `tungstenite` (MIT / Apache-2.0 dual-licensed).
- **Open-Source Performance & Media Crates:**
  - `mimalloc` (`https://github.com/purpleprotocol/mimalloc_rust` / Microsoft mimalloc, MIT License) — low-fragmentation global memory allocator.
  - `arc-swap` (`https://github.com/vorner/arc-swap`, MIT OR Apache-2.0) — wait-free atomic frame buffer swapping.
  - `fast_image_resize` (`https://github.com/Cykooz/fast_image_resize`, MIT OR Apache-2.0) — SIMD (AVX2 / SSE4.1) canvas & preview image scaling.
  - `yuv` (`https://github.com/awxkee/yuvutils-rs`, BSD-3-Clause OR Apache-2.0) — SIMD BT.709 RGBA-to-NV12 color space conversion.
  - `spin_sleep` (`https://github.com/alexheretic/spin-sleep`, Apache-2.0) — sub-millisecond hybrid sleep + spin frame/audio pacing.
  - `ringbuf` (`https://github.com/agerasev/ringbuf`, MIT OR Apache-2.0) — lock-free SPSC audio capture & monitor ring buffers.
- **Audio Noise Suppression:** `nnnoiseless` (BSD-3-Clause).
- **Icons:** Phosphor Icons (`Phosphor.ttf`, MIT License).
- **Sakuga Anime UI/UX & Motion Reference:** [`finktheartist/sakuga-vfx`](https://github.com/finktheartist/sakuga-vfx) (MIT License) — anime control palette tokens, spring/on-twos motion choreography, Yutapon cel debris & katakana SFX design language adapted cleanly into KansoCast's Sakuga GPUI themes, Overlay Studio #20, and Touch Stream Deck.

## External Media Runtime (`runtime/ffmpeg.exe`, `KansoCast.app/Contents/Resources/runtime/ffmpeg`)
KansoCast spawns `ffmpeg` strictly as an external CLI subprocess communicating over OS pipes (Named Pipes on Windows, POSIX FIFOs on macOS/Linux). (`ffprobe` is excluded from end-user distribution bundles to keep downloads lightweight.):
- **Zero Cost / Free Distribution:** Distributing KansoCast with FFmpeg carries **$0 licensing cost**.
- **Windows x64 Bundle (`KansoCast-v*-win64`):** Bundles unmodified static `ffmpeg.exe` (`9.1 Essentials` from `GyanD/codexffmpeg`, [ffmpeg.org](https://ffmpeg.org) / [gyan.dev/ffmpeg/builds](https://www.gyan.dev/ffmpeg/builds/)) alongside `FFMPEG_LICENSE.txt` and `FFMPEG_README.txt` inside `runtime/`.
- **macOS Apple Silicon Bundle (`KansoCast.app`):** Bundles unmodified static `darwin-arm64` `ffmpeg` from Martin Riedl (`1795207104_9.1`, [ffmpeg.org](https://ffmpeg.org) / [build-script](https://git.martin-riedl.de/ffmpeg/build-script)) alongside `FFMPEG_VERSIONS.txt`, `FFMPEG_LICENSE.txt`, and `FFMPEG_README.txt` inside `Contents/Resources/runtime/`.
- **License Compliance Options when Redistributing `ffmpeg`:**
  1. **LGPL FFmpeg build (recommended for MIT distributions):** Allows bundling FFmpeg alongside MIT binaries cleanly without GPL viral requirements when keeping FFmpeg unmodified and linking/providing LGPL attribution.
  2. **GPL FFmpeg build (e.g., builds compiled with `--enable-gpl --enable-libx264`):** Requires distributing/linking the corresponding FFmpeg source archive (`ffsource` / upstream build commit + build flags) alongside your release notes to satisfy GPLv2/v3 source-availability obligations, while keeping KansoCast's own source code MIT-licensed.
- Users may also delete the bundled `runtime/ffmpeg` binary and point KansoCast to their own system `ffmpeg` on `PATH` (or via `KANSO_FFMPEG_PATH`).
