pub mod replay;
pub mod streaming;

pub use replay::ReplayBufferSession;
pub use streaming::{build_tee_muxer_string, FfmpegStreamer, StreamSupervisor};

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use chrono::Local;
use core_types::{
    GpuInfo, InputPixelFormat, OutputContainer, RateControlMode, RecordingConfig, RecordingStats,
    VideoEncoderKind,
};
use parking_lot::Mutex;
use tracing::{debug, info, warn};
use uuid::Uuid;
use windows::core::{HRESULT, HSTRING};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, WriteFile, PIPE_ACCESS_OUTBOUND,
};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};

pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FALLBACK_FFMPEG_PATH: &str = r"C:\Users\USER\Music\ffmpeg\bin\ffmpeg.exe";

pub(crate) struct SendHandle(pub(crate) HANDLE);
unsafe impl Send for SendHandle {}

impl Drop for SendHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Locates `ffmpeg.exe` across bundled zero-dependency runtime paths, `KANSO_FFMPEG_PATH`, `PATH`, or fallback.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("KANSO_FFMPEG_PATH") {
        let p = PathBuf::from(env_path);
        if p.exists() {
            return Some(p);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for rel in ["runtime\\ffmpeg.exe", "ffmpeg.exe"] {
                let bundled = exe_dir.join(rel);
                if bundled.exists() {
                    return Some(bundled);
                }
            }
        }
    }

    if let Ok(output) = Command::new("where.exe")
        .arg("ffmpeg")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(first_line) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
                let path = PathBuf::from(first_line);
                if path.exists() {
                    if first_line
                        .to_ascii_lowercase()
                        .ends_with(r"\chocolatey\bin\ffmpeg.exe")
                    {
                        let real_choco = PathBuf::from(
                            r"C:\ProgramData\chocolatey\lib\ffmpeg\tools\ffmpeg\bin\ffmpeg.exe",
                        );
                        if real_choco.exists() {
                            return Some(real_choco);
                        }
                    }
                    return Some(path);
                }
            }
        }
    }

    if let Ok(status) = Command::new("ffmpeg")
        .arg("-version")
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if status.success() {
            return Some(PathBuf::from("ffmpeg"));
        }
    }

    let fallback = PathBuf::from(FALLBACK_FFMPEG_PATH);
    if fallback.exists() {
        return Some(fallback);
    }

    None
}

/// Locates `ffprobe.exe` alongside `ffmpeg.exe` or on `PATH`.
pub fn find_ffprobe(ffmpeg: Option<&Path>) -> Option<PathBuf> {
    if let Some(ff) = ffmpeg {
        if let Some(parent) = ff.parent() {
            let sibling = parent.join("ffprobe.exe");
            if sibling.exists() {
                return Some(sibling);
            }
        }
    }

    if let Ok(output) = Command::new("where.exe")
        .arg("ffprobe")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(first_line) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
                let path = PathBuf::from(first_line);
                if path.exists() {
                    return Some(path);
                }
            }
        }
    }

    None
}

/// Probes encoders listed by FFmpeg and runs a 0.1 s hardware smoke test on each GPU candidate.
pub fn probe_encoders(ffmpeg: &Path) -> Vec<VideoEncoderKind> {
    let listed = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    let hw_candidates = [
        VideoEncoderKind::NvencH264,
        VideoEncoderKind::NvencHevc,
        VideoEncoderKind::AmfH264,
        VideoEncoderKind::QsvH264,
    ];

    let mut verified = Vec::new();
    for enc in hw_candidates {
        let name = enc.ffmpeg_name();
        if !listed.is_empty() && !listed.contains(name) {
            continue;
        }
        if smoke_test_encoder(ffmpeg, name) {
            info!("Verified hardware encoder: {name}");
            verified.push(enc);
        } else {
            debug!("Hardware encoder unavailable on this system: {name}");
        }
    }

    if listed.is_empty() || listed.contains("libx264") || verified.is_empty() {
        verified.push(VideoEncoderKind::X264);
    }

    verified
}

