use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use core_types::{
    hide_console_window, InputPixelFormat, RecordingConfig, StreamCanvasTarget, StreamConfig,
    StreamProtocol, StreamStats, StreamTarget, StreamTargetStatus, VideoEncoderKind,
};
use parking_lot::Mutex;
use tracing::{info, warn};

use crate::{create_audio_pipe, drain_stderr, run_audio_pipe_writer, run_video_writer};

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
            width,
            height,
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
            "Live streamer started ({} target(s), {}x{} @ {}fps, {} kbps)",
            active.len(),
            width,
            height,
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
    width: u32,
    height: u32,
    fps: u32,
    video_bitrate_kbps: u32,
    audio_bitrate_kbps: u32,
    pix_fmt: InputPixelFormat,
    audio_pipe_path: &str,
    targets: &[StreamTarget],
) -> Result<Vec<String>> {
    let size = format!("{width}x{height}");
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
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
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
    stream_cfg: StreamConfig,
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
            let (width, height) = match canvas_target {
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
            let bitrate = targets
                .first()
                .and_then(|t| t.video_bitrate_kbps)
                .unwrap_or_else(|| rec_cfg.video_bitrate_kbps.min(6500));

            let (streamer, audio_tx) = FfmpegStreamer::start(
                ffmpeg,
                rec_cfg.encoder,
                width,
                height,
                rec_cfg.fps,
                bitrate,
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
                width,
                height,
                fps: rec_cfg.fps,
                bitrate_kbps: bitrate,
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
        let mon_slots = slots_arc.clone();
        let mon_stop = stop_flag.clone();
        let mon_ffmpeg = ffmpeg.to_path_buf();
        let mon_enc = rec_cfg.encoder;
        let mon_cfg = stream_cfg.clone();

        let monitor_thread = thread::Builder::new()
            .name("kanso-stream-supervisor".to_string())
            .spawn(move || {
                run_supervisor_monitor(mon_slots, mon_stop, mon_ffmpeg, mon_enc, pix_fmt, mon_cfg)
            })?;

        Ok(Self {
            ffmpeg: ffmpeg.to_path_buf(),
            encoder: rec_cfg.encoder,
            pix_fmt,
            stream_cfg: stream_cfg.clone(),
            slots: slots_arc,
            delay_queue: Mutex::new(VecDeque::new()),
            started_at: Instant::now(),
            stop_flag,
            monitor_thread: Some(monitor_thread),
        })
    }

    pub fn push_video_frame(&self, is_portrait_frame: bool, frame: Vec<u8>) {
        if self.stop_flag.load(Ordering::Relaxed) {
            return;
        }
        let delay_secs = self.stream_cfg.stream_delay_secs;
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
        let mut active_bitrate = 0u32;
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
            active_bitrate = slot.bitrate_kbps;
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
                    current_bitrate_kbps: slot.bitrate_kbps,
                    last_error: err_now.clone(),
                });
            }
        }

        let current_fps = if elapsed_secs > 0.25 {
            (total_sent as f64 / elapsed_secs) as f32
        } else {
            0.0
        };

        let _ = (&self.ffmpeg, &self.encoder, self.pix_fmt, &self.stream_cfg);

        StreamStats {
            is_streaming: !self.stop_flag.load(Ordering::Relaxed),
            elapsed_secs,
            frames_sent: total_sent,
            frames_dropped: total_dropped,
            current_fps,
            active_bitrate_kbps: active_bitrate,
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
    stream_cfg: StreamConfig,
) {
    let mut dynamic_bitrates: Vec<u32> = slots.iter().map(|s| s.bitrate_kbps).collect();
    let mut prev_sent: Vec<u64> = vec![0; slots.len()];
    let mut prev_drop: Vec<u64> = vec![0; slots.len()];
    let mut last_check = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(450));
        if stop_flag.load(Ordering::Relaxed) {
            break;
        }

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
                    } else if check_congestion && stream_cfg.dynamic_bitrate {
                        let s_now = st.frames_sent();
                        let d_now = st.frames_dropped();
                        let ds = s_now.saturating_sub(prev_sent[idx]);
                        let dd = d_now.saturating_sub(prev_drop[idx]);
                        prev_sent[idx] = s_now;
                        prev_drop[idx] = d_now;
                        if dd > 8 && (ds + dd) > 0 && (dd * 100 / (ds + dd)) >= 15 {
                            let next_br = ((dynamic_bitrates[idx] as f32 * 0.75) as u32)
                                .max(stream_cfg.min_bitrate_kbps);
                            if next_br < dynamic_bitrates[idx] {
                                warn!(
                                    "Dynamic bitrate scaling down {} -> {} kbps due to drops",
                                    dynamic_bitrates[idx], next_br
                                );
                                dynamic_bitrates[idx] = next_br;
                                congested_restart = true;
                            }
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

                match FfmpegStreamer::start(
                    &ffmpeg,
                    encoder,
                    slot.width,
                    slot.height,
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
