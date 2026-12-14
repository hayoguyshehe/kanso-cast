use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use tracing::warn;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StartupLockState {
    consecutive_failures: u32,
}

pub fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KansoCast")
}

pub fn crashes_dir() -> PathBuf {
    app_data_dir().join("crashes")
}

/// Tracks repeated crashes across startups and enables Safe Mode (`--safe-mode` or `>= 2` consecutive crashes).
pub struct SafeModeGuard {
    lock_path: PathBuf,
    safe_mode: bool,
    marked_healthy: AtomicBool,
}

impl SafeModeGuard {
    pub fn check_and_arm() -> Self {
        let dir = app_data_dir();
        let _ = fs::create_dir_all(&dir);
        let lock_path = dir.join("startup.lock");
        let cli_safe = std::env::args().any(|a| a == "--safe-mode");

        let mut state: StartupLockState = fs::read_to_string(&lock_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let safe_mode = cli_safe || state.consecutive_failures >= 2;
        if safe_mode {
            warn!(
                "Safe Mode active (cli_safe={}, consecutive_failures={}); plugins paused until user resumes.",
                cli_safe, state.consecutive_failures
            );
        }

        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        if let Ok(json) = serde_json::to_string_pretty(&state) {
            let _ = fs::write(&lock_path, json);
        }

        Self {
            lock_path,
            safe_mode,
            marked_healthy: AtomicBool::new(false),
        }
    }

    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode
    }

    pub fn mark_healthy(&self) {
        if self.marked_healthy.swap(true, Ordering::SeqCst) {
            return;
        }
        let clean = StartupLockState {
            consecutive_failures: 0,
        };
        if let Ok(json) = serde_json::to_string_pretty(&clean) {
            let _ = fs::write(&self.lock_path, json);
        }
    }
}

/// Registers a persistent panic handler that writes crash reports under `%APPDATA%\KansoCast\crashes\`.
pub fn install_crash_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let dir = crashes_dir();
        let _ = fs::create_dir_all(&dir);
        let ts = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let path = dir.join(format!("crash_{ts}.txt"));
        let report = format!(
            "KansoCast Crash Report ({ts})\nVersion: {}\nOS: {} ({})\nPanic Info: {}\nBacktrace:\n{:?}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            info,
            std::backtrace::Backtrace::force_capture()
        );
        let _ = fs::write(&path, report);
        prev(info);
    }));
}

/// Bundles profile, plugin manifests/state, capabilities JSON, and recent crash logs into one `.zip` archive.
pub fn export_diagnostic_bundle(
    profile_path: &Path,
    plugins_dir: &Path,
    caps_json: &str,
) -> Result<PathBuf> {
    let out_dir = app_data_dir();
    fs::create_dir_all(&out_dir)?;
    let ts = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let out_zip = out_dir.join(format!("KansoCast_Diagnostics_{ts}.zip"));

    let file = File::create(&out_zip)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("system_capabilities.json", opts)?;
    zip.write_all(caps_json.as_bytes())?;

    if profile_path.exists() {
        if let Ok(bytes) = fs::read(profile_path) {
            let safe_bytes = crate::secrets::redact_profile_json_bytes(&bytes);
            zip.start_file("profile.json", opts)?;
            zip.write_all(&safe_bytes)?;
        }
    }

    for fname in ["plugins_state.json", "permissions.json"] {
        let p = plugins_dir.join(fname);
        if p.exists() {
            if let Ok(bytes) = fs::read(&p) {
                zip.start_file(format!("plugins/{fname}"), opts)?;
                zip.write_all(&bytes)?;
            }
        }
    }

    let cdir = crashes_dir();
    if let Ok(entries) = fs::read_dir(&cdir) {
        for entry in entries.filter_map(|e| e.ok()).take(5) {
            let p = entry.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) = (p.file_name().and_then(|s| s.to_str()), fs::read(&p)) {
                    zip.start_file(format!("crashes/{name}"), opts)?;
                    zip.write_all(&bytes)?;
                }
            }
        }
    }

    zip.finish()?;
    Ok(out_zip)
}

