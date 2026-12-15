use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use chrono::Local;
use core_types::{
    hide_console_window, InputPixelFormat, OutputContainer, RecordingConfig, ReplayBufferStats,
    VideoEncoderKind,
};
use parking_lot::Mutex;
use tracing::{info, warn};

use crate::{create_audio_pipe, drain_stderr, run_audio_pipe_writer, run_video_writer};

struct ReplayChunk {
    ts: Instant,
    bytes: Vec<u8>,
}

/// Continuously encodes into an in-RAM MPEG-TS ring buffer for instant <1s highlight saving.
pub struct ReplayBufferSession {
    video_tx: Option<SyncSender<Vec<u8>>>,
    ring: Arc<Mutex<VecDeque<ReplayChunk>>>,
    buffered_bytes: Arc<AtomicU64>,
    duration_secs: u32,
    clips_saved: AtomicU32,
    last_saved_path: Mutex<Option<String>>,
    last_error: Arc<Mutex<Option<String>>>,
    child: Child,
    video_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
    reader_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
}

impl ReplayBufferSession {
    pub fn start(
        ffmpeg: &Path,
        config: &RecordingConfig,
        duration_secs: u32,
        pix_fmt: InputPixelFormat,
    ) -> Result<(Self, SyncSender<Vec<u8>>)> {
        let dur_clamped = duration_secs.clamp(5, 180);
        let (pipe_path, pipe_handle) = create_audio_pipe("replay_aud")?;

        let size = format!("{}x{}", config.width, config.height);
        let fps = config.fps.to_string();
        let gop = config.fps.max(15).to_string();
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
            pipe_path,
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "1:a:0".into(),
        ];

