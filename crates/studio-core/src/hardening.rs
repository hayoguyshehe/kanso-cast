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
        Self::check_and_arm_in(&app_data_dir())
    }

    pub(crate) fn check_and_arm_in(dir: &Path) -> Self {
        let _ = fs::create_dir_all(dir);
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

pub fn collect_recent_crash_files(cdir: &Path, max_count: usize) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(cdir) else {
        return Vec::new();
    };
    let mut items: Vec<(std::time::SystemTime, String, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file() {
                return None;
            }
            let name = path.file_name()?.to_string_lossy().into_owned();
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, name, path))
        })
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    items
        .into_iter()
        .take(max_count)
        .map(|(_, _, p)| p)
        .collect()
}

/// Bundles profile, overlay packs, health alerts, plugin manifests/state, capabilities JSON, and recent crash logs into one `.zip` archive.
pub fn export_diagnostic_bundle(
    profile_path: &Path,
    plugins_dir: &Path,
    caps_json: &str,
) -> Result<PathBuf> {
    export_diagnostic_bundle_with_alerts(profile_path, plugins_dir, caps_json, None)
}

pub fn export_diagnostic_bundle_with_alerts(
    profile_path: &Path,
    plugins_dir: &Path,
    caps_json: &str,
    health_alerts_json: Option<&str>,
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

    if let Some(alerts_json) = health_alerts_json {
        zip.start_file("health_alerts.json", opts)?;
        zip.write_all(alerts_json.as_bytes())?;
    }

    if profile_path.exists() {
        if let Ok(bytes) = fs::read(profile_path) {
            let safe_bytes = crate::secrets::redact_profile_json_bytes(&bytes);
            zip.start_file("profile.json", opts)?;
            zip.write_all(&safe_bytes)?;
        }
    }

    if let Some(data_root) = profile_path.parent() {
        let packs_path = data_root.join("overlay_packs.json");
        if packs_path.exists() {
            if let Ok(bytes) = fs::read(&packs_path) {
                zip.start_file("overlay_packs.json", opts)?;
                zip.write_all(&bytes)?;
            }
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
    for p in collect_recent_crash_files(&cdir, 5) {
        if let (Some(name), Ok(bytes)) = (p.file_name().and_then(|s| s.to_str()), fs::read(&p)) {
            zip.start_file(format!("crashes/{name}"), opts)?;
            zip.write_all(&bytes)?;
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

/// Exports full studio scenes, audio DSP, stream targets, plugins, overlay packs, templates, and custom decks into a single `.kansobackup` archive.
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

    let data_root = profile_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(app_data_dir);
    let overlay_packs_path = data_root.join("overlay_packs.json");
    if overlay_packs_path.exists() {
        if let Ok(bytes) = fs::read(&overlay_packs_path) {
            zip.start_file("overlay_packs.json", opts)?;
            zip.write_all(&bytes)?;
        }
    }

    add_dir_files_to_zip(&mut zip, opts, plugins_dir, "plugins", 0)?;
    let modules_dir = data_root.join("modules");
    add_dir_files_to_zip(&mut zip, opts, &modules_dir, "modules", 0)?;
    let tpl_dir = data_root.join("templates").join("broadcast-overlays");
    add_dir_files_to_zip(&mut zip, opts, &tpl_dir, "templates/broadcast-overlays", 0)?;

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

    // First pass: verify all archive entry paths are safe and JSON configs parse cleanly.
    let mut profile_bytes: Option<Vec<u8>> = None;
    let mut staged_files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let data_root = profile_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(app_data_dir);
    let modules_dir = data_root.join("modules");
    let tpl_dir = data_root.join("templates").join("broadcast-overlays");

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
        } else if normalized == "overlay_packs.json" {
            let _: Vec<core_types::CustomOverlayPack> =
                serde_json::from_slice(&buf).context("validate backup overlay_packs.json schema")?;
            staged_files.push((data_root.join("overlay_packs.json"), buf));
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
        } else if let Some(rel) = normalized.strip_prefix("templates/broadcast-overlays/") {
            let rel_path = Path::new(rel);
            if !rel_path.as_os_str().is_empty() {
                staged_files.push((tpl_dir.join(rel_path), buf));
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
        fs::create_dir_all(src_dir.join("templates/broadcast-overlays")).unwrap();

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
        fs::write(src_dir.join("overlay_packs.json"), b"[]").unwrap();
        fs::write(src_dir.join("plugins/custom.rhai"), b"// script").unwrap();
        fs::write(src_dir.join("modules/deck.json"), b"[]").unwrap();
        fs::write(
            src_dir.join("templates/broadcast-overlays/custom_overlay.html"),
            b"<html>custom</html>",
        )
        .unwrap();

        let backup_zip = base.join("studio.kansobackup");
        export_studio_backup(&backup_zip, &src_profile, &src_dir.join("plugins")).unwrap();

        let dst_profile = dst_dir.join("profile.json");
        let dst_plugins = dst_dir.join("plugins");
        let count = import_studio_backup(&backup_zip, &dst_profile, &dst_plugins).unwrap();
        assert_eq!(count, 5);
        assert!(dst_profile.exists());
        let restored_raw = fs::read_to_string(&dst_profile).unwrap();
        assert!(
            !restored_raw.contains("sk_live_SUPER_SECRET_999"),
            "Stream key must be redacted in .kansobackup exports"
        );
        assert_eq!(fs::read(dst_plugins.join("custom.rhai")).unwrap(), b"// script");
        assert_eq!(fs::read(dst_dir.join("modules/deck.json")).unwrap(), b"[]");
        assert_eq!(fs::read(dst_dir.join("overlay_packs.json")).unwrap(), b"[]");
        assert_eq!(
            fs::read(dst_dir.join("templates/broadcast-overlays/custom_overlay.html")).unwrap(),
            b"<html>custom</html>"
        );

        let diag_zip = export_diagnostic_bundle_with_alerts(
            &src_profile,
            &src_dir.join("plugins"),
            "{}",
            Some(r#"[{"kind":"AudioClipping","message":"test"}]"#),
        )
        .unwrap();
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
        assert!(diag_arch.by_name("health_alerts.json").is_ok());
        assert!(diag_arch.by_name("overlay_packs.json").is_ok());
        drop(diag_arch);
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

        // Verify malformed overlay_packs.json schema fails validation cleanly.
        let bad_packs_zip = base.join("bad_packs.kansobackup");
        {
            let f = File::create(&bad_packs_zip).unwrap();
            let mut zw = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("overlay_packs.json", opts).unwrap();
            zw.write_all(b"{invalid}").unwrap();
            zw.finish().unwrap();
        }
        assert!(import_studio_backup(&bad_packs_zip, &dst_profile, &dst_plugins).is_err());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn collect_recent_crash_files_returns_newest_first() {
        let dir = std::env::temp_dir().join(format!(
            "kanso_crashes_test_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        for i in 1..=7 {
            let p = dir.join(format!("crash_2026-01-0{i}_00-00-00.txt"));
            fs::write(&p, format!("crash {i}")).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let picked = collect_recent_crash_files(&dir, 5);
        assert_eq!(picked.len(), 5);
        let names: Vec<String> = picked
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        assert_eq!(
            names[0], "crash_2026-01-07_00-00-00.txt",
            "Newest crash log must be sorted first"
        );
        assert_eq!(names[4], "crash_2026-01-03_00-00-00.txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_mode_guard_mark_healthy_resets_lock() {
        let dir = std::env::temp_dir().join(format!(
            "kanso_safemode_test_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let g1 = SafeModeGuard::check_and_arm_in(&dir);
        assert!(!g1.is_safe_mode());
        let g2 = SafeModeGuard::check_and_arm_in(&dir);
        assert!(!g2.is_safe_mode());
        let g3 = SafeModeGuard::check_and_arm_in(&dir);
        assert!(g3.is_safe_mode());

        g3.mark_healthy();
        let g4 = SafeModeGuard::check_and_arm_in(&dir);
        assert!(!g4.is_safe_mode());
        let _ = fs::remove_dir_all(&dir);
    }
}
