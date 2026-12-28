use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::registry::ModuleManager;

pub const DEFAULT_LOCALE_BASE_URL: &str =
    "https://raw.githubusercontent.com/hayoguyshehe/kanso-cast/main/locales";
const MAX_LOCALE_PACK_BYTES: usize = 2 * 1024 * 1024;

static BUILTIN_ID_JSON: &str = include_str!("../../../locales/id.json");
static BUILTIN_EN_JSON: &str = include_str!("../../../locales/en.json");
static BUILTIN_ID_PACK: OnceLock<LanguagePackFile> = OnceLock::new();
static BUILTIN_EN_PACK: OnceLock<LanguagePackFile> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguagePackFile {
    pub code: String,
    pub name: String,
    pub native_name: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub version: String,
    pub strings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalePackDescriptor {
    pub code: String,
    pub name: String,
    pub native_name: String,
    pub region: String,
    pub builtin: bool,
    pub approx_size: String,
    pub download_url: String,
    pub sha256: Option<String>,
    pub installed: bool,
    pub disk_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct LocalePackDownloadResult {
    pub path: PathBuf,
    pub bytes: u64,
    pub from_local_fallback: bool,
}

pub fn builtin_id_pack() -> &'static LanguagePackFile {
    BUILTIN_ID_PACK.get_or_init(|| {
        serde_json::from_str(BUILTIN_ID_JSON).expect("embedded locales/id.json must parse")
    })
}

pub fn builtin_en_pack() -> &'static LanguagePackFile {
    BUILTIN_EN_PACK.get_or_init(|| {
        serde_json::from_str(BUILTIN_EN_JSON).expect("embedded locales/en.json must parse")
    })
}

pub fn is_valid_locale_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 16
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn format_pack_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}

