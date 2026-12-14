# Changelog

## [Unreleased] (`v2.3.1` Performance & CI Polish)

### Performance Optimizations
- **Microsoft `mimalloc` Global Allocator (`purpleprotocol/mimalloc_rust`):** Reduces multi-threaded heap contention and RSS fragmentation across capture, GPU compositor, encoder, and GPUI threads.
- **Wait-Free Frame Handoff (`vorner/arc-swap`) & Zero-Clone Frame Clock:** Replaced mutex-locked frame/preview slots (`LatestFrameSlot`, preview buffers, and `last_raw_primary`/`portrait`) with wait-free `ArcSwapOption` and moved end-of-tick buffers instead of cloning full 1080p frames every tick.
- **SIMD Image Scaling & BT.709 NV12 (`Cykooz/fast_image_resize` + `awxkee/yuvutils-rs`):** Upgraded `SoftwareCompositor`, `downscale_rgba`, preview JPEG encoding, and CPU fallback `rgba_to_nv12_bt709` to runtime-dispatched AVX2/SSE4.1 SIMD kernels.
- **Lock-Free Real-Time Audio Queues (`agerasev/ringbuf`) & Sub-ms Pacing (`alexheretic/spin-sleep`):** Eliminated mutex locks and allocations inside WASAPI/CPAL audio capture and monitoring callbacks, and replaced coarse OS thread sleeps in the 60fps frame clock and 10ms audio mixer with sub-millisecond hybrid timing.
- **Release Profile (`[profile.release]`):** Enabled `opt-level = 3`, ThinLTO (`lto = "thin"`), `codegen-units = 1`, and symbol stripping.

### CI & Build Fixes
- Untracked machine-local `.cargo/config.toml` from Git and added `/.cargo/config.toml` to `.gitignore` so GitHub Actions `windows-latest` runners resolve their native VS Build Tools linker cleanly.

## v2.3.0-beta.1 — First Public Beta Release (`KansoCast`)

### Highlights
- **Full Rebrand to KansoCast (`hayoguyshehe/kanso-cast`):** Clean Pure Rust identity, `kansocast.exe` binary, `.kansoplugin` / `.kansobackup` / `.kansotheme` formats, and MIT Open-Source documentation suite (`LICENSE`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`).
- **4-Tier Adaptive GPUI Interface:** Automatic responsive layout classification across `Ultrawide 21:9` (3-column + optional Dual Right Dock), `Portrait Vertikal`, `HalfScreen` (50% snap with merged `Adegan|Layar` deck & slide-over drawer), and `Standard` (`760×580` minimum window size) with automatic layout persistence (`%APPDATA%\KansoCast\layout_v2.json`).
- **Direct Canvas Manipulation & Multi-Window Popouts:** Interactive layer move/corner-resize overlay with `0% / 33.3% / 50% / 66.7% / 100%` magnetic snap guides, native detached **Live Feed Monitor 2** window, and aspect-locked **Program Projector** window.
- **UX Polish & Anti-Blunder Safety Guards:** Native hover tooltips with shortcut keycaps, 2-click armed guard (3.5s) on critical destructive actions (`Stop Live`, delete scene, delete layer) + inline `Urungkan (Ctrl+Z)` toast action, double-click audio fader unity (`100%`) reset, and `?`/`F1` Shortcuts Cheatsheet modal.
- **Security Hardening:** Windows DPAPI (`CryptProtectData`) encryption at rest for stream keys in `profile.json`, automatic secret redaction in `.kansobackup` and diagnostic bundles, random pairing tokens for LAN Stream Deck / Cast Device / Guest Collab endpoints, loopback-only (`127.0.0.1`) Virtual Camera binding, FFmpeg `stderr` key redaction, and HTTPS-enforced update checks.

### Verification
- Verified workspace test suite (`cargo test --workspace`) passing with zero compiler warnings before release packaging.
