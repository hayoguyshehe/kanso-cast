---
name: KansoCast
description: Zero-bloat Pure Rust live streaming studio and Cloudflare Edge Source Hub built on an anodized Broadcast Tally Deck interface.
colors:
  anodized-void: "#0D1016"
  chassis-deck: "#14181F"
  hardware-key: "#1B212C"
  hardware-key-hover: "#232A38"
  panel-ink: "#EEF2F6"
  muted-readout: "#94A3B8"
  secondary-ink: "#CBD5E1"
  rack-rule: "#242C38"
  rack-rule-hi: "#334155"
  program-crimson: "#C8143C"
  crimson-active: "#A60F30"
  tally-red: "#F43F5E"
  tally-green: "#10B981"
  tally-amber: "#F59E0B"
  tally-cyan: "#38BDF8"
  on-crimson: "#FFFFFF"
typography:
  display:
    fontFamily: "\"Barlow Condensed\", sans-serif"
    fontSize: "4.75rem"
    fontWeight: 700
    lineHeight: 0.94
    letterSpacing: "-0.02em"
  headline:
    fontFamily: "\"Barlow Condensed\", sans-serif"
    fontSize: "2.85rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-0.015em"
  title:
    fontFamily: "\"Manrope\", sans-serif"
    fontSize: "1.125rem"
    fontWeight: 800
    lineHeight: 1.25
    letterSpacing: "0em"
  body:
    fontFamily: "\"Manrope\", sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.6
    letterSpacing: "0em"
  label-mono:
    fontFamily: "\"JetBrains Mono\", monospace"
    fontSize: "0.75rem"
    fontWeight: 700
    lineHeight: 1.3
    letterSpacing: "0.02em"
rounded:
  sm: "6px"
  md: "12px"
  pill: "99px"
spacing:
  xs: "6px"
  sm: "12px"
  md: "20px"
  lg: "28px"
  band: "64px"
components:
  button-crimson:
    backgroundColor: "{colors.program-crimson}"
    textColor: "{colors.on-crimson}"
    rounded: "{rounded.sm}"
    padding: "11px 18px"
  button-crimson-hover:
    backgroundColor: "{colors.crimson-active}"
    textColor: "{colors.on-crimson}"
    rounded: "{rounded.sm}"
    padding: "11px 18px"
  button-deck:
    backgroundColor: "{colors.hardware-key}"
    textColor: "{colors.panel-ink}"
    rounded: "{rounded.sm}"
    padding: "11px 18px"
  button-deck-hover:
    backgroundColor: "{colors.hardware-key-hover}"
    textColor: "{colors.panel-ink}"
    rounded: "{rounded.sm}"
    padding: "11px 18px"
  hub-card:
    backgroundColor: "{colors.chassis-deck}"
    textColor: "{colors.secondary-ink}"
    rounded: "{rounded.md}"
    padding: "16px"
  hardware-chip:
    backgroundColor: "{colors.anodized-void}"
    textColor: "{colors.secondary-ink}"
    rounded: "4px"
    padding: "4px 8px"
  search-input:
    backgroundColor: "{colors.chassis-deck}"
    textColor: "{colors.panel-ink}"
    rounded: "{rounded.sm}"
    padding: "9px 12px"
---

# Design System: KansoCast

## Overview
**Creative North Star: "The Broadcast Tally Deck"**

KansoCast draws its visual language from physical video switchers and studio multiviewer bays: low-reflectance matte anodized slate metal (`#0D1016` recessed bays and `#14181F` deck chassis), crisp `1px` milled dividers (`#242C38` and `#334155`), and surgical signal-grade LED tallies rather than atmospheric gradients or translucent glass panels.

Every surface earns trust through verifiable telemetry and direct product artifacts. The hero presents real native GPUI desktop captures (`16:9` On-Air Program alongside `9:16` Portrait Safe Zone) instead of illustrated UI abstractions, while Source Hub items surface native preset IDs, file sizes, geometric overlay wireframes, and copyable SHA-256 digests directly in flow.

**Key Characteristics:**
- Matte anodized aluminum dark slate grounds (`#0D1016`, `#14181F`, `#1B212C`) with zero decorative gradients or frosted glass.
- Dual semantic LED hierarchy pairing crimson program actions (`#C8143C`) and bright tally accents (`#F43F5E`) with verified emerald readiness (`#10B981`).
- Condensed uppercase display headlines (`Barlow Condensed`) balanced by legible UI prose (`Manrope`) and strict tabular data monospacing (`JetBrains Mono`).
- Verified real asset provenance across 13 native GPUI captures (`docs/screenshots/v23_01` through `v23_13.png`) plus a composed `1200x630` Open Graph card (`website/public/og-image.png`).

