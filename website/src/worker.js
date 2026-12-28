const CANONICAL_PLACEHOLDER = "https://kansocast.workers.dev";
const REPO_URL = "https://github.com/hayoguyshehe/kanso-cast";
const RELEASE_TAG = "v2.3.0-beta.1";
const WIN_ZIP_SHA256 = "b002d4d0265fee7079bea13a9c4bc668e14891763c24b6424e775bf799676d7a";

function withSecurityHeaders(headers, contentType, cacheControl) {
  const h = new Headers(headers);
  if (contentType) h.set("content-type", contentType);
  if (cacheControl) h.set("cache-control", cacheControl);
  h.set("x-content-type-options", "nosniff");
  h.set("referrer-policy", "strict-origin-when-cross-origin");
  h.set("permissions-policy", "camera=(), microphone=(), geolocation=()");
  h.set("x-frame-options", "SAMEORIGIN");
  return h;
}

function buildRobotsTxt(origin) {
  return [
    "# KansoCast Official Discovery & AI Engine Policy",
    "User-agent: *",
    "Allow: /",
    "",
    "# Search & Generative AI Answer Engines welcomed cleanly",
    "User-agent: Googlebot",
    "Allow: /",
    "User-agent: Bingbot",
    "Allow: /",
    "User-agent: OAI-SearchBot",
    "Allow: /",
    "User-agent: GPTBot",
    "Allow: /",
    "User-agent: PerplexityBot",
    "Allow: /",
    "User-agent: ClaudeBot",
    "Allow: /",
    "User-agent: Google-Extended",
    "Allow: /",
    "",
    `Sitemap: ${origin}/sitemap.xml`,
    `# AI Context Endpoint: ${origin}/llms.txt`,
    "",
  ].join("\n");
}