fn remote_base_url() -> String {
    std::env::var("KANSO_LOCALE_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_LOCALE_BASE_URL.to_string())
}

/// Canonical catalog of all 8 studio languages:
/// 2 built-in offline core packs (`id`, `en`) + 6 on-demand downloadable packs.
pub fn builtin_locale_catalog() -> Vec<LocalePackDescriptor> {
    let base = remote_base_url();
    let specs: &[(&str, &str, &str, &str, bool, &str, Option<&str>)] = &[
        (
            "id",
            "Indonesian",
            "Bahasa Indonesia",
            "Indonesia • Bawaan",
            true,
            "6.2 KB (Built-in)",
            None,
        ),
        (
            "en",
            "English",
            "English",
            "Global • Built-in Fallback",
            true,
            "6.1 KB (Built-in)",
            None,
        ),
        (
            "ja",
            "Japanese",
            "日本語",
            "Japan • Anime & VTuber",
            false,
            "7.2 KB",
            Some("fb5e983bcb1bfaf724f2dbe870f4dbc364438c5cc988fbd2a83caa2402ffd5a9"),
        ),
        (
            "es",
            "Spanish",
            "Español",
            "LATAM & España",
            false,
            "6.2 KB",
            Some("f5efb39ae43c4ca79ec82cefbe74cccd1417d7fc05a1f1e998896e2ce3e89f36"),
        ),
        (
            "pt-BR",
            "Portuguese (Brazil)",
            "Português (Brasil)",
            "Brasil • Gaming & Live",
            false,
            "6.2 KB",
            Some("da81bb72b0ead3c95bb732ecf4cbcd6251ae5f1bf6bc4e19cb114cdb3234fcc4"),
        ),
        (
            "ko",
            "Korean",
            "한국어",
            "South Korea • Esports & VTuber",
            false,
            "6.7 KB",
            Some("ce6be0f7238aceb65cb2add67ac068cb86b4f714ffd48c199e1f77bc08f5c59a"),
        ),
        (
            "zh-Hans",
            "Chinese (Simplified)",
            "简体中文",
            "Global • 简体中文",
            false,
            "6.2 KB",
            Some("96413e1488fc59d9834cfaf6603dd1842029d24a01e02b6a6ada0ba32c233ab8"),
        ),
        (
            "fr",
            "French",
            "Français",
            "Europe & Canada",
            false,
            "6.4 KB",
            Some("a596d2023fbb010acae769da4a2c32f64c8cd79ed1d10fa047c1455a64ee00a9"),
        ),
    ];

    specs
        .iter()
        .map(
            |(code, name, native, region, builtin, size, sha)| LocalePackDescriptor {
                code: (*code).to_string(),
                name: (*name).to_string(),
                native_name: (*native).to_string(),
                region: (*region).to_string(),
                builtin: *builtin,
                approx_size: (*size).to_string(),
                download_url: if *builtin {
                    String::new()
                } else {
                    format!("{base}/{code}.json")
                },
                sha256: sha.map(str::to_string),
                installed: *builtin,
                disk_bytes: 0,
            },
        )
        .collect()
}

/// Manages zero-bloat on-demand language packs stored in `%APPDATA%\KansoCast\locales\`.
/// Non-builtin languages MUST be downloaded before they can be activated.
#[derive(Debug, Clone)]
pub struct LocalePackManager {
    root_dir: PathBuf,
}

impl LocalePackManager {
    pub fn open_default() -> Self {
        let root_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("KansoCast")
            .join("locales");
        Self::open_at(root_dir)
    }

    pub fn open_at(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn pack_path(&self, code: &str) -> Option<PathBuf> {
        if !is_valid_locale_code(code) {
            return None;
        }
        Some(self.root_dir.join(format!("{code}.json")))
    }

    pub fn is_ready_to_use(&self, code: &str) -> bool {
        if !is_valid_locale_code(code) {
            return false;
        }
        if matches!(code, "id" | "en") {
            return true;
        }
        self.pack_path(code).is_some_and(|p| p.is_file())
    }

    pub fn list_packs(&self) -> Vec<LocalePackDescriptor> {
        let mut seen = BTreeSet::new();
        let mut packs: Vec<LocalePackDescriptor> = builtin_locale_catalog()
            .into_iter()
            .map(|mut desc| {
                seen.insert(desc.code.clone());
                if let Some(p) = self.pack_path(&desc.code) {
                    if let Ok(meta) = fs::metadata(&p) {
                        if meta.is_file() {
                            desc.installed = true;
                            desc.disk_bytes = meta.len();
                        }
                    }
                }
                desc
            })
            .collect();

        // Also surface any community custom packs dropped directly into `%APPDATA%/KansoCast/locales/`
        if let Ok(entries) = fs::read_dir(&self.root_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if seen.contains(stem) || !is_valid_locale_code(stem) {
                    continue;
                }
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(parsed) = serde_json::from_str::<LanguagePackFile>(&raw) {
                        if parsed.code == stem && !parsed.strings.is_empty() {
                            let len = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                            packs.push(LocalePackDescriptor {
                                code: parsed.code,
                                name: parsed.name,
                                native_name: parsed.native_name,
                                region: if parsed.region.is_empty() {
                                    "Community Custom Pack".to_string()
                                } else {
                                    parsed.region
                                },
                                builtin: false,
                                approx_size: format_pack_size(len),
                                download_url: String::new(),
                                sha256: None,
                                installed: true,
                                disk_bytes: len,
                            });
                        }
                    }
                }
            }
        }

        packs
    }

    pub fn load_strings(&self, code: &str) -> Result<BTreeMap<String, String>> {
        if !is_valid_locale_code(code) {
            return Err(anyhow!("Invalid locale code '{code}'"));
        }
        if let Some(p) = self.pack_path(code) {
            if p.is_file() {
                let raw = fs::read_to_string(&p)
                    .with_context(|| format!("Failed reading locale pack {:?}", p))?;
                let parsed: LanguagePackFile = serde_json::from_str(&raw)
                    .with_context(|| format!("Invalid JSON in locale pack {:?}", p))?;
                if parsed.code != code {
                    return Err(anyhow!(
                        "Locale code mismatch in {:?}: expected '{}', found '{}'",
                        p,
                        code,
                        parsed.code
                    ));
                }
                if parsed.strings.is_empty() {
                    return Err(anyhow!("Locale pack '{code}' contains zero strings"));
                }
                return Ok(parsed.strings);
            }
        }

        match code {
            "id" => Ok(builtin_id_pack().strings.clone()),
            "en" => Ok(builtin_en_pack().strings.clone()),
            _ => Err(anyhow!(
                "Language pack '{code}' is not installed. Download it first before use."
            )),
        }
    }

    pub fn download_pack(&self, code: &str) -> Result<LocalePackDownloadResult> {
        let base = remote_base_url();
        let allow_local = std::env::var("KANSO_LOCALE_BASE_URL")
            .ok()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);
        self.download_pack_with_options(code, &base, allow_local)
    }

    pub fn download_pack_from_base_url(
        &self,
        code: &str,
        base_url: &str,
    ) -> Result<LocalePackDownloadResult> {
        self.download_pack_with_options(code, base_url, false)
    }

    fn download_pack_with_options(
        &self,
        code: &str,
        base_url: &str,
        allow_local_fallback: bool,
    ) -> Result<LocalePackDownloadResult> {
        if !is_valid_locale_code(code) {
            return Err(anyhow!("Invalid locale code '{code}'"));
        }
        let catalog = builtin_locale_catalog();
        let desc = catalog
            .iter()
            .find(|p| p.code == code)
            .ok_or_else(|| anyhow!("Unknown downloadable language pack '{code}'"))?;
        if desc.builtin {
            return Err(anyhow!(
                "Language pack '{code}' is built-in and does not need downloading"
            ));
        }
        let expected_sha = desc
            .sha256
            .as_deref()
            .ok_or_else(|| anyhow!("Missing SHA-256 checksum for '{code}'"))?;
        let url = format!("{}/{}.json", base_url.trim_end_matches('/'), code);
        if !ModuleManager::is_allowed_asset_url(&url) {
            return Err(anyhow!(
                "Blocked insecure locale download URL '{url}' (HTTPS required)"
            ));
        }

        let dest = self
            .pack_path(code)
            .ok_or_else(|| anyhow!("Invalid destination path for '{code}'"))?;
        fs::create_dir_all(&self.root_dir)?;
        let part_path = dest.with_extension("json.part");

        let download_attempt = (|| -> Result<u64> {
            let response = ureq::get(&url)
                .call()
                .map_err(|e| anyhow!("HTTP request failed for '{url}': {e}"))?;
            let mut reader = response.into_body().into_reader();
            let mut out = File::create(&part_path)?;
            let mut hasher = Sha256::new();
            let mut buf = [0u8; 16 * 1024];
            let mut total = 0usize;
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                total = total.saturating_add(n);
                if total > MAX_LOCALE_PACK_BYTES {
                    return Err(anyhow!(
                        "Locale pack '{code}' exceeded maximum size limit ({MAX_LOCALE_PACK_BYTES} bytes)"
                    ));
                }
                out.write_all(&buf[..n])?;
                hasher.update(&buf[..n]);
            }
            out.flush()?;
            drop(out);

            let actual_sha = format!("{:x}", hasher.finalize());
            if !ModuleManager::verify_sha256_constant_time(expected_sha, &actual_sha) {
                return Err(anyhow!(
                    "SHA-256 mismatch for '{code}': expected {expected_sha}, got {actual_sha}"
                ));
            }

            let raw = fs::read_to_string(&part_path)?;
            let parsed: LanguagePackFile = serde_json::from_str(&raw)
                .with_context(|| format!("Invalid JSON payload for '{code}'"))?;
            if parsed.code != code || parsed.strings.is_empty() {
                return Err(anyhow!(
                    "Malformed language pack metadata or empty strings for '{code}'"
                ));
            }
            if dest.exists() {
                let _ = fs::remove_file(&dest);
            }
            fs::rename(&part_path, &dest)?;
            Ok(total as u64)
        })();

        match download_attempt {
            Ok(bytes) => Ok(LocalePackDownloadResult {
                path: dest,
                bytes,
                from_local_fallback: false,
            }),
            Err(remote_err) => {
                let _ = fs::remove_file(&part_path);
                if allow_local_fallback {
                    if let Some(bytes) = self.try_stage_local_bundle(code, expected_sha, &dest)? {
                        return Ok(LocalePackDownloadResult {
                            path: dest,
                            bytes,
                            from_local_fallback: true,
                        });
                    }
                }
                Err(remote_err)
            }
        }
    }

    fn try_stage_local_bundle(
        &self,
        code: &str,
        expected_sha: &str,
        dest: &Path,
    ) -> Result<Option<u64>> {
        let mut candidates = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("locales").join(format!("{code}.json")));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("locales").join(format!("{code}.json")));
                candidates.push(
                    dir.join("..")
                        .join("Resources")
                        .join("locales")
                        .join(format!("{code}.json")),
                );
            }
        }

        for src in candidates {
            if !src.is_file() {
                continue;
            }
            let bytes = fs::read(&src)?;
            if bytes.len() > MAX_LOCALE_PACK_BYTES {
                continue;
            }
            let mut hasher = Sha256::new();
            hasher.update(&bytes);
            let actual_sha = format!("{:x}", hasher.finalize());
            if !ModuleManager::verify_sha256_constant_time(expected_sha, &actual_sha) {
                continue;
            }
            let parsed: LanguagePackFile = serde_json::from_slice(&bytes)?;
            if parsed.code != code || parsed.strings.is_empty() {
                continue;
            }
            let part_path = dest.with_extension("json.part");
            fs::write(&part_path, &bytes)?;
            if dest.exists() {
                let _ = fs::remove_file(dest);
            }
            fs::rename(&part_path, dest)?;
            return Ok(Some(bytes.len() as u64));
        }

        Ok(None)
    }

    pub fn delete_pack(&self, code: &str) -> Result<()> {
        if !is_valid_locale_code(code) {
            return Err(anyhow!("Invalid locale code '{code}'"));
        }
        if matches!(code, "id" | "en") {
            return Err(anyhow!("Built-in core language '{code}' cannot be removed"));
        }
        if let Some(p) = self.pack_path(code) {
            if p.exists() {
                fs::remove_file(&p)
                    .with_context(|| format!("Failed deleting language pack {:?}", p))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn catalog_has_8_languages_and_blocks_uninstalled_activation() {
        let dir = std::env::temp_dir().join("kanso_locale_test_block");
        let _ = fs::remove_dir_all(&dir);
        let mgr = LocalePackManager::open_at(dir.clone());

        let packs = mgr.list_packs();
        assert_eq!(packs.len(), 8);
        assert_eq!(packs.iter().filter(|p| p.builtin).count(), 2);
        assert_eq!(packs.iter().filter(|p| !p.builtin).count(), 6);

        assert!(mgr.is_ready_to_use("id"));
        assert!(mgr.is_ready_to_use("en"));
        assert!(!mgr.load_strings("id").unwrap().is_empty());
        assert!(!mgr.load_strings("en").unwrap().is_empty());

        for dl_code in ["ja", "es", "pt-BR", "ko", "zh-Hans", "fr"] {
            assert!(
                !mgr.is_ready_to_use(dl_code),
                "{dl_code} should require download first"
            );
            assert!(
                mgr.load_strings(dl_code).is_err(),
                "{dl_code} must not load before downloading"
            );
        }

        assert!(mgr.load_strings("../etc/passwd").is_err());
        assert!(!mgr.is_ready_to_use("../etc/passwd"));
        let _ = fs::remove_dir_all(&dir);
    }

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let mut rest = s;
        while let Some(start) = rest.find('{') {
            if let Some(end) = rest[start + 1..].find('}') {
                set.insert(rest[start + 1..start + 1 + end].to_string());
                rest = &rest[start + 1 + end + 1..];
            } else {
                break;
            }
        }
        set
    }

    #[test]
    fn repo_locale_files_match_catalog_sha256_and_full_key_parity() {
        let repo_locales = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        let id_pack = builtin_id_pack();
        let en_pack = builtin_en_pack();
        assert_eq!(id_pack.code, "id");
        assert_eq!(en_pack.code, "en");

        let base_keys: BTreeSet<&String> = id_pack.strings.keys().collect();
        assert!(base_keys.len() >= 100);

        for desc in builtin_locale_catalog() {
            let p = repo_locales.join(format!("{}.json", desc.code));
            let bytes = fs::read(&p).unwrap_or_else(|e| panic!("missing {:?}: {e}", p));
            let parsed: LanguagePackFile = serde_json::from_slice(&bytes)
                .unwrap_or_else(|e| panic!("bad JSON {:?}: {e}", p));
            assert_eq!(parsed.code, desc.code);

            if let Some(expected_sha) = desc.sha256.as_deref() {
                let mut hasher = Sha256::new();
                hasher.update(&bytes);
                let actual = format!("{:x}", hasher.finalize());
                assert_eq!(
                    actual, expected_sha,
                    "SHA-256 mismatch for {:?}",
                    p
                );
            }

            let keys: BTreeSet<&String> = parsed.strings.keys().collect();
            assert_eq!(
                keys, base_keys,
                "key parity mismatch between id.json and {}.json",
                desc.code
            );
            for (k, base_val) in &id_pack.strings {
                let val = &parsed.strings[k];
                assert!(!val.trim().is_empty(), "empty value for {}.{}", desc.code, k);
                assert_eq!(
                    extract_placeholders(val),
                    extract_placeholders(base_val),
                    "placeholder mismatch for {}.{}",
                    desc.code,
                    k
                );
            }
        }
    }

    #[test]
    fn download_pack_http_verifies_sha256_rejects_tamper_and_deletes() {
        let repo_locales = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../locales");
        let ja_bytes = fs::read(repo_locales.join("ja.json")).unwrap();
        let mut es_tampered = fs::read(repo_locales.join("es.json")).unwrap();
        es_tampered.extend_from_slice(b"\n");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let ja_copy = ja_bytes.clone();
        let es_copy = es_tampered.clone();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut req_line = String::new();
                    let _ = reader.read_line(&mut req_line);
                    let mut line = String::new();
                    while reader.read_line(&mut line).is_ok() {
                        if line.trim().is_empty() {
                            break;
                        }
                        line.clear();
                    }
                    let body = if req_line.contains("/ja.json") {
                        ja_copy.as_slice()
                    } else {
                        es_copy.as_slice()
                    };
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(body);
                }
            }
        });

        let dir = std::env::temp_dir().join("kanso_locale_test_http");
        let _ = fs::remove_dir_all(&dir);
        let mgr = LocalePackManager::open_at(dir.clone());
        let base_url = format!("http://127.0.0.1:{port}");

        // Valid download passes SHA-256 verification and unlocks activation
        let dl = mgr.download_pack_from_base_url("ja", &base_url).unwrap();
        assert!(!dl.from_local_fallback);
        assert_eq!(dl.bytes as usize, ja_bytes.len());
        assert!(mgr.is_ready_to_use("ja"));
        let strings = mgr.load_strings("ja").unwrap();
        assert_eq!(strings.get("deck.scenes").map(String::as_str), Some("シーン"));

        // Tampered file fails SHA-256 and leaves no file behind
        let bad = mgr.download_pack_from_base_url("es", &base_url);
        assert!(bad.is_err());
        assert!(!mgr.is_ready_to_use("es"));
        assert!(!mgr.pack_path("es").unwrap().exists());

        // Deletion works for downloaded packs and is refused for built-ins
        mgr.delete_pack("ja").unwrap();
        assert!(!mgr.is_ready_to_use("ja"));
        assert!(mgr.delete_pack("id").is_err());

        let _ = server.join();
        let _ = fs::remove_dir_all(&dir);
    }
}
