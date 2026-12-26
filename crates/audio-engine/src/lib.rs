pub mod dsp;
pub mod hotkeys;
pub mod process_loopback;

pub use dsp::{apply_audio_enhance_preset, estimate_noise_floor_db, ChannelDspProcessor};
pub use hotkeys::{vk_label, GlobalHotkeyListener, HotkeyEvent};
pub use process_loopback::list_audio_processes;

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
use core_types::{
    linear_to_db, AudioChannelState, AudioDspConfig, AudioSourceKind, MasterBusConfig, DB_FLOOR,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Data, Device, SampleFormat, Stream, StreamConfig};
use parking_lot::Mutex;
use process_loopback::ProcessLoopbackHandle;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use tracing::{debug, info, warn};

/// Output audio format expected by KansoCast's FFmpeg audio pipes (`f32le`).
pub const TARGET_SAMPLE_RATE: u32 = 48_000;
pub const TARGET_CHANNELS: usize = 2;
pub const NUM_MIXER_TRACKS: usize = 6;
const MIX_INTERVAL_MS: u64 = 10;
const CHUNK_FRAMES: usize = 480; // 10 ms at 48,000 Hz
const CHUNK_SAMPLES: usize = CHUNK_FRAMES * TARGET_CHANNELS;
const MAX_RING_SAMPLES: usize = 19_200; // 200 ms safety buffer at 48 kHz stereo

/// Associates a downstream FFmpeg Named Pipe audio sink with one of the 6 mixer tracks (`0..=5`).
#[derive(Clone)]
pub struct TrackSink {
    pub track_index: usize,
    pub sender: SyncSender<Vec<u8>>,
}

struct ActiveSfxTone {
    phase: f32,
    freq_hz: f32,
    samples_left: usize,
    total_samples: usize,
}

struct ActivePcmClip {
    samples: Vec<f32>,
    cursor: usize,
    gain: f32,
}

struct ChannelBuffer {
    id: String,
    label: String,
    device_name: String,
    source_kind: AudioSourceKind,
    volume: f32,
    muted: bool,
    peak_db: f32,
    rms_db: f32,
    active: bool,
    dsp_cfg: AudioDspConfig,
    dsp: ChannelDspProcessor,
    vad_speech_prob: f32,
    gain_reduction_db: f32,
    ring_prod: Option<HeapProd<f32>>,
    ring_cons: HeapCons<f32>,
}

impl ChannelBuffer {
    fn new(id: &str, label: &str, source_kind: AudioSourceKind) -> Self {
        let (prod, cons) = HeapRb::<f32>::new(MAX_RING_SAMPLES).split();
        Self {
            id: id.to_string(),
            label: label.to_string(),
            device_name: "Not connected".to_string(),
            source_kind,
            volume: 1.0,
            muted: false,
            peak_db: DB_FLOOR,
            rms_db: DB_FLOOR,
            active: false,
            dsp_cfg: AudioDspConfig::default(),
            dsp: ChannelDspProcessor::new(),
            vad_speech_prob: 0.0,
            gain_reduction_db: 0.0,
            ring_prod: Some(prod),
            ring_cons: cons,
        }
    }

    fn snapshot(&self) -> AudioChannelState {
        AudioChannelState {
            id: self.id.clone(),
            label: self.label.clone(),
            device_name: self.device_name.clone(),
            volume: self.volume,
            muted: self.muted,
            peak_db: self.peak_db,
            rms_db: self.rms_db,
            active: self.active,
            source_kind: self.source_kind.clone(),
            dsp: self.dsp_cfg.clone(),
            vad_speech_prob: self.vad_speech_prob,
            gain_reduction_db: self.gain_reduction_db,
        }
    }
}

/// Outcome of the most recent local-only microphone loopback check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MicLoopbackOutcome {
    #[default]
    Idle,
    CompletedAudible,
    CompletedSilent,
    NoMicDetected,
}

struct MicLoopbackState {
    recording_remaining_frames: usize,
    total_frames: usize,
    captured_stereo: Vec<f32>,
    playback_cursor: usize,
    playing_back: bool,
    peak_db: f32,
    last_outcome: MicLoopbackOutcome,
}

impl Default for MicLoopbackState {
    fn default() -> Self {
        Self {
            recording_remaining_frames: 0,
            total_frames: 0,
            captured_stereo: Vec::new(),
            playback_cursor: 0,
            playing_back: false,
            peak_db: DB_FLOOR,
            last_outcome: MicLoopbackOutcome::Idle,
        }
    }
}

impl MicLoopbackState {
    fn start(&mut self, duration_secs: u32) {
        let secs = duration_secs.clamp(2, 6) as usize;
        let frames = secs * (TARGET_SAMPLE_RATE as usize);
        self.recording_remaining_frames = frames;
        self.total_frames = frames;
        self.captured_stereo.clear();
        self.captured_stereo.reserve(frames * TARGET_CHANNELS);
        self.playback_cursor = 0;
        self.playing_back = false;
        self.peak_db = DB_FLOOR;
        self.last_outcome = MicLoopbackOutcome::Idle;
    }

    fn stop(&mut self) {
        self.recording_remaining_frames = 0;
        self.playing_back = false;
        self.playback_cursor = 0;
        self.captured_stereo.clear();
        self.peak_db = DB_FLOOR;
        self.last_outcome = MicLoopbackOutcome::Idle;
    }

    fn wants_monitor_warmup(&self) -> bool {
        self.playing_back
            || (self.recording_remaining_frames > 0
                && self.recording_remaining_frames <= 15 * CHUNK_FRAMES)
    }

    fn abort_no_mic(&mut self) {
        self.stop();
        self.last_outcome = MicLoopbackOutcome::NoMicDetected;
    }

    fn outcome(&self) -> MicLoopbackOutcome {
        self.last_outcome
    }

    fn record_chunk(&mut self, stereo_samples: &[f32]) {
        if self.recording_remaining_frames == 0 {
            return;
        }
        let max_samples = self.recording_remaining_frames * TARGET_CHANNELS;
        let take = stereo_samples.len().min(max_samples);
        self.captured_stereo.extend_from_slice(&stereo_samples[..take]);
        let mut peak = 0.0f32;
        for &s in &stereo_samples[..take] {
            peak = peak.max(s.abs());
        }
        let chunk_db = linear_to_db(peak);
        if chunk_db > self.peak_db {
            self.peak_db = chunk_db;
        }
        let consumed_frames = take / TARGET_CHANNELS;
        self.recording_remaining_frames = self.recording_remaining_frames.saturating_sub(consumed_frames);
        if self.recording_remaining_frames == 0 && !self.captured_stereo.is_empty() {
            self.playing_back = true;
            self.playback_cursor = 0;
        }
    }