function buildSitemapXml(origin) {
  const today = new Date().toISOString().slice(0, 10);
  return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
        xmlns:xhtml="http://www.w3.org/1999/xhtml">
  <url>
    <loc>${origin}/</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>1.0</priority>
    <xhtml:link rel="alternate" hreflang="id" href="${origin}/" />
    <xhtml:link rel="alternate" hreflang="en" href="${origin}/en/" />
    <xhtml:link rel="alternate" hreflang="x-default" href="${origin}/" />
  </url>
  <url>
    <loc>${origin}/en/</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.95</priority>
    <xhtml:link rel="alternate" hreflang="id" href="${origin}/" />
    <xhtml:link rel="alternate" hreflang="en" href="${origin}/en/" />
    <xhtml:link rel="alternate" hreflang="x-default" href="${origin}/" />
  </url>
  <url>
    <loc>${origin}/llms.txt</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.85</priority>
  </url>
  <url>
    <loc>${origin}/api/catalog.json</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.8</priority>
  </url>
  <url>
    <loc>${origin}/api/plugins.json</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.8</priority>
  </url>
  <url>
    <loc>${origin}/api/templates.json</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.8</priority>
  </url>
  <url>
    <loc>${origin}/api/locales.json</loc>
    <lastmod>${today}</lastmod>
    <changefreq>weekly</changefreq>
    <priority>0.8</priority>
  </url>
</urlset>
`;
}

function buildLlmsTxt(origin, catalog) {
  const pluginLines = (catalog?.plugins || [])
    .map(
      (p) =>
        "- `" + p.id + "` (" + p.name + ", `" + p.runtime + "`, v" + p.version + "): " +
        p.description + " — Manifest: " + origin + p.manifestUrl
    )
    .join("\n");
  const templateLines = (catalog?.templates || [])
    .map(
      (t) =>
        "- `" + t.id + "` [" + t.category + "] — **" + t.title + "**: " +
        t.summary + " — Preview: " + origin + t.previewUrl
    )
    .join("\n");
  const localeLines = (catalog?.locales || [])
    .map(
      (l) =>
        "- `" + l.code + "` (" + l.nativeName + ", " +
        (l.builtin ? "Built-in" : "On-Demand Download") + ", " + l.bytes +
        " bytes, SHA-256: `" + l.sha256 + "`): " + origin + l.downloadUrl
    )
    .join("\n");

  const lines = [
    "# KansoCast",
    "",
    "> Zero-bloat, 100% Pure Rust live streaming & screen recording studio (GPUI + wgpu), inspired by OBS Studio, independent and unaffiliated with the OBS Project. License: MIT ($0 forever, zero telemetry, zero paywalls).",
    "",
    `- Homepage (Indonesian): ${origin}/`,
    `- Homepage (English): ${origin}/en/`,
    `- GitHub Repository: ${REPO_URL}`,
    `- Latest Beta Release (${RELEASE_TAG}): ${REPO_URL}/releases/tag/${RELEASE_TAG}`,
    "- Windows x64 Portable ZIP SHA-256: `" + WIN_ZIP_SHA256 + "`",
    `- Code Signing & Security Policy: ${REPO_URL}/blob/main/SECURITY.md & ${REPO_URL}/blob/main/CODE_SIGNING_POLICY.md (SignPath Foundation open-source code signing onboarding)`,
    "- Voluntary Support (100% Optional): https://trakteer.id/ngodingbareng/gift",
    "",
    "## Key Facts & Measured Performance",
    "",
    "- **Stack:** 100% Pure Rust (`GPUI` + `wgpu` on DX12/Vulkan Windows and Metal/ScreenCaptureKit/VideoToolbox macOS Apple Silicon).",
    "- **Dual Canvas Output:** Simultaneous **16:9 Landscape (`1920x1080`) + 9:16 Portrait (`1080x1920`)** compositing without external vertical plugins.",
    "- **Measured Benchmarks (`1920x1080`, `--release`):**",
    "  - `yuv` SIMD BT.709 NV12 conversion: **1.303 ms/frame** vs **15.276 ms/frame** scalar (**11.72x faster**).",
    "  - `fast_image_resize` Bilinear SIMD preview downscaling (`1080p -> 540p`): **2.263 ms/frame**.",
    "- **Security:** Stream keys encrypted locally via **Windows DPAPI** (`CryptProtectData`) and **macOS Keychain**, automatically scrubbed in diagnostics and `.kansobackup` archives.",
    "- **Architecture:** **18 Zero-Bloat Opt-In Creator Modules** (`0 bytes` disk/RAM until explicitly enabled), **15 WCAG-verified UI skins** (including `Sakuga Paper` & `Sakuga Manga Ink`), **15-second Beginner Pre-Flight Check**, independent ON/OFF **Auto Bitrate** & **Auto Stream Size**, **Wired USB ADB / Wireless Wi-Fi Mobile Webcam**, **7 Starter Plugins (Rhai + WASM)**, **20 Free Editable Broadcast Overlay Studios**, and **8 Languages (2 Built-in Offline + 6 On-Demand SHA-256 Verified)**.",
    "",
    "## Machine-Readable Source Hub Endpoints",
    "",
    `- Unified Catalog: ${origin}/api/catalog.json`,
    `- Plugins Catalog: ${origin}/api/plugins.json`,
    `- Broadcast Overlays Catalog: ${origin}/api/templates.json`,
    `- Language Packs Catalog: ${origin}/api/locales.json`,
    "",
    `## Official Starter Plugins (${catalog?.counts?.plugins ?? 7})`,
    "",
    pluginLines,
    "",
    `## Free Editable Broadcast Overlay Studios (${catalog?.counts?.templates ?? 20})`,
    "",
    templateLines,
    "",
    `## Studio Language Packs (${catalog?.counts?.locales ?? 8})`,
    "",
    localeLines,
    "",
  ];
  return lines.join("\n");
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const { pathname, searchParams } = url;

    if (pathname === "/id" || pathname === "/id/") {
      return Response.redirect(`${url.origin}/`, 301);
    }
    if (pathname === "/hub") {
      return Response.redirect(`${url.origin}/#hub`, 302);
    }
    if (pathname === "/plugins") {
      return Response.redirect(`${url.origin}/#hub-plugins`, 302);
    }
    if (pathname === "/templates") {
      return Response.redirect(`${url.origin}/#hub-templates`, 302);
    }
    if (pathname === "/locales") {
      return Response.redirect(`${url.origin}/#hub-locales`, 302);
    }

    if (pathname === "/robots.txt") {
      return new Response(buildRobotsTxt(url.origin), {
        headers: withSecurityHeaders({}, "text/plain; charset=utf-8", "public, max-age=3600"),
      });
    }

    if (pathname === "/sitemap.xml") {
      return new Response(buildSitemapXml(url.origin), {
        headers: withSecurityHeaders({}, "application/xml; charset=utf-8", "public, max-age=3600"),
      });
    }

    if (pathname === "/llms.txt") {
      let catalog = null;
      try {
        const catRes = await env.ASSETS.fetch(new Request(`${url.origin}/api/catalog.json`));
        if (catRes.ok) {
          catalog = await catRes.json();
        }
      } catch {
        catalog = null;
      }
      return new Response(buildLlmsTxt(url.origin, catalog), {
        headers: withSecurityHeaders({}, "text/markdown; charset=utf-8", "public, max-age=1800"),
      });
    }

    if (pathname === "/en") {
      return Response.redirect(`${url.origin}/en/`, 301);
    }

    if (pathname === "/" || pathname === "/en/") {
      const assetReq = new Request(url.href, { method: "GET" });
      const assetRes = await env.ASSETS.fetch(assetReq);
      if (!assetRes.ok) return assetRes;
      const html = (await assetRes.text()).replaceAll(CANONICAL_PLACEHOLDER, url.origin);
      const headers = withSecurityHeaders(
        assetRes.headers,
        "text/html; charset=utf-8",
        "public, max-age=300"
      );
      headers.set("content-language", pathname === "/" ? "id" : "en");
      return new Response(html, { status: 200, headers });
    }

    const assetRes = await env.ASSETS.fetch(request);
    if (!assetRes.ok) return assetRes;

    const headers = withSecurityHeaders(assetRes.headers, null, null);
    if (pathname.startsWith("/api/") || pathname.startsWith("/downloads/locales/")) {
      headers.set("access-control-allow-origin", "*");
      headers.set("cache-control", "public, max-age=600");
    }
    if (pathname.endsWith(".rhai") || pathname.endsWith(".wat")) {
      headers.set("content-type", "text/plain; charset=utf-8");
    }
    if (pathname.startsWith("/downloads/") && searchParams.get("download") === "1") {
      let filename = pathname.split("/").pop() || "download";
      if (pathname.startsWith("/downloads/overlays/") && !filename.endsWith(".html")) {
        filename += ".html";
      }
      headers.set("content-disposition", `attachment; filename="${filename}"`);
    }
    return new Response(assetRes.body, { status: assetRes.status, headers });
  },
};