fn smoke_test_encoder(ffmpeg: &Path, encoder_name: &str) -> bool {
    Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:r=30",
            "-t",
            "0.1",
            "-c:v",
            encoder_name,
            "-f",
            "null",
            "-",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Produces an optimal default `RecordingConfig` based on verified hardware encoders & GPU.
pub fn auto_optimize(
    gpu: Option<&GpuInfo>,
    encoders: &[VideoEncoderKind],
    default_output_dir: String,
) -> RecordingConfig {
    if let Some(info) = gpu {
        debug!("Auto-optimizing for GPU: {}", info.name);
    }

    let preferred = [
        VideoEncoderKind::NvencH264,
        VideoEncoderKind::NvencHevc,
        VideoEncoderKind::AmfH264,
        VideoEncoderKind::QsvH264,
    ]
    .into_iter()
    .find(|cand| encoders.contains(cand))
    .unwrap_or(VideoEncoderKind::X264);

    let (width, height, fps, video_bitrate_kbps) = if preferred.is_hardware() {
        (1920, 1080, 60, 8000)
    } else {
        (1280, 720, 30, 4500)
    };

    RecordingConfig {
        output_dir: default_output_dir,
        container: OutputContainer::Mkv,
        encoder: preferred,
        width,
        height,
        fps,
        video_bitrate_kbps,
        audio_bitrate_kbps: 192,
        capture_cursor: true,
        draw_border: false,
        include_desktop_audio: true,
        include_mic_audio: true,
        canvas_mode: core_types::CanvasPreset::Landscape1080p,
        audio_tracks: vec![0],
        rate_control: RateControlMode::Vbr,
        keyframe_interval_secs: 2,
        auto_remux_mkv: false,
    }
}

/// Dual-pipe FFmpeg recorder: raw RGBA video via stdin (`pipe:0`) + 48 kHz `f32le` audio via Windows Named Pipe.
pub struct FfmpegRecorder {
    output_path: PathBuf,
    encoder_label: String,
    started_at: Instant,
    video_tx: Option<SyncSender<Vec<u8>>>,
    frames_encoded: Arc<AtomicU64>,
    frames_dropped: Arc<AtomicU64>,
    last_error: Arc<Mutex<Option<String>>>,
    child: Child,
    video_thread: Option<JoinHandle<()>>,
    audio_threads: Vec<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl FfmpegRecorder {
    /// Spawns FFmpeg and opens a Windows Named Pipe for synchronized audio + video recording.
    /// Returns `(recorder, audio_pcm_sink)`.
    pub fn start(ffmpeg: &Path, config: &RecordingConfig) -> Result<(Self, SyncSender<Vec<u8>>)> {
        Self::start_with_format(ffmpeg, config, None, InputPixelFormat::Rgba)
    }

    /// Spawns FFmpeg with explicit pixel format (`Rgba` or `Nv12`) and optional filename suffix.
    pub fn start_with_format(
        ffmpeg: &Path,
        config: &RecordingConfig,
        suffix: Option<&str>,
        pix_fmt: InputPixelFormat,
    ) -> Result<(Self, SyncSender<Vec<u8>>)> {
        let (rec, mut sinks) = Self::start_multi_track(ffmpeg, config, suffix, 1, pix_fmt)?;
        let tx = sinks.remove(0);
        Ok((rec, tx))
    }

    /// Spawns FFmpeg with an optional filename suffix (e.g. `"16x9"` or `"9x16"` for Dual-Canvas).
    pub fn start_with_suffix(
        ffmpeg: &Path,
        config: &RecordingConfig,
        suffix: Option<&str>,
    ) -> Result<(Self, SyncSender<Vec<u8>>)> {
        Self::start_with_format(ffmpeg, config, suffix, InputPixelFormat::Rgba)
    }

    /// Spawns FFmpeg with `1..=6` independent audio track pipes (for VOD/Post-Editing splits).
    pub fn start_multi_track(
        ffmpeg: &Path,
        config: &RecordingConfig,
        suffix: Option<&str>,
        track_count: usize,
        pix_fmt: InputPixelFormat,
    ) -> Result<(Self, Vec<SyncSender<Vec<u8>>>)> {
        if config.width == 0 || config.height == 0 || config.fps == 0 {
            anyhow::bail!(
                "Invalid recording geometry/fps: {}x{} @ {} fps",
                config.width,
                config.height,
                config.fps
            );
        }

        let n_tracks = track_count.clamp(1, 6);
        let output_dir = PathBuf::from(&config.output_dir);
        fs::create_dir_all(&output_dir)
            .with_context(|| format!("Failed to create output directory {:?}", output_dir))?;

        let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let file_name = match suffix {
            Some(tag) if !tag.trim().is_empty() => format!(
                "KansoCast_{timestamp}_{tag}.{}",
                config.container.extension()
            ),
            _ => format!("KansoCast_{timestamp}.{}", config.container.extension()),
        };
        let output_path = output_dir.join(file_name);

        let mut pipe_paths = Vec::with_capacity(n_tracks);
        let mut pipe_handles = Vec::with_capacity(n_tracks);
        for t in 0..n_tracks {
            let pipe_path = format!(r"\\.\pipe\kanso_audio_{}_t{t}", Uuid::new_v4().simple());
            pipe_handles.push(create_outbound_named_pipe(&pipe_path)?);
            pipe_paths.push(pipe_path);
        }

        let args = build_ffmpeg_args_multi(config, &pipe_paths, &output_path, pix_fmt);
        debug!("Spawning FFmpeg recorder: {:?} {:?}", ffmpeg, args);

        let mut child = Command::new(ffmpeg)
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Failed to spawn FFmpeg at {:?}", ffmpeg))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire FFmpeg stdin handle"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire FFmpeg stderr handle"))?;

        let (video_tx, video_rx) = mpsc::sync_channel::<Vec<u8>>(6);

        let frames_encoded = Arc::new(AtomicU64::new(0));
        let frames_dropped = Arc::new(AtomicU64::new(0));
        let last_error = Arc::new(Mutex::new(None::<String>));
        let stopped = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));

        let v_encoded = frames_encoded.clone();
        let v_err = last_error.clone();
        let video_thread = thread::Builder::new()
            .name("kanso-ffmpeg-video".to_string())
            .spawn(move || run_video_writer(stdin, video_rx, v_encoded, v_err))?;

        let mut audio_txs = Vec::with_capacity(n_tracks);
        let mut audio_threads = Vec::with_capacity(n_tracks);
        for (t, pipe_handle) in pipe_handles.into_iter().enumerate() {
            let (audio_tx, audio_rx) = mpsc::sync_channel::<Vec<u8>>(64);
            let a_err = last_error.clone();
            let a_paused = paused.clone();
            let ath = thread::Builder::new()
                .name(format!("kanso-ffmpeg-audio-t{t}"))
                .spawn(move || run_audio_pipe_writer(pipe_handle, audio_rx, a_err, Some(a_paused)))?;
            audio_txs.push(audio_tx);
            audio_threads.push(ath);
        }

        let s_err = last_error.clone();
        let stderr_thread = thread::Builder::new()
            .name("kanso-ffmpeg-stderr".to_string())
            .spawn(move || drain_stderr(stderr, s_err))?;

        info!(
            "Recording started -> {:?} ({}, {} track(s), {:?})",
            output_path,
            config.encoder.display_name(),
            n_tracks,
            pix_fmt
        );

        Ok((
            Self {
                output_path,
                encoder_label: config.encoder.display_name().to_string(),
                started_at: Instant::now(),
                video_tx: Some(video_tx),
                frames_encoded,
                frames_dropped,
                last_error,
                child,
                video_thread: Some(video_thread),
                audio_threads,
                stderr_thread: Some(stderr_thread),
                stopped,
                paused,
            },
            audio_txs,
        ))
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// Non-blocking enqueue of a composed RGBA frame (`width * height * 4` bytes).
    pub fn push_video_frame(&self, frame_rgba: Vec<u8>) {
        if self.stopped.load(Ordering::Relaxed) || self.paused.load(Ordering::Relaxed) {
            return;
        }
        if let Some(tx) = self.video_tx.as_ref() {
            match tx.try_send(frame_rgba) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) => {
                    self.frames_dropped.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.frames_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    /// Returns live recording telemetry.
    pub fn stats(&self, frames_captured: u64, target_fps: f32) -> RecordingStats {
        let elapsed_secs = self.started_at.elapsed().as_secs_f64();
        let encoded = self.frames_encoded.load(Ordering::Relaxed);
        let dropped = self.frames_dropped.load(Ordering::Relaxed);
        let output_bytes = fs::metadata(&self.output_path).map(|m| m.len()).unwrap_or(0);
        let current_fps = if elapsed_secs > 0.25 {
            (encoded as f64 / elapsed_secs) as f32
        } else {
            target_fps
        };

        RecordingStats {
            is_recording: !self.stopped.load(Ordering::Relaxed),
            is_paused: self.paused.load(Ordering::Relaxed),
            output_path: Some(self.output_path.to_string_lossy().into_owned()),
            remuxed_mp4_path: None,
            elapsed_secs,
            frames_captured,
            frames_encoded: encoded,
            frames_dropped: dropped,
            current_fps,
            output_bytes,
            encoder_label: self.encoder_label.clone(),
            last_error: self.last_error.lock().clone(),
        }
    }

    pub fn output_path(&self) -> &Path {
        &self.output_path
    }

    /// Closes video & audio pipes and waits cleanly for FFmpeg to finalize the file.
    /// IMPORTANT: Detach `AudioEngine::attach_recorder_sink(None)` before calling `stop()`.
    pub fn stop(mut self, frames_captured: u64) -> Result<RecordingStats> {
        self.stopped.store(true, Ordering::SeqCst);
        self.video_tx.take();

        if let Some(handle) = self.video_thread.take() {
            let _ = handle.join();
        }
        for handle in self.audio_threads.drain(..) {
            let _ = handle.join();
        }

        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        warn!("FFmpeg exited with non-zero status: {status}");
                    }
                    break;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        warn!("FFmpeg did not exit within 8s; terminating");
                        let _ = self.child.kill();
                        let _ = self.child.wait();
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(err) => {
                    warn!("Error polling FFmpeg child: {err}");
                    break;
                }
            }
        }

        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }

        let mut final_stats = self.stats(frames_captured, 0.0);
        final_stats.is_recording = false;
        info!(
            "Recording finalized: {:?} ({} bytes, {} encoded, {} dropped)",
            self.output_path,
            final_stats.output_bytes,
            final_stats.frames_encoded,
            final_stats.frames_dropped
        );
        Ok(final_stats)
    }
}

