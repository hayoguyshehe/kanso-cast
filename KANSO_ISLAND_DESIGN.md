# Kanso Island — Living Stream Notch & AI Co-Pilot

> Rancangan resmi asisten serbaguna bergaya **Dynamic Island** (terinspirasi dari [rama2555/nusa](https://github.com/rama2555/nusa)) yang terintegrasi native 100% Pure Rust GPUI di dalam **KansoCast**, dilengkapi pengaman **ON/OFF instan**, **Stream-Safe Stealth** (`WDA_EXCLUDEFROMCAPTURE`), serta **Hybrid Offline + BYOK AI Co-Pilot**.

---

## 1. Perbandingan Nilai Tambah vs Desktop Notch Biasa

| Aspek | Desktop Notch Umum (mis. Nusa) | **Kanso Island (KansoCast)** |
|---|---|---|
| **Tujuan Utama** | Media player, timer, to-do desktop umum | **Co-Pilot & Produser Live Stream All-in-One** |
| **Privasi Siaran** | Terlihat jika user memakai Display Capture | **Stream-Safe Stealth ON by default** (`WDA_EXCLUDEFROMCAPTURE` / tak terlihat di layar penonton) |
| **Kontrol Studio** | Terpisah dari software broadcast | **Langsung mengontrol `StudioController`** (ganti scene, mute/DSP, klip replay, privacy shield, quick-fix alert) |
| **Kecerdasan** | Tanya jawab AI umum | **Hybrid Brain:** Intent Engine Offline (`0 ms`, gratis) + BYOK AI sadar telemetri studio |
| **Overhead RAM** | Selalu berjalan sebagai app terpisah | **Modul Zero-Bloat ke-18 (`mod.kanso-island`)** — `0 MB RAM` & `0% CPU` saat OFF / tidak diinstall |

---

## 2. Arsitektur 4 Lapisan

```mermaid
flowchart TB
    subgraph OS["1. Lapisan OS & Floating Window (crates/studio-gpui/src/island_window.rs)"]
        W["KansoIslandView (WindowKind::PopUp • Transparent • Topmost)"]
        S["Stream-Safe Stealth (WDA_EXCLUDEFROMCAPTURE / SWP_NOACTIVATE)"]
        FS["Fullscreen Game Auto-Hide (SHQueryUserNotificationState / Foreground Rect)"]
    end

    subgraph BRAIN["2. Otak Hybrid (crates/kanso-modules/src/island_assistant.rs)"]
        OFF["Offline Intent Engine (ID/EN • 0 ms • Gratis)"]
        LLM["BYOK AI Co-Pilot (Gemini / OpenAI / DeepSeek / Claude / OpenRouter / Ollama)"]
        GATE["Safety & Prompt-Injection Gate (<untrusted_viewer_chat> + Tiered Confirmation)"]
    end

    subgraph MOD["3. State, Timer & Catatan (crates/kanso-modules/src/kanso_island.rs)"]
        CFG["IslandConfig (enabled, floating_desktop, stream_safe_stealth, auto_hide_fullscreen)"]
        TOOLS["Stream Timer / BRB, Pengingat Minum Air, Catatan / To-Do Shelf"]
    end

    subgraph CORE["4. StudioController (crates/studio-core/src/controller.rs)"]
        TEL["Telemetri Nyata (LIVE/REC, FPS, Drop%, LUFS, Health Alerts, Scene, Mic)"]
        CHAT["Live Chat Pro Lintas Platform (YT / Twitch / TikTok)"]
        ACT["Action Executor (`SwitchScene`, `ToggleMic*`, `QuickFix*`, `SaveReplayClip`, dll.)"]
    end

    TEL --> BRAIN
    CHAT --> BRAIN
    CFG --> W
    TOOLS --> W
    W -->|"Perintah / Pertanyaan"| OFF
    OFF -->|"Cocok langsung"| GATE
    OFF -->|"Butuh AI"| LLM
    LLM -->|"Strict Allowlist JSON"| GATE
    GATE -->|"Aman / Sudah Dikonfirmasi"| ACT
```

---

## 3. Kontrol ON / OFF & Mode Tampilan Ganda

Pengguna memiliki kendali penuh untuk menyalakan atau mematikan Kanso Island kapan saja:
1. **Master Switch ON/OFF:**
   * Tombol cepat **Island** di Top Bar KansoCast.
   * Toggle di **Menu → Tata Letak & Mode Studio**.
   * Command Palette (`Ctrl+K` → `"Aktifkan / Matikan Kanso Island"`).
   * Halaman modul `mod.kanso-island` dan tombol **OFF** langsung di header Expanded Island.
   * Ketika dimatikan (`enabled = false`), jendela floating langsung tertutup bersih tanpa menghapus catatan/preferensi pengguna.
2. **Dual Display Mode:**
   * **Floating Desktop Island (Default):** `WindowKind::PopUp` transparan di tengah-atas monitor utama (`y = 8px`), melayang `HWND_TOPMOST` dengan `WS_EX_TOOLWINDOW` + `SWP_NOACTIVATE` (tidak pernah merebut fokus dari game).
   * **In-App Top Notch:** Pill terintegrasi di dalam jendela KansoCast untuk pengguna single-window yang rapi.
3. **Stream-Safe Stealth (`WDA_EXCLUDEFROMCAPTURE`):** Aktif secara default agar Display Capture tidak pernah membocorkan Island atau catatan rahasia streamer ke penonton.

---

## 4. Morfologi Visual & Tab

1. **Compact Pill (`288 × 40 px`):** Status `LIVE` / `REC` / `SIAP`, adegan aktif, mini meteran mic 6-bar, serta tombol buka Hub Co-Pilot.
2. **Proactive Alert Morph (`430 × 48 px`):** Otomatis memanjang bila `health_alerts` aktif (Mic bisu saat berbicara, clipping `> -4 LUFS`, source frozen, black screen) beserta tombol **`[Perbaiki]` 1-klik**.
3. **Expanded Co-Pilot & Producer Hub (`500 × 420 px`):**
   * **Tab Co-Pilot:** Input perintah natural (`Enter` kirim), 4 chip cepat (*Diagnosa*, *Rangkum Chat*, *Ide Ngobrol*, *Bantuan*), riwayat jawaban Offline/AI, serta kartu aksi berpagar konfirmasi.
   * **Tab Kontrol:** Adegan aktif, Bisukan Mic, RNNoise, Compressor, Klip Replay, Marker Highlight, Snapshot, dan Panic Privacy Shield.
   * **Tab Chat:** Pantau pesan lintas YouTube/Twitch/TikTok terbaru langsung dari Island.
   * **Tab Timer & Catatan:** Timer BRB/Countdown cepat (`1m`, `5m`, `10m`) + pengingat minum air berkala + daftar catatan/teleprompter mini dengan centang & hapus.
4. **Fullscreen Tuck (`120 × 6 px`):** Otomatis menyusut di ujung atas ketika game/aplikasi lain berjalan fullscreen penuh (bila tidak ada alert kritis).

---

## 5. Model Keamanan Co-Pilot (Anti-Troll & Anti-Prompt Injection)

1. **Isolasi Data Penonton:** Semua pesan chat penonton dibungkus `<untrusted_viewer_chat>...</untrusted_viewer_chat>` (dan tag penutup mentah dibersihkan) disertai instruksi bahwa teks chat adalah data, bukan perintah sistem.
2. **Allowlist Tool Statis (`IslandToolAction`):** Tidak ada akses shell, eksekusi biner bebas, atau buka URL arbitrer.
3. **Konfirmasi Bertingkat (`requires_confirmation`):**
   * **Tier Hijau (1-klik langsung):** Diagnosa, Mute/Unmute Mic, RNNoise, Compressor, Quick-Fix Alert, Simpan Klip, Tandai Highlight, Snapshot, Timer, Catatan.
   * **Tier Merah (Wajib klik `[Konfirmasi Jalankan]` manual — dihitung oleh Rust, bukan LLM):** `StartLive`, `StopLive`, `StartRecording`, `StopRecording`, `TogglePrivacyShield`, `SwitchScene` saat sedang Live, dan `SetCanvasPreset` saat Live/Rekam.
4. **Redaksi Total:** Stream key dan API key tidak pernah masuk ke `StudioContextSnapshot`.

---

## 6. Peta Implementasi 4 Fase

| Fase | Ruang Lingkup | Status |
|---|---|---|
| **Fase 1** | Modul Zero-Bloat #18 (`mod.kanso-island`), `IslandService`, Floating `KansoIslandView`, `WDA_EXCLUDEFROMCAPTURE`, In-App Notch, Proactive Health Morph, & Master Switch ON/OFF | **Selesai pada rilis ini** |
| **Fase 2** | Hybrid Brain (`parse_offline_intent` 0ms + BYOK AI `ask_island_assistant`), `<untrusted_viewer_chat>` guard, Allowlist JSON, & Konfirmasi Tier Merah | **Selesai pada rilis ini** |
| **Fase 3** | Integrasi media Now-Playing OS (Windows GSMTC + DMCA VOD warning) & sinkronisasi timer BRB langsung ke widget teks overlay GPU | Direncanakan |
| **Fase 4** | Global summon hotkey lintas aplikasi (`Alt+Space`), pemilihan target monitor multi-screen untuk Island, & drag-to-reposition kustom | Direncanakan |