pub fn default_backup_path() -> PathBuf {
    let ts = Local::now().format("%Y-%m-%d_%H-%M-%S");
    app_data_dir().join(format!("KansoCast_Backup_{ts}.kansobackup"))
}

fn add_dir_files_to_zip(
    zip: &mut ZipWriter<File>,
    opts: SimpleFileOptions,
    base_dir: &Path,
    prefix: &str,
    depth: usize,
) -> Result<()> {
    if depth > 4 || !base_dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(base_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if path.is_dir() {
            add_dir_files_to_zip(zip, opts, &path, &format!("{prefix}/{name_str}"), depth + 1)?;
        } else if path.is_file() {
            let low = name_str.to_ascii_lowercase();
            let is_sensitive_file = low.ends_with(".key")
                || low.ends_with(".pem")
                || low.ends_with(".pfx")
                || low.ends_with(".p12")
                || low == "secrets.json"
                || low == "credentials.json";
            if is_sensitive_file {
                continue;
            }
            if let Ok(bytes) = fs::read(&path) {
                zip.start_file(format!("{prefix}/{name_str}"), opts)?;
                zip.write_all(&bytes)?;
            }
        }
    }
    Ok(())
}

/// Exports full studio scenes, audio DSP, stream targets, plugins, and custom decks into a single `.kansobackup` archive.
pub fn export_studio_backup(
    out_path: &Path,
    profile_path: &Path,
    plugins_dir: &Path,
) -> Result<PathBuf> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(out_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    if profile_path.exists() {
        let bytes = fs::read(profile_path).context("read profile.json for backup")?;
        let safe_bytes = crate::secrets::redact_profile_json_bytes(&bytes);
        zip.start_file("profile.json", opts)?;
        zip.write_all(&safe_bytes)?;
    }

    add_dir_files_to_zip(&mut zip, opts, plugins_dir, "plugins", 0)?;
    let modules_dir = profile_path
        .parent()
        .map(|p| p.join("modules"))
        .unwrap_or_else(|| app_data_dir().join("modules"));
    add_dir_files_to_zip(&mut zip, opts, &modules_dir, "modules", 0)?;

    zip.finish()?;
    Ok(out_path.to_path_buf())
}