pub(crate) fn create_outbound_named_pipe(pipe_path: &str) -> Result<SendHandle> {
    let wide = HSTRING::from(pipe_path);
    let handle = unsafe {
        CreateNamedPipeW(
            &wide,
            PIPE_ACCESS_OUTBOUND,
            PIPE_TYPE_BYTE | PIPE_WAIT,
            1,
            1024 * 1024,
            0,
            0,
            None,
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
        return Err(anyhow!(
            "CreateNamedPipeW failed for {pipe_path}: {}",
            windows::core::Error::from_win32()
        ));
    }
    Ok(SendHandle(handle))
}

pub fn build_ffmpeg_args_multi(
    config: &RecordingConfig,
    audio_pipe_paths: &[String],
    output_path: &Path,
    pix_fmt: InputPixelFormat,
) -> Vec<String> {
    let size = format!("{}x{}", config.width, config.height);
    let fps = config.fps.to_string();
    let gop = (config.fps.max(1).saturating_mul(config.keyframe_interval_secs.max(1)))
        .max(1)
        .to_string();
    let v_bitrate = format!("{}k", config.video_bitrate_kbps);
    let v_bufsize = format!("{}k", config.video_bitrate_kbps * 2);
    let a_bitrate = format!("{}k", config.audio_bitrate_kbps);

    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-y".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        pix_fmt.ffmpeg_pix_fmt().into(),
        "-s".into(),
        size,
        "-r".into(),
        fps,
        "-i".into(),
        "pipe:0".into(),
    ];

    for pipe in audio_pipe_paths {
        args.extend([
            "-f".into(),
            "f32le".into(),
            "-ar".into(),
            "48000".into(),
            "-ac".into(),
            "2".into(),
            "-i".into(),
            pipe.clone(),
        ]);
    }

    args.extend(["-map".into(), "0:v:0".into()]);
    for i in 0..audio_pipe_paths.len() {
        args.extend(["-map".into(), format!("{}:a:0", i + 1)]);
    }

    let nvenc_rc = match config.rate_control {
        RateControlMode::Cbr => "cbr",
        RateControlMode::Vbr => "vbr",
        RateControlMode::Cqp => "constqp",
    };

    match config.encoder {
        VideoEncoderKind::NvencH264 => {
            args.extend([
                "-c:v".into(),
                "h264_nvenc".into(),
                "-preset".into(),
                "p4".into(),
                "-tune".into(),
                "hq".into(),
                "-rc".into(),
                nvenc_rc.into(),
                "-g".into(),
                gop,
            ]);
            if config.rate_control == RateControlMode::Cqp {
                args.extend(["-qp".into(), "20".into()]);
            } else {
                args.extend([
                    "-cq".into(),
                    "23".into(),
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                ]);
            }
            args.extend(["-pix_fmt".into(), "yuv420p".into()]);
        }
        VideoEncoderKind::NvencHevc => {
            args.extend([
                "-c:v".into(),
                "hevc_nvenc".into(),
                "-preset".into(),
                "p4".into(),
                "-rc".into(),
                nvenc_rc.into(),
                "-g".into(),
                gop,
            ]);
            if config.rate_control == RateControlMode::Cqp {
                args.extend(["-qp".into(), "22".into()]);
            } else {
                args.extend([
                    "-cq".into(),
                    "24".into(),
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                ]);
            }
            args.extend(["-pix_fmt".into(), "yuv420p".into()]);
        }
        VideoEncoderKind::AmfH264 => {
            let amf_rc = match config.rate_control {
                RateControlMode::Cbr => "cbr",
                RateControlMode::Vbr => "vbr_latency",
                RateControlMode::Cqp => "cqp",
            };
            args.extend([
                "-c:v".into(),
                "h264_amf".into(),
                "-rc".into(),
                amf_rc.into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
        }
        VideoEncoderKind::QsvH264 => {
            args.extend(["-c:v".into(), "h264_qsv".into(), "-g".into(), gop]);
            if config.rate_control == RateControlMode::Cqp {
                args.extend(["-global_quality".into(), "21".into()]);
            } else {
                args.extend(["-b:v".into(), v_bitrate]);
            }
            args.extend(["-pix_fmt".into(), "yuv420p".into()]);
        }
        VideoEncoderKind::X264 => {
            args.extend([
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "veryfast".into(),
                "-tune".into(),
                "zerolatency".into(),
                "-g".into(),
                gop,
            ]);
            match config.rate_control {
                RateControlMode::Cqp => args.extend(["-qp".into(), "20".into()]),
                RateControlMode::Cbr => args.extend([
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-minrate".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                ]),
                RateControlMode::Vbr => args.extend([
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                ]),
            }
            args.extend(["-pix_fmt".into(), "yuv420p".into()]);
        }
    }

    args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), a_bitrate]);

    if config.container == OutputContainer::Mp4 {
        args.extend(["-movflags".into(), "+frag_keyframe+empty_moov".into()]);
    }

    args.push(output_path.to_string_lossy().into_owned());
    args
}

/// Losslessly remuxes an `.mkv` (or Matroska) recording into a web/editor-ready `.mp4` (`-c copy`).
pub fn remux_mkv_to_mp4(ffmpeg: &Path, mkv_path: &Path) -> Result<PathBuf> {
    if !mkv_path.exists() {
        return Err(anyhow!("Recording file does not exist: {:?}", mkv_path));
    }
    let mp4_path = mkv_path.with_extension("mp4");
    let out = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "warning",
            "-y",
            "-i",
        ])
        .arg(mkv_path)
        .args(["-c", "copy", "-movflags", "+faststart"])
        .arg(&mp4_path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .with_context(|| format!("Failed to spawn FFmpeg remux for {:?}", mkv_path))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!("FFmpeg remux failed ({}): {}", out.status, stderr.trim()));
    }
    Ok(mp4_path)
}