    fn pop_playback_into(&mut self, monitor_mix: &mut [f32]) -> bool {
        if !self.playing_back {
            return false;
        }
        let avail = self.captured_stereo.len().saturating_sub(self.playback_cursor);
        let take = avail.min(monitor_mix.len());
        for (i, dst) in monitor_mix.iter_mut().take(take).enumerate() {
            *dst += self.captured_stereo[self.playback_cursor + i];
        }
        self.playback_cursor += take;
        if self.playback_cursor >= self.captured_stereo.len() {
            self.playing_back = false;
            self.playback_cursor = 0;
            self.captured_stereo.clear();
            self.last_outcome = if self.peak_db > DB_FLOOR + 2.0 {
                MicLoopbackOutcome::CompletedAudible
            } else {
                MicLoopbackOutcome::CompletedSilent
            };
        }
        true
    }

    fn status(&self) -> (bool, bool, f32, f32) {
        if self.recording_remaining_frames > 0 && self.total_frames > 0 {
            let done = self.total_frames.saturating_sub(self.recording_remaining_frames);
            return (true, false, done as f32 / self.total_frames as f32, self.peak_db);
        }
        if self.playing_back && !self.captured_stereo.is_empty() {
            let frac = (self.playback_cursor as f32 / self.captured_stereo.len() as f32).clamp(0.0, 1.0);
            return (false, true, frac, self.peak_db);
        }
        (false, false, 0.0, self.peak_db)
    }
}

pub(crate) struct AudioShared {
    pub(crate) channels: Mutex<Vec<ChannelBuffer>>,
    track_sinks: Mutex<Vec<TrackSink>>,
    subtitle_tap: Mutex<Option<SyncSender<Vec<f32>>>>,
    sfx_tones: Mutex<Vec<ActiveSfxTone>>,
    pcm_clips: Mutex<Vec<ActivePcmClip>>,
    mic_loopback: Mutex<MicLoopbackState>,
    mic_loopback_recording: AtomicBool,
    mic_loopback_playing: AtomicBool,
    master_bus: Mutex<MasterBusConfig>,
    master_lufs_x100: AtomicI32,
    mic_pre_mute_peak_x100: AtomicI32,
    privacy_mute: AtomicBool,
    monitor_prod: Mutex<Option<HeapProd<f32>>>,
    monitor_requested: AtomicBool,
    ptt_configured: AtomicBool,
    ptt_held: AtomicBool,
    ptm_held: AtomicBool,
    stop: AtomicBool,
}

/// Windows WASAPI Loopback + Per-App Process Loopback + Microphone broadcast mixer (48 kHz stereo).
/// Includes Pure Rust DSP (RNNoise, Gate, Compressor, Limiter, 3-Band EQ), 6-Track Matrix & Monitoring.
pub struct AudioEngine {
    shared: Arc<AudioShared>,
    process_captures: Mutex<HashMap<String, ProcessLoopbackHandle>>,
    capture_thread: Option<JoinHandle<()>>,
    mixer_thread: Option<JoinHandle<()>>,
    monitor_thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Initializes WASAPI capture threads and the drift-compensated 10 ms broadcast DSP mixer.
    pub fn start() -> Result<Self> {
        let shared = Arc::new(AudioShared {
            channels: Mutex::new(vec![
                ChannelBuffer::new("desktop", "Desktop Audio", AudioSourceKind::DesktopLoopback),
                ChannelBuffer::new("mic", "Microphone", AudioSourceKind::Microphone),
            ]),
            track_sinks: Mutex::new(Vec::new()),
            subtitle_tap: Mutex::new(None),
            sfx_tones: Mutex::new(Vec::new()),
            pcm_clips: Mutex::new(Vec::new()),
            mic_loopback: Mutex::new(MicLoopbackState::default()),
            mic_loopback_recording: AtomicBool::new(false),
            mic_loopback_playing: AtomicBool::new(false),
            master_bus: Mutex::new(MasterBusConfig::default()),
            master_lufs_x100: AtomicI32::new(-6000),
            mic_pre_mute_peak_x100: AtomicI32::new(-6000),
            privacy_mute: AtomicBool::new(false),
            monitor_prod: Mutex::new(None),
            monitor_requested: AtomicBool::new(false),
            ptt_configured: AtomicBool::new(false),
            ptt_held: AtomicBool::new(false),
            ptm_held: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });

        let cap_shared = shared.clone();
        let capture_thread = thread::Builder::new()
            .name("kanso-audio-capture".to_string())
            .spawn(move || run_capture_thread(cap_shared))?;

        let mix_shared = shared.clone();
        let mixer_thread = thread::Builder::new()
            .name("kanso-audio-mixer".to_string())
            .spawn(move || run_mixer_thread(mix_shared))?;

        let mon_shared = shared.clone();
        let monitor_thread = thread::Builder::new()
            .name("kanso-audio-monitor".to_string())
            .spawn(move || run_monitor_thread(mon_shared))?;

        Ok(Self {
            shared,
            process_captures: Mutex::new(HashMap::new()),
            capture_thread: Some(capture_thread),
            mixer_thread: Some(mixer_thread),
            monitor_thread: Some(monitor_thread),
        })
    }

    pub fn channels(&self) -> Vec<AudioChannelState> {
        self.shared
            .channels
            .lock()
            .iter()
            .map(ChannelBuffer::snapshot)
            .collect()
    }

    pub fn set_channel(&self, id: &str, volume: f32, muted: bool) {
        let mut channels = self.shared.channels.lock();
        if let Some(ch) = channels.iter_mut().find(|c| c.id == id) {
            ch.volume = volume.clamp(0.0, 2.0);
            ch.muted = muted;
        }
    }

    pub fn set_channel_dsp(&self, id: &str, dsp: AudioDspConfig) {
        let any_monitor = {
            let mut channels = self.shared.channels.lock();
            if let Some(ch) = channels.iter_mut().find(|c| c.id == id) {
                ch.dsp_cfg = dsp;
            }
            channels.iter().any(|c| c.dsp_cfg.monitor_enabled)
        };
        self.shared
            .monitor_requested
            .store(any_monitor, Ordering::Relaxed);
    }

