# KansoCast Cross-Platform Architecture & Roadmap (macOS First -> Linux Next)

## 1. Codebase Portability Audit (10 Workspace Crates)

| Portability Status | Workspace Crates | Current Readiness |
|---|---|---|
| **Already 100% Portable (0 Win32 APIs)** | `core-types`, `compositor-gpu` (`wgpu`), `plugin-runtime` (`rhai` + `wasmi`), `studio-gpui` (`gpui 0.3`), `studio-app` (`eframe 0.31`) | Native support across Windows DX12/Vulkan, macOS Metal, and Linux Vulkan/Wayland/X11, including `mimalloc`, `arc-swap`, `fast_image_resize`, `yuv`, `ringbuf`, and `spin_sleep`. |
| **Light `#[cfg]` OS Gating Needed** | `studio-core`, `kanso-modules` | Replace Windows `CREATE_NO_WINDOW` subprocess helper (`core_types::hide_console_window`), gate DPAPI (`secrets.rs`), foreground window (`auto_switcher.rs`), and secondary HID keyboard RawInput (`stream_deck.rs`). |
| **Native OS Subsystems** | `capture-win`, `encoder-output`, `audio-engine` | Replace Win32 Named Pipes with POSIX FIFOs on Unix; add VideoToolbox (`h264_videotoolbox`/`hevc_videotoolbox`) & VA-API (`h264_vaapi`); integrate ScreenCaptureKit (macOS) & PipeWire/ashpd (Linux). |

---

## 2. Target Backend Matrix (MIT / Apache-2.0 Compatible)

| Subsystem | Windows (Live) | macOS Apple Silicon (Phase 1–3) | Linux Wayland & X11 (Phase 4) |
|---|---|---|---|
| **Screen & Window Capture** | `windows-capture` (WGC) | `screencapturekit` (Apple 12.3+, MIT/Apache-2.0) | Wayland: `ashpd` + PipeWire; X11 fallback: `xcap` |
| **Webcam Capture** | `nokhwa` (`input-msmf`) | `nokhwa` (`input-avfoundation`) | `nokhwa` (`input-native` / V4L2) |
| **FFmpeg Audio IPC Pipe** | `\\.\pipe\kanso_*` (`CreateNamedPipeW`) | POSIX FIFO (`/tmp/kanso_*.fifo` via `libc::mkfifo`) | POSIX FIFO (`/tmp/kanso_*.fifo` via `libc::mkfifo`) |
| **Hardware Video Encoders** | NVENC, AMF, QSV, `libx264` | **`h264_videotoolbox`**, **`hevc_videotoolbox`**, `libx264` | **`h264_vaapi`**, NVENC, QSV, `libx264` |
| **System & Per-App Audio** | WASAPI Loopback + Process Loopback | `cpal` CoreAudio + ScreenCaptureKit Audio (no third-party drivers!) | `cpal` PipeWire/ALSA + PipeWire monitor nodes |
| **Secrets At Rest** | Windows DPAPI (`dpapi:v1:`) | macOS Keychain (`security-framework`, `keychain:v1:`) | Linux Secret Service (`libsecret` via `keyring`) |
| **Packaging & Distribution** | `.zip` + NSIS `.exe` installer | `KansoCast.app` + `.dmg` (Apple Silicon `arm64`) | `.AppImage` + `.deb` + `.tar.gz` |

---

## 3. Execution Phases (macOS Apple Silicon First -> Linux Next)

1. **Phase 1 — Portability Foundation & Apple Silicon CI (Completed):**
   - Cross-OS `hide_console_window`, POSIX FIFO audio pipes in `encoder-output`, `VideoToolboxH264` / `VideoToolboxHevc` / `VaapiH264` encoder variants, Homebrew/Unix `ffmpeg` discovery, `#[cfg(windows)]` gating across `capture-win`, `audio-engine`, `kanso-modules`, `studio-core`, plus macOS fonts & `say` TTS.
   - Verified compilation, real POSIX FIFO encoding, and Metal GPUI binary check on GitHub Actions `macos-latest` (Apple Silicon) alongside existing Windows CI.
2. **Phase 2 — Native macOS ScreenCaptureKit, AVFoundation & Keychain (Completed):**
   - Real macOS display/window + system/per-app audio capture via ScreenCaptureKit, webcam via AVFoundation, Keychain secret storage (`keychain:v1:`), and `CGEventSourceKeyState` global hotkeys / `CGWindowListCopyWindowInfo` auto-switcher.
3. **Phase 3 — macOS App Bundle & `.dmg` Release CI (Completed):**
   - Bundle `KansoCast.app` (`Info.plist.template`, `entitlements.plist`, generated `KansoCast.icns`, SHA-256 verified zero-dependency static arm64 `ffmpeg` with `ffprobe` excluded from end-user bundles to keep downloads lightweight, and writable `~/Library/Application Support/KansoCast/plugins` seeding from read-only `Contents/Resources/plugins`).
   - Added [`scripts/fetch-macos-ffmpeg.sh`](scripts/fetch-macos-ffmpeg.sh), [`scripts/package-macos.sh`](scripts/package-macos.sh) (`codesign`, `hdiutil create`/`verify`, mounted DMG layout audit, `otool -L` non-Homebrew check), and `macos-arm64-build-and-package` in [`.github/workflows/release.yml`](.github/workflows/release.yml) publishing `KansoCast-v*-macos-arm64.dmg` + `SHA256SUMS-macos-arm64.txt`.
4. **Phase 4 — Linux Native Backend & `.AppImage` / `.deb` Packaging:**
   - XDG Desktop Portal (`ashpd`) + PipeWire screen/audio capture, X11 fallback, V4L2 webcam, VA-API hardware encoding, Secret Service (`libsecret`), and `ubuntu-latest` `.AppImage` / `.deb` CI builds.
