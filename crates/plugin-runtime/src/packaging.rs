use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use core_types::{PluginManifest, KansoTheme};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Computes lowercase hex SHA-256 digest of a file on disk.
pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("Failed to open {:?}", path))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Packages a plugin directory (`plugin.toml` + scripts/assets) into a `.kansoplugin` archive and returns its SHA-256 hex digest.
pub fn pack_kansoplugin(plugin_dir: &Path, out_path: &Path) -> Result<String> {
    if !plugin_dir.join("plugin.toml").exists() {
        anyhow::bail!("Plugin directory {:?} does not contain plugin.toml", plugin_dir);
    }
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file = File::create(out_path)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add_dir_recursive(plugin_dir, plugin_dir, &mut writer, options)?;
    writer.finish()?;

    compute_file_sha256(out_path)
}

fn add_dir_recursive(
    base: &Path,
    current: &Path,
    writer: &mut ZipWriter<File>,
    options: SimpleFileOptions,
) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(current)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            add_dir_recursive(base, &path, writer, options)?;
        } else {
            let rel = path.strip_prefix(base)?;
            let name = rel.to_string_lossy().replace('\\', "/");
            writer.start_file(name, options)?;
            let bytes = fs::read(&path)?;
            writer.write_all(&bytes)?;
        }
    }
    Ok(())
}

/// Verifies optional SHA-256, guards against Zip Slip, validates `plugin.toml`, and extracts a `.kansoplugin` archive.
pub fn install_kansoplugin(
    archive_path: &Path,
    expected_sha256: Option<&str>,
    plugins_dir: &Path,
) -> Result<PathBuf> {
    if !archive_path.exists() {
        anyhow::bail!("Archive {:?} does not exist", archive_path);
    }

    if let Some(expected) = expected_sha256 {
        let clean_expected = expected.trim().to_ascii_lowercase();
        if !clean_expected.is_empty() {
            let actual = compute_file_sha256(archive_path)?;
            if actual != clean_expected {
                anyhow::bail!(
                    "SHA-256 verification failed! expected={clean_expected}, actual={actual}"
                );
            }
        }
    }

    let f = File::open(archive_path)?;
    let mut archive = ZipArchive::new(f)?;

    let mut manifest_opt: Option<PluginManifest> = None;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(enclosed) = entry.enclosed_name() else {
            anyhow::bail!("Unsafe archive entry path (Zip Slip rejected)");
        };
        if !is_safe_rel_path(&enclosed) {
            anyhow::bail!("Unsafe relative path in archive: {:?}", enclosed);
        }
        if enclosed == Path::new("plugin.toml") {
            let mut raw = String::new();
            entry.read_to_string(&mut raw)?;
            manifest_opt = Some(toml::from_str(&raw).context("Invalid plugin.toml inside package")?);
        }
    }

    let manifest = manifest_opt.ok_or_else(|| anyhow!("Missing plugin.toml at archive root"))?;
    let slug: String = manifest
        .id
        .split('.')
        .next_back()
        .unwrap_or(&manifest.id)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        anyhow::bail!("Invalid plugin id inside manifest");
    }

    let dest_dir = plugins_dir.join(slug);
    if dest_dir.exists() {
        fs::remove_dir_all(&dest_dir)?;
    }
    fs::create_dir_all(&dest_dir)?;

    let f2 = File::open(archive_path)?;
    let mut archive2 = ZipArchive::new(f2)?;
    for i in 0..archive2.len() {
        let mut entry = archive2.by_index(i)?;
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| anyhow!("Unsafe entry path"))?
            .to_path_buf();
        let target = dest_dir.join(&enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(p) = target.parent() {
                fs::create_dir_all(p)?;
            }
            let mut out = File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }

    Ok(dest_dir)
}

fn is_safe_rel_path(path: &Path) -> bool {
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
}

pub fn load_kansotheme(path: &Path) -> Result<KansoTheme> {
    let raw = fs::read_to_string(path)?;
    let theme: KansoTheme = serde_json::from_str(&raw)?;
    Ok(theme)
}

pub fn save_kansotheme(theme: &KansoTheme, path: &Path) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let json = serde_json::to_string_pretty(theme)?;
    fs::write(path, json)?;
    Ok(())
}
