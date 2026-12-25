use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use core_types::{
    hide_console_window, InputPixelFormat, RecordingConfig, StreamCanvasTarget, StreamConfig,
    StreamOutputSize, StreamProtocol, StreamStats, StreamTarget, StreamTargetStatus,
    VideoEncoderKind,
};
use parking_lot::Mutex;
use tracing::{info, warn};

use crate::{create_audio_pipe, drain_stderr, run_audio_pipe_writer, run_video_writer};

/// Computes adaptive stream resolution clamped cleanly to `(base_w, base_h)` while preserving orientation.
pub fn select_stream_size_for_bitrate(
    base_w: u32,
    base_h: u32,
    bitrate_kbps: u32,
) -> (u32, u32) {
    let bw = base_w.max(320) & !1;
    let bh = base_h.max(240) & !1;
    let portrait = bh > bw;
    let (tw, th) = if bitrate_kbps >= 4200 {
        (bw, bh)
    } else if bitrate_kbps >= 2200 {
        if portrait { (720, 1280) } else { (1280, 720) }
    } else if bitrate_kbps >= 1200 {
        if portrait { (540, 960) } else { (960, 540) }
    } else if portrait {
        (480, 856)
    } else {
        (856, 480)
    };
    (tw.min(bw).max(320) & !1, th.min(bh).max(240) & !1)
}

pub fn step_down_stream_size(cur_w: u32, cur_h: u32) -> (u32, u32) {
    let short_side = cur_w.min(cur_h);
    let portrait = cur_h > cur_w;
    if short_side > 720 {
        if portrait { (720, 1280) } else { (1280, 720) }
    } else if short_side > 540 {
        if portrait { (540, 960) } else { (960, 540) }
    } else if portrait {
        (480, 856)
    } else {
        (856, 480)
    }
}

pub fn step_up_stream_size(cur_w: u32, cur_h: u32, base_w: u32, base_h: u32) -> (u32, u32) {
    let bw = base_w.max(320) & !1;
    let bh = base_h.max(240) & !1;
    let short_side = cur_w.min(cur_h);
    let portrait = bh > bw;
    let (tw, th) = if short_side < 540 {
        if portrait { (540, 960) } else { (960, 540) }
    } else if short_side < 720 {
        if portrait { (720, 1280) } else { (1280, 720) }
    } else {
        (bw, bh)
    };
    (tw.min(bw).max(320) & !1, th.min(bh).max(240) & !1)
}

/// Deterministic Auto Bitrate + Auto Stream Size step controller (down on congestion, recover after stable windows).
#[allow(clippy::too_many_arguments)]
pub fn compute_adaptive_stream_step(
    base_w: u32,
    base_h: u32,
    base_bitrate: u32,
    cur_bitrate: u32,
    cur_w: u32,
    cur_h: u32,
    min_bitrate: u32,
    auto_bitrate: bool,
    auto_size: bool,
    drop_pct: u64,
    clean_windows: u32,
) -> Option<(u32, u32, u32)> {
    if !auto_bitrate && !auto_size {
        return None;
    }
    let bw = base_w.max(320) & !1;
    let bh = base_h.max(240) & !1;
    if drop_pct >= 15 {
        let floor = min_bitrate.max(500).min(base_bitrate);
        let next_br = if auto_bitrate {
            ((cur_bitrate as f32 * 0.75).round() as u32)
                .max(floor)
                .min(base_bitrate)
        } else {
            cur_bitrate
        };
        let (next_w, next_h) = if auto_size {
            if auto_bitrate {
                select_stream_size_for_bitrate(bw, bh, next_br)
            } else {
                step_down_stream_size(cur_w, cur_h)
            }
        } else {
            (cur_w, cur_h)
        };
        if (next_br, next_w, next_h) != (cur_bitrate, cur_w, cur_h) {
            return Some((next_br, next_w, next_h));
        }
    } else if drop_pct <= 2 && clean_windows >= 12 {
        let next_br = if auto_bitrate && cur_bitrate < base_bitrate {
            let stepped = (cur_bitrate as f32 * 1.35).round() as u32;
            if stepped >= ((base_bitrate as f32 * 0.85) as u32) {
                base_bitrate
            } else {
                stepped.min(base_bitrate)
            }
        } else {
            cur_bitrate.min(base_bitrate)
        };
        let (next_w, next_h) = if auto_size {
            if auto_bitrate {
                select_stream_size_for_bitrate(bw, bh, next_br)
            } else {
                step_up_stream_size(cur_w, cur_h, bw, bh)
            }
        } else {
            (bw, bh)
        };
        if (next_br, next_w, next_h) != (cur_bitrate, cur_w, cur_h) {
            return Some((next_br, next_w, next_h));
        }
    }
    None
}