    /// Starts isolated WASAPI Per-Application Process Loopback capture for `pid` (e.g., Game / Discord / Spotify).
    pub fn add_process_channel(&self, pid: u32, process_name: String) -> Result<String> {
        let channel_id = format!("app-{pid}");
        {
            let channels = self.shared.channels.lock();
            if channels.iter().any(|c| c.id == channel_id) {
                return Ok(channel_id);
            }
        }

        let clean_label = process_name
            .strip_suffix(".exe")
            .unwrap_or(&process_name)
            .to_string();
        let mut ch = ChannelBuffer::new(
            &channel_id,
            &format!("App: {clean_label}"),
            AudioSourceKind::ProcessLoopback {
                pid,
                process_name: process_name.clone(),
            },
        );
        // Isolate Per-App channel on Tracks 1, 2, 3 by default (great for multi-track VOD exclusion!)
        ch.dsp_cfg.tracks = [true, false, true, false, false, false];
        self.shared.channels.lock().push(ch);

        let handle =
            ProcessLoopbackHandle::start(pid, process_name, channel_id.clone(), self.shared.clone())?;
        self.process_captures
            .lock()
            .insert(channel_id.clone(), handle);
        Ok(channel_id)
    }

    pub fn remove_process_channel(&self, channel_id: &str) {
        if let Some(handle) = self.process_captures.lock().remove(channel_id) {
            handle.stop();
        }
        self.shared
            .channels
            .lock()
            .retain(|c| c.id != channel_id);
        let any_mon = self
            .shared
            .channels
            .lock()
            .iter()
            .any(|c| c.dsp_cfg.monitor_enabled);
        self.shared
            .monitor_requested
            .store(any_mon, Ordering::Relaxed);
    }

    /// Updates global Push-to-Talk / Push-to-Mute state for Microphone channel.
    pub fn set_ptt_ptm_state(&self, ptt_configured: bool, ptt_held: bool, ptm_held: bool) {
        self.shared
            .ptt_configured
            .store(ptt_configured, Ordering::Relaxed);
        self.shared.ptt_held.store(ptt_held, Ordering::Relaxed);
        self.shared.ptm_held.store(ptm_held, Ordering::Relaxed);
    }

    /// Starts a local-only N-second processed microphone loopback test (never leaks to live stream tracks).
    pub fn start_mic_loopback_test(&self, duration_secs: u32) {
        self.shared.mic_loopback.lock().start(duration_secs);
        self.shared.mic_loopback_playing.store(false, Ordering::Relaxed);
        self.shared.mic_loopback_recording.store(true, Ordering::Relaxed);
    }

    pub fn stop_mic_loopback_test(&self) {
        self.shared.mic_loopback.lock().stop();
        self.shared.mic_loopback_recording.store(false, Ordering::Relaxed);
        self.shared.mic_loopback_playing.store(false, Ordering::Relaxed);
    }

    /// Returns `(is_recording, is_playing, progress_0_to_1, measured_peak_db)`.
    pub fn mic_loopback_status(&self) -> (bool, bool, f32, f32) {
        self.shared.mic_loopback.lock().status()
    }

    /// Returns the outcome of the most recent local-only microphone loopback check.
    pub fn mic_loopback_outcome(&self) -> MicLoopbackOutcome {
        self.shared.mic_loopback.lock().outcome()
    }

    /// Detects beginner echo feedback risk (Mic channel monitor enabled directly to desktop speaker output).
    pub fn has_echo_risk(&self) -> bool {
        self.shared.channels.lock().iter().any(|c| {
            matches!(c.source_kind, AudioSourceKind::Microphone) && c.dsp_cfg.monitor_enabled
        })
    }

    /// Synthesizes a clean chime/alert SFX tone directly into Track 0 + Monitor Output (used by Creator Alert plugins).
    pub fn play_sfx_tone(&self, freq_hz: f32, duration_ms: u32) {
        let total_samples = ((TARGET_SAMPLE_RATE as u64 * u64::from(duration_ms.clamp(40, 2000)))
            / 1000) as usize;
        let mut tones = self.shared.sfx_tones.lock();
        if tones.len() < 8 {
            tones.push(ActiveSfxTone {
                phase: 0.0,
                freq_hz: freq_hz.clamp(150.0, 4000.0),
                samples_left: total_samples,
                total_samples: total_samples.max(1),
            });
        }
    }

    /// Plays a 48 kHz mono or stereo PCM `f32` clip into Track 0 + Monitor Output (Soundboard / TTS).
    pub fn play_pcm_clip(&self, samples: Vec<f32>, src_channels: usize, gain: f32) {
        if samples.is_empty() || src_channels == 0 {
            return;
        }
        let stereo = if src_channels == 2 {
            samples
        } else {
            let frames = samples.len() / src_channels;
            let mut out = Vec::with_capacity(frames * 2);
            for f in 0..frames {
                let s = samples[f * src_channels];
                out.push(s);
                out.push(s);
            }
            out
        };
        if stereo.is_empty() {
            return;
        }
        let mut clips = self.shared.pcm_clips.lock();
        if clips.len() >= 8 {
            clips.remove(0);
        }
        clips.push(ActivePcmClip {
            samples: stereo,
            cursor: 0,
            gain: gain.clamp(0.0, 2.0),
        });
    }

    /// Updates Master Output Bus limiter & LUFS settings.
    pub fn set_master_bus(&self, cfg: MasterBusConfig) {
        *self.shared.master_bus.lock() = cfg;
    }

    /// Short-term integrated broadcast loudness (`-60.0..=0.0` LUFS) of Master Track 0.
    pub fn master_lufs(&self) -> f32 {
        (self.shared.master_lufs_x100.load(Ordering::Relaxed) as f32) / 100.0
    }

    /// Pre-mute peak level (`-60.0..=0.0` dBFS) on Microphone channels for muted-mic speaking alerts.
    pub fn mic_pre_mute_peak_db(&self) -> f32 {
        (self.shared.mic_pre_mute_peak_x100.load(Ordering::Relaxed) as f32) / 100.0
    }

    /// Privacy Panic Mute: instantaneously silences all live capture channels without altering UI faders.
    pub fn set_privacy_mute(&self, muted: bool) {
        self.shared.privacy_mute.store(muted, Ordering::Relaxed);
    }

