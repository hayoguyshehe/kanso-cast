# Contributing to KansoCast

Thank you for helping make **KansoCast** a cleaner, faster, open-source streaming studio for everyone!

## 1. Helping Test (Even Without Writing Code)

Real-world hardware and network testing is just as valuable as code PRs. We especially welcome creator feedback on:
- **AMD AMF & Intel QSV GPUs** (hardware encoding, Dual Canvas 16:9 + 9:16)
- **Webcams, capture cards & low-spec laptops** (CPU fallback `x264` behavior)
- **Long live streams (2–12 hours)** on real home/mobile ISP connections

Please open a structured report via our [**Hardware Test Report**](https://github.com/hayoguyshehe/kanso-cast/issues/new?template=hardware_test_report.yml) or **Bug Report** issue form and include your OS version, GPU model, and whether hardware acceleration or software fallback was active. Never paste raw stream keys or API keys!

Contributors looking for starter tasks can browse open [`good first issue`](https://github.com/hayoguyshehe/kanso-cast/labels/good%20first%20issue) tickets.

## 2. Building Locally

### Windows 10/11 (x64)

Prerequisites:
- Rust stable toolchain (`rustup`)
- MSVC Build Tools + Windows 10/11 SDK
- `ffmpeg.exe` on `PATH` (or set `$env:KANSO_FFMPEG_PATH`)

Run the full workspace verification (**131/131** tests pass with 0 compiler warnings):
```powershell
. .\scripts\env.ps1
cargo test --workspace -- --test-threads=1
```

> **Note:** If `vswhom-sys` reports `cl.exe: program not found`, run `. .\scripts\env.ps1` or launch your shell from Visual Studio **x64 Native Tools Command Prompt** (`vcvars64.bat`) before building.

Launch KansoCast (GPUI native):
```powershell
.\scripts\run-studio.ps1
```

### macOS Apple Silicon (`arm64`)

Prerequisites:
- Rust stable toolchain (`rustup`)
- Xcode Command Line Tools (`macOS 13+`)

```bash
cargo test --workspace -- --test-threads=1
bash scripts/package-macos.sh
```

## 3. Building Plugins (`.kansoplugin`)

KansoCast supports hot-reloading **Rhai** scripts and fuel-metered **WebAssembly (WASM/WAT)** overlays. See [PLUGIN_SDK.md](PLUGIN_SDK.md) for the exact sandbox API, manifest permissions, and packaging guide.

## 4. Pull Request Standards

- Keep changes modular and strictly scoped to one crate where possible.
- Zero compiler warnings and full test suite green (**131/131** tests passing in `cargo test --workspace`).
- Update unit/integration tests for any security, layout, compositor, or encoder change.