pub(crate) fn run_video_writer(
    mut stdin: std::process::ChildStdin,
    rx: Receiver<Vec<u8>>,
    frames_encoded: Arc<AtomicU64>,
    last_error: Arc<Mutex<Option<String>>>,
) {
    while let Ok(frame) = rx.recv() {
        if let Err(err) = stdin.write_all(&frame) {
            let msg = format!("Video pipe write error: {err}");
            warn!("{msg}");
            *last_error.lock() = Some(msg);
            break;
        }
        frames_encoded.fetch_add(1, Ordering::Relaxed);
    }
    let _ = stdin.flush();
    drop(stdin);
}

pub(crate) fn run_audio_pipe_writer(
    pipe: SendHandle,
    rx: Receiver<Vec<u8>>,
    last_error: Arc<Mutex<Option<String>>>,
    paused: Option<Arc<AtomicBool>>,
) {
    let connected = unsafe { ConnectNamedPipe(pipe.0, None) };
    if let Err(err) = connected {
        if err.code() != HRESULT::from_win32(ERROR_PIPE_CONNECTED.0) {
            let msg = format!("ConnectNamedPipe failed: {err}");
            warn!("{msg}");
            *last_error.lock() = Some(msg);
            return;
        }
    }

    while let Ok(chunk) = rx.recv() {
        if paused.as_ref().is_some_and(|p| p.load(Ordering::Relaxed)) {
            continue;
        }
        let mut offset = 0usize;
        while offset < chunk.len() {
            let mut written = 0u32;
            let res = unsafe {
                WriteFile(pipe.0, Some(&chunk[offset..]), Some(&mut written), None)
            };
            if let Err(err) = res {
                let msg = format!("Audio pipe write error: {err}");
                warn!("{msg}");
                *last_error.lock() = Some(msg);
                return;
            }
            if written == 0 {
                break;
            }
            offset += written as usize;
        }
    }

    unsafe {
        let _ = FlushFileBuffers(pipe.0);
    }
    // SendHandle drops here and calls CloseHandle, signaling EOF to FFmpeg
}