    pub fn attach_recorder_sink(&self, sink: Option<SyncSender<Vec<u8>>>) {
        self.set_recorder_sinks(sink.into_iter().collect());
    }

    pub fn set_recorder_sinks(&self, sinks: Vec<SyncSender<Vec<u8>>>) {
        let mapped = sinks
            .into_iter()
            .map(|sender| TrackSink {
                track_index: 0,
                sender,
            })
            .collect();
        self.set_track_sinks(mapped);
    }

    /// Sets explicit multi-track audio sinks (`track_index` in `0..6`).
    pub fn set_track_sinks(&self, sinks: Vec<TrackSink>) {
        *self.shared.track_sinks.lock() = sinks;
    }

    /// Attaches or detaches a 16 kHz mono microphone PCM tap for `mod.auto-subtitle` (None = zero CPU).
    pub fn set_subtitle_tap(&self, tap: Option<SyncSender<Vec<f32>>>) {
        *self.shared.subtitle_tap.lock() = tap;
    }

    pub fn shutdown(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.track_sinks.lock().clear();

        let captures: Vec<ProcessLoopbackHandle> = self
            .process_captures
            .lock()
            .drain()
            .map(|(_, h)| h)
            .collect();
        for cap in captures {
            cap.stop();
        }

        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.mixer_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.monitor_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_capture_thread(shared: Arc<AudioShared>) {
    let host = cpal::default_host();
    let mut streams: Vec<Stream> = Vec::new();

    #[cfg(windows)]
    match host.default_output_device() {
        Some(device) => match open_capture_stream(&device, true, "desktop", shared.clone()) {
            Ok((stream, dev_name)) => {
                if let Err(err) = stream.play() {
                    warn!("Failed to start desktop loopback stream ({dev_name}): {err}");
                    mark_channel_status(
                        &shared,
                        "desktop",
                        &format!("{dev_name} (Start failed)"),
                        false,
                    );
                } else {
                    info!("WASAPI Desktop Loopback active: {dev_name}");
                    mark_channel_status(&shared, "desktop", &dev_name, true);
                    streams.push(stream);
                }
            }
            Err(err) => {
                warn!("Could not open WASAPI desktop loopback: {err}");
                mark_channel_status(&shared, "desktop", "Unavailable", false);
            }
        },
        None => {
            warn!("No default output audio device found for loopback capture");
            mark_channel_status(&shared, "desktop", "No output device", false);
        }
    }

    #[cfg(target_os = "macos")]
    let mut macos_desktop_stream = match process_loopback::start_macos_desktop_audio_stream(shared.clone()) {
        Ok((stream, label)) => {
            info!("ScreenCaptureKit Desktop Loopback active: {label}");
            mark_channel_status(&shared, "desktop", &label, true);
            Some(stream)
        }
        Err(err) => {
            warn!("ScreenCaptureKit desktop audio unavailable: {err}");
            mark_channel_status(
                &shared,
                "desktop",
                "Grant Screen Recording Permission",
                false,
            );
            None
        }
    };

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        info!("Desktop loopback audio deferred to Cross-Platform Phase 4 (PipeWire)");
        mark_channel_status(
            &shared,
            "desktop",
            "Desktop Audio (Phase 4 PipeWire)",
            false,
        );
    }

    match host.default_input_device() {
        Some(device) => match open_capture_stream(&device, false, "mic", shared.clone()) {
            Ok((stream, dev_name)) => {
                if let Err(err) = stream.play() {
                    warn!("Failed to start microphone stream ({dev_name}): {err}");
                    mark_channel_status(
                        &shared,
                        "mic",
                        &format!("{dev_name} (Start failed)"),
                        false,
                    );
                } else {
                    info!("WASAPI Microphone active: {dev_name}");
                    mark_channel_status(&shared, "mic", &dev_name, true);
                    streams.push(stream);
                }
            }
            Err(err) => {
                warn!("Could not open microphone input: {err}");
                mark_channel_status(&shared, "mic", "Unavailable", false);
            }
        },
        None => {
            warn!("No default input microphone found");
            mark_channel_status(&shared, "mic", "No microphone", false);
        }
    }

    while !shared.stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(40));
    }

    #[cfg(target_os = "macos")]
    if let Some(stream) = macos_desktop_stream.take() {
        let _ = stream.stop_capture();
    }

    drop(streams);
    debug!("Audio capture thread exited cleanly");
}

fn run_monitor_thread(shared: Arc<AudioShared>) {
    let host = cpal::default_host();
    let mut active_stream: Option<Stream> = None;

    while !shared.stop.load(Ordering::Relaxed) {
        let loopback_want_out = shared.mic_loopback_playing.load(Ordering::Relaxed)
            || (shared.mic_loopback_recording.load(Ordering::Relaxed)
                && shared.mic_loopback.lock().wants_monitor_warmup());
        let want_monitor = shared.monitor_requested.load(Ordering::Relaxed) || loopback_want_out;
        if want_monitor && active_stream.is_none() {
            if let Some(device) = host.default_output_device() {
                if let Ok(supported) = device.default_output_config() {
                    let out_channels = supported.channels() as usize;
                    let sample_format = supported.sample_format();
                    let config: StreamConfig = supported.into();
                    let (prod, mut cons) = HeapRb::<f32>::new(MAX_RING_SAMPLES).split();
                    *shared.monitor_prod.lock() = Some(prod);
                    let mut mon_tmp = vec![0.0f32; 4096];

                    if let Ok(stream) = device.build_output_stream_raw(
                        config,
                        sample_format,
                        move |data: &mut Data, _| {
                            if sample_format == SampleFormat::F32 {
                                if let Some(out_slice) = data.as_slice_mut::<f32>() {
                                    let ch_count = out_channels.max(1);
                                    let frames = out_slice.len() / ch_count;
                                    let stereo_needed = frames * TARGET_CHANNELS;
                                    if mon_tmp.len() < stereo_needed {
                                        mon_tmp.resize(stereo_needed, 0.0);
                                    }
                                    let popped = cons.pop_slice(&mut mon_tmp[..stereo_needed]);
                                    if popped < stereo_needed {
                                        mon_tmp[popped..stereo_needed].fill(0.0);
                                    }
                                    if ch_count == TARGET_CHANNELS {
                                        out_slice[..stereo_needed]
                                            .copy_from_slice(&mon_tmp[..stereo_needed]);
                                    } else {
                                        for f in 0..frames {
                                            let l = mon_tmp[f * 2];
                                            let r = mon_tmp[f * 2 + 1];
                                            for c in 0..ch_count {
                                                out_slice[f * ch_count + c] =
                                                    if c == 0 { l } else { r };
                                            }
                                        }
                                    }
                                }
                            }
                        },
                        move |err| {
                            warn!("Audio monitor output error: {err}");
                        },
                        None,
                    ) {
                        if stream.play().is_ok() {
                            info!("WASAPI Audio Monitoring output enabled");
                            active_stream = Some(stream);
                        } else {
                            *shared.monitor_prod.lock() = None;
                        }
                    } else {
                        *shared.monitor_prod.lock() = None;
                    }
                }
            }
        } else if !want_monitor && active_stream.is_some() {
            active_stream.take();
            *shared.monitor_prod.lock() = None;
        }
        thread::sleep(Duration::from_millis(60));
    }

    drop(active_stream);
    *shared.monitor_prod.lock() = None;
}

