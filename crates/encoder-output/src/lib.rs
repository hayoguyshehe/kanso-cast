pub mod replay;
pub mod streaming;

pub use replay::ReplayBufferSession;
pub use streaming::{
    build_tee_muxer_string, compute_adaptive_stream_step, recommend_stream_profile_for_upload,
    select_stream_size_for_bitrate, step_down_stream_size, step_up_stream_size, FfmpegStreamer,
    StreamSupervisor,
};

use std::fs;
use std::io::{BufRead, BufReader, Write};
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
    hide_console_window, GpuInfo, InputPixelFormat, OutputContainer, RateControlMode,
    RecordingConfig, RecordingStats, VideoEncoderKind,
};
use parking_lot::Mutex;
use tracing::{debug, info, warn};
use uuid::Uuid;

#[cfg(windows)]
use windows::core::{HRESULT, HSTRING};
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, WriteFile, PIPE_ACCESS_OUTBOUND,
};
#[cfg(windows)]
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT,
};

#[cfg(windows)]
const FALLBACK_FFMPEG_PATH: &str = r"C:\Users\USER\Music\ffmpeg\bin\ffmpeg.exe";

#[cfg(windows)]
pub(crate) struct SendHandle(pub(crate) HANDLE);
#[cfg(windows)]
unsafe impl Send for SendHandle {}

#[cfg(windows)]
impl Drop for SendHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(unix)]
pub(crate) struct UnixFifoGuard {
    path: PathBuf,
}

#[cfg(unix)]
impl Drop for UnixFifoGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) enum AudioPipeEndpoint {
    #[cfg(windows)]
    Windows(SendHandle),
    #[cfg(unix)]
    Unix(UnixFifoGuard),
}