## Colors
The palette pairs dark low-glare studio aluminum grounds with high-contrast signal LEDs reserved exclusively for broadcast state, primary CTAs, and verified metrics.

### Primary
- **Program Crimson** (`#C8143C`): Solid fill for the primary download CTA, active Source Hub tab, and primary focus actions paired strictly with pure white label ink (`#FFFFFF`).
- **Crimson Active** (`#A60F30`): Hover and pressed state for primary crimson triggers.
- **Tally Red** (`#F43F5E`): Active headline highlight accent, Program (`PGM 16:9`) frame key border, and active channel border indicator.

### Secondary
- **Tally Green** (`#10B981`): Verified state readouts, `9:16` Portrait frame indicator (`VRT 9:16`), 18-module active switches, and SIMD NV12 benchmark bars.
- **Tally Cyan** (`#38BDF8`): Keyboard focus rings (`2px solid`), preview downscale telemetry bar, WASM runtime chip, and language code tags.
- **Tally Amber** (`#F59E0B`): Rhai script runtime indicator and DPAPI/Keychain security readiness meter.

### Neutral
- **Anodized Void** (`#0D1016`): Deepest recessed viewport canvas and inset code/hash containers.
- **Chassis Deck** (`#14181F`): Elevated alternating horizontal bands, sticky tally bar, multiview housing, and Source Hub cards.
- **Hardware Key** (`#1B212C`) / **Hover** (`#232A38`): Rest and hover fills for secondary action buttons, channel switcher tabs, and 18-module opt-in switches.
- **Panel Ink** (`#EEF2F6`), **Secondary Ink** (`#CBD5E1`), and **Muted Readout** (`#94A3B8`): High-contrast text ramp calibrated against slate surfaces.
- **Rack Rule** (`#242C38`) / **Rack Rule Hi** (`#334155`): Primary structural borders and hairline grid separators.
- **On Crimson** (`#FFFFFF`): Pure white text over `#C8143C` buttons and major display headers.

### Named Rules
**The Single Crimson Tally Rule.** Only one action surface in a cluster takes filled `#C8143C` crimson with `#FFFFFF` ink; neighboring actions sit on anodized `#1B212C` hardware keys so primary conversion paths remain unambiguous.
**The Signal-Only Hue Rule.** Reserve `#F43F5E`, `#10B981`, `#38BDF8`, and `#F59E0B` strictly for broadcast status LEDs, category chips, focus rings, and benchmark readouts—never for background washes or decorative borders.

## Typography
**Display / Body / Label-Mono Fonts:** Self-hosted `Barlow Condensed` (weights 400, 700), `Manrope` (variable 400–800), and `JetBrains Mono` (variable 400–700) served directly from `/assets/fonts/` with clean sans/mono system fallbacks.

### Hierarchy
- **Display** (`700`, `clamp(2.85rem, 5.1vw, 4.75rem)`, `0.94` line-height, `-0.02em` tracking): Uppercase hero headline in `Barlow Condensed` engineered for compact above-the-fold density.
- **Headline** (`700`, `clamp(2rem, 3.3vw, 2.85rem)`, `1.0` line-height, `-0.015em` tracking): Uppercase band titles (`Perbandingan`, `Matriks 18 Modul`, `Source Hub`).
- **Title** (`800`, `16px–18px`, `1.25` line-height, `0em` tracking): Card titles, download steps, and comparison table labels in `Manrope`.
- **Body** (`400–700`, `13px–17px`, `1.5–1.6` line-height, `65–75ch` max measure): Section subheadings, FAQ answers, descriptions, category chips, and navigation links in `Manrope`.
- **Label-Mono** (`600–700`, `11px–12px`, `tabular-nums`): Strictly scoped in `JetBrains Mono` to channel indices (`CH 01`), frame timings (`1.303 ms/frame`), SHA-256 digests, API routes (`/api/catalog.json`), preset IDs, and byte counts.

### Named Rules
**The Data-Only Mono Rule.** Restrict `JetBrains Mono` to quantitative telemetry, hashes, channel indices, and filesystem/API paths; all prose labels, badges, table headers, and toasts render in `Manrope` for effortless scanning.

## Layout
Content centers inside a `1320px` outer wrapper (`28px` desktop padding, `16px` mobile padding) separated into full-bleed alternating `#0D1016` void and `#14181F` deck bands with `64px` desktop (`44px` mobile) vertical breathing room.

- **Hero Split:** Asymmetric two-column grid (`0.92fr` copy / `1.18fr` Multiview Bay) keeping the primary headline, dual CTAs, Multiview monitor, and 4-column telemetry strip inside a `1440x900` first viewport.
- **Breakpoints:** `1080px` (`@media (max-width: 1080px)`) collapses hero split, comparison board, and 4-column rack into 1–2 columns and compresses the 6-column module matrix to 3 columns; `640px` (`@media (max-width: 640px)`) stacks cards single-column, compacts the header to retain a visible crimson Download action, converts the 4-column comparison table into vertical criterion cards (`data-col`), and displays 6 overlays initially with an explicit `+14` expand control.

