# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Static HTML/CSS/JS + Cloudflare Workers (`website/` directory with `wrangler.jsonc` static assets and lightweight edge routes for SEO/GEO metadata, `/api/*` catalog endpoints, and the Plugin/Template/Locale Source Hub)

## Users

- **Primary:** Indie live streamers, VTubers, gaming creators, and creators on low-to-mid-spec PCs in Indonesia and globally (YouTube Live, Twitch, TikTok Live) looking for a free, lightweight OBS/Streamlabs alternative without subscriptions, ads, or bloat.
- **Secondary:** Open-source contributors, Rhai/WASM `.kansoplugin` authors, HTML Broadcast Overlay designers, community translators (`locales/*.json`), and hardware beta testers (AMD AMF, Intel QSV, NVIDIA NVENC, Apple Silicon VideoToolbox).

## Product Purpose

Official promotional web home, SEO/GEO discovery hub, and community app-ecosystem source directory for **KansoCast** — converting visitors into Windows/macOS Beta downloads, GitHub Stars, hardware beta test reports, and voluntary Trakteer support while letting users and contributors browse, preview, download, and submit KansoCast plugins, 20 free editable Broadcast Overlay Studios, and 8 on-demand language packs.

## Positioning

Named after the Japanese aesthetic principle *Kanso* (簡素 — clarity and elimination of clutter), **KansoCast** is written from scratch in **100% Pure Rust** (`GPUI` + `wgpu`), inspired by OBS Studio, featuring native simultaneous **16:9 + 9:16** dual canvas rendering/output, built-in **RNNoise** denoising, **18 zero-bloat opt-in creator modules** (`0 bytes` footprint until enabled), **20 free editable Broadcast Overlay Studios**, **8 languages** (2 built-in offline + 6 SHA-256 on-demand packs), **Windows DPAPI / macOS Keychain** stream-key encryption, zero telemetry, and zero paywalls under the MIT License.

## Operating Context

Bilingual Indonesian + English (`ID` / `EN` switcher with `hreflang` SEO/GEO URLs) visited from creator desktop workstations, mobile social links, and AI search/answer engines (`/llms.txt`, JSON-LD `SoftwareApplication` + `FAQPage`, `/sitemap.xml`, `/robots.txt`). Serves both creators evaluating/downloading KansoCast and community ecosystem authors browsing, downloading, or contributing `.kansoplugin` packages, HTML overlay studios, and locale packs.

## Capabilities and Constraints

- **Host & Edge Endpoints:** Deployed on **Cloudflare Workers** (`website/`, `wrangler.jsonc`), serving static assets alongside clean edge routes (`/`, `/en`, `/hub`, `/plugins`, `/templates`, `/locales`, `/api/catalog.json`, `/api/plugins.json`, `/api/templates.json`, `/api/locales.json`, `/sitemap.xml`, `/robots.txt`, `/llms.txt`).
- **Factual Integrity:** Only cite verified repository facts and benchmarks: `1.303 ms/frame` SIMD BT.709 NV12 conversion vs `15.276 ms/frame` scalar (`11.72×` faster), `2.263 ms/frame` Bilinear SIMD `1080p -> 540p` preview downscaling, `131/131` workspace baseline tests (+ `locale_packs` 3/3 & `kansocast` 16/16), `15` WCAG themes, `20` Broadcast Overlays, `18` opt-in modules, `8` languages, `7` starter plugins, `MIT` License, and `v2.3.0-beta.1` Windows x64 portable ZIP + macOS Apple Silicon `.dmg` CI builds.
- **No Fabricated Social Proof:** No invented user counts, customer quotes, paid tiers, or fake testimonials.
- **Undecided Fact:** Custom production domain name is undecided (deploys initially to `*.workers.dev` until the user binds a custom domain in Cloudflare Dashboard).

## Brand Commitments

- **Identity & Attribution:** **KansoCast** is inspired by OBS Studio and explicitly states it is independent and unaffiliated with the OBS Project; Sakuga UI/VFX acknowledges MIT-licensed `finktheartist/sakuga-vfx`.
- **Transparent Early Beta Trust:** Explicitly discloses unsigned early-beta Windows SmartScreen / macOS Gatekeeper notes alongside `SignPath Foundation` open-source code signing onboarding (`CODE_SIGNING_POLICY.md`), `SHA256SUMS.txt` verification, and one-command source compilation.
- **Free Forever + Voluntary Support:** 100% free MIT features forever with zero "Pro/Ultra" upsell; voluntary community support links only to Trakteer (`https://trakteer.id/ngodingbareng/gift`) and `.github/FUNDING.yml`.
- **Anti-Toxic Community:** Follows `CODE_OF_CONDUCT.md` for welcoming Indonesia & global creator collaboration.

## Evidence on Hand

- `docs/screenshots/v23_01..v23_13*.png` — 13 real native GPUI captures (Ultrawide, Portrait, Half-Screen, Laptop On-Air, Canvas Edit, Live Feed Popout, Sakuga Paper, Sakuga Manga Ink, Pre-Flight Check, 20-Overlay Gallery, Mobile Webcam QR/USB, `Ctrl+K` Command Palette, Language Pack Manager).
- `plugins/` — 7 real starter plugins with `plugin.toml` manifests (`id-donations`, `live-hud`, `multi-chat`, `stream-alerts`, `twitch-live`, `wasm-ticker`, `youtube-live`).
- `templates/broadcast-overlays/` — 20 real editable HTML Broadcast Overlay Studios across `Horor` (3), `Anti-Mainstream` (8 incl. `Sakuga-20`), and `Hero & Awal` (9).
- `locales/` — 8 real UTF-8 LF JSON language packs with verified SHA-256 checksums (`id`, `en`, `ja`, `es`, `pt-BR`, `ko`, `zh-Hans`, `fr`).
- GitHub Release `v2.3.0-beta.1` (`https://github.com/hayoguyshehe/kanso-cast/releases/tag/v2.3.0-beta.1` with `KansoCast-v2.3.0-win64-portable.zip` and `SHA256SUMS.txt`).
- **Confirmed Absence:** No third-party press reviews or user testimonials exist on hand — never fabricate any.

## Product Principles

1. **Zero-bloat transparency:** Prove Pure Rust speed, zero telemetry, and opt-in modularity using real GPUI captures and measured benchmarks.
2. **Dual-purpose clarity:** Make downloading KansoCast effortless within seconds while offering a genuinely useful Source Hub for plugins, 20 overlays, and 8 language packs.
3. **Search & AI-engine readiness (SEO + GEO):** Ship clean semantic HTML, bilingual `ID`/`EN` canonical links & `hreflang`, rich JSON-LD (`SoftwareApplication`, `FAQPage`, `ItemList`), and a structured `/llms.txt`.
4. **Honest beta trust:** Present unsigned-beta SmartScreen guidance and SHA-256 verification transparently so creators know the binary is safe and verifiable.

## Accessibility & Inclusion

WCAG AA contrast compliance (`>= 4.5:1` body text, `>= 3:1` large text & UI controls), full keyboard navigation and visible focus rings, semantic landmark hierarchy, `prefers-reduced-motion` support, and bilingual Indonesian (`id`) + English (`en`) parity across all copy and controls.