/// Locates a bundled `ffmpeg` executable relative to an application executable path
/// (supports Windows portable/installer layout and macOS `.app/Contents/Resources/runtime`).
pub fn find_bundled_ffmpeg_for_exe(exe: &Path) -> Option<PathBuf> {
    let exe_dir = exe.parent()?;
    let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut candidates = vec![exe_dir.join("runtime").join(bin_name), exe_dir.join(bin_name)];
    if let Some(contents_dir) = exe_dir.parent() {
        candidates.push(contents_dir.join("Resources").join("runtime").join(bin_name));
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Locates `ffmpeg` across bundled runtime paths, `KANSO_FFMPEG_PATH`, `PATH`, Homebrew, or fallback.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("KANSO_FFMPEG_PATH") {
        let p = PathBuf::from(env_path);
        if p.exists() {
            return Some(p);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(bundled) = find_bundled_ffmpeg_for_exe(&exe) {
            return Some(bundled);
        }
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("where.exe");
        cmd.arg("ffmpeg");
        hide_console_window(&mut cmd);
        if let Ok(output) = cmd.output() {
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

        let mut ver_cmd = Command::new("ffmpeg");
        ver_cmd
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console_window(&mut ver_cmd);
        if ver_cmd.status().is_ok_and(|s| s.success()) {
            return Some(PathBuf::from("ffmpeg"));
        }

        let fallback = PathBuf::from(FALLBACK_FFMPEG_PATH);
        if fallback.exists() {
            return Some(fallback);
        }
    }

    #[cfg(not(windows))]
    {
        for std_path in [
            "/opt/homebrew/bin/ffmpeg",
            "/usr/local/bin/ffmpeg",
            "/usr/bin/ffmpeg",
        ] {
            let p = PathBuf::from(std_path);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(output) = Command::new("which").arg("ffmpeg").output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
                    let p = PathBuf::from(first_line);
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
    }

    None
}

/// Locates `ffprobe` alongside `ffmpeg` or on `PATH`.
pub fn find_ffprobe(ffmpeg: Option<&Path>) -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
    if let Some(ff) = ffmpeg {
        if let Some(parent) = ff.parent() {
            let sibling = parent.join(bin_name);
            if sibling.exists() {
                return Some(sibling);
            }
        }
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("where.exe");
        cmd.arg("ffprobe");
        hide_console_window(&mut cmd);
        if let Ok(output) = cmd.output() {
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
    }

    #[cfg(not(windows))]
    {
        for std_path in [
            "/opt/homebrew/bin/ffprobe",
            "/usr/local/bin/ffprobe",
            "/usr/bin/ffprobe",
        ] {
            let p = PathBuf::from(std_path);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(output) = Command::new("which").arg("ffprobe").output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
                    let p = PathBuf::from(first_line);
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }
    }

    None
}

/// Probes encoders listed by FFmpeg and runs a 0.1 s hardware smoke test on each GPU candidate.
pub fn probe_encoders(ffmpeg: &Path) -> Vec<VideoEncoderKind> {
    let mut list_cmd = Command::new(ffmpeg);
    list_cmd.args(["-hide_banner", "-encoders"]);
    hide_console_window(&mut list_cmd);
    let listed = list_cmd
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();

    #[cfg(target_os = "macos")]
    let hw_candidates = [
        VideoEncoderKind::VideoToolboxH264,
        VideoEncoderKind::VideoToolboxHevc,
    ];
    #[cfg(target_os = "linux")]
    let hw_candidates = [
        VideoEncoderKind::NvencH264,
        VideoEncoderKind::NvencHevc,
        VideoEncoderKind::VaapiH264,
        VideoEncoderKind::QsvH264,
    ];
    #[cfg(windows)]
    let hw_candidates = [
        VideoEncoderKind::NvencH264,
        VideoEncoderKind::NvencHevc,
        VideoEncoderKind::AmfH264,
        VideoEncoderKind::QsvH264,
    ];
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    let hw_candidates: [VideoEncoderKind; 0] = [];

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
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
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
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    hide_console_window(&mut cmd);
    cmd.status().is_ok_and(|s| s.success())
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
        VideoEncoderKind::VideoToolboxH264,
        VideoEncoderKind::AmfH264,
        VideoEncoderKind::QsvH264,
        VideoEncoderKind::VaapiH264,
        VideoEncoderKind::NvencHevc,
        VideoEncoderKind::VideoToolboxHevc,
    ]
    .into_iter()
    .find(|cand| encoders.contains(cand))
    .unwrap_or(VideoEncoderKind::X264);

    let (width, height, fps, video_bitrate_kbps, canvas_mode) = if preferred.is_hardware() {
        (1920, 1080, 60, 8000, core_types::CanvasPreset::Landscape1080p)
    } else {
        (1280, 720, 30, 4500, core_types::CanvasPreset::Landscape720p)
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
        canvas_mode,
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
            let (pipe_path, handle) = create_audio_pipe(&format!("audio_{}", t))?;
            pipe_handles.push(handle);
            pipe_paths.push(pipe_path);
        }

        let args = build_ffmpeg_args_multi(config, &pipe_paths, &output_path, pix_fmt);
        debug!("Spawning FFmpeg recorder: {:?} {:?}", ffmpeg, args);

        let mut cmd = Command::new(ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        hide_console_window(&mut cmd);
        let mut child = cmd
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

        let (video_tx, video_rx) = mpsc::sync_channel::<Vec<u8>>(16);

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
            let a_stopped = stopped.clone();
            let ath = thread::Builder::new()
                .name(format!("kanso-ffmpeg-audio-t{t}"))
                .spawn(move || {
                    run_audio_pipe_writer(pipe_handle, audio_rx, a_err, Some(a_paused), a_stopped)
                })?;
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

pub(crate) fn create_audio_pipe(tag: &str) -> Result<(String, AudioPipeEndpoint)> {
    let unique = Uuid::new_v4().simple();
    #[cfg(windows)]
    {
        let pipe_path = format!(r"\\.\pipe\kanso_{tag}_{unique}");
        let wide = HSTRING::from(&pipe_path);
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
        Ok((pipe_path, AudioPipeEndpoint::Windows(SendHandle(handle))))
    }
    #[cfg(unix)]
    {
        let fifo_path = std::env::temp_dir().join(format!("kanso_{tag}_{unique}.fifo"));
        let _ = fs::remove_file(&fifo_path);
        let c_path = std::ffi::CString::new(fifo_path.to_string_lossy().as_bytes())
            .map_err(|_| anyhow!("FIFO path contains interior NUL byte"))?;
        let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
        if rc != 0 {
            return Err(anyhow!(
                "mkfifo failed for {:?}: {}",
                fifo_path,
                std::io::Error::last_os_error()
            ));
        }
        let path_str = fifo_path.to_string_lossy().into_owned();
        Ok((path_str, AudioPipeEndpoint::Unix(UnixFifoGuard { path: fifo_path })))
    }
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
        "-analyzeduration".into(),
        "0".into(),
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
            "-analyzeduration".into(),
            "0".into(),
            "-probesize".into(),
            "32768".into(),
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
        VideoEncoderKind::VideoToolboxH264 => {
            args.extend([
                "-c:v".into(),
                "h264_videotoolbox".into(),
                "-allow_sw".into(),
                "1".into(),
                "-realtime".into(),
                "1".into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
        }
        VideoEncoderKind::VideoToolboxHevc => {
            args.extend([
                "-c:v".into(),
                "hevc_videotoolbox".into(),
                "-allow_sw".into(),
                "1".into(),
                "-realtime".into(),
                "1".into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
        }
        VideoEncoderKind::VaapiH264 => {
            args.extend([
                "-c:v".into(),
                "h264_vaapi".into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
            ]);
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
    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "warning",
        "-y",
        "-i",
    ])
    .arg(mkv_path)
    .args(["-c", "copy", "-movflags", "+faststart"])
    .arg(&mp4_path);
    hide_console_window(&mut cmd);
    let out = cmd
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
    pipe: AudioPipeEndpoint,
    rx: Receiver<Vec<u8>>,
    last_error: Arc<Mutex<Option<String>>>,
    paused: Option<Arc<AtomicBool>>,
    stopped: Arc<AtomicBool>,
) {
    #[cfg(windows)]
    {
        let AudioPipeEndpoint::Windows(win_pipe) = pipe;
        let _ = &stopped;
        let connected = unsafe { ConnectNamedPipe(win_pipe.0, None) };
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
                    WriteFile(win_pipe.0, Some(&chunk[offset..]), Some(&mut written), None)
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
            let _ = FlushFileBuffers(win_pipe.0);
        }
        // SendHandle drops here and calls CloseHandle, signaling EOF to FFmpeg
    }

    #[cfg(unix)]
    {
        use std::os::unix::io::FromRawFd;

        let AudioPipeEndpoint::Unix(_fifo_guard) = pipe;
        let c_path = match std::ffi::CString::new(_fifo_guard.path.to_string_lossy().as_bytes()) {
            Ok(c) => c,
            Err(_) => {
                *last_error.lock() = Some("Invalid Unix FIFO path".to_string());
                return;
            }
        };

        let deadline = Instant::now() + Duration::from_secs(4);
        let fd = loop {
            let raw_fd = unsafe { libc::open(c_path.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK) };
            if raw_fd >= 0 {
                break raw_fd;
            }
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ENXIO)
                && !stopped.load(Ordering::Relaxed)
                && Instant::now() < deadline
            {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            let msg = format!("Audio FIFO open failed ({:?}): {err}", _fifo_guard.path);
            warn!("{msg}");
            *last_error.lock() = Some(msg);
            return;
        };

        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 {
                let _ = libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK);
            }
            #[cfg(target_os = "macos")]
            {
                let _ = libc::fcntl(fd, libc::F_SETNOSIGPIPE, 1);
            }
        }

        let mut file = unsafe { fs::File::from_raw_fd(fd) };
        while let Ok(chunk) = rx.recv() {
            if paused.as_ref().is_some_and(|p| p.load(Ordering::Relaxed)) {
                continue;
            }
            if let Err(err) = file.write_all(&chunk) {
                let msg = format!("Audio FIFO write error: {err}");
                warn!("{msg}");
                *last_error.lock() = Some(msg);
                return;
            }
        }
        let _ = file.flush();
    }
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
    use super::{build_ffmpeg_args_multi, find_bundled_ffmpeg_for_exe, find_ffprobe, redact_sensitive_urls};
    use core_types::{InputPixelFormat, RecordingConfig, VideoEncoderKind};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn builds_videotoolbox_and_vaapi_ffmpeg_args_cleanly() {
        let out = PathBuf::from("out.mkv");
        let pipes = vec!["/tmp/test_audio.fifo".to_string()];

        let mut cfg_vt = RecordingConfig::default();
        cfg_vt.encoder = VideoEncoderKind::VideoToolboxH264;
        let vt_args = build_ffmpeg_args_multi(&cfg_vt, &pipes, &out, InputPixelFormat::Nv12);
        assert!(vt_args.contains(&"h264_videotoolbox".to_string()));
        assert!(vt_args.contains(&"-realtime".to_string()));
        assert!(vt_args.contains(&"-analyzeduration".to_string()));
        assert!(vt_args.contains(&"-probesize".to_string()));

        let mut cfg_vt_hevc = RecordingConfig::default();
        cfg_vt_hevc.encoder = VideoEncoderKind::VideoToolboxHevc;
        let vt_hevc_args =
            build_ffmpeg_args_multi(&cfg_vt_hevc, &pipes, &out, InputPixelFormat::Nv12);
        assert!(vt_hevc_args.contains(&"hevc_videotoolbox".to_string()));

        let mut cfg_va = RecordingConfig::default();
        cfg_va.encoder = VideoEncoderKind::VaapiH264;
        let va_args = build_ffmpeg_args_multi(&cfg_va, &pipes, &out, InputPixelFormat::Nv12);
        assert!(va_args.contains(&"h264_vaapi".to_string()));
    }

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

    #[test]
    fn resolves_bundled_ffmpeg_and_ffprobe_in_macos_app_bundle_layout() {
        let temp = std::env::temp_dir().join(format!("kanso_macos_ffmpeg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);

        let fake_exe = temp.join("KansoCast.app/Contents/MacOS/kansocast");
        let runtime_dir = temp.join("KansoCast.app/Contents/Resources/runtime");
        let ff_bin = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let fp_bin = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
        let expected_ffmpeg = runtime_dir.join(ff_bin);
        let expected_ffprobe = runtime_dir.join(fp_bin);

        fs::create_dir_all(fake_exe.parent().unwrap()).unwrap();
        fs::create_dir_all(&runtime_dir).unwrap();
        fs::write(&fake_exe, b"").unwrap();
        fs::write(&expected_ffmpeg, b"").unwrap();
        fs::write(&expected_ffprobe, b"").unwrap();

        let resolved = find_bundled_ffmpeg_for_exe(&fake_exe)
            .expect("bundled ffmpeg in ../Resources/runtime must resolve");
        assert_eq!(resolved, expected_ffmpeg);

        let resolved_probe = find_ffprobe(Some(&resolved))
            .expect("sibling ffprobe in ../Resources/runtime must resolve");
        assert_eq!(resolved_probe, expected_ffprobe);

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn auto_optimize_matches_canvas_preset_for_cpu_and_hw() {
        let cpu_cfg = super::auto_optimize(None, &[VideoEncoderKind::X264], "out".into());
        assert_eq!(cpu_cfg.encoder, VideoEncoderKind::X264);
        assert_eq!((cpu_cfg.width, cpu_cfg.height, cpu_cfg.fps), (1280, 720, 30));
        assert_eq!(cpu_cfg.canvas_mode, core_types::CanvasPreset::Landscape720p);

        let nv_cfg = super::auto_optimize(
            None,
            &[VideoEncoderKind::NvencH264, VideoEncoderKind::X264],
            "out".into(),
        );
        assert_eq!(nv_cfg.encoder, VideoEncoderKind::NvencH264);
        assert_eq!((nv_cfg.width, nv_cfg.height, nv_cfg.fps), (1920, 1080, 60));
        assert_eq!(nv_cfg.canvas_mode, core_types::CanvasPreset::Landscape1080p);
    }
}