        match config.encoder {
            VideoEncoderKind::NvencH264 => {
                args.extend([
                    "-c:v".into(),
                    "h264_nvenc".into(),
                    "-preset".into(),
                    "p4".into(),
                    "-g".into(),
                    gop,
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]);
            }
            VideoEncoderKind::NvencHevc => {
                args.extend([
                    "-c:v".into(),
                    "hevc_nvenc".into(),
                    "-preset".into(),
                    "p4".into(),
                    "-g".into(),
                    gop,
                    "-b:v".into(),
                    v_bitrate.clone(),
                    "-maxrate".into(),
                    v_bitrate,
                    "-bufsize".into(),
                    v_bufsize,
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]);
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
            _ => {
                args.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-preset".into(),
                    "veryfast".into(),
                    "-tune".into(),
                    "zerolatency".into(),
                    "-g".into(),
                    gop,
                    "-b:v".into(),
                    v_bitrate,
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]);
            }
        }

        args.extend([
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            a_bitrate,
            "-f".into(),
            "mpegts".into(),
            "-mpegts_flags".into(),
            "+resend_headers".into(),
            "-pat_period".into(),
            "0.5".into(),
            "pipe:1".into(),
        ]);

        let mut cmd = Command::new(ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("Failed to spawn Replay Buffer FFmpeg at {:?}", ffmpeg))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire replay stdin"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire replay stdout"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire replay stderr"))?;

        let (video_tx, video_rx) = mpsc::sync_channel::<Vec<u8>>(4);
        let (audio_tx, audio_rx) = mpsc::sync_channel::<Vec<u8>>(64);
        let frames_counter = Arc::new(AtomicU64::new(0));
        let last_error = Arc::new(Mutex::new(None::<String>));
        let stopped = Arc::new(AtomicBool::new(false));
        let ring = Arc::new(Mutex::new(VecDeque::<ReplayChunk>::new()));
        let buffered_bytes = Arc::new(AtomicU64::new(0));

        let v_err = last_error.clone();
        let video_thread = thread::Builder::new()
            .name("kanso-replay-video".to_string())
            .spawn(move || run_video_writer(stdin, video_rx, frames_counter, v_err))?;

        let a_err = last_error.clone();
        let a_stopped = stopped.clone();
        let audio_thread = thread::Builder::new()
            .name("kanso-replay-audio".to_string())
            .spawn(move || run_audio_pipe_writer(pipe_handle, audio_rx, a_err, None, a_stopped))?;

        let r_ring = ring.clone();
        let r_bytes = buffered_bytes.clone();
        let r_stop = stopped.clone();
        let max_age = Duration::from_secs(u64::from(dur_clamped));

        let reader_thread = thread::Builder::new()
            .name("kanso-replay-ring".to_string())
            .spawn(move || {
                let mut buf = [0u8; 32 * 1024];
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let now = Instant::now();
                            let mut q = r_ring.lock();
                            q.push_back(ReplayChunk {
                                ts: now,
                                bytes: buf[..n].to_vec(),
                            });
                            let mut total = r_bytes.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
                            while q.len() > 2 {
                                if let Some(front) = q.front() {
                                    if now.duration_since(front.ts) > max_age {
                                        if let Some(evicted) = q.pop_front() {
                                            total = total.saturating_sub(evicted.bytes.len() as u64);
                                            r_bytes.store(total, Ordering::Relaxed);
                                        }
                                        continue;
                                    }
                                }
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                    if r_stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
            })?;

        let s_err = last_error.clone();
        let stderr_thread = thread::Builder::new()
            .name("kanso-replay-stderr".to_string())
            .spawn(move || drain_stderr(stderr, s_err))?;

        info!("RAM Replay Buffer started ({dur_clamped}s ring)");

        Ok((
            Self {
                video_tx: Some(video_tx),
                ring,
                buffered_bytes,
                duration_secs: dur_clamped,
                clips_saved: AtomicU32::new(0),
                last_saved_path: Mutex::new(None),
                last_error,
                child,
                video_thread: Some(video_thread),
                audio_thread: Some(audio_thread),
                reader_thread: Some(reader_thread),
                stderr_thread: Some(stderr_thread),
                stopped,
            },
            audio_tx,
        ))
    }

    pub fn push_video_frame(&self, frame: Vec<u8>) {
        if self.stopped.load(Ordering::Relaxed) {
            return;
        }
        if let Some(ref tx) = self.video_tx {
            let _ = tx.try_send(frame);
        }
    }

    /// Snapshots the in-RAM MPEG-TS ring buffer and stream-copies (`-c copy`) to disk in < 1s.
    pub fn save_replay(
        &self,
        ffmpeg: &Path,
        output_dir: &Path,
        container: OutputContainer,
    ) -> Result<PathBuf> {
        let chunks: Vec<Vec<u8>> = {
            let q = self.ring.lock();
            if q.is_empty() {
                anyhow::bail!("Replay buffer has not accumulated enough frames yet");
            }
            q.iter().map(|c| c.bytes.clone()).collect()
        };

        fs::create_dir_all(output_dir)?;
        let ts = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let path = output_dir.join(format!("KansoReplay_{ts}.{}", container.extension()));

        let mut args = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-y".into(),
            "-f".into(),
            "mpegts".into(),
            "-i".into(),
            "pipe:0".into(),
            "-c".into(),
            "copy".into(),
        ];
        if container == OutputContainer::Mp4 {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        args.push(path.to_string_lossy().into_owned());

        let mut remux_cmd = Command::new(ffmpeg);
        remux_cmd
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        hide_console_window(&mut remux_cmd);
        let mut remux = remux_cmd
            .spawn()
            .context("Failed to spawn replay remux FFmpeg")?;

        if let Some(mut stdin) = remux.stdin.take() {
            for c in chunks {
                let _ = stdin.write_all(&c);
            }
            let _ = stdin.flush();
        }

        let output = remux.wait_with_output()?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("Replay remux failed: {}", err.trim());
        }

        let count = self.clips_saved.fetch_add(1, Ordering::Relaxed) + 1;
        *self.last_saved_path.lock() = Some(path.to_string_lossy().into_owned());
        info!("Instant Replay saved (#{}): {:?}", count, path);
        Ok(path)
    }

    pub fn stats(&self) -> ReplayBufferStats {
        let (span_secs, bytes) = {
            let q = self.ring.lock();
            let span = match (q.front(), q.back()) {
                (Some(f), Some(b)) => b.ts.duration_since(f.ts).as_secs_f32(),
                _ => 0.0,
            };
            (span.min(self.duration_secs as f32), self.buffered_bytes.load(Ordering::Relaxed))
        };

        let _ = TrySendError::Full(());
        let _ = &self.last_error;

        ReplayBufferStats {
            is_running: !self.stopped.load(Ordering::Relaxed),
            buffered_secs: span_secs,
            buffered_bytes: bytes,
            last_saved_path: self.last_saved_path.lock().clone(),
            clips_saved: self.clips_saved.load(Ordering::Relaxed),
        }
    }

    pub fn stop(mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.video_tx.take();

        if let Some(h) = self.video_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.audio_thread.take() {
            let _ = h.join();
        }

        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(40)),
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    break;
                }
            }
        }
        if let Some(h) = self.reader_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.stderr_thread.take() {
            let _ = h.join();
        }
        warn!("RAM Replay Buffer stopped cleanly");
    }
}
