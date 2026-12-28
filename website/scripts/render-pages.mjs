const SITE_URL = "https://kansocast.workers.dev";
const REPO_URL = "https://github.com/hayoguyshehe/kanso-cast";
const RELEASE_URL = `${REPO_URL}/releases/tag/v2.3.0-beta.1`;
const WIN_ZIP_URL = `${REPO_URL}/releases/download/v2.3.0-beta.1/KansoCast-v2.3.0-win64-portable.zip`;
const SHA_TXT_URL = `${REPO_URL}/releases/download/v2.3.0-beta.1/SHA256SUMS.txt`;
const WIN_ZIP_SHA = "b002d4d0265fee7079bea13a9c4bc668e14891763c24b6424e775bf799676d7a";
const TRAKTEER_URL = "https://trakteer.id/ngodingbareng/gift";

const ICONS = {
  download: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 20h14"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
  copy: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
  globe: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M3.6 9h16.8M3.6 15h16.8"/><path d="M12 3a14 14 0 0 0 0 18M12 3a14 14 0 0 1 0 18"/></svg>',
  code: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="8 7 3 12 8 17"/><polyline points="16 7 21 12 16 17"/><line x1="14" y1="5" x2="10" y2="19"/></svg>',
  external: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6"/><path d="M10 14 20 4"/><path d="M19 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h6"/></svg>',
  heart: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20.5s-7.5-4.8-9.2-9.2A5.3 5.3 0 0 1 12 6.8a5.3 5.3 0 0 1 9.2 4.5c-1.7 4.4-9.2 9.2-9.2 9.2z"/></svg>',
  shield: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 4 6.5v5.8c0 4.6 3.4 8.2 8 9.7 4.6-1.5 8-5.1 8-9.7V6.5L12 3z"/><path d="m9 12 2 2 4-4"/></svg>',
};