pub(crate) fn take_channel_producer(shared: &AudioShared, id: &str) -> Option<HeapProd<f32>> {
    let mut channels = shared.channels.lock();
    channels
        .iter_mut()
        .find(|c| c.id == id)
        .and_then(|ch| ch.ring_prod.take())
}

pub(crate) fn mark_channel_status(
    shared: &AudioShared,
    id: &str,
    device_name: &str,
    active: bool,
) {
    let mut channels = shared.channels.lock();
    if let Some(ch) = channels.iter_mut().find(|c| c.id == id) {
        ch.device_name = device_name.to_string();
        ch.active = active;
    }
}

fn open_capture_stream(
    device: &Device,
    is_loopback: bool,
    channel_id: &'static str,
    shared: Arc<AudioShared>,
) -> Result<(Stream, String)> {
    let dev_name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| device.to_string());

    let supported = if is_loopback {
        device.default_output_config()?
    } else {
        device.default_input_config()?
    };

    let sample_format = supported.sample_format();
    let src_channels = supported.channels() as usize;
    let src_rate = supported.sample_rate();
    let config: StreamConfig = supported.into();

    let mut scratch = Vec::with_capacity(4096);
    let mut resampled = Vec::with_capacity(4096);
    let mut ring_prod = take_channel_producer(&shared, channel_id)
        .ok_or_else(|| anyhow::anyhow!("Missing ring producer for channel '{channel_id}'"))?;

    let stream = device.build_input_stream_raw(
        config,
        sample_format,
        move |data: &Data, _| {
            decode_to_f32(data, &mut scratch);
            normalize_to_stereo_48k(&scratch, src_channels, src_rate, &mut resampled);
            if !resampled.is_empty() {
                let _ = ring_prod.push_slice(&resampled);
            }
        },
        move |err| {
            warn!("Audio stream error on {channel_id}: {err}");
        },
        None,
    )?;

    Ok((stream, dev_name))
}