## Elevation & Depth
This design uses zero drop shadows and zero blur halos. Depth is communicated entirely through progressive matte tonal steps (`#0D1016` recessed ground -> `#14181F` deck band/card -> `#1B212C` raised interactive key) bounded by crisp `1px` borders.

**Shadow Vocabulary:**
- None (`box-shadow: none`). Interactive overlays (`#copy-toast`) and hardware bays rely exclusively on `1px solid` high-contrast borders (`#10B981` or `#334155`).

### Named Rules
**The Single-Elevation Border Rule.** Declare component boundaries once using crisp `1px` borders and stepped slate fills; never pair a `1px` hardware stroke with a soft drop shadow or outer glow halo.

## Shapes
Containers maintain machined industrial geometry with clean corner steps matched to functional hierarchy: `6px` (`--radius-sm`) on action keys, switches, inputs, and overlay thumbnails; `12px` (`--radius-md`) on multiview bays, comparison shells, module consoles, Hub cards, and FAQ rows; `99px` (`--radius-pill`) on category filters; `4px` on micro-chips; and crisp `8px` circles with a `2px` discrete ring outline for active LED tally indicators.

**Geometric Overlay Previews:** Each Broadcast Overlay card in Source Hub renders a dedicated `1px`-bordered schematic wireframe SVG (reticle corners for Horror, isometric diagonal blocks for Anti-Mainstream, cam-plus-chat layout for Hero/Starter) tinted with its native RGBA-derived `accentHex` token instead of generic stock illustrations.

## Components
- **Tally Header (`.tally-header`):** Sticky `64px` matte slate bar housing the live tally brand mark, single-line section links, compact `ID / EN` switcher, GitHub source trigger (collapsing cleanly to icon-only below `640px`), and persistent crimson Beta Download button across all breakpoints.
- **Buttons (`.btn-crimson`, `.btn-deck`):** `11px 18px` default (`8px 12px` small), `6px` radius, sharp `150ms cubic-bezier(0.22, 1, 0.36, 1)` hover darken (`#A60F30` / `#232A38`), `2px solid #38BDF8` `:focus-visible` outline.
- **Dual-Canvas GPUI Multiview Bay (`.multiview-bay`):** `12px` radius chassis holding `PGM 16:9` and `VRT 9:16` screens side-by-side (`object-fit: contain`, zero dock cropping), `CH 01–06` switcher keys, caption bar, and a `160ms` border tally relay pulse on channel selection.
- **18-Module Zero-Bloat Switch Matrix (`.module-console`):** 6-column key grid (`3` tablet, `2` mobile) toggling `aria-pressed` LED states (`#10261F` active fill + emerald LED dot) with live memory tally readout (`0 / 18 active = 0 B`).
- **Source Hub Cards & Pagination (`.hub-item`):** 3-column grid featuring wireframe preview / plugin runtime chip (`RHAI` amber, `WASM` cyan) / locale SHA-256 copy trigger, manifest `plugin.toml` download, and non-destructive initial 6-item display controlled by `#btn-toggle-overlays`.
- **Responsive Comparison Table (`.spec-table`):** Clean 4-column desktop comparison morphing below `640px` into full-width bordered criterion cards using `data-col` pseudo-labels so zero vendor text overflows horizontally.

## Do's and Don'ts

### Do:
- **Do** keep `JetBrains Mono` strictly for timestamps, frame times (`1.303 ms/frame`), SHA-256 hashes, channel codes (`CH 01`), preset IDs, and API routes.
- **Do** use `object-fit: contain` on all Multiview and dual-canvas frames so native GPUI side docks (`Scenes/Layers` and `Live Feed`) stay completely visible.
- **Do** pair `1px solid` borders (`#242C38` / `#334155`) cleanly with matte tonal surface changes (`#0D1016` / `#14181F` / `#1B212C`) and zero drop shadows.
- **Do** maintain full bilingual string parity across Indonesian (`/`) and English (`/en/`) routes, including JSON-LD metadata, category filters, and overlay summaries.

### Don't:
- **Don't** apply monospace styling to prose table headers, category filter pills, hardware rack labels, or toast status notifications.
- **Don't** add glowing neon halos (`box-shadow: 0 0 ...`), multi-stop gradients, backdrop-blur panels, or eyebrow kickers above section headlines.
- **Don't** hide the header conversion CTA on mobile viewports (`<= 640px`) or allow multi-column comparison tables to clip off mobile screens.
- **Don't** fabricate benchmarks, download counts, or artificial GPU telemetry—publish only measured `--release` numbers and verified SHA-256 metadata.
