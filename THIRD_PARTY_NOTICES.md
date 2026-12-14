# Third-Party Notices & Open-Source Compliance — KansoCast

KansoCast itself is licensed under the **MIT License** ([LICENSE](LICENSE)) and is free of charge for creators and contributors.

## Embedded & Linked Libraries (Permissive Licenses)
- **Rust Core Crates:** `gpui` / `wgpu` / `serde` / `tokio` / `windows` / `rhai` / `wasmi` / `cpal` / `sha2` / `zip` / `ureq` / `tungstenite` (MIT / Apache-2.0 dual-licensed).
- **Audio Noise Suppression:** `nnnoiseless` (BSD-3-Clause).
- **Icons:** Phosphor Icons (`Phosphor.ttf`, MIT License).

## External Media Runtime (`runtime/ffmpeg.exe`, `runtime/ffprobe.exe`)
KansoCast spawns `ffmpeg.exe` and `ffprobe.exe` strictly as external CLI subprocesses communicating over OS pipes:
- **Zero Cost / Free Distribution:** Distributing KansoCast with FFmpeg carries **$0 licensing cost**.
- **License Compliance Options when Redistributing `ffmpeg.exe`:**
  1. **LGPL FFmpeg build (recommended for MIT distributions):** Allows bundling FFmpeg alongside MIT binaries cleanly without GPL viral requirements when keeping FFmpeg unmodified and linking/providing LGPL attribution.
  2. **GPL FFmpeg build (e.g., builds compiled with `--enable-gpl --enable-libx264`):** Requires distributing/linking the corresponding FFmpeg source archive (`ffsource` / upstream build commit + build flags) alongside your release notes to satisfy GPLv2/v3 source-availability obligations, while keeping KansoCast's own source code MIT-licensed.
- Users may also delete `runtime/ffmpeg.exe` and point KansoCast to their own system `ffmpeg` on `PATH`.
