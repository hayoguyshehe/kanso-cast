# Contributing to KansoCast

Thank you for helping make **KansoCast** a cleaner, faster, open-source streaming studio for everyone!

## 1. Helping Test (Even Without Writing Code)

Real-world hardware and network testing is just as valuable as code PRs. We especially welcome creator feedback on:
- **AMD AMF & Intel QSV GPUs** (hardware encoding, Dual Canvas 16:9 + 9:16)
- **Webcams, capture cards & low-spec laptops** (CPU fallback `x264` behavior)
- **Long live streams (2–12 hours)** on real home/mobile ISP connections

Please open a structured report via **GitHub Issues** -> **Bug Report** and include your Windows version, GPU model, and whether hardware acceleration or software fallback was active. Never paste raw stream keys or API keys!

## 2. Building Locally (Windows 64-bit)

Prerequisites:
- Rust stable toolchain (`rustup`)
- MSVC Build Tools + Windows 10/11 SDK
- `ffmpeg.exe` & `ffprobe.exe` on `PATH` (or set `$env:KANSO_FFMPEG_PATH`)

Run the full workspace verification:
```powershell
. .\scripts\env.ps1
cargo test --workspace -- --test-threads=1
```

Launch KansoCast (GPUI native):
```powershell
.\scripts\run-studio.ps1
```

## 3. Building Plugins (`.kansoplugin`)

KansoCast supports hot-reloading **Rhai** scripts and fuel-metered **WebAssembly (WASM/WAT)** overlays. See [PLUGIN_SDK.md](PLUGIN_SDK.md) for the exact sandbox API, manifest permissions, and packaging guide.

## 4. Pull Request Standards

- Keep changes modular and strictly scoped to one crate where possible.
- Zero compiler warnings (`cargo test --workspace`).
- Update unit/integration tests for any security, layout, compositor, or encoder change.