/// Masks stream keys, SRT passphrases, and token query parameters in log lines.
pub fn redact_sensitive_urls(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(idx) = find_next_scheme(rest) {
        out.push_str(&rest[..idx]);
        let url_start = &rest[idx..];
        let end = url_start
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ',' | ')' | '>' | ']'))
            .unwrap_or(url_start.len());
        let raw_url = &url_start[..end];
        out.push_str(&redact_single_url(raw_url));
        rest = &url_start[end..];
    }
    out.push_str(rest);
    out
}

fn find_next_scheme(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    ["rtmps://", "rtmp://", "srt://", "https://", "http://"]
        .iter()
        .filter_map(|sch| lower.find(sch))
        .min()
}

fn redact_single_url(raw_url: &str) -> String {
    let (base_and_path, query_opt) = match raw_url.split_once('?') {
        Some((l, r)) => (l, Some(r)),
        None => (raw_url, None),
    };

    let lower = base_and_path.to_ascii_lowercase();
    let clean_path = if lower.starts_with("rtmp://") || lower.starts_with("rtmps://") {
        if let Some(scheme_pos) = lower.find("://").map(|i| i + 3) {
            let after_scheme = &base_and_path[scheme_pos..];
            if let Some(s1) = after_scheme.find('/') {
                let after_app = &after_scheme[s1 + 1..];
                if let Some(s2) = after_app.find('/') {
                    let key_tail = &after_app[s2 + 1..];
                    if !key_tail.is_empty() {
                        let prefix = &base_and_path[..scheme_pos + s1 + 1 + s2 + 1];
                        format!("{prefix}[REDACTED]")
                    } else {
                        base_and_path.to_string()
                    }
                } else {
                    base_and_path.to_string()
                }
            } else {
                base_and_path.to_string()
            }
        } else {
            base_and_path.to_string()
        }
    } else {
        base_and_path.to_string()
    };

    let Some(query) = query_opt else {
        return clean_path;
    };
    let clean_params: Vec<String> = query
        .split('&')
        .map(|pair| {
            if let Some((k, v)) = pair.split_once('=') {
                let k_low = k.trim().to_ascii_lowercase();
                if !v.is_empty()
                    && matches!(
                        k_low.as_str(),
                        "key" | "api_key" | "token" | "passphrase" | "secret" | "streamid" | "auth"
                    )
                {
                    format!("{k}=[REDACTED]")
                } else {
                    pair.to_string()
                }
            } else {
                pair.to_string()
            }
        })
        .collect();
    format!("{clean_path}?{}", clean_params.join("&"))
}

