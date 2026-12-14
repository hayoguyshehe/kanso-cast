use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use anyhow::{anyhow, Context, Result};
use encoder_output::find_ffmpeg;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipExportMode {
    LosslessTrim,
    Vertical9x16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipExportRequest {
    pub input_path: PathBuf,
    pub output_dir: PathBuf,
    pub start_secs: f32,
    pub end_secs: f32,
    pub mode: ClipExportMode,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipFileEntry {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClipJobStatus {
    pub busy: bool,
    pub last_output: Option<PathBuf>,
    pub last_error: Option<String>,
}

/// Zero-bloat on-demand clip trimmer & 9:16 social Shorts exporter.
/// Spawns zero background threads until an export job is explicitly requested.
pub struct ClipTrimmerService {
    status: std::sync::Arc<Mutex<ClipJobStatus>>,
}

impl Default for ClipTrimmerService {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipTrimmerService {
    pub fn new() -> Self {
        Self {
            status: std::sync::Arc::new(Mutex::new(ClipJobStatus::default())),
        }
    }

    pub fn status(&self) -> ClipJobStatus {
        self.status.lock().clone()
    }

    pub fn export_async(&self, req: ClipExportRequest) {
        {
            let mut st = self.status.lock();
            if st.busy {
                return;
            }
            st.busy = true;
            st.last_error = None;
        }
        let status = self.status.clone();
        let _ = thread::Builder::new()
            .name("kanso-clip-trim".to_string())
            .spawn(move || {
                let res = trim_and_export_clip(&req);
                let mut st = status.lock();
                st.busy = false;
                match res {
                    Ok(path) => {
                        info!("Clip exported cleanly -> {:?}", path);
                        st.last_output = Some(path);
                        st.last_error = None;
                    }
                    Err(err) => {
                        warn!("Clip export failed: {err}");
                        st.last_error = Some(err.to_string());
                    }
                }
            });
    }
}

pub fn list_media_clips(dir: &Path) -> Vec<ClipFileEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<(std::time::SystemTime, ClipFileEntry)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "mkv" | "mp4" | "mov" | "webm") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("clip")
            .to_string();
        list.push((
            modified,
            ClipFileEntry {
                name,
                path: p,
                size_bytes: meta.len(),
            },
        ));
    }
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.into_iter().take(40).map(|(_, item)| item).collect()
}

pub fn build_ffmpeg_clip_args(req: &ClipExportRequest, out_path: &Path) -> Result<Vec<String>> {
    if !req.start_secs.is_finite()
        || !req.end_secs.is_finite()
        || req.start_secs < 0.0
        || req.end_secs <= req.start_secs + 0.1
    {
        anyhow::bail!(
            "Invalid trim window ({:.2}s .. {:.2}s)",
            req.start_secs,
            req.end_secs
        );
    }

    let start = format!("{:.3}", req.start_secs);
    let end = format!("{:.3}", req.end_secs);
    let input = req.input_path.to_string_lossy().into_owned();
    let output = out_path.to_string_lossy().into_owned();

    let args = match req.mode {
        ClipExportMode::LosslessTrim => vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-y".to_string(),
            "-ss".to_string(),
            start,
            "-to".to_string(),
            end,
            "-i".to_string(),
            input,
            "-c".to_string(),
            "copy".to_string(),
            output,
        ],
        ClipExportMode::Vertical9x16 => vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-y".to_string(),
            "-ss".to_string(),
            start,
            "-to".to_string(),
            end,
            "-i".to_string(),
            input,
            "-vf".to_string(),
            "scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "veryfast".to_string(),
            "-crf".to_string(),
            "20".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            "192k".to_string(),
            "-movflags".to_string(),
            "+faststart".to_string(),
            output,
        ],
    };
    Ok(args)
}

pub fn trim_and_export_clip(req: &ClipExportRequest) -> Result<PathBuf> {
    if !req.input_path.exists() {
        anyhow::bail!("Source clip does not exist: {:?}", req.input_path);
    }
    let ffmpeg = find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg binary not found"))?;
    fs::create_dir_all(&req.output_dir)?;

    let safe_title: String = req
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if safe_title.trim_matches('_').is_empty() {
        "KansoClip"
    } else {
        safe_title.trim_matches('_')
    };
    let ts = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let ext = match req.mode {
        ClipExportMode::LosslessTrim => req
            .input_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("mp4"),
        ClipExportMode::Vertical9x16 => "mp4",
    };
    let suffix = match req.mode {
        ClipExportMode::LosslessTrim => "trim",
        ClipExportMode::Vertical9x16 => "9x16",
    };
    let out_path = req
        .output_dir
        .join(format!("{stem}_{ts}_{suffix}.{ext}"));

    let args = build_ffmpeg_clip_args(req, &out_path).context("build trim args")?;
    let out = Command::new(&ffmpeg)
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("execute ffmpeg clip export")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("FFmpeg clip export failed: {}", stderr.trim());
    }
    Ok(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_lossless_and_vertical_args_and_trims_real_mkv() {
        let req = ClipExportRequest {
            input_path: PathBuf::from("in.mkv"),
            output_dir: PathBuf::from("out"),
            start_secs: 2.5,
            end_secs: 10.0,
            mode: ClipExportMode::Vertical9x16,
            title: "Ace Clip!".to_string(),
        };
        let args = build_ffmpeg_clip_args(&req, Path::new("out/out.mp4")).expect("args");
        assert!(args.contains(&"scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920".to_string()));
        assert!(args.contains(&"2.500".to_string()));
        assert!(args.contains(&"10.000".to_string()));

        let bad = ClipExportRequest {
            start_secs: 5.0,
            end_secs: 4.0,
            ..req.clone()
        };
        assert!(build_ffmpeg_clip_args(&bad, Path::new("out/bad.mp4")).is_err());

        let Some(ffmpeg) = find_ffmpeg() else {
            return;
        };
        let tmp = std::env::temp_dir().join(format!("kanso_clip_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let src_mkv = tmp.join("source.mkv");
        let gen = Command::new(&ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x1e293b:s=640x360:d=2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                &src_mkv.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .expect("generate synthetic mkv");
        assert!(gen.status.success());

        let real_req = ClipExportRequest {
            input_path: src_mkv.clone(),
            output_dir: tmp.join("clips"),
            start_secs: 0.1,
            end_secs: 1.2,
            mode: ClipExportMode::LosslessTrim,
            title: "Highlight 1".to_string(),
        };
        let trimmed = trim_and_export_clip(&real_req).expect("trim real mkv");
        assert!(trimmed.exists());
        assert!(fs::metadata(&trimmed).unwrap().len() > 256);

        let vert_req = ClipExportRequest {
            mode: ClipExportMode::Vertical9x16,
            ..real_req
        };
        let vert = trim_and_export_clip(&vert_req).expect("export vertical 9x16");
        assert!(vert.exists());
        assert!(fs::metadata(&vert).unwrap().len() > 256);

        let listed = list_media_clips(&tmp.join("clips"));
        assert_eq!(listed.len(), 2);

        let _ = fs::remove_dir_all(tmp);
    }
}
