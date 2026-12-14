# Changelog

## v2.3.0-beta.1 — First Public Beta Release (`KansoCast`)

### Highlights
- **Full Rebrand to KansoCast (`hayoguyshehe/kanso-cast`):** Clean Pure Rust identity, `kansocast.exe` binary, `.kansoplugin` / `.kansobackup` / `.kansotheme` formats, and MIT Open-Source documentation suite (`LICENSE`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`).
- **4-Tier Adaptive GPUI Interface:** Automatic responsive layout classification across `Ultrawide 21:9` (3-column + optional Dual Right Dock), `Portrait Vertikal`, `HalfScreen` (50% snap with merged `Adegan|Layar` deck & slide-over drawer), and `Standard` (`760×580` minimum window size) with automatic layout persistence (`%APPDATA%\KansoCast\layout_v2.json`).
- **Direct Canvas Manipulation & Multi-Window Popouts:** Interactive layer move/corner-resize overlay with `0% / 33.3% / 50% / 66.7% / 100%` magnetic snap guides, native detached **Live Feed Monitor 2** window, and aspect-locked **Program Projector** window.
- **UX Polish & Anti-Blunder Safety Guards:** Native hover tooltips with shortcut keycaps, 2-click armed guard (3.5s) on critical destructive actions (`Stop Live`, delete scene, delete layer) + inline `Urungkan (Ctrl+Z)` toast action, double-click audio fader unity (`100%`) reset, and `?`/`F1` Shortcuts Cheatsheet modal.
- **Security Hardening:** Windows DPAPI (`CryptProtectData`) encryption at rest for stream keys in `profile.json`, automatic secret redaction in `.kansobackup` and diagnostic bundles, random pairing tokens for LAN Stream Deck / Cast Device / Guest Collab endpoints, loopback-only (`127.0.0.1`) Virtual Camera binding, FFmpeg `stderr` key redaction, and HTTPS-enforced update checks.

### Verification
- Verified workspace test suite (`cargo test --workspace`) passing with zero compiler warnings before release packaging.
