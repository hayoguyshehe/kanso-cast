# KansoCast Plugin SDK v2.0 (Rhai + Pure Rust WASM Sandbox)

KansoCast mendukung **plugin lepas-pasang**, **hot-reload**, dan **dual runtime** (**Rhai** untuk skrip cepat + **WebAssembly** `wasmi 2.0` untuk performa native berbatas *fuel*). Setiap plugin berjalan terisolasi sehingga plugin yang error, panik, atau mengalami *infinite loop* tidak akan mematikan *livestream* maupun rekaman Anda.

---

## 1. Memasang, Melepas, & Distribusi `.kansoplugin`

- **Memasang folder plugin:** Salin folder plugin ke `plugins/<nama>/` lalu tekan **Reload All**.
- **Memasang paket `.kansoplugin`:** Gunakan tab **Discover** di dock kanan untuk verifikasi opsional **SHA-256** dan proteksi anti *Zip Slip* otomatis.
- **Ekspor `.kansoplugin`:** Tekan tombol **Pack** pada kartu plugin untuk membuat arsip `.kansoplugin` + checksum SHA-256 siap distribusi.
- **Melepas plugin:** Matikan *toggle* **ON/OFF** di panel **Plugins** (atau hapus foldernya).
- **Membuat tema `.kansotheme`:** Tab **Discover** mendukung pengalihan tema bawaan (`Kanso Cyber`, `Obsidian Pro`, `Sakura Neon`, `Solar Slate`) dan memuat file JSON `.kansotheme` kustom.

---

## 2. Manifest `plugin.toml` & Sistem Izin (`permissions`)

```toml
id = "user.custom-alerts"
name = "Custom Stream Alerts"
version = "1.0.0"
author = "Creator"
description = "Alerts & chat integration."
runtime = "rhai"        # "rhai" atau "wasm"
entry = "main.rhai"     # atau "plugin.wat" / "plugin.wasm"
enabled = true
visibility = "streamOnly" # "both" | "streamOnly" | "recordOnly"
capabilities = ["overlay", "dock_panel"]
permissions = [
    "net:https://api.example.com/*",
    "net:wss://irc-ws.chat.twitch.tv/*"
]
```

> **Model Consent Jaringan:** Plugin **tidak dapat membuka koneksi HTTP maupun WebSocket** sebelum permission terkait dideklarasikan pada `plugin.toml` dan disetujui langsung oleh kreator melalui modal konfirmasi in-app (disimpan di `plugins/permissions.json`).

---

## 3. Lifecycle Functions di Rhai (`main.rhai`)

| Fungsi | Kegunaan |
| :--- | :--- |
| `fn init()` | Mengembalikan state awal plugin (`#{ key: value }`). |
| `fn on_tick(state, ctx, dt)` | Dipanggil berkala dengan delta waktu `dt` (detik); kembalikan `state` baru. |
| `fn on_action(state, action_id, payload, ctx)` | Dipanggil saat tombol `ui_button` / `ui_input` ditekan. |
| `fn on_toggle(state, key, value, ctx)` | Dipanggil saat `ui_toggle` diubah. |
| `fn on_ui(state, ctx)` | Mengembalikan array item `ui_*` untuk ditampilkan sebagai tab di Dock. |
| `fn on_overlay(state, ctx)` | Mengembalikan array perintah `ov_*` (`0.0..=1.0`) untuk kanvas & encoder. |

### Field `ctx` (Read-Only)
`ctx.is_recording`, `ctx.is_streaming`, `ctx.replay_active`, `ctx.elapsed_secs`, `ctx.fps`, `ctx.encoder_label`, `ctx.canvas_mode`, `ctx.active_scene`, `ctx.desktop_peak_db`, `ctx.mic_peak_db`, `ctx.frames_encoded`, `ctx.frames_dropped`, `ctx.stream_dropped_frames`.

---

## 4. API Host Helper (Rhai v2)

- **Utilitas:** `rgba(r, g, b, a)`, `clamp01(v)`, `fmt_time(secs)`
- **Event Bus & Audio SFX:**
  - `bus_publish(topic, msg)` / `bus_poll(topic)` — menghubungkan plugin sumber (`youtube-live`, `twitch-live`, `id-donations`) ke `multi-chat` & `stream-alerts`.
  - `play_sfx(freq_hz, duration_ms)` — memicu synthesizer audio alert masuk ke Mix Track 1 & Monitor Output.
- **Permissioned Network Bridge (Non-Blocking):**
  - `net_http_get(req_id, url)` / `net_http_poll(req_id)`
  - `net_ws_connect(conn_id, url)` / `net_ws_send(conn_id, msg)` / `net_ws_poll(conn_id)` / `net_ws_close(conn_id)`
- **UI Dock (`on_ui`):** `ui_heading`, `ui_label`, `ui_kv`, `ui_button`, `ui_toggle`, `ui_input`, `ui_sep`
- **Overlay (`on_overlay`):** `ov_rect`, `ov_text`, `ov_text_bg`, `ov_badge`, `ov_bar`

---

## 5. ABI WebAssembly (`runtime = "wasm"` via `wasmi 2.0`)

Plugin WASM/WAT beroperasi dalam sandbox berbatas *fuel* (`250_000` unit per panggilan) dan mengimpor fungsi modul `"kanso"`:
- `(import "kanso" "emit_overlay_json" (func (param i32 i32)))` — pointer & byte length JSON `OverlayCommand`
- `(import "kanso" "emit_ui_json" (func (param i32 i32)))` — pointer & byte length JSON `PluginUiItem`
- `(import "kanso" "log" (func (param i32 i32)))` — pesan debug UTF-8

Serta mengekspor fungsi opsional: `init()`, `on_tick(dt_ms: i32)`, `on_overlay()`, `on_ui()`, `on_action(code: i32)`.
