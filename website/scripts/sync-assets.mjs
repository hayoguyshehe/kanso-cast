import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { renderPage } from "./render-pages.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WEBSITE_DIR = path.resolve(__dirname, "..");
const REPO_ROOT = path.resolve(WEBSITE_DIR, "..");
const PUBLIC_DIR = path.join(WEBSITE_DIR, "public");

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function formatBytes(n) {
  return n < 1024 ? `${n} B` : `${(n / 1024).toFixed(1)} KB`;
}

function rgbaToHex([r, g, b]) {
  return (
    "#" +
    [r, g, b]
      .map((x) => Number(x).toString(16).padStart(2, "0"))
      .join("")
      .toUpperCase()
  );
}

function syncScreenshots() {
  const srcDir = path.join(REPO_ROOT, "docs", "screenshots");
  const outDir = path.join(PUBLIC_DIR, "assets", "screens");
  ensureDir(outDir);

  const files = fs.readdirSync(srcDir).filter((f) => f.endsWith(".png"));
  for (const f of files) {
    fs.copyFileSync(path.join(srcDir, f), path.join(outDir, f));
  }
  const customOg = path.join(WEBSITE_DIR, "assets-src", "og-image.png");
  const fallbackOg = path.join(srcDir, "v23_04_laptop_1280x720_onair.png");
  const ogSrc = fs.existsSync(customOg) ? customOg : fallbackOg;
  if (fs.existsSync(ogSrc)) {
    fs.copyFileSync(ogSrc, path.join(PUBLIC_DIR, "og-image.png"));
  }
  return files;
}

function parsePluginToml(raw) {
  const res = {};
  const strRe = /^(\w+)\s*=\s*"([^"]*)"/gm;
  let m;
  while ((m = strRe.exec(raw)) !== null) {
    res[m[1]] = m[2];
  }
  const boolMatch = raw.match(/^enabled\s*=\s*(true|false)/m);
  res.enabled = boolMatch ? boolMatch[1] === "true" : true;
  const permMatch = raw.match(/permissions\s*=\s*\[([\s\S]*?)\]/);
  res.permissions = permMatch
    ? [...permMatch[1].matchAll(/"([^"]+)"/g)].map((x) => x[1])
    : [];
  const capMatch = raw.match(/capabilities\s*=\s*\[([\s\S]*?)\]/);
  res.capabilities = capMatch
    ? [...capMatch[1].matchAll(/"([^"]+)"/g)].map((x) => x[1])
    : [];
  return res;
}

function syncPlugins() {
  const srcDir = path.join(REPO_ROOT, "plugins");
  const outRoot = path.join(PUBLIC_DIR, "downloads", "plugins");
  ensureDir(outRoot);

  const dirs = fs
    .readdirSync(srcDir, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => d.name)
    .sort();

  const items = [];
  for (const dirName of dirs) {
    const pDir = path.join(srcDir, dirName);
    const tomlPath = path.join(pDir, "plugin.toml");
    if (!fs.existsSync(tomlPath)) continue;

    const parsed = parsePluginToml(fs.readFileSync(tomlPath, "utf8"));
    const destDir = path.join(outRoot, dirName);
    ensureDir(destDir);
    fs.copyFileSync(tomlPath, path.join(destDir, "plugin.toml"));

    const entry = parsed.entry || "main.rhai";
    const entryPath = path.join(pDir, entry);
    let entrySha = "";
    let entryBytes = 0;
    if (fs.existsSync(entryPath)) {
      const buf = fs.readFileSync(entryPath);
      entrySha = sha256Hex(buf);
      entryBytes = buf.length;
      fs.copyFileSync(entryPath, path.join(destDir, entry));
    }

    items.push({
      dir: dirName,
      id: parsed.id || `kanso.${dirName}`,
      name: parsed.name || dirName,
      version: parsed.version || "1.0.0",
      author: parsed.author || "KansoCast Official",
      description: parsed.description || "",
      runtime: parsed.runtime || "rhai",
      entry,
      visibility: parsed.visibility || "both",
      capabilities: parsed.capabilities,
      permissions: parsed.permissions,
      entryBytes,
      entrySha256: entrySha,
      manifestUrl: `/downloads/plugins/${dirName}/plugin.toml`,
      entryUrl: `/downloads/plugins/${dirName}/${entry}`,
      githubUrl: `https://github.com/hayoguyshehe/kanso-cast/tree/main/plugins/${dirName}`,
    });
  }
  return items;
}