/// Safely restores a `.kansobackup` archive, rejecting Zip-Slip traversal and malformed profiles.
pub fn import_studio_backup(
    archive_path: &Path,
    profile_path: &Path,
    plugins_dir: &Path,
) -> Result<usize> {
    let file = File::open(archive_path).context("open .kansobackup archive")?;
    let mut archive = ZipArchive::new(file).context("parse .kansobackup archive")?;

    // First pass: verify all archive entry paths are safe and profile.json (if present) parses cleanly.
    let mut profile_bytes: Option<Vec<u8>> = None;
    let mut staged_files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let modules_dir = profile_path
        .parent()
        .map(|p| p.join("modules"))
        .unwrap_or_else(|| app_data_dir().join("modules"));

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(safe_rel) = entry.enclosed_name() else {
            anyhow::bail!("Unsafe path traversal entry blocked in archive: {:?}", entry.name());
        };
        if entry.is_dir() {
            continue;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;

        let normalized = safe_rel.to_string_lossy().replace('\\', "/");
        if normalized == "profile.json" {
            let _: core_types::StudioProfile =
                serde_json::from_slice(&buf).context("validate backup profile.json schema")?;
            profile_bytes = Some(buf);
        } else if let Some(rel) = normalized.strip_prefix("plugins/") {
            let rel_path = Path::new(rel);
            if !rel_path.as_os_str().is_empty() {
                staged_files.push((plugins_dir.join(rel_path), buf));
            }
        } else if let Some(rel) = normalized.strip_prefix("modules/") {
            let rel_path = Path::new(rel);
            if !rel_path.as_os_str().is_empty() {
                staged_files.push((modules_dir.join(rel_path), buf));
            }
        }
    }

    let mut written = 0usize;
    if let Some(bytes) = profile_bytes {
        if let Some(parent) = profile_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(profile_path, bytes)?;
        written += 1;
    }
    for (dest, bytes) in staged_files {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dest, bytes)?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_export_and_import_round_trip_and_zip_slip_rejected() {
        let base = std::env::temp_dir().join(format!(
            "kanso_backup_test_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let src_dir = base.join("src");
        let dst_dir = base.join("dst");
        fs::create_dir_all(src_dir.join("plugins")).unwrap();
        fs::create_dir_all(src_dir.join("modules")).unwrap();

        let mut prof_with_secret = core_types::StudioProfile {
            version: 3,
            scenes: core_types::default_scenes(),
            active_scene_id: "gaming-main".to_string(),
            transition: core_types::TransitionConfig::default(),
            config: core_types::RecordingConfig::default(),
            stream: core_types::StreamConfig::default(),
            replay: core_types::ReplayBufferConfig::default(),
            channel_dsp: std::collections::HashMap::new(),
            hotkeys: core_types::HotkeyConfig::default(),
            theme_name: "Kanso Cyber".to_string(),
            onboarding_completed: true,
            installed_modules: vec![],
            master_bus: core_types::MasterBusConfig::default(),
        };
        prof_with_secret.stream.targets[0].stream_key = "sk_live_SUPER_SECRET_999".to_string();
        let profile = prof_with_secret;
        let src_profile = src_dir.join("profile.json");
        fs::write(&src_profile, serde_json::to_vec(&profile).unwrap()).unwrap();
        fs::write(src_dir.join("plugins/custom.rhai"), b"// script").unwrap();
        fs::write(src_dir.join("modules/deck.json"), b"[]").unwrap();

        let backup_zip = base.join("studio.kansobackup");
        export_studio_backup(&backup_zip, &src_profile, &src_dir.join("plugins")).unwrap();

        let dst_profile = dst_dir.join("profile.json");
        let dst_plugins = dst_dir.join("plugins");
        let count = import_studio_backup(&backup_zip, &dst_profile, &dst_plugins).unwrap();
        assert_eq!(count, 3);
        assert!(dst_profile.exists());
        let restored_raw = fs::read_to_string(&dst_profile).unwrap();
        assert!(
            !restored_raw.contains("sk_live_SUPER_SECRET_999"),
            "Stream key must be redacted in .kansobackup exports"
        );
        assert_eq!(fs::read(dst_plugins.join("custom.rhai")).unwrap(), b"// script");
        assert_eq!(fs::read(dst_dir.join("modules/deck.json")).unwrap(), b"[]");

        let diag_zip =
            export_diagnostic_bundle(&src_profile, &src_dir.join("plugins"), "{}").unwrap();
        let mut diag_arch = ZipArchive::new(File::open(&diag_zip).unwrap()).unwrap();
        let mut diag_prof = String::new();
        diag_arch
            .by_name("profile.json")
            .unwrap()
            .read_to_string(&mut diag_prof)
            .unwrap();
        assert!(
            !diag_prof.contains("sk_live_SUPER_SECRET_999"),
            "Stream key must be redacted in diagnostics exports"
        );
        let _ = fs::remove_file(diag_zip);

        // Verify Zip-Slip traversal entry is rejected before writing anything.
        let evil_zip = base.join("evil.kansobackup");
        {
            let f = File::create(&evil_zip).unwrap();
            let mut zw = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("../../escaped.txt", opts).unwrap();
            zw.write_all(b"bad").unwrap();
            zw.finish().unwrap();
        }
        let err = import_studio_backup(&evil_zip, &dst_profile, &dst_plugins).unwrap_err();
        assert!(err.to_string().contains("Unsafe path traversal"));

        let _ = fs::remove_dir_all(&base);
    }
}