/// Recommends safe initial stream bitrate + resolution tier for an estimated upload bandwidth (kbps).
pub fn recommend_stream_profile_for_upload(upload_kbps: u32) -> (u32, StreamOutputSize, &'static str) {
    if upload_kbps >= 7500 {
        (6000, StreamOutputSize::P1080, "1080p60 Lancar")
    } else if upload_kbps >= 4500 {
        (3500, StreamOutputSize::P720, "720p60 Stabil")
    } else if upload_kbps >= 2500 {
        (2000, StreamOutputSize::P540, "540p Hemat Kuota")
    } else {
        (1200, StreamOutputSize::P480, "480p Anti-Buffering")
    }
}

/// Builds FFmpeg `-f tee` output specification for 1x-encode zero-fee multistream fan-out.
pub fn build_tee_muxer_string(targets: &[StreamTarget]) -> String {
    targets
        .iter()
        .filter(|t| t.enabled && !t.ingest_url.trim().is_empty())
        .map(|t| {
            let mux = t.protocol.ffmpeg_muxer();
            let url = t.full_endpoint_url();
            format!("[f={mux}:onfail=ignore]{url}")
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// Live FFmpeg streaming process (RTMP / RTMPS / SRT / WHIP or multi-target `tee`).
pub struct FfmpegStreamer {
    video_tx: Option<SyncSender<Vec<u8>>>,
    frames_sent: Arc<AtomicU64>,
    frames_dropped: Arc<AtomicU64>,
    last_error: Arc<Mutex<Option<String>>>,
    child: Child,
    video_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
}

impl FfmpegStreamer {
    pub fn start(
        ffmpeg: &Path,
        encoder: VideoEncoderKind,
        width: u32,
        height: u32,
        fps: u32,
        video_bitrate_kbps: u32,
        audio_bitrate_kbps: u32,
        pix_fmt: InputPixelFormat,
        targets: &[StreamTarget],
    ) -> Result<(Self, SyncSender<Vec<u8>>)> {
        Self::start_scaled(
            ffmpeg,
            encoder,
            width,
            height,
            width,
            height,
            fps,
            video_bitrate_kbps,
            audio_bitrate_kbps,
            pix_fmt,
            targets,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_scaled(
        ffmpeg: &Path,
        encoder: VideoEncoderKind,
        src_width: u32,
        src_height: u32,
        out_width: u32,
        out_height: u32,
        fps: u32,
        video_bitrate_kbps: u32,
        audio_bitrate_kbps: u32,
        pix_fmt: InputPixelFormat,
        targets: &[StreamTarget],
    ) -> Result<(Self, SyncSender<Vec<u8>>)> {
        let active: Vec<StreamTarget> = targets
            .iter()
            .filter(|t| t.enabled && !t.ingest_url.trim().is_empty())
            .cloned()
            .collect();
        if active.is_empty() {
            anyhow::bail!("No enabled streaming target with a valid ingest URL");
        }

        let (pipe_path, pipe_handle) = create_audio_pipe("stream_aud")?;

        let args = build_stream_ffmpeg_args(
            encoder,
            src_width,
            src_height,
            out_width,
            out_height,
            fps,
            video_bitrate_kbps,
            audio_bitrate_kbps,
            pix_fmt,
            &pipe_path,
            &active,
        )?;

        let mut cmd = Command::new(ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        hide_console_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("Failed to spawn FFmpeg streamer at {:?}", ffmpeg))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire FFmpeg streamer stdin"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| anyhow!("Failed to acquire FFmpeg streamer stderr"))?;

        let (video_tx, video_rx) = mpsc::sync_channel::<Vec<u8>>(4);
        let (audio_tx, audio_rx) = mpsc::sync_channel::<Vec<u8>>(64);

        let frames_sent = Arc::new(AtomicU64::new(0));
        let frames_dropped = Arc::new(AtomicU64::new(0));
        let last_error = Arc::new(Mutex::new(None::<String>));
        let stopped = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));

        let v_sent = frames_sent.clone();
        let v_err = last_error.clone();
        let video_thread = thread::Builder::new()
            .name("kanso-stream-video".to_string())
            .spawn(move || run_video_writer(stdin, video_rx, v_sent, v_err))?;

        let a_err = last_error.clone();
        let a_stopped = stopped.clone();
        let audio_thread = thread::Builder::new()
            .name("kanso-stream-audio".to_string())
            .spawn(move || run_audio_pipe_writer(pipe_handle, audio_rx, a_err, None, a_stopped))?;

        let s_err = last_error.clone();
        let stderr_thread = thread::Builder::new()
            .name("kanso-stream-stderr".to_string())
            .spawn(move || drain_stderr(stderr, s_err))?;

        info!(
            "Live streamer started ({} target(s), src {}x{} -> out {}x{} @ {}fps, {} kbps)",
            active.len(),
            src_width,
            src_height,
            out_width,
            out_height,
            fps,
            video_bitrate_kbps
        );

        Ok((
            Self {
                video_tx: Some(video_tx),
                frames_sent,
                frames_dropped,
                last_error,
                child,
                video_thread: Some(video_thread),
                audio_thread: Some(audio_thread),
                stderr_thread: Some(stderr_thread),
                stopped,
                exited,
            },
            audio_tx,
        ))
    }

    pub fn push_video_frame(&self, frame: Vec<u8>) {
        if self.stopped.load(Ordering::Relaxed) {
            return;
        }
        if let Some(ref tx) = self.video_tx {
            match tx.try_send(frame) {
                Ok(()) => {}
                Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                    self.frames_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    pub fn poll_exited(&mut self) -> bool {
        if self.exited.load(Ordering::Relaxed) {
            return true;
        }
        match self.child.try_wait() {
            Ok(Some(_status)) => {
                self.exited.store(true, Ordering::Relaxed);
                true
            }
            _ => false,
        }
    }

    pub fn frames_sent(&self) -> u64 {
        self.frames_sent.load(Ordering::Relaxed)
    }

    pub fn frames_dropped(&self) -> u64 {
        self.frames_dropped.load(Ordering::Relaxed)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().clone()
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
        if let Some(h) = self.stderr_thread.take() {
            let _ = h.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_stream_ffmpeg_args(
    encoder: VideoEncoderKind,
    src_width: u32,
    src_height: u32,
    out_width: u32,
    out_height: u32,
    fps: u32,
    video_bitrate_kbps: u32,
    audio_bitrate_kbps: u32,
    pix_fmt: InputPixelFormat,
    audio_pipe_path: &str,
    targets: &[StreamTarget],
) -> Result<Vec<String>> {
    let size = format!("{src_width}x{src_height}");
    let fps_str = fps.to_string();
    let gop = (fps.saturating_mul(2)).max(30).to_string();
    let v_bitrate = format!("{video_bitrate_kbps}k");
    let v_bufsize = format!("{}k", video_bitrate_kbps.saturating_mul(2));
    let a_bitrate = format!("{audio_bitrate_kbps}k");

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
        fps_str,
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
        audio_pipe_path.to_string(),
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        "1:a:0".into(),
    ];

    if (out_width, out_height) != (src_width, src_height) {
        args.extend([
            "-vf".into(),
            format!("scale={out_width}:{out_height}:flags=fast_bilinear"),
        ]);
    }

    match encoder {
        VideoEncoderKind::NvencH264 => {
            args.extend([
                "-c:v".into(),
                "h264_nvenc".into(),
                "-preset".into(),
                "p4".into(),
                "-tune".into(),
                "ll".into(),
                "-rc".into(),
                "cbr".into(),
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
                "-rc".into(),
                "cbr".into(),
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
        VideoEncoderKind::AmfH264 => {
            args.extend([
                "-c:v".into(),
                "h264_amf".into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
                "-pix_fmt".into(),
                "yuv420p".into(),
            ]);
        }
        VideoEncoderKind::QsvH264 => {
            args.extend([
                "-c:v".into(),
                "h264_qsv".into(),
                "-g".into(),
                gop,
                "-b:v".into(),
                v_bitrate,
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
    }

    args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), a_bitrate]);

    if targets.len() == 1 {
        let single = &targets[0];
        args.extend(["-f".into(), single.protocol.ffmpeg_muxer().into(), single.full_endpoint_url()]);
    } else {
        let tee = build_tee_muxer_string(targets);
        if tee.is_empty() {
            anyhow::bail!("Tee muxer target string is empty");
        }
        args.extend([
            "-flags".into(),
            "+global_header".into(),
            "-f".into(),
            "tee".into(),
            tee,
        ]);
    }

    Ok(args)
}

struct PipelineSlot {
    canvas_target: StreamCanvasTarget,
    src_width: u32,
    src_height: u32,
    fps: u32,
    base_bitrate_kbps: u32,
    active_bitrate_kbps: AtomicU32,
    active_out_width: AtomicU32,
    active_out_height: AtomicU32,
    audio_bitrate_kbps: u32,
    targets: Vec<StreamTarget>,
    streamer: Mutex<Option<FfmpegStreamer>>,
    audio_in_tx: SyncSender<Vec<u8>>,
    audio_forward_tx: Arc<Mutex<Option<SyncSender<Vec<u8>>>>>,
    audio_bridge: Mutex<Option<JoinHandle<()>>>,
    reconnecting: AtomicBool,
    reconnect_attempts: AtomicU64,
    cumulative_sent: AtomicU64,
    cumulative_dropped: AtomicU64,
}

/// Supervises 1..N live streaming pipelines (1x encode + free tee multistream per canvas orientation),
/// handling auto-reconnect and dynamic bitrate scaling on congestion.
pub struct StreamSupervisor {
    ffmpeg: PathBuf,
    encoder: VideoEncoderKind,
    pix_fmt: InputPixelFormat,
    live_cfg: Arc<Mutex<StreamConfig>>,
    slots: Arc<Vec<PipelineSlot>>,
    delay_queue: Mutex<VecDeque<(Instant, bool, Vec<u8>)>>,
    started_at: Instant,
    stop_flag: Arc<AtomicBool>,
    monitor_thread: Option<JoinHandle<()>>,
}

impl StreamSupervisor {
    pub fn start(
        ffmpeg: &Path,
        rec_cfg: &RecordingConfig,
        stream_cfg: &StreamConfig,
        pix_fmt: InputPixelFormat,
    ) -> Result<Self> {
        let enabled: Vec<StreamTarget> = stream_cfg
            .targets
            .iter()
            .filter(|t| t.enabled && !t.ingest_url.trim().is_empty())
            .cloned()
            .collect();

        if enabled.is_empty() {
            anyhow::bail!("Enable at least one streaming destination with a valid ingest URL");
        }

        let mut groups: Vec<(StreamCanvasTarget, Vec<StreamTarget>)> = Vec::new();
        let mut whip_targets = Vec::new();
        let mut land_targets = Vec::new();
        let mut port_targets = Vec::new();

        for t in enabled {
            if t.protocol == StreamProtocol::Whip {
                whip_targets.push(t);
            } else {
                match t.canvas_target {
                    StreamCanvasTarget::Primary16x9 => land_targets.push(t),
                    StreamCanvasTarget::Portrait9x16 => port_targets.push(t),
                }
            }
        }

        if !land_targets.is_empty() {
            groups.push((StreamCanvasTarget::Primary16x9, land_targets));
        }
        if !port_targets.is_empty() {
            groups.push((StreamCanvasTarget::Portrait9x16, port_targets));
        }
        for wt in whip_targets {
            groups.push((wt.canvas_target, vec![wt]));
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let mut slots = Vec::with_capacity(groups.len());

        for (canvas_target, targets) in groups {
            let (src_width, src_height) = match canvas_target {
                StreamCanvasTarget::Primary16x9 => {
                    if rec_cfg.canvas_mode == core_types::CanvasPreset::Portrait1080p {
                        (1080, 1920)
                    } else if rec_cfg.canvas_mode == core_types::CanvasPreset::Landscape720p {
                        (1280, 720)
                    } else {
                        (1920, 1080)
                    }
                }
                StreamCanvasTarget::Portrait9x16 => (1080, 1920),
            };
            let base_bitrate_kbps = targets
                .first()
                .and_then(|t| t.video_bitrate_kbps)
                .unwrap_or_else(|| {
                    if stream_cfg.max_bitrate_kbps > 0 {
                        stream_cfg.max_bitrate_kbps.clamp(500, 25_000)
                    } else {
                        rec_cfg.video_bitrate_kbps.min(6500)
                    }
                });
            let (base_out_width, base_out_height) = stream_cfg
                .stream_output_size
                .dimensions_for(src_width, src_height);
            let (init_w, init_h) = if stream_cfg.auto_stream_size {
                select_stream_size_for_bitrate(base_out_width, base_out_height, base_bitrate_kbps)
            } else {
                (base_out_width, base_out_height)
            };

            let (streamer, audio_tx) = FfmpegStreamer::start_scaled(
                ffmpeg,
                rec_cfg.encoder,
                src_width,
                src_height,
                init_w,
                init_h,
                rec_cfg.fps,
                base_bitrate_kbps,
                rec_cfg.audio_bitrate_kbps,
                pix_fmt,
                &targets,
            )?;

            let (audio_in_tx, audio_in_rx) = mpsc::sync_channel::<Vec<u8>>(64);
            let audio_forward_tx = Arc::new(Mutex::new(Some(audio_tx)));
            let fwd_clone = audio_forward_tx.clone();
            let stop_clone = stop_flag.clone();
            let bridge = thread::Builder::new()
                .name("kanso-stream-audio-bridge".to_string())
                .spawn(move || {
                    loop {
                        if stop_clone.load(Ordering::Relaxed) {
                            break;
                        }
                        match audio_in_rx.recv_timeout(Duration::from_millis(80)) {
                            Ok(chunk) => {
                                if let Some(ref inner) = *fwd_clone.lock() {
                                    let _ = inner.try_send(chunk);
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                })?;

            slots.push(PipelineSlot {
                canvas_target,
                src_width,
                src_height,
                fps: rec_cfg.fps,
                base_bitrate_kbps,
                active_bitrate_kbps: AtomicU32::new(base_bitrate_kbps),
                active_out_width: AtomicU32::new(init_w),
                active_out_height: AtomicU32::new(init_h),
                audio_bitrate_kbps: rec_cfg.audio_bitrate_kbps,
                targets,
                streamer: Mutex::new(Some(streamer)),
                audio_in_tx,
                audio_forward_tx,
                audio_bridge: Mutex::new(Some(bridge)),
                reconnecting: AtomicBool::new(false),
                reconnect_attempts: AtomicU64::new(0),
                cumulative_sent: AtomicU64::new(0),
                cumulative_dropped: AtomicU64::new(0),
            });
        }

        let slots_arc = Arc::new(slots);
        let live_cfg = Arc::new(Mutex::new(stream_cfg.clone()));
        let mon_slots = slots_arc.clone();
        let mon_stop = stop_flag.clone();
        let mon_ffmpeg = ffmpeg.to_path_buf();
        let mon_enc = rec_cfg.encoder;
        let mon_cfg = live_cfg.clone();

        let monitor_thread = thread::Builder::new()
            .name("kanso-stream-supervisor".to_string())
            .spawn(move || {
                run_supervisor_monitor(mon_slots, mon_stop, mon_ffmpeg, mon_enc, pix_fmt, mon_cfg)
            })?;

        Ok(Self {
            ffmpeg: ffmpeg.to_path_buf(),
            encoder: rec_cfg.encoder,
            pix_fmt,
            live_cfg,
            slots: slots_arc,
            delay_queue: Mutex::new(VecDeque::new()),
            started_at: Instant::now(),
            stop_flag,
            monitor_thread: Some(monitor_thread),
        })
    }

    /// Updates adaptive flags/caps live without tearing down an active stream.
    pub fn update_live_config(&self, next: StreamConfig) {
        *self.live_cfg.lock() = next;
    }

    pub fn push_video_frame(&self, is_portrait_frame: bool, frame: Vec<u8>) {
        if self.stop_flag.load(Ordering::Relaxed) {
            return;
        }
        let delay_secs = self.live_cfg.lock().stream_delay_secs;
        if delay_secs > 0 {
            let release_at = Instant::now() + Duration::from_secs(u64::from(delay_secs));
            let mut q = self.delay_queue.lock();
            if q.len() < 1800 {
                q.push_back((release_at, is_portrait_frame, frame));
            }
            let now = Instant::now();
            while let Some((due, _, _)) = q.front() {
                if *due <= now {
                    let (_, port, f) = q.pop_front().unwrap();
                    self.dispatch_frame_to_slots(port, f);
                } else {
                    break;
                }
            }
            return;
        }
        self.dispatch_frame_to_slots(is_portrait_frame, frame);
    }

    fn dispatch_frame_to_slots(&self, is_portrait_frame: bool, frame: Vec<u8>) {
        let target_canvas = if is_portrait_frame {
            StreamCanvasTarget::Portrait9x16
        } else {
            StreamCanvasTarget::Primary16x9
        };
        let matching_indices: Vec<usize> = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.canvas_target == target_canvas)
            .map(|(i, _)| i)
            .collect();

        for idx in matching_indices {
            if let Some(ref s) = *self.slots[idx].streamer.lock() {
                s.push_video_frame(frame.clone());
            }
        }
    }

    pub fn audio_sinks(&self) -> Vec<SyncSender<Vec<u8>>> {
        self.slots
            .iter()
            .map(|s| s.audio_in_tx.clone())
            .collect()
    }

    pub fn needs_portrait_frames(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.canvas_target == StreamCanvasTarget::Portrait9x16)
    }

    pub fn needs_landscape_frames(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.canvas_target == StreamCanvasTarget::Primary16x9)
    }

    pub fn stats(&self) -> StreamStats {
        let elapsed_secs = self.started_at.elapsed().as_secs_f64();
        let mut total_sent = 0u64;
        let mut total_dropped = 0u64;
        let live_snap = self.live_cfg.lock().clone();
        let mut active_bitrate = 0u32;
        let mut active_w = 0u32;
        let mut active_h = 0u32;
        let mut scaled_down = false;
        let mut last_error = None;
        let mut target_statuses = Vec::new();

        for slot in self.slots.iter() {
            let guard = slot.streamer.lock();
            let (sent_now, drop_now, err_now, alive) = match guard.as_ref() {
                Some(st) => (
                    st.frames_sent(),
                    st.frames_dropped(),
                    st.last_error(),
                    true,
                ),
                None => (0, 0, None, false),
            };
            let s_sent = slot.cumulative_sent.load(Ordering::Relaxed) + sent_now;
            let s_drop = slot.cumulative_dropped.load(Ordering::Relaxed) + drop_now;
            total_sent += s_sent;
            total_dropped += s_drop;
            let cur_br = slot.active_bitrate_kbps.load(Ordering::Relaxed);
            let cur_w = slot.active_out_width.load(Ordering::Relaxed);
            let cur_h = slot.active_out_height.load(Ordering::Relaxed);
            active_bitrate = cur_br;
            active_w = cur_w;
            active_h = cur_h;
            let has_per_target_br =
                slot.targets.first().and_then(|t| t.video_bitrate_kbps).is_some();
            let eff_base_br = if !has_per_target_br && live_snap.max_bitrate_kbps > 0 {
                live_snap.max_bitrate_kbps.clamp(500, 25_000)
            } else {
                slot.base_bitrate_kbps
            };
            let (eff_w, eff_h) = live_snap
                .stream_output_size
                .dimensions_for(slot.src_width, slot.src_height);
            if cur_br < eff_base_br || cur_w < eff_w || cur_h < eff_h {
                scaled_down = true;
            }
            if err_now.is_some() {
                last_error = err_now.clone();
            }
            let reconnecting = slot.reconnecting.load(Ordering::Relaxed);
            let attempts = slot.reconnect_attempts.load(Ordering::Relaxed) as u32;

            for t in &slot.targets {
                target_statuses.push(StreamTargetStatus {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    connected: alive && !reconnecting,
                    reconnecting,
                    reconnect_attempts: attempts,
                    dropped_frames: s_drop,
                    current_bitrate_kbps: cur_br,
                    current_output_width: cur_w,
                    current_output_height: cur_h,
                    last_error: err_now.clone(),
                });
            }
        }

        let current_fps = if elapsed_secs > 0.25 {
            (total_sent as f64 / elapsed_secs) as f32
        } else {
            0.0
        };

        let _ = (&self.ffmpeg, &self.encoder, self.pix_fmt, &self.live_cfg);

        StreamStats {
            is_streaming: !self.stop_flag.load(Ordering::Relaxed),
            elapsed_secs,
            frames_sent: total_sent,
            frames_dropped: total_dropped,
            current_fps,
            active_bitrate_kbps: active_bitrate,
            active_output_width: active_w,
            active_output_height: active_h,
            auto_scaled_down: scaled_down,
            target_statuses,
            last_error,
        }
    }

    pub fn stop(self) -> StreamStats {
        let final_stats = {
            let mut st = self.stats();
            st.is_streaming = false;
            st
        };
        self.stop_flag.store(true, Ordering::SeqCst);

        if let Some(h) = self.monitor_thread {
            let _ = h.join();
        }

        for slot in self.slots.iter() {
            *slot.audio_forward_tx.lock() = None;
            if let Some(streamer) = slot.streamer.lock().take() {
                streamer.stop();
            }
            if let Some(h) = slot.audio_bridge.lock().take() {
                let _ = h.join();
            }
        }
        final_stats
    }
}

fn run_supervisor_monitor(
    slots: Arc<Vec<PipelineSlot>>,
    stop_flag: Arc<AtomicBool>,
    ffmpeg: PathBuf,
    encoder: VideoEncoderKind,
    pix_fmt: InputPixelFormat,
    live_cfg: Arc<Mutex<StreamConfig>>,
) {
    let mut dynamic_bitrates: Vec<u32> = slots
        .iter()
        .map(|s| s.active_bitrate_kbps.load(Ordering::Relaxed))
        .collect();
    let mut dynamic_sizes: Vec<(u32, u32)> = slots
        .iter()
        .map(|s| {
            (
                s.active_out_width.load(Ordering::Relaxed),
                s.active_out_height.load(Ordering::Relaxed),
            )
        })
        .collect();
    let mut prev_sent: Vec<u64> = vec![0; slots.len()];
    let mut prev_drop: Vec<u64> = vec![0; slots.len()];
    let mut clean_windows: Vec<u32> = vec![0; slots.len()];
    let mut last_check = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(450));
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }

        let stream_cfg = live_cfg.lock().clone();
        let check_congestion = last_check.elapsed() >= Duration::from_secs(4);
        if check_congestion {
            last_check = Instant::now();
        }

        for (idx, slot) in slots.iter().enumerate() {
            let mut died = false;
            let mut congested_restart = false;

            {
                let mut guard = slot.streamer.lock();
                if let Some(ref mut st) = *guard {
                    if st.poll_exited() {
                        slot.cumulative_sent
                            .fetch_add(st.frames_sent(), Ordering::Relaxed);
                        slot.cumulative_dropped
                            .fetch_add(st.frames_dropped(), Ordering::Relaxed);
                        died = true;
                    } else if check_congestion
                        && (stream_cfg.dynamic_bitrate || stream_cfg.auto_stream_size)
                    {
                        let s_now = st.frames_sent();
                        let d_now = st.frames_dropped();
                        let ds = s_now.saturating_sub(prev_sent[idx]);
                        let dd = d_now.saturating_sub(prev_drop[idx]);
                        prev_sent[idx] = s_now;
                        prev_drop[idx] = d_now;
                        let drop_pct = if (ds + dd) > 0 {
                            (dd * 100) / (ds + dd)
                        } else {
                            0
                        };
                        if drop_pct >= 15 && dd > 8 {
                            clean_windows[idx] = 0;
                        } else if drop_pct <= 2 && ds > 0 {
                            clean_windows[idx] = clean_windows[idx].saturating_add(1);
                        } else {
                            clean_windows[idx] = 0;
                        }

                        let has_per_target_br =
                            slot.targets.first().and_then(|t| t.video_bitrate_kbps).is_some();
                        let eff_base_br = if !has_per_target_br && stream_cfg.max_bitrate_kbps > 0 {
                            stream_cfg.max_bitrate_kbps.clamp(500, 25_000)
                        } else {
                            slot.base_bitrate_kbps
                        };
                        let (eff_base_w, eff_base_h) = stream_cfg
                            .stream_output_size
                            .dimensions_for(slot.src_width, slot.src_height);

                        if let Some((next_br, next_w, next_h)) = compute_adaptive_stream_step(
                            eff_base_w,
                            eff_base_h,
                            eff_base_br,
                            dynamic_bitrates[idx],
                            dynamic_sizes[idx].0,
                            dynamic_sizes[idx].1,
                            stream_cfg.min_bitrate_kbps,
                            stream_cfg.dynamic_bitrate,
                            stream_cfg.auto_stream_size,
                            if dd > 8 { drop_pct } else { drop_pct.min(14) },
                            clean_windows[idx],
                        ) {
                            warn!(
                                "Adaptive stream scaling {} kbps ({}x{}) -> {} kbps ({}x{})",
                                dynamic_bitrates[idx],
                                dynamic_sizes[idx].0,
                                dynamic_sizes[idx].1,
                                next_br,
                                next_w,
                                next_h
                            );
                            dynamic_bitrates[idx] = next_br;
                            dynamic_sizes[idx] = (next_w, next_h);
                            slot.active_bitrate_kbps.store(next_br, Ordering::Relaxed);
                            slot.active_out_width.store(next_w, Ordering::Relaxed);
                            slot.active_out_height.store(next_h, Ordering::Relaxed);
                            clean_windows[idx] = 0;
                            congested_restart = true;
                        }
                    }
                }
            }

            if (died && stream_cfg.auto_reconnect) || congested_restart {
                slot.reconnecting.store(true, Ordering::Relaxed);
                *slot.audio_forward_tx.lock() = None;
                if let Some(old) = slot.streamer.lock().take() {
                    old.stop();
                }

                if died {
                    let wait_ms = u64::from(stream_cfg.reconnect_delay_secs.max(1)) * 1000;
                    let start_wait = Instant::now();
                    while start_wait.elapsed().as_millis() < wait_ms as u128 {
                        if stop_flag.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }

                if stop_flag.load(Ordering::Relaxed) {
                    return;
                }

                match FfmpegStreamer::start_scaled(
                    &ffmpeg,
                    encoder,
                    slot.src_width,
                    slot.src_height,
                    dynamic_sizes[idx].0,
                    dynamic_sizes[idx].1,
                    slot.fps,
                    dynamic_bitrates[idx],
                    slot.audio_bitrate_kbps,
                    pix_fmt,
                    &slot.targets,
                ) {
                    Ok((new_st, new_aud)) => {
                        *slot.audio_forward_tx.lock() = Some(new_aud);
                        *slot.streamer.lock() = Some(new_st);
                        slot.reconnect_attempts.fetch_add(1, Ordering::Relaxed);
                        slot.reconnecting.store(false, Ordering::Relaxed);
                        prev_sent[idx] = 0;
                        prev_drop[idx] = 0;
                    }
                    Err(err) => {
                        warn!("Stream reconnect attempt failed: {err}");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_stream_respects_on_off_and_recovers() {
        // Strict OFF: neither bitrate nor size moves even at 40% drops
        assert_eq!(
            compute_adaptive_stream_step(
                1920, 1080, 6000, 6000, 1920, 1080, 1500, false, false, 40, 0
            ),
            None
        );

        // Both ON: steps down bitrate + size cleanly on congestion
        let step1 = compute_adaptive_stream_step(
            1920, 1080, 4800, 4800, 1920, 1080, 1500, true, true, 25, 0,
        )
        .expect("step down");
        assert_eq!(step1, (3600, 1280, 720));

        // Only Auto Size ON (Auto Bitrate OFF): drops resolution stepwise without altering bitrate
        let size_only = compute_adaptive_stream_step(
            1080, 1920, 5000, 5000, 1080, 1920, 1500, false, true, 20, 0,
        )
        .expect("portrait size-only step down");
        assert_eq!(size_only, (5000, 720, 1280));

        // Anti-reconnect hysteresis: 4 clean windows should NOT reconnect yet
        assert_eq!(
            compute_adaptive_stream_step(
                1920, 1080, 4800, 3600, 1280, 720, 1500, true, true, 0, 4,
            ),
            None
        );

        // Sustained clean recovery (>= 12 windows) restores target bitrate and resolution
        let rec = compute_adaptive_stream_step(
            1920, 1080, 4800, 3600, 1280, 720, 1500, true, true, 0, 12,
        )
        .expect("clean recovery");
        assert_eq!(rec, (4800, 1920, 1080));
    }

    #[test]
    fn scaled_ffmpeg_args_injects_scale_filter_when_needed() {
        let tgt = vec![StreamTarget {
            id: "yt".into(),
            name: "YouTube".into(),
            platform: "YouTube".into(),
            protocol: StreamProtocol::Rtmp,
            ingest_url: "rtmp://example.com/live".into(),
            stream_key: "k".into(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: None,
        }];
        let args = build_stream_ffmpeg_args(
            VideoEncoderKind::X264,
            1920,
            1080,
            1280,
            720,
            60,
            3000,
            128,
            InputPixelFormat::Nv12,
            "pipe",
            &tgt,
        )
        .expect("args");
        assert!(args.windows(2).any(|w| w == ["-vf", "scale=1280:720:flags=fast_bilinear"]));
    }
}