fn run_mixer_thread(shared: Arc<AudioShared>) {
    let mixer_sleeper = spin_sleep::SpinSleeper::default();
    let tick = Duration::from_millis(MIX_INTERVAL_MS);
    let mut next_deadline = Instant::now() + tick;

    let mut ch_chunk = vec![0.0f32; CHUNK_SAMPLES];
    let mut tracks = vec![vec![0.0f32; CHUNK_SAMPLES]; NUM_MIXER_TRACKS];
    let mut monitor_mix = vec![0.0f32; CHUNK_SAMPLES];
    let mut pcm_bytes_per_track =
        vec![vec![0u8; CHUNK_SAMPLES * std::mem::size_of::<f32>()]; NUM_MIXER_TRACKS];
    let mut duck_gain = 1.0f32;
    let mut master_mean_sq = 1e-6f32;

    while !shared.stop.load(Ordering::Relaxed) {
        for t in tracks.iter_mut() {
            t.fill(0.0);
        }
        monitor_mix.fill(0.0);

        let ptt_configured = shared.ptt_configured.load(Ordering::Relaxed);
        let ptt_held = shared.ptt_held.load(Ordering::Relaxed);
        let ptm_held = shared.ptm_held.load(Ordering::Relaxed);
        let loopback_rec = shared.mic_loopback_recording.load(Ordering::Relaxed);
        let mut any_monitor = shared.monitor_requested.load(Ordering::Relaxed)
            || shared.mic_loopback_playing.load(Ordering::Relaxed);
        let privacy_muted = shared.privacy_mute.load(Ordering::Relaxed);
        let mut pre_mute_mic_peak = 0.0f32;
        let mut loopback_buf = [0.0f32; CHUNK_SAMPLES];
        let mut has_loopback_cap = false;

        {
            let mut channels = shared.channels.lock();
            let mic_speaking = channels.iter().any(|c| {
                matches!(c.source_kind, AudioSourceKind::Microphone)
                    && !c.muted
                    && !(ptm_held || (ptt_configured && !ptt_held))
                    && (c.vad_speech_prob > 0.45 || c.peak_db > -32.0)
            });

            let mut duck_target_db = -10.0f32;
            for ch in channels.iter() {
                if ch.dsp_cfg.enhance.auto_duck_enabled {
                    duck_target_db = ch.dsp_cfg.enhance.auto_duck_db.clamp(-24.0, -2.0);
                    break;
                }
            }
            let target_duck = if mic_speaking {
                10.0f32.powf(duck_target_db / 20.0)
            } else {
                1.0
            };
            duck_gain = update_duck_gain(duck_gain, target_duck);

            let mut mic_tap_buf: Option<Vec<f32>> = None;
            let want_tap = shared.subtitle_tap.lock().is_some();

            for ch in channels.iter_mut() {
                let occ = ch.ring_cons.occupied_len();
                if occ > CHUNK_SAMPLES * 8 {
                    ch.ring_cons.skip(occ - CHUNK_SAMPLES * 2);
                }
                let read = ch.ring_cons.pop_slice(&mut ch_chunk);
                if read < ch_chunk.len() {
                    ch_chunk[read..].fill(0.0);
                }

                // Apply per-channel broadcast DSP chain (Sync Offset -> RNNoise -> Gate -> EQ -> Compressor -> DeEsser/Pitch -> Limiter)
                let cfg_snapshot = ch.dsp_cfg.clone();
                let (vad, gr_db) = ch.dsp.process_chunk(&mut ch_chunk, &cfg_snapshot);
                ch.vad_speech_prob = vad;
                ch.gain_reduction_db = gr_db;

                let is_mic = matches!(ch.source_kind, AudioSourceKind::Microphone);
                if is_mic {
                    let mut raw_peak = 0.0f32;
                    for &s in &ch_chunk {
                        let a = (s * ch.volume).abs();
                        if a > raw_peak {
                            raw_peak = a;
                        }
                    }
                    if raw_peak > pre_mute_mic_peak {
                        pre_mute_mic_peak = raw_peak;
                    }
                    if loopback_rec && !has_loopback_cap {
                        for (dst, &s) in loopback_buf.iter_mut().zip(ch_chunk.iter()) {
                            *dst = s * ch.volume;
                        }
                        has_loopback_cap = true;
                    }
                }

                let mut effective_muted = ch.muted || privacy_muted;
                if is_mic && (ptm_held || (ptt_configured && !ptt_held)) {
                    effective_muted = true;
                }

                if is_mic && want_tap && !effective_muted {
                    let mut mono_16k = Vec::with_capacity(CHUNK_FRAMES / 3);
                    for i in 0..(CHUNK_FRAMES / 3) {
                        let base = i * 3;
                        let s0 = 0.5 * (ch_chunk[base * 2] + ch_chunk[base * 2 + 1]);
                        let s1 = 0.5 * (ch_chunk[(base + 1) * 2] + ch_chunk[(base + 1) * 2 + 1]);
                        let s2 = 0.5 * (ch_chunk[(base + 2) * 2] + ch_chunk[(base + 2) * 2 + 1]);
                        mono_16k.push(((s0 + s1 + s2) / 3.0) * ch.volume);
                    }
                    mic_tap_buf = Some(mono_16k);
                }

                let duck = if !is_mic && cfg_snapshot.enhance.auto_duck_enabled {
                    duck_gain
                } else {
                    1.0
                };
                let vol = if effective_muted { 0.0 } else { ch.volume * duck };
                let mut peak = 0.0f32;
                let mut sum_sq = 0.0f32;

                for (i, &sample) in ch_chunk.iter().enumerate() {
                    let scaled = sample * vol;
                    let abs = scaled.abs();
                    if abs > peak {
                        peak = abs;
                    }
                    sum_sq += scaled * scaled;

                    for (t_idx, &enabled) in cfg_snapshot.tracks.iter().enumerate() {
                        if enabled {
                            tracks[t_idx][i] += scaled;
                        }
                    }

                    if any_monitor && cfg_snapshot.monitor_enabled {
                        monitor_mix[i] += scaled;
                    }
                }

                let rms = (sum_sq / CHUNK_SAMPLES as f32).sqrt();
                let next_peak = linear_to_db(peak);
                let next_rms = linear_to_db(rms);
                ch.peak_db = if next_peak > ch.peak_db {
                    next_peak
                } else {
                    (ch.peak_db * 0.72 + next_peak * 0.28).max(DB_FLOOR)
                };
                ch.rms_db = if next_rms > ch.rms_db {
                    next_rms
                } else {
                    (ch.rms_db * 0.72 + next_rms * 0.28).max(DB_FLOOR)
                };
            }

            if let Some(mono_16k) = mic_tap_buf {
                if let Some(ref tap) = *shared.subtitle_tap.lock() {
                    let _ = tap.try_send(mono_16k);
                }
            }
        }

        if loopback_rec || shared.mic_loopback_playing.load(Ordering::Relaxed) {
            let mut lb = shared.mic_loopback.lock();
            if loopback_rec {
                if has_loopback_cap {
                    lb.record_chunk(&loopback_buf);
                } else {
                    lb.abort_no_mic();
                }
            }
            let lb_played = lb.pop_playback_into(&mut monitor_mix);
            shared
                .mic_loopback_recording
                .store(lb.recording_remaining_frames > 0, Ordering::Relaxed);
            shared
                .mic_loopback_playing
                .store(lb.playing_back, Ordering::Relaxed);
            if lb_played {
                any_monitor = true;
            }
        }

        let pre_mute_db = linear_to_db(pre_mute_mic_peak);
        shared
            .mic_pre_mute_peak_x100
            .store((pre_mute_db * 100.0).round() as i32, Ordering::Relaxed);

        // Mix any active synthesized plugin SFX alerts into Track 0 & Monitor
        if !privacy_muted {
            let mut tones = shared.sfx_tones.lock();
            if !tones.is_empty() {
                for f in 0..CHUNK_FRAMES {
                    let mut sfx_sum = 0.0f32;
                    for tone in tones.iter_mut() {
                        if tone.samples_left > 0 {
                            let progress = 1.0
                                - (tone.samples_left as f32 / tone.total_samples.max(1) as f32);
                            let env = (progress * 12.0).min(1.0) * (1.0 - progress).powf(0.6);
                            sfx_sum += (tone.phase).sin() * 0.18 * env;
                            tone.phase += TAU * tone.freq_hz / TARGET_SAMPLE_RATE as f32;
                            tone.samples_left -= 1;
                        }
                    }
                    tracks[0][f * 2] += sfx_sum;
                    tracks[0][f * 2 + 1] += sfx_sum;
                    if any_monitor {
                        monitor_mix[f * 2] += sfx_sum;
                        monitor_mix[f * 2 + 1] += sfx_sum;
                    }
                }
                tones.retain(|t| t.samples_left > 0);
            }

            // Mix active Soundboard / TTS PCM clips into Track 0 & Monitor
            let mut clips = shared.pcm_clips.lock();
            if !clips.is_empty() {
                for clip in clips.iter_mut() {
                    let avail = clip.samples.len().saturating_sub(clip.cursor);
                    let take = avail.min(CHUNK_SAMPLES);
                    for i in 0..take {
                        let sample = clip.samples[clip.cursor + i] * clip.gain;
                        tracks[0][i] += sample;
                        if any_monitor {
                            monitor_mix[i] += sample;
                        }
                    }
                    clip.cursor += take;
                }
                clips.retain(|c| c.cursor < c.samples.len());
            }
        }

        let master_cfg = shared.master_bus.lock().clone();
        let master_lufs =
            apply_master_limiter_and_lufs(&mut tracks[0], &master_cfg, &mut master_mean_sq);
        shared
            .master_lufs_x100
            .store((master_lufs * 100.0).round() as i32, Ordering::Relaxed);

        if any_monitor {
            for s in &mut monitor_mix {
                *s = soft_clip(*s);
            }
            if let Some(ref mut prod) = *shared.monitor_prod.lock() {
                let _ = prod.push_slice(&monitor_mix);
            }
        }

        for t_idx in 0..NUM_MIXER_TRACKS {
            let buf = &tracks[t_idx];
            let out_bytes = &mut pcm_bytes_per_track[t_idx];
            for (i, sample) in buf.iter().enumerate() {
                let clipped = soft_clip(*sample);
                out_bytes[i * 4..(i + 1) * 4].copy_from_slice(&clipped.to_le_bytes());
            }
        }

        {
            let mut sinks = shared.track_sinks.lock();
            if !sinks.is_empty() {
                sinks.retain(|ts| {
                    let idx = ts.track_index.min(NUM_MIXER_TRACKS - 1);
                    match ts.sender.try_send(pcm_bytes_per_track[idx].clone()) {
                        Ok(()) => true,
                        Err(std::sync::mpsc::TrySendError::Full(_)) => true,
                        Err(std::sync::mpsc::TrySendError::Disconnected(_)) => false,
                    }
                });
            }
        }

        let now = Instant::now();
        if next_deadline > now {
            mixer_sleeper.sleep(next_deadline - now);
        } else if now.duration_since(next_deadline) > Duration::from_millis(60) {
            next_deadline = now;
        }
        next_deadline += tick;
    }

    debug!("Audio mixer thread exited cleanly");
}