pub(crate) fn drain_stderr(stderr: std::process::ChildStderr, last_error: Arc<Mutex<Option<String>>>) {
    let reader = BufReader::new(stderr);
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let safe_line = redact_sensitive_urls(trimmed);
        warn!("FFmpeg: {safe_line}");
        let low = safe_line.to_ascii_lowercase();
        if low.contains("error") || low.contains("failed") {
            *last_error.lock() = Some(safe_line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::redact_sensitive_urls;

    #[test]
    fn redacts_rtmp_and_srt_secrets_in_ffmpeg_logs() {
        let yt = redact_sensitive_urls(
            "Error writing header 'rtmps://a.rtmp.youtube.com/live2/xxxx-yyyy-zzzz': broken pipe",
        );
        assert!(!yt.contains("xxxx-yyyy-zzzz"));
        assert!(yt.contains("rtmps://a.rtmp.youtube.com/live2/[REDACTED]"));

        let tw = redact_sensitive_urls(
            "Connection to rtmp://live.twitch.tv/app/live_123456_secretkey failed",
        );
        assert!(!tw.contains("live_123456_secretkey"));
        assert!(tw.contains("rtmp://live.twitch.tv/app/[REDACTED]"));

        let srt = redact_sensitive_urls(
            "Opening srt://ingest.example.com:9000?streamid=secret-id&passphrase=mysecret&latency=200",
        );
        assert!(!srt.contains("secret-id"));
        assert!(!srt.contains("mysecret"));
        assert!(srt.contains("streamid=[REDACTED]"));
        assert!(srt.contains("passphrase=[REDACTED]"));
        assert!(srt.contains("latency=200"));
    }
}