function esc(str) {
  return String(str)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function catSlug(cat) {
  if (cat === "Horor") return "horor";
  if (cat === "Hero & Awal") return "hero-awal";
  return "anti-mainstream";
}

function localizedCat(cat, lang) {
  if (lang === "en") {
    if (cat === "Horor") return "Horror";
    if (cat === "Hero & Awal") return "Hero & Starter";
  }
  return cat;
}

function localizedVisibility(vis, lang) {
  if (lang === "id") {
    if (vis === "streamOnly") return "Khusus Stream";
    if (vis === "both") return "Stream + Rekaman";
    return vis;
  }
  if (vis === "streamOnly") return "Stream Only";
  if (vis === "both") return "Stream + Recording";
  return vis;
}

const PLUGIN_DESC_ID = {
  "kanso.id-donations": "Notifikasi donasi dan efek suara instan untuk kreator Saweria, Trakteer, dan Sociabuzz.",
  "kanso.live-hud": "Badge rekaman on-canvas, pewaktu siaran, pembacaan encoder, dan batang meter audio live.",
  "kanso.multi-chat": "Dock Multi-Chat terpadu dengan pesan host interaktif serta bilah target Follower Goal.",
  "kanso.stream-alerts": "Pop-up Alert Box ala Streamlabs dan feed aktivitas dengan perekaman selektif khusus stream.",
  "kanso.twitch-live": "Terhubung ke obrolan Twitch melalui WebSocket IRC dan mengalirkan chat ke Multi-Chat.",
  "kanso.wasm-ticker": "Ticker teks berjalan WebAssembly (wasmi 2.0) terisolasi yang dieksekusi secara native.",
  "kanso.youtube-live": "Pengambil pesan live chat YouTube Data API v3 yang diteruskan langsung ke Unified Multi-Chat.",
};

const TEMPLATE_SUMMARY_EN = {
  "tpl-nocturne-seance": "Gothic seance studio framing with Ouija board accents and occult lantern widgets (editable).",
  "tpl-occult-dossier": "Classified horror investigation dossier layout with stamped alert tags.",
  "tpl-silent-98": "1998 PS1 survival-horror CRT HUD aesthetic with phosphor green telemetry and fog vignette.",
  "tpl-rec-94-vhs": "1994 analog camcorder timecode, CCTV night-vision framing, and tape snow stinger.",
  "tpl-jihanki-24h": "Diegetic 24-hour Japanese vending machine broadcast HUD with illuminated coin slots.",
  "tpl-editorial-riso": "Japanese risograph print editorial framing featuring stark ink typography and orange accents.",
  "tpl-atelier-desk": "Warm isometric workstation diorama crafted for cozy co-working and Just Chatting streams.",
  "tpl-kinetic-manga": "High-contrast kinetic diagonal manga panel dividers and dramatic frame callouts.",
  "tpl-solari-07": "Mechanical split-flap airport departure board ticker (Haneda Amber / Zurich style).",
  "tpl-sumie-liquid": "Organic sumi-e black ink brush sweeps with zen calm lower thirds.",
  "tpl-sakuga-vfx": "Cel-shaded anime broadcast studio with Sakuga canvas VFX (impact burst, 3D Yutapon cubes, Itano contrails & katakana SFX).",
  "tpl-cozy-grove": "Botanical woodland greens and soft pastel webcam widgets tailored for chill streams.",
  "tpl-cyberpunk-oni": "High-voltage cyber neon Oni battle HUD built for esports and competitive gameplay.",
  "tpl-genshin-celestia": "Astral Celestia sky framing adorned with warm gold filigree and serene panels.",
  "tpl-kaijuu-defense": "Tactical kaiju command bunker HUD featuring radar sweeps and warning status indicators.",
  "tpl-master-suite": "All-purpose modular creator stream pack built for showcases, talkshows, and tournaments.",
  "tpl-neobrutalism": "Bold Y2K pop-art zine blocks paired with crisp heavy structural borders.",
  "tpl-retro-os": "1990s desktop window manager styling re-imagined with modern clean telemetry readouts.",
  "tpl-stream-v1": "Clean modern creator broadcast framing suitable for both beginners and veteran streamers.",
  "tpl-tri-concept": "Three-zone modular creator studio package that adapts cleanly across scene switches.",
};

const LOCALE_REGION_I18N = {
  id: { id: "Indonesia • Bawaan", en: "Indonesia • Built-in" },
  en: { id: "Global • Fallback Bawaan", en: "Global • Built-in Fallback" },
  ja: { id: "Jepang • Anime & VTuber", en: "Japan • Anime & VTuber" },
  es: { id: "LATAM & Spanyol", en: "LATAM & Spain" },
  "pt-BR": { id: "Brasil • Gaming & Live", en: "Brazil • Gaming & Live" },
  ko: { id: "Korea Selatan • Esports & VTuber", en: "South Korea • Esports & VTuber" },
  "zh-Hans": { id: "Global • Aksara Tionghoa Sederhana", en: "Global • Simplified Chinese" },
  fr: { id: "Eropa & Kanada", en: "Europe & Canada" },
};

const MODULES_18 = [
  "Kanso Island",
  "Mobile Webcam",
  "VRM 3D VTuber",
  "PNGTuber",
  "Live2D Bridge",
  "Unified Chat Pro",
  "Auto Subtitle",
  "Touch Stream Deck",
  "20 Overlays",
  "AI SEO BYOK",
  "Clip Trimmer 9:16",
  "Soundboard + TTS",
  "Auto Scene Switch",
  "Virtual Camera",
  "Multi-Guest",
  "Audio Enhance FX",
  "Webcam Bokeh",
  "Replay Buffer",
];

const CHANNELS = [
  {
    code: "CH 01",
    mode: "dual",
    tag: "CH 01 • 16:9 + 9:16",
    labelId: "Dual 16:9+9:16",
    labelEn: "Dual 16:9+9:16",
    src: "/assets/screens/v23_04_laptop_1280x720_onair.png",
    srcSecondary: "/assets/screens/v23_02_portrait_1080x1920.png",
    w: 2560,
    h: 1440,
    wSecondary: 2160,
    hSecondary: 3840,
    capId: "Dual Output Serentak: Canvas 16:9 On-Air & 9:16 Portrait Safe Zone tanpa plugin eksternal.",
    capEn: "Simultaneous Dual Output: 16:9 On-Air & 9:16 Portrait Safe Zone with zero external plugins.",
  },
  {
    code: "CH 02",
    mode: "single",
    tag: "CH 02 • 21:9",
    labelId: "Dock 21:9",
    labelEn: "21:9 Dock",
    src: "/assets/screens/v23_01_ultrawide_2560x1080.png",
    w: 5120,
    h: 2160,
    capId: "Obsidian Craft — Tampilan Ultrawide 21:9 dengan dock Adegan/Layer & Live Feed penuh tanpa terpotong.",
    capEn: "Obsidian Craft — Uncropped Ultrawide 21:9 workspace showing Scenes/Layers & Live Feed docks.",
  },
  {
    code: "CH 03",
    mode: "single",
    tag: "CH 03 • SAKUGA",
    labelId: "Sakuga UI",
    labelEn: "Sakuga UI",
    src: "/assets/screens/v23_07_sakuga_paper_vfx_1380x860.png",
    w: 2760,
    h: 1720,
    capId: "Sakuga Paper — Tema cel-shaded bersih dengan Stamp Aksi Sakuga opsional di pojok kanan-bawah.",
    capEn: "Sakuga Paper — Clean cel-shaded skin with optional corner Manga Action Stamp.",
  },
  {
    code: "CH 04",
    mode: "single",
    tag: "CH 04 • HUB 20",
    labelId: "20 Overlay",
    labelEn: "20 Overlays",
    src: "/assets/screens/v23_10_overlay_gallery_20_templates_1380x860.png",
    w: 2760,
    h: 1720,
    capId: "Galeri 20 Broadcast Overlay Studios gratis & bisa diedit (Horor, Anti-Mainstream, Sakuga-20, Hero).",
    capEn: "Gallery of 20 free editable Broadcast Overlay Studios (Horror, Anti-Mainstream, Sakuga-20, Hero).",
  },
  {
    code: "CH 05",
    mode: "single",
    tag: "CH 05 • CAM HP",
    labelId: "Kamera HP",
    labelEn: "Mobile Cam",
    src: "/assets/screens/v23_11_mobile_webcam_qr_usb_1380x860.png",
    w: 2760,
    h: 1720,
    capId: "Webcam HP Wired USB (ADB/scrcpy) & Wireless Wi-Fi QR tanpa instal driver pihak ketiga berbayar.",
    capEn: "Phone-as-Webcam via Wired USB ADB/scrcpy & Wireless Wi-Fi QR with zero paid drivers.",
  },
  {
    code: "CH 06",
    mode: "single",
    tag: "CH 06 • 15S CHECK",
    labelId: "Pra-Live 15d",
    labelEn: "15s Check",
    src: "/assets/screens/v23_09_preflight_beginner_toolkit_1380x860.png",
    w: 2760,
    h: 1720,
    capId: "Cek Pra-Live 15 Detik: loopback mic lokal, deteksi gema, dan paket 5 adegan instan pemula.",
    capEn: "15-Second Pre-Flight Check: isolated local mic loopback, echo detection, and 5-scene starter pack.",
  },
];

function overlayWireframeSvg(slug, accentHex) {
  const accent = esc(accentHex);
  if (slug === "horor") {
    return `<svg viewBox="0 0 240 64" fill="none" aria-hidden="true">
      <rect x="4" y="4" width="232" height="56" rx="4" stroke="#263040" stroke-width="1"/>
      <path d="M12 16V10h10M228 16V10h-10M12 48v6h10M228 48v6h-10" stroke="${accent}" stroke-width="1.6"/>
      <circle cx="198" cy="24" r="9" stroke="${accent}" stroke-width="1.3"/>
      <path d="M198 13v22M187 24h22" stroke="#334155" stroke-width="1"/>
      <rect x="16" y="42" width="118" height="9" rx="2" fill="#18202C" stroke="${accent}" stroke-width="1"/>
      <rect x="16" y="16" width="52" height="5" rx="2" fill="#2A3446"/>
    </svg>`;
  }
  if (slug === "hero-awal") {
    return `<svg viewBox="0 0 240 64" fill="none" aria-hidden="true">
      <rect x="4" y="4" width="232" height="56" rx="4" stroke="#263040" stroke-width="1"/>
      <rect x="14" y="12" width="64" height="36" rx="3" fill="#131922" stroke="${accent}" stroke-width="1.4"/>
      <rect x="88" y="12" width="84" height="9" rx="2" fill="${accent}" fill-opacity="0.24" stroke="${accent}" stroke-width="1"/>
      <rect x="88" y="27" width="104" height="5" rx="2" fill="#293446"/>
      <rect x="88" y="36" width="76" height="5" rx="2" fill="#202836"/>
      <rect x="180" y="12" width="46" height="40" rx="3" fill="#121720" stroke="#334155" stroke-width="1"/>
    </svg>`;
  }
  return `<svg viewBox="0 0 240 64" fill="none" aria-hidden="true">
    <rect x="4" y="4" width="232" height="56" rx="4" stroke="#263040" stroke-width="1"/>
    <path d="M12 46 38 14h82l-18 32H12Z" fill="#131922" stroke="${accent}" stroke-width="1.3"/>
    <rect x="132" y="14" width="94" height="10" rx="2" fill="#18202C" stroke="${accent}" stroke-width="1"/>
    <rect x="132" y="30" width="66" height="5" rx="2" fill="#2B3548"/>
    <rect x="132" y="40" width="88" height="6" rx="2" fill="${accent}" fill-opacity="0.28"/>
  </svg>`;
}

function copyText(lang) {
  if (lang === "id") {
    return {
      htmlLang: "id",
      title: "KansoCast — Aplikasi Live Streaming & Rekam Layar Pure Rust Alternatif OBS Gratis",
      desc: "Aplikasi live streaming & screen recorder gratis 100% Pure Rust (GPUI + wgpu) terinspirasi OBS. Dual 16:9 + 9:16, RNNoise, 7 plugin, 20 overlay editable gratis, dan 8 paket bahasa.",
      ogLocale: "id_ID",
      canonical: `${SITE_URL}/`,
      navDownload: "Unduh",
      navHub: "Source Hub",
      navBench: "Performa",
      navFaq: "FAQ",
      ctaTop: "Unduh v2.3.0 Beta",
      h1Pre: "Studio Siaran",
      h1Accent: "Pure Rust",
      h1Post: "Tanpa Bloat.",
      lead: "Terinspirasi OBS Studio dan dibangun dari nol dengan GPUI + wgpu. Siaran 16:9 + 9:16 bersamaan, RNNoise AI, 18 modul 0-byte opt-in, serta hub resmi 7 plugin, 20 broadcast overlay gratis, dan 8 paket bahasa.",
      ctaPrimary: "Unduh Windows / macOS Beta",
      ctaHub: "Jelajahi Plugin & Overlay Hub",
      specs: ["1.303 ms/frame NV12 (11.72x)", "Tanpa Telemetri", "MIT Gratis 100%"],
      mvTitle: "PRATINJAU GPUI NATIVE • DUAL 16:9 + 9:16",
      mvBadge: "SIAP SIAR",
      rack: [
        ["7 Plugin", "RHAI & WASM SANDBOX"],
        ["20 Overlay", "SAKUGA-20 • HOROR • HERO"],
        ["8 Bahasa", "UNDUHAN SHA-256 EDGE"],
        ["11.72× Lebih Cepat", "SIMD BT.709 NV12"],
      ],
      compHead: "Perbandingan Studio & Data Terukur",
      compSub: "Seluruh angka di bawah berasal dari benchmark --release 1920x1080 dan audit kode nyata tanpa klaim rekayasa.",
      thCriteria: "Kriteria",
      compRows: [
        ["Stack UI & Compositor", "100% Pure Rust (GPUI + wgpu)", "C++ / Qt", "Electron / Chromium + libobs"],
        ["Lisensi & Paywall", "MIT Gratis $0 Selamanya (tanpa tier berbayar)", "GPLv2 Gratis", "Freemium (tier Ultra berbayar)"],
        ["Output 16:9 + 9:16", "Terintegrasi serentak + Safe Zone 9:16", "Butuh plugin pihak ketiga", "Tersedia di tier berbayar"],
        ["Keamanan Stream Key", "Enkripsi Windows DPAPI & macOS Keychain", "JSON lokal plaintext", "Sinkronisasi cloud / akun"],
        ["Ekosistem & Bloat", "18 modul 0-byte opt-in + 20 overlay + 7 plugin", "Aplikasi/plugin terpisah", "Bundel berat di awal"],
      ],
      meters: [
        ["Konversi yuv SIMD BT.709 NV12 vs Skalar", "1.303 ms vs 15.276 ms (11.72x)", 92, ""],
        ["Downscale Preview Bilinear SIMD (1080p -> 540p)", "2.263 ms/frame", 84, "meter-fill--cyan"],
        ["Unit & Integration Test Workspace", "131/131 + i18n Lulus (0 Warning)", 100, ""],
        ["Keamanan Kunci Stream & ZIP Backup Redaction", "DPAPI / Keychain + TLS/SHA-256", 96, "meter-fill--warn"],
      ],
      modHead: "Matriks 18 Modul Zero-Bloat Opt-In",
      modSub: "Klik sakelar modul di bawah untuk mensimulasikan jejak memori. Modul tidak memakan RAM maupun ruang disk sampai Anda menyalakannya.",
      hubHead: "Source Hub Resmi: Overlay, Plugin & Bahasa",
      hubSub: "Preview langsung, salin checksum SHA-256, atau unduh file asli dari edge Cloudflare Workers KansoCast — seluruhnya berlisensi gratis.",
      tabOverlays: "Broadcast Overlays",
      tabPlugins: "Starter Plugins",
      tabLocales: "Paket Bahasa",
      tabSubmit: "Kirim & JSON API",
      searchOverlays: "Cari overlay (Sakuga, Horor, Solari, Retro)...",
      searchPlugins: "Cari plugin (Saweria, Twitch, WASM, HUD)...",
      catAll: "Semua (20)",
      btnPreview: "Preview",
      btnDownload: "Unduh",
      btnSource: "Kode GitHub",
      btnCopySha: "Salin SHA-256",
      moreOverlays: "Tampilkan Semua 20 Overlay (+14 lainnya)",
      lessOverlays: "Ringkas ke 6 Overlay Utama",
      langBuiltin: "Bawaan Offline",
      langOnDemand: "Unduh On-Demand",
      keyLabel: "kunci",
      submitTitleA: "Kontribusi Plugin, Overlay, atau Bahasa Baru",
      submitDescA: "Ingin plugin Rhai/WASM, template HTML overlay, atau paket bahasa komunitas Anda muncul di Source Hub KansoCast? Ikuti standar manifest repositori dan kirim Pull Request ke GitHub.",
      submitPrBtn: "Kirim Pull Request di GitHub",
      submitTitleB: "Endpoint JSON Edge & GEO Publik (CORS *)",
      submitDescB: "Konsumsi katalog langsung oleh CLI, alat komunitas, maupun AI answer engine:",
      apiCounts: { plugins: "7 Plugin", templates: "20 Overlay", locales: "8 Bahasa" },
      dlHead: "Unduh Beta & Verifikasi Transparan",
      dlSub: "Versi Beta awal belum ditandatangani sembari proses onboarding code signing gratis SignPath Foundation berjalan — verifikasi integritas biner Anda secara langsung.",
      dlStep1Title: "Unduh Paket Beta",
      dlStep1Body: "Unduh ZIP portabel Windows 10/11 x64 atau artefak .dmg macOS Apple Silicon (Metal + ScreenCaptureKit + VideoToolbox) beserta ffmpeg statis.",
      dlWinBtn: "Unduh Win64 Portable ZIP",
      dlMacBtn: "Rilis & macOS .dmg (GitHub)",
      dlStep2Title: "Verifikasi Digest SHA-256",
      dlStep2Body: "Pastikan hash berkas sama persis dengan SHA256SUMS.txt resmi sebelum mengekstrak dan menjalankan kansocast.exe.",
      dlCopyCmd: "Salin Perintah PowerShell",
      dlStep3Title: "SmartScreen & 15-Detik Pra-Live",
      dlStep3Body: "Jika Windows SmartScreen muncul pada rilis awal ini, klik More info -> Run anyway setelah cocok SHA-256, atau compile langsung dari source Rust.",
      dlReportBtn: "Kirim Laporan Uji Hardware",
      dlSignPathBtn: "Kebijakan SignPath",
      trustNote: "KansoCast gratis selamanya di bawah lisensi MIT tanpa fitur terkunci. Dukungan sukarela melalui Trakteer membantu pengujian lintas GPU & OS.",
      trakteerBtn: "Dukung di Trakteer (Opsional)",
      faqs: [
        [
          "Apakah KansoCast benar-benar gratis 100% tanpa langganan atau paywall?",
          "Ya. KansoCast berlisensi MIT. Output ganda 16:9 + 9:16, multistream RTMP/SRT, RNNoise, 20 overlay editable, 7 plugin, dan 18 modul kreator tersedia $0 tanpa versi Pro/Ultra.",
        ],
        [
          "Bagaimana cara kerja Source Hub untuk Plugin, Template Overlay, dan Paket Bahasa?",
          "Source Hub mendistribusikan file asli langsung dari Cloudflare Workers edge dan repositori GitHub resmi: preview langsung 20 HTML5 Broadcast Overlay, unduh manifest .toml/.rhai/.wat starter plugin, dan unduh JSON paket bahasa lengkap dengan verifikasi SHA-256.",
        ],
        [
          "Apakah jalan di laptop spek kentang, AMD Radeon, atau Intel QuickSync tanpa NVIDIA?",
          "Ya. KansoCast otomatis mendeteksi NVIDIA NVENC, AMD AMF, Intel QSV, Apple VideoToolbox, dan fallback CPU x264 serta software GPU WARP.",
        ],
        [
          "Mengapa ada peringatan Windows SmartScreen di rilis Beta awal?",
          "Biner Beta awal belum memiliki sertifikat tanda tangan digital komersial sementara pengajuan sertifikat open-source gratis via SignPath Foundation sedang diproses. Pengumpulan data telemetri adalah nol dan setiap rilis disertai SHA256SUMS.txt.",
        ],
      ],
      footerLegal: "Terinspirasi oleh OBS Studio; KansoCast dikembangkan independen dalam Pure Rust dan tidak berafiliasi dengan OBS Project. Tema & efek Sakuga menghormati lisensi MIT finktheartist/sakuga-vfx.",
    };
  }

  return {
    htmlLang: "en",
    title: "KansoCast — Zero-Bloat Pure Rust Live Streaming Studio & Source Hub",
    desc: "Free open-source live streaming & screen recording studio written in 100% Pure Rust (GPUI + wgpu). Dual 16:9 + 9:16 canvases, RNNoise, 7 plugins, 20 editable overlays, and 8 languages.",
    ogLocale: "en_US",
    canonical: `${SITE_URL}/en/`,
    navDownload: "Download",
    navHub: "Source Hub",
    navBench: "Benchmarks",
    navFaq: "FAQ",
    ctaTop: "Download v2.3.0 Beta",
    h1Pre: "Pure Rust",
    h1Accent: "Dual-Canvas",
    h1Post: "Studio.",
    lead: "Inspired by OBS Studio and built from scratch with GPUI + wgpu. Simultaneous 16:9 + 9:16 streaming, built-in RNNoise, 18 zero-byte opt-in modules, plus the official hub for 7 plugins, 20 free overlays, and 8 language packs.",
    ctaPrimary: "Download Windows / macOS Beta",
    ctaHub: "Explore Plugin & Overlay Hub",
    specs: ["1.303 ms/frame NV12 (11.72x)", "Zero Telemetry", "MIT Free Forever"],
    mvTitle: "NATIVE GPUI MULTIVIEW • DUAL 16:9 + 9:16",
    mvBadge: "READY",
    rack: [
      ["7 Plugins", "RHAI & WASM SANDBOX"],
      ["20 Overlays", "SAKUGA-20 • HORROR • HERO"],
      ["8 Languages", "SHA-256 EDGE PACKS"],
      ["11.72× Faster", "SIMD BT.709 NV12"],
    ],
    compHead: "Studio Comparison & Measured Benchmarks",
    compSub: "Every number below comes directly from measured 1920x1080 --release runs and verified workspace audits.",
    thCriteria: "Criteria",
    compRows: [
      ["UI & Compositor Stack", "100% Pure Rust (GPUI + wgpu)", "C++ / Qt", "Electron / Chromium + libobs"],
      ["License & Paywalls", "MIT Free $0 Forever (no paid tiers)", "GPLv2 Free", "Freemium (paid Ultra tiers)"],
      ["Dual 16:9 + 9:16 Output", "Built-in simultaneous + 9:16 Safe Zone", "Requires 3rd-party plugin", "Paid tier / bundled"],
      ["Stream Key Security", "Encrypted at rest (Windows DPAPI / macOS Keychain)", "Plaintext local JSON", "Cloud / account backed"],
      ["Ecosystem & Footprint", "18 0-byte opt-in modules + 20 overlays + 7 plugins", "External apps & plugins", "Heavy upfront bundle"],
    ],
    meters: [
      ["yuv SIMD BT.709 NV12 vs Scalar", "1.303 ms vs 15.276 ms (11.72x)", 92, ""],
      ["Bilinear SIMD Preview Downscale (1080p -> 540p)", "2.263 ms/frame", 84, "meter-fill--cyan"],
      ["Workspace Unit & Integration Suite", "131/131 + i18n Passing (0 Warnings)", 100, ""],
      ["Key Encryption & Backup Redaction", "DPAPI / Keychain + TLS/SHA-256", 96, "meter-fill--warn"],
    ],
    modHead: "18 Zero-Bloat Opt-In Module Matrix",
    modSub: "Toggle modules below to inspect how KansoCast keeps memory and disk usage at zero until you explicitly turn a feature on.",
    hubHead: "Official Source Hub: Overlays, Plugins & Languages",
    hubSub: "Preview live overlays, copy SHA-256 digests, or download official packages directly from KansoCast's Cloudflare Workers edge.",
    tabOverlays: "Broadcast Overlays",
    tabPlugins: "Starter Plugins",
    tabLocales: "Language Packs",
    tabSubmit: "Submit & Edge API",
    searchOverlays: "Search overlays (Sakuga, Horror, Solari, Retro)...",
    searchPlugins: "Search plugins (Saweria, Twitch, WASM, HUD)...",
    catAll: "All (20)",
    btnPreview: "Live Preview",
    btnDownload: "Download",
    btnSource: "GitHub Source",
    btnCopySha: "Copy SHA-256",
    moreOverlays: "Show All 20 Overlays (+14 more)",
    lessOverlays: "Show Top 6 Overlays",
    langBuiltin: "Built-in Offline",
    langOnDemand: "On-Demand Download",
    keyLabel: "keys",
    submitTitleA: "Submit a Community Plugin, Overlay, or Language",
    submitDescA: "Want your Rhai/WASM .kansoplugin package, custom HTML overlay studio, or language JSON pack listed in KansoCast's official Source Hub? Follow the repo manifest rules and open a Pull Request.",
    submitPrBtn: "Open Pull Request on GitHub",
    submitTitleB: "Public Edge JSON API & GEO Endpoints (CORS *)",
    submitDescB: "Live structured catalogs served directly at the Cloudflare edge for tools, apps, and AI answer engines:",
    apiCounts: { plugins: "7 Plugins", templates: "20 Overlays", locales: "8 Languages" },
    dlHead: "Download Beta & Transparent Integrity Verification",
    dlSub: "Early beta builds are unsigned while free open-source code signing onboarding via SignPath Foundation proceeds — verify every binary directly.",
    dlStep1Title: "Download Beta Package",
    dlStep1Body: "Grab the Windows 10/11 x64 portable ZIP or macOS Apple Silicon .dmg (Metal + ScreenCaptureKit + VideoToolbox) with static ffmpeg.",
    dlWinBtn: "Download Win64 Portable ZIP",
    dlMacBtn: "Releases & macOS .dmg (GitHub)",
    dlStep2Title: "Verify SHA-256 Digest",
    dlStep2Body: "Confirm the archive checksum matches the published SHA256SUMS.txt before extracting and running kansocast.exe.",
    dlCopyCmd: "Copy PowerShell Command",
    dlStep3Title: "SmartScreen & 15s Pre-Flight",
    dlStep3Body: "If Windows SmartScreen warns on this early beta build, choose More info -> Run anyway after matching SHA-256, or compile directly from Rust source.",
    dlReportBtn: "Submit Hardware Test Report",
    dlSignPathBtn: "SignPath Policy",
    trustNote: "KansoCast is MIT-licensed and $0 forever with zero locked features. Voluntary Trakteer support funds cross-GPU & cross-OS beta hardware testing.",
    trakteerBtn: "Support via Trakteer (Optional)",
    faqs: [
      [
        "Is KansoCast truly 100% free with no subscriptions or paywalls?",
        "Yes. KansoCast is MIT-licensed open-source software. Dual 16:9 + 9:16 output, multistream RTMP/SRT, RNNoise, 20 editable overlays, 7 starter plugins, and all 18 opt-in modules cost $0 with no Pro/Ultra tier.",
      ],
      [
        "How does the Cloudflare Source Hub serve plugins, overlays, and language packs?",
        "The Source Hub serves native files directly from Cloudflare Workers edge alongside machine-readable JSON catalogs (/api/*.json): live HTML5 preview for all 20 Broadcast Overlays, direct starter plugin manifests & scripts, and SHA-256 verified JSON language packs.",
      ],
      [
        "Does it work on AMD Radeon, Intel QuickSync, or laptops without NVIDIA?",
        "Yes. KansoCast automatically detects NVIDIA NVENC, AMD AMF, Intel QSV, Apple VideoToolbox, and x264 CPU + WARP fallback.",
      ],
      [
        "Why does Windows SmartScreen warn on the early Beta binary?",
        "Early v2.3.0-beta.1 binaries are unsigned while SignPath Foundation open-source code signing onboarding is underway. Zero telemetry is collected and every release ships verifiable SHA-256 hashes.",
      ],
    ],
    footerLegal: "Inspired by OBS Studio; KansoCast is developed independently in Pure Rust and is not affiliated with the OBS Project. Sakuga UI/VFX acknowledges MIT-licensed finktheartist/sakuga-vfx.",
  };
}

export function renderPage({ lang, plugins, templates, locales }) {
  const c = copyText(lang);
  const categories = [...new Set(templates.map((t) => t.category))];
  const schemaGraph = {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "SoftwareApplication",
        name: "KansoCast",
        applicationCategory: "MultimediaApplication",
        operatingSystem: "Windows 10, Windows 11, macOS Apple Silicon",
        softwareVersion: "2.3.0-beta.1",
        license: "https://opensource.org/licenses/MIT",
        url: c.canonical,
        downloadUrl: WIN_ZIP_URL,
        screenshot: `${SITE_URL}/og-image.png`,
        description: c.desc,
        offers: {
          "@type": "Offer",
          price: "0",
          priceCurrency: "USD",
        },
        featureList: [
          "100% Pure Rust GPUI + wgpu native UI & compositor",
          "Simultaneous 16:9 Landscape + 9:16 Portrait dual output",
          "Built-in RNNoise AI audio denoising",
          "18 zero-bloat opt-in creator modules",
          "20 free editable HTML5 & native Broadcast Overlay Studios",
          "7 official starter Rhai & WASM plugins",
          "8 studio languages with SHA-256 on-demand packs",
        ],
      },
      {
        "@type": "FAQPage",
        mainEntity: c.faqs.map(([q, a]) => ({
          "@type": "Question",
          name: q,
          acceptedAnswer: { "@type": "Answer", text: a },
        })),
      },
      {
        "@type": "ItemList",
        name: "KansoCast Official Source Hub Catalog",
        numberOfItems: templates.length + plugins.length + locales.length,
        itemListElement: [
          ...plugins.slice(0, 4).map((p, idx) => ({
            "@type": "ListItem",
            position: idx + 1,
            name: `${p.name} (${p.runtime})`,
            url: `${SITE_URL}${p.manifestUrl}`,
          })),
          ...templates.slice(0, 4).map((t, idx) => ({
            "@type": "ListItem",
            position: idx + 5,
            name: `${t.title} [${localizedCat(t.category, lang)}]`,
            url: `${SITE_URL}${t.previewUrl}`,
          })),
        ],
      },
    ],
  };

  const pluginCards = plugins
    .map((p) => {
      const desc = lang === "id" ? PLUGIN_DESC_ID[p.id] || p.description : p.description;
      const visLabel = localizedVisibility(p.visibility, lang);
      return `
      <article class="hub-item" data-search="${esc(`${p.id} ${p.name} ${p.runtime} ${desc} ${p.author}`)}">
        <div>
          <div class="hub-item-top">
            <div>
              <h3 class="hub-item-title">${esc(p.name)}</h3>
              <span class="mono" style="font-size:12px;color:var(--muted)">${esc(p.id)} • v${esc(p.version)}</span>
            </div>
            <span class="chip ${p.runtime === "wasm" ? "chip--cyan" : "chip--amber"}">${esc(p.runtime.toUpperCase())}</span>
          </div>
          <p class="hub-item-desc" style="margin-top:10px">${esc(desc)}</p>
        </div>
        <div class="hub-item-actions">
          <span class="chip">${esc(visLabel)}</span>
          <div class="btn-row" style="flex-wrap:wrap">
            <a class="btn btn-deck btn-sm" href="${esc(p.entryUrl)}" download>${ICONS.download} <span>${esc(c.btnDownload)}</span></a>
            <a class="btn btn-deck btn-sm" href="${esc(p.manifestUrl)}" download="plugin.toml"><span class="mono">plugin.toml</span></a>
            <a class="btn btn-deck btn-sm" href="${esc(p.githubUrl)}" target="_blank" rel="noopener">${ICONS.external} <span>${esc(c.btnSource)}</span></a>
          </div>
        </div>
      </article>`;
    })
    .join("\n");

  const templateCards = templates
    .map((t, idx) => {
      const slug = catSlug(t.category);
      const catLabel = localizedCat(t.category, lang);
      const summary = lang === "en" ? TEMPLATE_SUMMARY_EN[t.id] || t.summary : t.summary;
      return `
      <article class="hub-item" data-cat="${esc(slug)}" data-extra="${idx >= 6 ? "true" : "false"}" data-search="${esc(`${t.id} ${t.title} ${catLabel} ${summary}`)}">
        <div>
          <div class="overlay-thumb">
            ${overlayWireframeSvg(slug, t.accentHex)}
            <div class="overlay-thumb-meta">
              <span class="mono">${esc(t.nativePresetId)}</span>
              <span class="mono">${esc(t.sizeLabel)}</span>
            </div>
          </div>
          <div class="hub-item-top">
            <h3 class="hub-item-title">${esc(t.title)}</h3>
            <span class="chip"><span class="swatch-dot" style="background:${esc(t.accentHex)}"></span>${esc(catLabel)}</span>
          </div>
          <p class="hub-item-desc" style="margin-top:8px">${esc(summary)}</p>
        </div>
        <div class="hub-item-actions">
          <a class="btn btn-crimson btn-sm" href="${esc(t.previewUrl)}" target="_blank" rel="noopener">${ICONS.play} <span>${esc(c.btnPreview)}</span></a>
          <a class="btn btn-deck btn-sm" href="${esc(t.downloadUrl)}" download="${esc(t.filename)}">${ICONS.download} <span>${esc(c.btnDownload)}</span></a>
        </div>
      </article>`;
    })
    .join("\n");

  const localeCards = locales
    .map((l) => {
      const regObj = LOCALE_REGION_I18N[l.code];
      const regionText = regObj ? regObj[lang] || l.region : l.region;
      return `
      <article class="hub-item">
        <div>
          <div class="hub-item-top">
            <div>
              <h3 class="hub-item-title">${esc(l.nativeName)} <span class="mono" style="font-size:12px;color:var(--tally-cyan)">(${esc(l.code)})</span></h3>
              <span class="mono" style="font-size:12px;color:var(--muted)">${esc(l.name)} • ${esc(l.keysCount)} ${esc(c.keyLabel)} • ${esc(l.sizeLabel)}</span>
            </div>
            <span class="chip ${l.builtin ? "chip--green" : "chip--cyan"}">${esc(l.builtin ? c.langBuiltin : c.langOnDemand)}</span>
          </div>
          <p class="hub-item-desc" style="margin-top:10px">${esc(regionText)}</p>
        </div>
        <div class="hub-item-actions">
          <button type="button" class="btn btn-deck btn-sm" data-copy="${esc(l.sha256)}">${ICONS.copy} <span>${esc(c.btnCopySha)}</span></button>
          <a class="btn btn-deck btn-sm" href="${esc(l.downloadUrl)}" download="${esc(`${l.code}.json`)}">${ICONS.download} <span class="mono">${esc(`${l.code}.json`)}</span></a>
        </div>
      </article>`;
    })
    .join("\n");

  return `<!doctype html>
<html lang="${c.htmlLang}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${esc(c.title)}</title>
  <meta name="description" content="${esc(c.desc)}" />
  <meta name="robots" content="index,follow,max-image-preview:large" />
  <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
  <link rel="canonical" href="${c.canonical}" />
  <link rel="alternate" hreflang="id" href="${SITE_URL}/" />
  <link rel="alternate" hreflang="en" href="${SITE_URL}/en/" />
  <link rel="alternate" hreflang="x-default" href="${SITE_URL}/" />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="KansoCast" />
  <meta property="og:locale" content="${c.ogLocale}" />
  <meta property="og:url" content="${c.canonical}" />
  <meta property="og:title" content="${esc(c.title)}" />
  <meta property="og:description" content="${esc(c.desc)}" />
  <meta property="og:image" content="${SITE_URL}/og-image.png" />
  <meta property="og:image:width" content="1200" />
  <meta property="og:image:height" content="630" />
  <meta name="twitter:card" content="summary_large_image" />
  <meta name="twitter:title" content="${esc(c.title)}" />
  <meta name="twitter:description" content="${esc(c.desc)}" />
  <meta name="twitter:image" content="${SITE_URL}/og-image.png" />
  <link rel="stylesheet" href="/styles.css" />
  <script type="application/ld+json">${JSON.stringify(schemaGraph)}</script>
</head>
<body>
  <a class="skip-link" href="#main-content">${lang === "id" ? "Langsung ke konten utama" : "Skip to main content"}</a>

  <header class="tally-header">
    <div class="wrap tally-header-inner">
      <a class="brand-link" href="${lang === "id" ? "/" : "/en/"}">
        <span class="tally-led" aria-hidden="true"></span>
        <span>KansoCast</span>
      </a>
      <nav class="top-nav" aria-label="Primary">
        <a href="#download">${esc(c.navDownload)}</a>
        <a href="#hub">${esc(c.navHub)}</a>
        <a href="#benchmarks">${esc(c.navBench)}</a>
        <a href="#faq">${esc(c.navFaq)}</a>
      </nav>
      <div class="top-actions">
        <div class="lang-switch" aria-label="Language switcher">
          <a href="/" class="${lang === "id" ? "active" : ""}" hreflang="id">ID</a>
          <a href="/en/" class="${lang === "en" ? "active" : ""}" hreflang="en">EN</a>
        </div>
        <a class="btn btn-deck btn-sm btn-gh-top" href="${REPO_URL}" target="_blank" rel="noopener" aria-label="GitHub">${ICONS.code} <span class="gh-label">GitHub</span></a>
        <a class="btn btn-crimson btn-sm btn-cta-top" href="#download">${ICONS.download} <span class="cta-top-full">${esc(c.ctaTop)}</span><span class="cta-top-short">${esc(c.btnDownload)}</span></a>
      </div>
    </div>
  </header>

  <main id="main-content">
    <section class="hero-stage">
      <div class="wrap hero-grid">
        <div class="hero-copy">
          <h1>${esc(c.h1Pre)} <span class="tally-accent">${esc(c.h1Accent)}</span> ${esc(c.h1Post)}</h1>
          <p class="hero-lead">${esc(c.lead)}</p>
          <div class="hero-cta-row">
            <a id="cta-download-primary" class="btn btn-crimson" href="#download">${ICONS.download} <span>${esc(c.ctaPrimary)}</span></a>
            <a class="btn btn-deck" href="#hub">${ICONS.globe} <span>${esc(c.ctaHub)}</span></a>
          </div>
          <div class="hero-spec-readout">
            <span class="mono">${esc(c.specs[0])}</span>
            <span class="hero-spec-sep" aria-hidden="true">/</span>
            <span>${esc(c.specs[1])}</span>
            <span class="hero-spec-sep" aria-hidden="true">/</span>
            <span>${esc(c.specs[2])}</span>
          </div>
        </div>

        <div class="multiview-bay">
          <div class="bay-topbar">
            <span class="bay-tally"><span class="tally-led" aria-hidden="true"></span> <span id="mv-tag" class="mono">${esc(CHANNELS[0].tag)}</span></span>
            <span class="bay-topbar-label">${esc(c.mvTitle)}</span>
            <span class="chip chip--green">${esc(c.mvBadge)}</span>
          </div>
          <div class="bay-frame">
            <div id="mv-dual" class="bay-dual">
              <div class="bay-slot bay-slot--pgm">
                <span class="bay-slot-tag">PGM 16:9</span>
                <img src="${esc(CHANNELS[0].src)}" alt="${esc(lang === "id" ? CHANNELS[0].capId : CHANNELS[0].capEn)}" width="${CHANNELS[0].w}" height="${CHANNELS[0].h}" loading="eager" />
              </div>
              <div class="bay-slot bay-slot--vrt">
                <span class="bay-slot-tag">VRT 9:16</span>
                <img src="${esc(CHANNELS[0].srcSecondary)}" alt="KansoCast 9:16 Portrait Safe Zone canvas" width="${CHANNELS[0].wSecondary}" height="${CHANNELS[0].hSecondary}" loading="eager" />
              </div>
            </div>
            <img id="mv-screen" src="${esc(CHANNELS[1].src)}" alt="${esc(lang === "id" ? CHANNELS[1].capId : CHANNELS[1].capEn)}" width="${CHANNELS[1].w}" height="${CHANNELS[1].h}" loading="lazy" hidden />
          </div>
          <div class="bay-caption">
            <span id="mv-caption">${esc(lang === "id" ? CHANNELS[0].capId : CHANNELS[0].capEn)}</span>
            <a class="chip" href="#hub">${esc(c.navHub)}</a>
          </div>
          <div class="channel-strip" role="tablist" aria-label="GPUI Capture Channels">
            ${CHANNELS.map(
              (ch, i) => `
              <button type="button" class="ch-btn" role="tab" aria-selected="${i === 0 ? "true" : "false"}"
                data-ch-mode="${esc(ch.mode)}"
                data-ch-src="${esc(ch.src)}"
                data-ch-w="${ch.w}"
                data-ch-h="${ch.h}"
                data-ch-tag="${esc(ch.tag)}"
                data-ch-caption="${esc(lang === "id" ? ch.capId : ch.capEn)}"><span class="ch-code mono">${esc(ch.code)}</span><span class="ch-name">${esc(lang === "id" ? ch.labelId : ch.labelEn)}</span></button>`
            ).join("")}
          </div>
        </div>
      </div>
    </section>

    <section class="rack-strip" aria-label="Verified platform highlights">
      <div class="wrap rack-grid">
        ${c.rack
          .map(
            ([val, lbl]) => `
          <div class="rack-cell">
            <span class="rack-val">${esc(val)}</span>
            <span class="rack-lbl">${esc(lbl)}</span>
          </div>`
          )
          .join("")}
      </div>
    </section>

    <section id="benchmarks" class="band">
      <div class="wrap">
        <div class="section-head">
          <div>
            <h2>${esc(c.compHead)}</h2>
            <p>${esc(c.compSub)}</p>
          </div>
        </div>
        <div class="split-board">
          <div class="table-shell">
            <table class="spec-table">
              <thead>
                <tr>
                  <th>${esc(c.thCriteria)}</th>
                  <th class="col-kc">KansoCast (Pure Rust)</th>
                  <th>OBS Studio</th>
                  <th>Streamlabs Desktop</th>
                </tr>
              </thead>
              <tbody>
                ${c.compRows
                  .map(
                    ([k, kc, obs, sl]) => `
                  <tr>
                    <td data-col="${esc(c.thCriteria)}">${esc(k)}</td>
                    <td class="col-kc" data-col="KansoCast (Pure Rust)">${esc(kc)}</td>
                    <td data-col="OBS Studio">${esc(obs)}</td>
                    <td data-col="Streamlabs Desktop">${esc(sl)}</td>
                  </tr>`
                  )
                  .join("")}
              </tbody>
            </table>
          </div>
          <div class="meter-panel">
            ${c.meters
              .map(
                ([name, val, pct, cls]) => `
              <div class="meter-row">
                <div class="meter-meta"><span>${esc(name)}</span><span class="mono">${esc(val)}</span></div>
                <div class="meter-bar"><div class="meter-fill ${cls}" style="width:${pct}%"></div></div>
              </div>`
              )
              .join("")}
          </div>
        </div>
      </div>
    </section>

    <section class="band band--deck">
      <div class="wrap">
        <div class="section-head">
          <div>
            <h2>${esc(c.modHead)}</h2>
            <p>${esc(c.modSub)}</p>
          </div>
        </div>
        <div class="module-console">
          <div class="module-bar-head">
            <span id="module-tally" class="module-status-pill">
              <span class="tally-led tally-led--green" aria-hidden="true"></span>
              <span id="module-tally-text">${lang === "id" ? "0 / 18 aktif = 0 B beban di latar belakang" : "0 / 18 active = 0 B background footprint"}</span>
            </span>
            <span class="mono" style="font-size:12px;color:var(--muted)">ModuleManager • %APPDATA%\\KansoCast\\modules</span>
          </div>
          <div class="module-switches">
            ${MODULES_18.map(
              (m) => `
              <button type="button" class="mod-key" aria-pressed="false">
                <span>${esc(m)}</span>
                <span class="mod-dot" aria-hidden="true"></span>
              </button>`
            ).join("")}
          </div>
        </div>
      </div>
    </section>

    <section id="hub" class="band">
      <div class="wrap">
        <div class="section-head">
          <div>
            <h2>${esc(c.hubHead)}</h2>
            <p>${esc(c.hubSub)}</p>
          </div>
        </div>

        <div class="hub-controls">
          <div class="tab-row" role="tablist" aria-label="Source Hub Catalog Tabs">
            <button type="button" class="hub-tab" role="tab" aria-selected="true" data-tab="hub-templates">
              <span>${esc(c.tabOverlays)}</span>
              <span class="hub-tab-count">${templates.length}</span>
            </button>
            <button type="button" class="hub-tab" role="tab" aria-selected="false" data-tab="hub-plugins">
              <span>${esc(c.tabPlugins)}</span>
              <span class="hub-tab-count">${plugins.length}</span>
            </button>
            <button type="button" class="hub-tab" role="tab" aria-selected="false" data-tab="hub-locales">
              <span>${esc(c.tabLocales)}</span>
              <span class="hub-tab-count">${locales.length}</span>
            </button>
            <button type="button" class="hub-tab" role="tab" aria-selected="false" data-tab="hub-submit">
              <span>${esc(c.tabSubmit)}</span>
            </button>
          </div>
        </div>

        <div id="hub-templates" class="hub-panel" role="tabpanel">
          <div class="hub-controls">
            <div class="filter-group" aria-label="Overlay category filters">
              <button type="button" class="cat-pill active" data-cat="ALL">${esc(c.catAll)}</button>
              ${categories
                .map(
                  (cat) =>
                    `<button type="button" class="cat-pill" data-cat="${esc(catSlug(cat))}">${esc(localizedCat(cat, lang))}</button>`
                )
                .join("")}
            </div>
            <label class="sr-only" for="hub-search">${esc(c.searchOverlays)}</label>
            <input id="hub-search" class="search-input" type="search" placeholder="${esc(c.searchOverlays)}" />
          </div>
          <div id="overlay-grid" class="hub-grid">${templateCards}</div>
          <div class="hub-more-wrap">
            <button type="button" id="btn-toggle-overlays" class="btn btn-deck btn-sm" aria-expanded="false"
              data-label-more="${esc(c.moreOverlays)}"
              data-label-less="${esc(c.lessOverlays)}"><span>${esc(c.moreOverlays)}</span></button>
          </div>
        </div>

        <div id="hub-plugins" class="hub-panel" role="tabpanel" hidden>
          <div class="hub-controls">
            <span class="chip chip--cyan">Rhai Hot-Reload + WASM (wasmi) • PLUGIN_SDK.md</span>
            <label class="sr-only" for="plugin-search">${esc(c.searchPlugins)}</label>
            <input id="plugin-search" class="search-input" type="search" placeholder="${esc(c.searchPlugins)}" />
          </div>
          <div class="hub-grid">${pluginCards}</div>
        </div>

        <div id="hub-locales" class="hub-panel" role="tabpanel" hidden>
          <div class="hub-grid">${localeCards}</div>
        </div>

        <div id="hub-submit" class="hub-panel" role="tabpanel" hidden>
          <div class="submit-grid">
            <div class="console-box">
              <h3>${esc(c.submitTitleA)}</h3>
              <p class="hub-item-desc">${esc(c.submitDescA)}</p>
              <div class="code-block">plugins/&lt;your-plugin&gt;/plugin.toml + main.rhai
templates/broadcast-overlays/&lt;your-overlay&gt;.html
locales/&lt;lang-code&gt;.json (121 matching keys, LF UTF-8)</div>
              <div class="btn-row">
                <a class="btn btn-crimson btn-sm" href="${REPO_URL}/pulls" target="_blank" rel="noopener">${ICONS.external} <span>${esc(c.submitPrBtn)}</span></a>
                <a class="btn btn-deck btn-sm" href="${REPO_URL}/blob/main/PLUGIN_SDK.md" target="_blank" rel="noopener">${ICONS.code} <span class="mono">PLUGIN_SDK.md</span></a>
              </div>
            </div>
            <div class="console-box">
              <h3>${esc(c.submitTitleB)}</h3>
              <p class="hub-item-desc">${esc(c.submitDescB)}</p>
              <div class="api-list">
                <a class="api-row" href="/api/catalog.json" target="_blank" rel="noopener"><span>GET /api/catalog.json</span><span>JSON</span></a>
                <a class="api-row" href="/api/plugins.json" target="_blank" rel="noopener"><span>GET /api/plugins.json</span><span>${esc(c.apiCounts.plugins)}</span></a>
                <a class="api-row" href="/api/templates.json" target="_blank" rel="noopener"><span>GET /api/templates.json</span><span>${esc(c.apiCounts.templates)}</span></a>
                <a class="api-row" href="/api/locales.json" target="_blank" rel="noopener"><span>GET /api/locales.json</span><span>${esc(c.apiCounts.locales)}</span></a>
                <a class="api-row" href="/llms.txt" target="_blank" rel="noopener"><span>GET /llms.txt</span><span>AI / GEO</span></a>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section id="download" class="band band--deck">
      <div class="wrap">
        <div class="section-head">
          <div>
            <h2>${esc(c.dlHead)}</h2>
            <p>${esc(c.dlSub)}</p>
          </div>
        </div>

        <div class="dl-steps">
          <div class="dl-box">
            <div>
              <h3>1. ${esc(c.dlStep1Title)}</h3>
              <p class="hub-item-desc" style="margin-top:8px">${esc(c.dlStep1Body)}</p>
            </div>
            <div class="btn-row" style="flex-wrap:wrap">
              <a class="btn btn-crimson btn-sm" href="${WIN_ZIP_URL}" target="_blank" rel="noopener">${ICONS.download} <span>${esc(c.dlWinBtn)}</span></a>
              <a class="btn btn-deck btn-sm" href="${RELEASE_URL}" target="_blank" rel="noopener">${ICONS.external} <span>${esc(c.dlMacBtn)}</span></a>
            </div>
          </div>

          <div class="dl-box">
            <div>
              <h3>2. ${esc(c.dlStep2Title)}</h3>
              <p class="hub-item-desc" style="margin-top:8px">${esc(c.dlStep2Body)}</p>
            </div>
            <div>
              <div class="hash-box" style="margin-bottom:10px">
                <span>${WIN_ZIP_SHA}</span>
              </div>
              <div class="btn-row" style="flex-wrap:wrap">
                <button type="button" class="btn btn-deck btn-sm" data-copy="Get-FileHash .\\KansoCast-v2.3.0-win64-portable.zip -Algorithm SHA256">${ICONS.copy} <span>${esc(c.dlCopyCmd)}</span></button>
                <a class="btn btn-deck btn-sm" href="${SHA_TXT_URL}" target="_blank" rel="noopener"><span class="mono">SHA256SUMS.txt</span></a>
              </div>
            </div>
          </div>

          <div class="dl-box">
            <div>
              <h3>3. ${esc(c.dlStep3Title)}</h3>
              <p class="hub-item-desc" style="margin-top:8px">${esc(c.dlStep3Body)}</p>
            </div>
            <div class="btn-row" style="flex-wrap:wrap">
              <a class="btn btn-deck btn-sm" href="${REPO_URL}/issues/new?template=hardware_test_report.yml" target="_blank" rel="noopener">${ICONS.shield} <span>${esc(c.dlReportBtn)}</span></a>
              <a class="btn btn-deck btn-sm" href="${REPO_URL}/blob/main/CODE_SIGNING_POLICY.md" target="_blank" rel="noopener"><span>${esc(c.dlSignPathBtn)}</span></a>
            </div>
          </div>
        </div>

        <div class="trust-strip">
          <p class="hub-item-desc" style="max-width:72ch">${esc(c.trustNote)}</p>
          <a class="btn btn-deck btn-sm" href="${TRAKTEER_URL}" target="_blank" rel="noopener">${ICONS.heart} <span>${esc(c.trakteerBtn)}</span></a>
        </div>
      </div>
    </section>

    <section id="faq" class="band">
      <div class="wrap">
        <div class="section-head">
          <div>
            <h2>${esc(c.navFaq)}</h2>
          </div>
        </div>
        <div class="faq-list">
          ${c.faqs
            .map(
              ([q, a]) => `
            <details class="faq-item">
              <summary>${esc(q)}</summary>
              <p>${esc(a)}</p>
            </details>`
            )
            .join("")}
        </div>
      </div>
    </section>
  </main>

  <footer class="site-footer">
    <div class="wrap">
      <div class="footer-grid">
        <a class="brand-link" href="${lang === "id" ? "/" : "/en/"}">
          <span class="tally-led tally-led--green" aria-hidden="true"></span>
          <span>KansoCast</span>
        </a>
        <div class="footer-links">
          <a href="${REPO_URL}" target="_blank" rel="noopener">GitHub MIT</a>
          <a href="${REPO_URL}/discussions" target="_blank" rel="noopener">Discussions</a>
          <a href="${REPO_URL}/blob/main/SECURITY.md" target="_blank" rel="noopener">SECURITY.md</a>
          <a href="${TRAKTEER_URL}" target="_blank" rel="noopener">Trakteer</a>
          <a href="/llms.txt">llms.txt (GEO)</a>
          <a href="/sitemap.xml">sitemap.xml</a>
          <a href="/robots.txt">robots.txt</a>
          <a href="/api/catalog.json">catalog.json</a>
        </div>
      </div>
      <p class="legal-note">${esc(c.footerLegal)}</p>
    </div>
  </footer>

  <div id="copy-toast" class="toast" role="status" aria-live="polite"></div>
  <script src="/app.js" defer></script>
</body>
</html>
`;
}