fn update_duck_gain(current: f32, target: f32) -> f32 {
    let coeff = if target < current { 0.33 } else { 0.028 };
    current + (target - current) * coeff
}

/// Applies Master Bus brickwall peak limiting to `buf` and updates a short-term BS.1770-style LUFS estimate.
pub fn apply_master_limiter_and_lufs(
    buf: &mut [f32],
    cfg: &MasterBusConfig,
    running_mean_sq: &mut f32,
) -> f32 {
    if buf.is_empty() {
        return DB_FLOOR;
    }
    if cfg.limiter_enabled {
        let ceil = 10.0f32.powf(cfg.ceiling_db.clamp(-12.0, -0.1) / 20.0);
        let peak = buf.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        if peak > ceil && peak > 1e-6 {
            let scale = ceil / peak;
            for s in buf.iter_mut() {
                *s *= scale;
            }
        }
    }

    let mean_sq = buf.iter().map(|&s| s * s).sum::<f32>() / (buf.len() as f32);
    *running_mean_sq = (*running_mean_sq * 0.96 + mean_sq * 0.04).max(1e-8);
    let lufs = -0.691 + 10.0 * (*running_mean_sq).log10();
    lufs.clamp(DB_FLOOR, 0.0)
}

#[inline]
fn soft_clip(sample: f32) -> f32 {
    if sample.abs() <= 0.95 {
        sample
    } else {
        sample.tanh()
    }
}

fn decode_to_f32(data: &Data, out: &mut Vec<f32>) {
    out.clear();
    match data.sample_format() {
        SampleFormat::F32 => {
            if let Some(slice) = data.as_slice::<f32>() {
                out.extend_from_slice(slice);
            }
        }
        SampleFormat::F64 => {
            if let Some(slice) = data.as_slice::<f64>() {
                out.extend(slice.iter().map(|&s| s as f32));
            }
        }
        SampleFormat::I16 => {
            if let Some(slice) = data.as_slice::<i16>() {
                out.extend(slice.iter().map(|&s| f32::from(s) / f32::from(i16::MAX)));
            }
        }
        SampleFormat::U16 => {
            if let Some(slice) = data.as_slice::<u16>() {
                out.extend(
                    slice
                        .iter()
                        .map(|&s| (f32::from(s) - 32768.0) / 32768.0),
                );
            }
        }
        SampleFormat::I32 => {
            if let Some(slice) = data.as_slice::<i32>() {
                out.extend(slice.iter().map(|&s| (s as f64 / i32::MAX as f64) as f32));
            }
        }
        SampleFormat::I8 => {
            if let Some(slice) = data.as_slice::<i8>() {
                out.extend(slice.iter().map(|&s| f32::from(s) / f32::from(i8::MAX)));
            }
        }
        SampleFormat::U8 => {
            if let Some(slice) = data.as_slice::<u8>() {
                out.extend(slice.iter().map(|&s| (f32::from(s) - 128.0) / 128.0));
            }
        }
        _ => {}
    }
}