function syncTemplates() {
  const rsPath = path.join(REPO_ROOT, "crates", "kanso-modules", "src", "overlay_builder.rs");
  const rsSrc = fs.readFileSync(rsPath, "utf8");
  const blockMatch = rsSrc.match(/const BUILTIN_TEMPLATE_SPECS:\s*&\[BuiltinTemplateSpec\]\s*=\s*&\[([\s\S]*?)\];/);
  if (!blockMatch) {
    throw new Error("Could not locate BUILTIN_TEMPLATE_SPECS in overlay_builder.rs");
  }

  const outDir = path.join(PUBLIC_DIR, "downloads", "overlays");
  ensureDir(outDir);
  const srcTemplatesDir = path.join(REPO_ROOT, "templates", "broadcast-overlays");

  const specRe = /BuiltinTemplateSpec\s*\{([\s\S]*?)\},/g;
  const items = [];
  let match;
  while ((match = specRe.exec(blockMatch[1])) !== null) {
    const body = match[1];
    const field = (k) => body.match(new RegExp(`${k}:\\s*"([^"]*)"`))?.[1] || "";
    const accentRaw = body.match(/accent:\s*\[([^\]]+)\]/)?.[1] || "244, 63, 94, 255";
    const accentArr = accentRaw.split(",").map((x) => Number(x.trim()));
    const filename = field("filename");
    const htmlSrc = path.join(srcTemplatesDir, filename);

    let sizeBytes = 0;
    let sha = "";
    if (fs.existsSync(htmlSrc)) {
      const buf = fs.readFileSync(htmlSrc);
      sizeBytes = buf.length;
      sha = sha256Hex(buf);
      fs.copyFileSync(htmlSrc, path.join(outDir, filename));
    }

    items.push({
      id: field("id"),
      title: field("title"),
      category: field("category"),
      filename,
      summary: field("summary"),
      nativePresetId: field("native_preset_id"),
      accentHex: rgbaToHex(accentArr),
      sizeBytes,
      sizeLabel: formatBytes(sizeBytes),
      sha256: sha,
      previewUrl: `/downloads/overlays/${filename}`,
      downloadUrl: `/downloads/overlays/${filename}?download=1`,
    });
  }
  return items;
}

function syncLocales() {
  const srcDir = path.join(REPO_ROOT, "locales");
  const outDir = path.join(PUBLIC_DIR, "downloads", "locales");
  ensureDir(outDir);

  const order = ["id", "en", "ja", "es", "pt-BR", "ko", "zh-Hans", "fr"];
  const items = [];
  for (const code of order) {
    const src = path.join(srcDir, `${code}.json`);
    if (!fs.existsSync(src)) continue;
    const buf = fs.readFileSync(src);
    const parsed = JSON.parse(buf.toString("utf8"));
    fs.copyFileSync(src, path.join(outDir, `${code}.json`));

    items.push({
      code: parsed.code,
      name: parsed.name,
      nativeName: parsed.nativeName,
      region: parsed.region,
      version: parsed.version || "2.3.0",
      builtin: code === "id" || code === "en",
      keysCount: Object.keys(parsed.strings || {}).length,
      bytes: buf.length,
      sizeLabel: formatBytes(buf.length),
      sha256: sha256Hex(buf),
      downloadUrl: `/downloads/locales/${code}.json`,
    });
  }
  return items;
}

function main() {
  const screens = syncScreenshots();
  const plugins = syncPlugins();
  const templates = syncTemplates();
  const locales = syncLocales();

  const apiDir = path.join(PUBLIC_DIR, "api");
  ensureDir(apiDir);

  fs.writeFileSync(path.join(apiDir, "plugins.json"), JSON.stringify({ count: plugins.length, plugins }, null, 2));
  fs.writeFileSync(path.join(apiDir, "templates.json"), JSON.stringify({ count: templates.length, templates }, null, 2));
  fs.writeFileSync(path.join(apiDir, "locales.json"), JSON.stringify({ count: locales.length, locales }, null, 2));

  const catalog = {
    name: "KansoCast",
    version: "2.3.0-beta.1",
    license: "MIT",
    repoUrl: "https://github.com/hayoguyshehe/kanso-cast",
    release: {
      tag: "v2.3.0-beta.1",
      windowsPortableZipUrl:
        "https://github.com/hayoguyshehe/kanso-cast/releases/download/v2.3.0-beta.1/KansoCast-v2.3.0-win64-portable.zip",
      windowsPortableZipSha256:
        "b002d4d0265fee7079bea13a9c4bc668e14891763c24b6424e775bf799676d7a",
      sha256SumsUrl:
        "https://github.com/hayoguyshehe/kanso-cast/releases/download/v2.3.0-beta.1/SHA256SUMS.txt",
    },
    counts: {
      screenshots: screens.length,
      plugins: plugins.length,
      templates: templates.length,
      locales: locales.length,
      modules: 18,
      themes: 15,
    },
    plugins,
    templates,
    locales,
  };
  fs.writeFileSync(path.join(apiDir, "catalog.json"), JSON.stringify(catalog, null, 2));

  fs.writeFileSync(path.join(PUBLIC_DIR, "index.html"), renderPage({ lang: "id", plugins, templates, locales }));
  ensureDir(path.join(PUBLIC_DIR, "en"));
  fs.writeFileSync(path.join(PUBLIC_DIR, "en", "index.html"), renderPage({ lang: "en", plugins, templates, locales }));

  console.log(
    `Synced ${screens.length} screens, ${plugins.length} plugins, ${templates.length} overlays, ${locales.length} locales -> generated / and /en/ pages.`
  );
}

main();