pub(crate) fn normalize_to_stereo_48k(
    input: &[f32],
    src_channels: usize,
    src_rate: u32,
    out: &mut Vec<f32>,
) {
    out.clear();
    if input.is_empty() || src_channels == 0 || src_rate == 0 {
        return;
    }

    let src_frames = input.len() / src_channels;
    if src_frames == 0 {
        return;
    }

    if src_channels == TARGET_CHANNELS && src_rate == TARGET_SAMPLE_RATE {
        out.extend_from_slice(&input[..src_frames * 2]);
        return;
    }

    let sample_at = |frame: usize, ch: usize| -> f32 {
        let f = frame.min(src_frames - 1);
        if src_channels == 1 {
            input[f]
        } else if src_channels == 2 {
            input[f * 2 + ch]
        } else {
            input[f * src_channels + ch.min(src_channels - 1)]
        }
    };

    if src_rate == TARGET_SAMPLE_RATE {
        out.reserve(src_frames * 2);
        for f in 0..src_frames {
            out.push(sample_at(f, 0));
            out.push(sample_at(f, 1));
        }
        return;
    }

    let out_frames = ((src_frames as u64 * u64::from(TARGET_SAMPLE_RATE)) / u64::from(src_rate))
        .max(1) as usize;
    out.reserve(out_frames * 2);
    let step = (src_rate as f64) / (TARGET_SAMPLE_RATE as f64);

    for i in 0..out_frames {
        let pos = (i as f64) * step;
        let idx0 = (pos.floor() as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1).min(src_frames - 1);
        let frac = (pos - (idx0 as f64)) as f32;

        let l = sample_at(idx0, 0) * (1.0 - frac) + sample_at(idx1, 0) * frac;
        let r = sample_at(idx0, 1) * (1.0 - frac) + sample_at(idx1, 1) * frac;
        out.push(l);
        out.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_44k_resamples_to_stereo_48k() {
        let input = vec![0.5f32; 441];
        let mut out = Vec::new();
        normalize_to_stereo_48k(&input, 1, 44_100, &mut out);
        assert_eq!(out.len(), 480 * 2);
        assert!((out[0] - 0.5).abs() < 1e-4);
        assert!((out[1] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn soft_clip_bounds_peaks() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert!(soft_clip(3.0) < 1.0);
        assert!(soft_clip(-3.0) > -1.0);
    }

    #[test]
    fn auto_ducking_gain_drops_smoothly_when_speaking() {
        let mut g = 1.0f32;
        let target_duck = 10.0f32.powf(-12.0 / 20.0); // ~0.251
        for _ in 0..12 {
            g = update_duck_gain(g, target_duck);
        }
        assert!(g < 0.30 && g >= target_duck - 0.01, "Expected smooth ducking, got {g}");

        for _ in 0..120 {
            g = update_duck_gain(g, 1.0);
        }
        assert!(g > 0.95, "Expected smooth release back toward 1.0, got {g}");
    }

    #[test]
    fn master_limiter_clamps_peaks_and_computes_lufs() {
        let cfg = MasterBusConfig {
            limiter_enabled: true,
            ceiling_db: -1.0,
            target_lufs: -14.0,
            ..MasterBusConfig::default()
        };
        let ceil = 10.0f32.powf(-1.0 / 20.0);
        let mut samples = vec![1.8f32; CHUNK_SAMPLES];
        let mut mean_sq = 1e-6f32;
        for _ in 0..80 {
            for s in samples.iter_mut() {
                *s = 1.8;
            }
            let _ = apply_master_limiter_and_lufs(&mut samples, &cfg, &mut mean_sq);
            let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
            assert!(
                peak <= ceil + 1e-4,
                "Peak {peak} exceeded ceiling {ceil}"
            );
        }

        // Verify -14 LUFS calibrated RMS input settles near -14 LUFS.
        let target_rms = 10.0f32.powf((-14.0 + 0.691) / 20.0);
        let mut quiet = vec![target_rms; CHUNK_SAMPLES];
        let mut quiet_sq = 1e-6f32;
        let mut lufs = -60.0f32;
        for _ in 0..200 {
            lufs = apply_master_limiter_and_lufs(&mut quiet, &cfg, &mut quiet_sq);
        }
        assert!(
            (lufs - (-14.0)).abs() < 0.25,
            "Expected LUFS around -14.0, got {lufs}"
        );
    }

    #[test]
    fn lock_free_ringbuf_bulk_push_pop_and_underflow_zero_fill() {
        let mut ch = ChannelBuffer::new("test", "Test", AudioSourceKind::Microphone);
        let mut prod = ch.ring_prod.take().expect("ring producer");

        let input: Vec<f32> = (0..480).map(|i| (i as f32) * 0.001).collect();
        let pushed = prod.push_slice(&input);
        assert_eq!(pushed, 480);
        assert_eq!(ch.ring_cons.occupied_len(), 480);

        let mut chunk = vec![9.0f32; CHUNK_SAMPLES];
        let popped = ch.ring_cons.pop_slice(&mut chunk);
        assert_eq!(popped, 480);
        if popped < chunk.len() {
            chunk[popped..].fill(0.0);
        }
        assert!((chunk[479] - 0.479).abs() < 1e-6);
        assert_eq!(chunk[480], 0.0);
        assert_eq!(chunk[CHUNK_SAMPLES - 1], 0.0);
    }

    #[test]
    fn mic_loopback_records_transitions_to_playback_and_finishes() {
        let mut lb = MicLoopbackState::default();
        lb.start(2);
        let (rec, play, prog, _) = lb.status();
        assert!(rec && !play && prog == 0.0);
        assert!(!lb.wants_monitor_warmup());

        let chunk = vec![0.25f32; CHUNK_SAMPLES];
        for _ in 0..190 {
            lb.record_chunk(&chunk);
        }
        assert!(lb.wants_monitor_warmup());
        for _ in 0..10 {
            lb.record_chunk(&chunk);
        }
        let (rec2, play2, _, peak_db) = lb.status();
        assert!(!rec2 && play2);
        assert!(lb.wants_monitor_warmup());
        assert!(peak_db > -15.0);

        let mut mon = vec![0.0f32; CHUNK_SAMPLES];
        let mut ticks = 0;
        while lb.pop_playback_into(&mut mon) {
            ticks += 1;
            if ticks > 300 {
                break;
            }
        }
        assert_eq!(ticks, 200);
        let (rec3, play3, _, _) = lb.status();
        assert!(!rec3 && !play3);

        lb.start(2);
        assert!(lb.status().0);
        lb.abort_no_mic();
        assert_eq!(lb.status(), (false, false, 0.0, DB_FLOOR));
    }

    #[test]
    fn mic_loopback_default_starts_at_db_floor_and_idle() {
        let mut lb = MicLoopbackState::default();
        assert_eq!(lb.status(), (false, false, 0.0, DB_FLOOR));
        assert_eq!(lb.outcome(), MicLoopbackOutcome::Idle);

        // Silent recording finishes with CompletedSilent and DB_FLOOR peak.
        lb.start(2);
        let silence = vec![0.0f32; CHUNK_SAMPLES];
        for _ in 0..200 {
            lb.record_chunk(&silence);
        }
        let mut mon = vec![0.0f32; CHUNK_SAMPLES];
        while lb.pop_playback_into(&mut mon) {}
        assert_eq!(lb.status(), (false, false, 0.0, DB_FLOOR));
        assert_eq!(lb.outcome(), MicLoopbackOutcome::CompletedSilent);

        // Audible recording finishes with CompletedAudible and measured peak > -15 dB.
        lb.start(2);
        let tone = vec![0.25f32; CHUNK_SAMPLES];
        for _ in 0..200 {
            lb.record_chunk(&tone);
        }
        while lb.pop_playback_into(&mut mon) {}
        let (_, _, _, peak_db) = lb.status();
        assert!(peak_db > -15.0);
        assert_eq!(lb.outcome(), MicLoopbackOutcome::CompletedAudible);

        // abort_no_mic sets NoMicDetected and resets status to DB_FLOOR.
        lb.start(2);
        lb.abort_no_mic();
        assert_eq!(lb.status(), (false, false, 0.0, DB_FLOOR));
        assert_eq!(lb.outcome(), MicLoopbackOutcome::NoMicDetected);

        // stop() clears outcome back to Idle.
        lb.stop();
        assert_eq!(lb.outcome(), MicLoopbackOutcome::Idle);
    }
}
