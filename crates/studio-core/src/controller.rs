use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use arc_swap::ArcSwapOption;
pub use audio_engine::MicLoopbackOutcome;
use audio_engine::{
    list_audio_processes, AudioEngine, GlobalHotkeyListener, HotkeyEvent, TrackSink,
};
use capture_win::media::{
    load_image_rgba, render_gradient_rgba, render_text_rgba, VideoMediaSession,
};
use capture_win::webcam::{list_webcams, WebcamSession};
use capture_win::{list_capture_targets, CapturedFrame, LatestFrameSlot, WgcSession};
use compositor_gpu::{
    blend_transition_frames, composite_overlays_for_pass, detect_gpu, downscale_rgba,
    interpolate_layer_transform, probe_hardware_pipeline_summary, rgba_to_nv12_bt709,
    should_include_visibility, FitMode, GpuCompositor, GpuLayerInput, PassKind, SoftwareCompositor,
};
use core_types::{
    builtin_themes, default_scenes, AiSeoRequest, AiSeoResult, AudioChannelState, AudioDspConfig,
    AudioProcessInfo, CanvasPreset, CaptureTargetKind, ChatPlatform, ChatUiTheme,
    CustomOverlayPack, DeckAction, DeckButton, HealthAlert, HealthAlertKind, HighlightMarker,
    HotkeyConfig, InputPixelFormat, LayerFilter, LayerTransform, LayerVisibility, MasterBusConfig,
    ModuleDescriptor, OverlayCommand, PendingPermissionPrompt, PluginCatalogEntry, PluginInfo,
    PluginOverlayBatch, PluginUiItem, KansoTheme, RecordingConfig, RecordingStats,
    ReplayBufferConfig, ReplayBufferStats, Scene, SceneLayer, SourceKind, StreamCanvasTarget,
    StreamConfig, StreamOutputSize, StreamProtocol, StreamStats, StreamTarget, StudioProfile,
    StudioRuntimeContext, SystemCapabilities, TransitionConfig, TransitionKind, UnifiedChatMessage,
    WebcamDeviceInfo, DB_FLOOR,
};
use encoder_output::{
    auto_optimize, find_ffmpeg, probe_encoders, recommend_stream_profile_for_upload,
    remux_mkv_to_mp4, FfmpegRecorder, ReplayBufferSession, StreamSupervisor,
};
use parking_lot::{Mutex, RwLock};
use plugin_runtime::{load_kansotheme, PluginManager};
use kanso_modules::{
    builtin_overlay_presets, compile_to_overlay_batch, default_deck_buttons,
    default_user_templates_dir, delete_custom_html_template, detect_system_edge_or_chrome,
    duplicate_html_template, generate_pack_with_ai, generate_seo,
    generate_seo_offline_template, is_builtin_overlay_pack_id, list_available_html_templates,
    list_media_clips, load_ai_config, load_overlay_packs_merged, parse_model3_json,
    probe_asio_drivers, reset_html_template_to_default, resolve_bundled_templates_dir,
    save_ai_config, save_overlay_packs, seed_html_templates, synthesize_windows_tts_48k_stereo,
    AiByokConfig, AsioDriverInfo, AutoSceneSwitcherService, AutoSubtitleService,
    BrowserSourceConfig, BrowserSourceService, CastDeviceService, CastStats, ChatConnectorStatus,
    ClipExportMode, ClipExportRequest, ClipFileEntry, ClipJobStatus, ClipTrimmerService,
    CubismSdkProbeResult, ForegroundWindowInfo, GuestCollabService, GuestSlotStatus,
    HtmlOverlayTemplate, Live2dHybridService, LiveChatProService, Model3Summary, ModuleManager,
    OverlayTemplateServer, PngTuberConfig, PngTuberService, PngTuberState, SceneSwitchRule,
    SoundPad, SoundboardTtsService, StreamDeckService, SubtitleConfig, SubtitleCue,
    VirtualCamService, VirtualCamStats, VmcTrackingState, VrmConfig, VrmVtuberService,
    VtsHotkeyInfo, MAX_GUEST_SLOTS,
    ask_island_assistant, IslandAssistantReply, IslandChatEntry, IslandConfig, IslandNoteItem,
    IslandService, IslandTimerState, IslandToolAction, StudioContextSnapshot,
};
use tracing::{info, warn};

use crate::hardening::{
    crashes_dir, default_backup_path, export_diagnostic_bundle_with_alerts, export_studio_backup,
    import_studio_backup, SafeModeGuard,
};
use crate::updater::{check_for_updates, UpdateStatus};

fn open_folder_in_os(dir: impl AsRef<Path>) {
    let dir = dir.as_ref();
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer");
        cmd.arg(dir);
        core_types::hide_console_window(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

pub fn is_trusted_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(after_prefix) = trimmed.strip_prefix("https://github.com/hayoguyshehe/kanso-cast")
    else {
        return false;
    };
    let valid_boundary = after_prefix.is_empty() || after_prefix.starts_with('/');
    let safe_chars = !trimmed.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '"' | '\'' | '<' | '>' | '|' | '&' | ';' | '`')
    });
    valid_boundary && safe_chars
}

pub fn should_flag_source_frozen(is_streaming: bool, is_recording: bool, elapsed: Duration) -> bool {
    (is_streaming || is_recording) && elapsed >= Duration::from_secs(15)
}

fn spawn_os_url_open(url: &str) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("rundll32");
        cmd.args(["url.dll,FileProtocolHandler", url]);
        core_types::hide_console_window(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn open_url_in_os(url: &str) {
    if !url.starts_with("http://127.0.0.1:") {
        warn!("Blocked opening non-localhost URL: {url}");
        return;
    }
    spawn_os_url_open(url);
}

/// Downscaled RGBA8 frame ready for GPU texture upload into `egui::TextureHandle`.
#[derive(Clone)]
pub struct PreviewFrameBuffer {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub seq: u64,
}

struct RawFrameBuffer {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

struct ActiveTransition {
    started_at: Instant,
    prev_primary: Option<Arc<RawFrameBuffer>>,
    prev_portrait: Option<Arc<RawFrameBuffer>>,
    prev_layers: Vec<SceneLayer>,
}

struct ActiveRecording {
    primary: FfmpegRecorder,
    secondary_portrait: Option<FfmpegRecorder>,
}

pub struct StudioController {
    capabilities: RwLock<SystemCapabilities>,
    capture_targets: RwLock<Vec<CaptureTargetKind>>,
    selected_target: RwLock<Option<CaptureTargetKind>>,
    webcams: RwLock<Vec<WebcamDeviceInfo>>,
    webcam_sessions: Mutex<HashMap<usize, (WebcamSession, LatestFrameSlot)>>,
    media_sessions: Mutex<HashMap<String, (VideoMediaSession, LatestFrameSlot)>>,
    static_media_cache: Mutex<HashMap<String, Arc<CapturedFrame>>>,
    scenes: RwLock<Vec<Scene>>,
    active_scene_id: RwLock<String>,
    preview_scene_id: RwLock<String>,
    studio_mode: AtomicBool,
    transition: RwLock<TransitionConfig>,
    transition_state: Mutex<Option<ActiveTransition>>,
    last_raw_primary: ArcSwapOption<RawFrameBuffer>,
    last_raw_portrait: ArcSwapOption<RawFrameBuffer>,
    config: RwLock<RecordingConfig>,
    stream_config: RwLock<StreamConfig>,
    replay_config: RwLock<ReplayBufferConfig>,
    frame_slot: LatestFrameSlot,
    capture_session: Mutex<Option<WgcSession>>,
    audio_engine: Mutex<Option<AudioEngine>>,
    audio_processes: RwLock<Vec<AudioProcessInfo>>,
    channel_dsp: RwLock<HashMap<String, AudioDspConfig>>,
    hotkeys: RwLock<HotkeyConfig>,
    theme_name: RwLock<String>,
    custom_theme: RwLock<Option<KansoTheme>>,
    hotkey_listener: Mutex<Option<GlobalHotkeyListener>>,
    recorder: Mutex<Option<ActiveRecording>>,
    rec_audio_sinks: Mutex<Vec<TrackSink>>,
    streamer: Mutex<Option<StreamSupervisor>>,
    replay_session: Mutex<Option<ReplayBufferSession>>,
    replay_audio_sink: Mutex<Option<SyncSender<Vec<u8>>>>,
    last_stats: RwLock<RecordingStats>,
    last_stream_stats: RwLock<StreamStats>,
    last_replay_stats: RwLock<ReplayBufferStats>,
    plugin_manager: Mutex<PluginManager>,
    latest_overlays: RwLock<Vec<PluginOverlayBatch>>,
    latest_preview: ArcSwapOption<PreviewFrameBuffer>,
    latest_preview_portrait: ArcSwapOption<PreviewFrameBuffer>,
    latest_studio_preview: ArcSwapOption<PreviewFrameBuffer>,
    preview_seq: AtomicU64,
    portrait_seq: AtomicU64,
    studio_preview_seq: AtomicU64,
    shutdown_flag: Arc<AtomicBool>,
    loop_handle: Mutex<Option<JoinHandle<()>>>,
    safe_mode_guard: SafeModeGuard,
    safe_mode: AtomicBool,
    onboarding_completed: AtomicBool,
    update_status: RwLock<UpdateStatus>,
    module_manager: Mutex<ModuleManager>,
    module_feeds: RwLock<HashMap<(String, String), LatestFrameSlot>>,
    deck_service: Mutex<Option<StreamDeckService>>,
    cast_service: Mutex<Option<CastDeviceService>>,
    ai_config: RwLock<AiByokConfig>,
    ai_seo_last: RwLock<Option<AiSeoResult>>,
    overlay_packs: RwLock<Vec<CustomOverlayPack>>,
    active_overlay_pack_id: RwLock<Option<String>>,
    overlay_template_server: Mutex<Option<OverlayTemplateServer>>,
    chat_service: Mutex<Option<LiveChatProService>>,
    subtitle_service: Mutex<Option<AutoSubtitleService>>,
    pngtuber_service: Mutex<Option<PngTuberService>>,
    vrm_service: Mutex<Option<VrmVtuberService>>,
    live2d_service: Mutex<Option<Live2dHybridService>>,
    clip_trimmer_service: Mutex<Option<ClipTrimmerService>>,
    soundboard_service: Mutex<Option<SoundboardTtsService>>,
    auto_switcher_service: Mutex<Option<AutoSceneSwitcherService>>,
    virtual_cam_service: Mutex<Option<VirtualCamService>>,
    browser_source_service: Mutex<Option<BrowserSourceService>>,
    guest_collab_service: Mutex<Option<GuestCollabService>>,
    island_service: Mutex<Option<IslandService>>,
    chat_overlay_visible: AtomicBool,
    undo_stack: Mutex<Vec<Vec<Scene>>>,
    redo_stack: Mutex<Vec<Vec<Scene>>>,
    master_bus: RwLock<MasterBusConfig>,
    privacy_shield_active: AtomicBool,
    health_alerts: RwLock<Vec<HealthAlert>>,
    highlight_markers: RwLock<Vec<HighlightMarker>>,
    last_snapshot_path: RwLock<Option<PathBuf>>,
    last_session_recap: RwLock<Option<SessionRecap>>,
    started_at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterScenePackKind {
    GamingPc,
    MobileGamingCast,
    JustChattingPodcast,
    VtuberPngTuber,
}

#[derive(Debug, Clone, Default)]
pub struct PreFlightReport {
    pub has_capture_source: bool,
    pub has_enabled_stream_target: bool,
    pub has_stream_key: bool,
    pub mic_ready: bool,
    pub mic_muted: bool,
    pub rnnoise_enabled: bool,
    pub echo_risk: bool,
    pub network_reachable: bool,
    pub network_rtt_ms: Option<u32>,
    pub estimated_upload_kbps: Option<u32>,
    pub recommended_bitrate_kbps: u32,
    pub recommended_size: StreamOutputSize,
    pub recommendation_label: String,
}

#[derive(Debug, Clone)]
pub struct SessionRecap {
    pub mode: String,
    pub duration_secs: f64,
    pub frames_total: u64,
    pub frames_dropped: u64,
    pub drop_pct: f32,
    pub final_bitrate_kbps: u32,
    pub final_resolution: String,
    pub output_path: Option<String>,
    pub highlight_count: usize,
}

impl StudioController {
    pub fn initialize() -> Arc<Self> {
        let safe_mode_guard = SafeModeGuard::check_and_arm();
        let initial_safe_mode = safe_mode_guard.is_safe_mode();

        let default_output_dir = dirs::video_dir()
            .unwrap_or_else(|| PathBuf::from(r"C:\Users\USER\Videos"))
            .join("KansoCast")
            .to_string_lossy()
            .into_owned();

        let capabilities = scan_capabilities(default_output_dir);
        let mut initial_config = capabilities.recommended_config.clone();
        let mut scenes = default_scenes();
        let mut active_scene_id = scenes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "gaming-main".to_string());
        let mut transition = TransitionConfig::default();
        let mut stream_config = StreamConfig::default();
        let mut replay_config = ReplayBufferConfig::default();
        let mut channel_dsp = HashMap::new();
        let mut hotkeys = HotkeyConfig::default();
        let mut theme_name = "Sakura Pastel (Anime)".to_string();
        let mut onboarding_completed = false;
        let mut saved_modules: Vec<String> = Vec::new();
        let mut master_bus = MasterBusConfig::default();

        if let Some(saved) = load_profile_from_disk() {
            if !saved.scenes.is_empty() {
                scenes = saved.scenes;
                if scenes.iter().any(|s| s.id == saved.active_scene_id) {
                    active_scene_id = saved.active_scene_id;
                } else {
                    active_scene_id = scenes[0].id.clone();
                }
            }
            transition = saved.transition;
            initial_config = saved.config;
            stream_config = saved.stream;
            replay_config = saved.replay;
            channel_dsp = saved.channel_dsp;
            hotkeys = saved.hotkeys;
            if !saved.theme_name.trim().is_empty() && saved.theme_name != "Kanso Cyber" {
                // Old default neon theme is migrated to the new pastel default.
                theme_name = saved.theme_name;
            }
            onboarding_completed = saved.onboarding_completed;
            saved_modules = saved.installed_modules;
            master_bus = saved.master_bus;
            if initial_config.output_dir.trim().is_empty() {
                initial_config.output_dir = capabilities.recommended_config.output_dir.clone();
            }
            if !capabilities.available_encoders.contains(&initial_config.encoder) {
                initial_config.encoder = capabilities.recommended_config.encoder;
            }
            info!("Loaded saved KansoCast profile from {:?}", profile_file_path());
        }

        let audio_engine = match AudioEngine::start() {
            Ok(engine) => {
                for (ch_id, dsp) in &channel_dsp {
                    engine.set_channel_dsp(ch_id, dsp.clone());
                }
                engine.set_master_bus(master_bus.clone());
                Some(engine)
            }
            Err(err) => {
                warn!("AudioEngine startup error (continuing without audio): {err}");
                None
            }
        };
        let hotkey_listener = Some(GlobalHotkeyListener::start(hotkeys.clone()));
        let audio_processes = list_audio_processes();

        let targets = list_capture_targets();
        let initial_target = targets
            .iter()
            .find(|t| matches!(t, CaptureTargetKind::Monitor { is_primary: true, .. }))
            .cloned()
            .or_else(|| targets.first().cloned());

        let webcams = list_webcams();
        info!("Detected {} webcam(s): {:?}", webcams.len(), webcams);

        let frame_slot = LatestFrameSlot::new();
        let mut initial_session = None;
        if let Some(ref target) = initial_target {
            match WgcSession::start(
                target,
                frame_slot.clone(),
                initial_config.capture_cursor,
                initial_config.draw_border,
            ) {
                Ok(session) => initial_session = Some(session),
                Err(err) => warn!("Failed to start initial WGC session: {err}"),
            }
        }

        let plugins_dir = PluginManager::resolve_plugins_dir();
        let plugin_manager = PluginManager::load_from_dir(plugins_dir);

        let mut module_manager = ModuleManager::open_default();
        if !saved_modules.is_empty() {
            module_manager.sync_from_list(&saved_modules);
        }
        let ai_cfg_path = module_manager.module_dir("mod.ai-seo").join("config.json");
        let ai_config = if module_manager.is_installed("mod.ai-seo") {
            load_ai_config(&ai_cfg_path)
        } else {
            AiByokConfig::default()
        };

        let preview_scene_id = scenes
            .get(1)
            .or_else(|| scenes.first())
            .map(|s| s.id.clone())
            .unwrap_or_else(|| active_scene_id.clone());

        let ctrl = Arc::new(Self {
            capabilities: RwLock::new(capabilities),
            capture_targets: RwLock::new(targets),
            selected_target: RwLock::new(if initial_session.is_some() {
                initial_target
            } else {
                None
            }),
            webcams: RwLock::new(webcams),
            webcam_sessions: Mutex::new(HashMap::new()),
            media_sessions: Mutex::new(HashMap::new()),
            static_media_cache: Mutex::new(HashMap::new()),
            scenes: RwLock::new(scenes),
            active_scene_id: RwLock::new(active_scene_id),
            preview_scene_id: RwLock::new(preview_scene_id),
            studio_mode: AtomicBool::new(false),
            transition: RwLock::new(transition),
            transition_state: Mutex::new(None),
            last_raw_primary: ArcSwapOption::empty(),
            last_raw_portrait: ArcSwapOption::empty(),
            config: RwLock::new(initial_config),
            stream_config: RwLock::new(stream_config),
            replay_config: RwLock::new(replay_config),
            frame_slot,
            capture_session: Mutex::new(initial_session),
            audio_engine: Mutex::new(audio_engine),
            audio_processes: RwLock::new(audio_processes),
            channel_dsp: RwLock::new(channel_dsp),
            hotkeys: RwLock::new(hotkeys),
            theme_name: RwLock::new(theme_name),
            custom_theme: RwLock::new(None),
            hotkey_listener: Mutex::new(hotkey_listener),
            recorder: Mutex::new(None),
            rec_audio_sinks: Mutex::new(Vec::new()),
            streamer: Mutex::new(None),
            replay_session: Mutex::new(None),
            replay_audio_sink: Mutex::new(None),
            last_stats: RwLock::new(RecordingStats::default()),
            last_stream_stats: RwLock::new(StreamStats::default()),
            last_replay_stats: RwLock::new(ReplayBufferStats::default()),
            plugin_manager: Mutex::new(plugin_manager),
            latest_overlays: RwLock::new(Vec::new()),
            latest_preview: ArcSwapOption::empty(),
            latest_preview_portrait: ArcSwapOption::empty(),
            latest_studio_preview: ArcSwapOption::empty(),
            preview_seq: AtomicU64::new(0),
            portrait_seq: AtomicU64::new(0),
            studio_preview_seq: AtomicU64::new(0),
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            loop_handle: Mutex::new(None),
            safe_mode_guard,
            safe_mode: AtomicBool::new(initial_safe_mode),
            onboarding_completed: AtomicBool::new(onboarding_completed),
            update_status: RwLock::new(UpdateStatus::Idle),
            module_manager: Mutex::new(module_manager),
            module_feeds: RwLock::new(HashMap::new()),
            deck_service: Mutex::new(None),
            cast_service: Mutex::new(None),
            ai_config: RwLock::new(ai_config),
            ai_seo_last: RwLock::new(None),
            overlay_packs: RwLock::new(load_overlay_packs_merged(&overlay_packs_file_path())),
            active_overlay_pack_id: RwLock::new(None),
            overlay_template_server: Mutex::new(None),
            chat_service: Mutex::new(None),
            subtitle_service: Mutex::new(None),
            pngtuber_service: Mutex::new(None),
            vrm_service: Mutex::new(None),
            live2d_service: Mutex::new(None),
            clip_trimmer_service: Mutex::new(None),
            soundboard_service: Mutex::new(None),
            auto_switcher_service: Mutex::new(None),
            virtual_cam_service: Mutex::new(None),
            browser_source_service: Mutex::new(None),
            guest_collab_service: Mutex::new(None),
            island_service: Mutex::new(None),
            chat_overlay_visible: AtomicBool::new(true),
            undo_stack: Mutex::new(Vec::new()),
            redo_stack: Mutex::new(Vec::new()),
            master_bus: RwLock::new(master_bus),
            privacy_shield_active: AtomicBool::new(false),
            health_alerts: RwLock::new(Vec::new()),
            highlight_markers: RwLock::new(Vec::new()),
            last_snapshot_path: RwLock::new(None),
            last_session_recap: RwLock::new(None),
            started_at: Instant::now(),
        });

        // Only lazily initialize modules that the user explicitly installed (zero-bloat invariant).
        ctrl.activate_installed_modules_on_boot();
        ctrl.sync_webcam_sessions();
        ctrl.sync_media_sessions();
        ctrl
    }

    pub fn start_background_loop(self: &Arc<Self>, on_repaint: Arc<dyn Fn() + Send + Sync>) {
        let mut guard = self.loop_handle.lock();
        if guard.is_some() {
            return;
        }
        let ctrl = self.clone();
        if let Ok(handle) = thread::Builder::new()
            .name("kanso-frame-clock".to_string())
            .spawn(move || run_frame_clock(ctrl, on_repaint))
        {
            *guard = Some(handle);
        }
    }

    pub fn capabilities(&self) -> SystemCapabilities {
        self.capabilities.read().clone()
    }

    pub fn capture_targets(&self) -> Vec<CaptureTargetKind> {
        self.capture_targets.read().clone()
    }

    pub fn selected_target(&self) -> Option<CaptureTargetKind> {
        self.selected_target.read().clone()
    }

    pub fn webcams(&self) -> Vec<WebcamDeviceInfo> {
        self.webcams.read().clone()
    }

    pub fn refresh_webcams(&self) {
        *self.webcams.write() = list_webcams();
    }

    pub fn scenes(&self) -> Vec<Scene> {
        self.scenes.read().clone()
    }

    pub fn active_scene_id(&self) -> String {
        self.active_scene_id.read().clone()
    }

    pub fn transition_config(&self) -> TransitionConfig {
        self.transition.read().clone()
    }

    pub fn config(&self) -> RecordingConfig {
        self.config.read().clone()
    }

    pub fn audio_channels(&self) -> Vec<AudioChannelState> {
        self.audio_engine
            .lock()
            .as_ref()
            .map(AudioEngine::channels)
            .unwrap_or_default()
    }

    pub fn recording_stats(&self) -> RecordingStats {
        let captured = self.frame_slot.frames_captured();
        let fps = self.config.read().fps as f32;
        if let Some(ref rec) = *self.recorder.lock() {
            let mut stats = rec.primary.stats(captured, fps);
            if let Some(ref sec) = rec.secondary_portrait {
                let sec_stats = sec.stats(captured, fps);
                stats.output_bytes += sec_stats.output_bytes;
                stats.frames_dropped += sec_stats.frames_dropped;
                stats.encoder_label = format!("Dual {} (16:9 + 9:16)", stats.encoder_label);
            }
            return stats;
        }
        let mut stats = self.last_stats.read().clone();
        stats.frames_captured = captured;
        stats
    }

    pub fn latest_preview(&self) -> Option<Arc<PreviewFrameBuffer>> {
        self.latest_preview.load_full()
    }

    pub fn latest_preview_portrait(&self) -> Option<Arc<PreviewFrameBuffer>> {
        self.latest_preview_portrait.load_full()
    }

    pub fn is_studio_mode(&self) -> bool {
        self.studio_mode.load(Ordering::Relaxed)
    }

    pub fn set_studio_mode(&self, enabled: bool) {
        self.studio_mode.store(enabled, Ordering::SeqCst);
        self.sync_webcam_sessions();
        self.sync_media_sessions();
    }

    pub fn preview_scene_id(&self) -> String {
        self.preview_scene_id.read().clone()
    }

    pub fn set_preview_scene(&self, scene_id: &str) {
        if self.scenes.read().iter().any(|s| s.id == scene_id) {
            *self.preview_scene_id.write() = scene_id.to_string();
            self.sync_webcam_sessions();
            self.sync_media_sessions();
        }
    }

    pub fn transition_preview_to_program(&self) {
        let preview_id = self.preview_scene_id.read().clone();
        self.set_active_scene(&preview_id);
    }

    pub fn latest_studio_preview(&self) -> Option<Arc<PreviewFrameBuffer>> {
        self.latest_studio_preview.load_full()
    }

    pub fn latest_overlays(&self) -> Vec<PluginOverlayBatch> {
        self.latest_overlays.read().clone()
    }

    pub fn runtime_context(&self) -> StudioRuntimeContext {
        let cfg = self.config.read().clone();
        let stats = self.recording_stats();
        let channels = self.audio_channels();
        let active_scene_id = self.active_scene_id.read().clone();
        let active_scene = self
            .scenes
            .read()
            .iter()
            .find(|s| s.id == active_scene_id)
            .map(|s| s.name.clone())
            .unwrap_or(active_scene_id);

        let desktop_peak_db = channels
            .iter()
            .find(|c| c.id == "desktop")
            .map(|c| if c.muted { DB_FLOOR } else { c.peak_db })
            .unwrap_or(DB_FLOOR);
        let mic_peak_db = channels
            .iter()
            .find(|c| c.id == "mic")
            .map(|c| if c.muted { DB_FLOOR } else { c.peak_db })
            .unwrap_or(DB_FLOOR);

        let canvas_mode = match cfg.canvas_mode {
            CanvasPreset::Landscape1080p => "16:9 1080p",
            CanvasPreset::Landscape720p => "16:9 720p",
            CanvasPreset::Portrait1080p => "9:16 Portrait",
            CanvasPreset::DualPreview => "Dual 16:9 + 9:16",
        }
        .to_string();

        let s_stats = self.stream_stats();
        let r_stats = self.replay_stats();

        StudioRuntimeContext {
            is_recording: stats.is_recording,
            elapsed_secs: if stats.is_recording {
                stats.elapsed_secs
            } else {
                s_stats.elapsed_secs
            },
            fps: if stats.is_recording {
                stats.current_fps
            } else if s_stats.is_streaming && s_stats.current_fps > 0.1 {
                s_stats.current_fps
            } else {
                cfg.fps as f32
            },
            encoder_label: cfg.encoder.display_name().to_string(),
            canvas_mode,
            active_scene,
            desktop_peak_db,
            mic_peak_db,
            frames_encoded: stats.frames_encoded,
            frames_dropped: stats.frames_dropped,
            is_streaming: s_stats.is_streaming,
            replay_active: r_stats.is_running,
            stream_dropped_frames: s_stats.frames_dropped,
        }
    }

    pub fn build_profile_snapshot(&self) -> StudioProfile {
        StudioProfile {
            version: 3,
            scenes: self.scenes.read().clone(),
            active_scene_id: self.active_scene_id.read().clone(),
            transition: self.transition.read().clone(),
            config: self.config.read().clone(),
            stream: self.stream_config.read().clone(),
            replay: self.replay_config.read().clone(),
            channel_dsp: self.channel_dsp.read().clone(),
            hotkeys: self.hotkeys.read().clone(),
            theme_name: self.theme_name.read().clone(),
            onboarding_completed: self.onboarding_completed.load(Ordering::Relaxed),
            installed_modules: self.module_manager.lock().installed_ids(),
            master_bus: self.master_bus.read().clone(),
        }
    }

    pub fn apply_profile_snapshot(&self, saved: StudioProfile) {
        if !saved.scenes.is_empty() {
            let active_valid = saved.scenes.iter().any(|s| s.id == saved.active_scene_id);
            let next_active = if active_valid {
                saved.active_scene_id
            } else {
                saved.scenes[0].id.clone()
            };
            let next_preview = saved
                .scenes
                .iter()
                .find(|s| s.id != next_active)
                .map(|s| s.id.clone())
                .unwrap_or_else(|| next_active.clone());
            *self.scenes.write() = saved.scenes;
            *self.active_scene_id.write() = next_active;
            *self.preview_scene_id.write() = next_preview;
        }
        *self.transition.write() = saved.transition;
        *self.config.write() = saved.config;
        *self.stream_config.write() = saved.stream;
        *self.replay_config.write() = saved.replay;
        *self.hotkeys.write() = saved.hotkeys;
        if !saved.theme_name.trim().is_empty() {
            *self.theme_name.write() = saved.theme_name;
        }
        *self.master_bus.write() = saved.master_bus.clone();
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.set_master_bus(saved.master_bus);
            for (ch_id, dsp) in &saved.channel_dsp {
                ae.set_channel_dsp(ch_id, dsp.clone());
            }
        }
        *self.channel_dsp.write() = saved.channel_dsp;
        self.sync_webcam_sessions();
        self.sync_media_sessions();
    }

    pub fn save_profile(&self) {
        let mut profile = self.build_profile_snapshot();
        crate::secrets::protect_profile_secrets(&mut profile);
        let path = profile_file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&profile) {
            let _ = fs::write(path, json);
        }
    }

    pub fn list_named_profiles(&self) -> Vec<String> {
        list_named_profiles_in(&profiles_dir())
    }

    pub fn list_named_profiles_in(&self, dir: &Path) -> Vec<String> {
        list_named_profiles_in(dir)
    }

    pub fn save_named_profile(&self, name: &str) -> Result<PathBuf> {
        self.save_named_profile_in(&profiles_dir(), name)
    }

    pub fn save_named_profile_in(&self, dir: &Path, name: &str) -> Result<PathBuf> {
        let slug = sanitize_profile_name(name)?;
        fs::create_dir_all(dir)?;
        let target = dir.join(format!("{slug}.json"));
        let mut profile = self.build_profile_snapshot();
        crate::secrets::protect_profile_secrets(&mut profile);
        let json = serde_json::to_string_pretty(&profile)?;
        fs::write(&target, json)?;
        Ok(target)
    }

    pub fn load_named_profile(&self, name: &str) -> Result<()> {
        self.load_named_profile_in(&profiles_dir(), name)
    }

    pub fn load_named_profile_in(&self, dir: &Path, name: &str) -> Result<()> {
        let slug = sanitize_profile_name(name)?;
        let target = dir.join(format!("{slug}.json"));
        let raw = fs::read_to_string(&target)
            .with_context(|| format!("Named profile '{slug}' not found at {:?}", target))?;
        let mut profile = serde_json::from_str::<StudioProfile>(&raw)?;
        crate::secrets::unprotect_profile_secrets(&mut profile);
        self.push_undo_snapshot();
        self.apply_profile_snapshot(profile);
        self.save_profile();
        Ok(())
    }

    pub fn delete_named_profile(&self, name: &str) -> Result<()> {
        self.delete_named_profile_in(&profiles_dir(), name)
    }

    pub fn delete_named_profile_in(&self, dir: &Path, name: &str) -> Result<()> {
        let slug = sanitize_profile_name(name)?;
        let target = dir.join(format!("{slug}.json"));
        if target.exists() {
            fs::remove_file(target)?;
        }
        Ok(())
    }

    pub fn refresh_targets(&self) {
        let targets = list_capture_targets();
        *self.capture_targets.write() = targets;
    }

    pub fn select_target(&self, target: CaptureTargetKind) -> Result<()> {
        let (cursor, border) = {
            let cfg = self.config.read();
            (cfg.capture_cursor, cfg.draw_border)
        };

        {
            let mut session = self.capture_session.lock();
            if let Some(old) = session.take() {
                old.stop();
            }
        }

        let new_session = WgcSession::start(&target, self.frame_slot.clone(), cursor, border)?;
        *self.capture_session.lock() = Some(new_session);
        *self.selected_target.write() = Some(target);
        Ok(())
    }

    pub fn stop_capture(&self) {
        if let Some(old) = self.capture_session.lock().take() {
            old.stop();
        }
        *self.selected_target.write() = None;
    }

    pub fn set_active_scene(&self, scene_id: &str) {
        let exists = self.scenes.read().iter().any(|s| s.id == scene_id);
        if !exists {
            return;
        }
        let changed = *self.active_scene_id.read() != scene_id;
        if changed {
            let trans = self.transition.read().clone();
            if trans.kind != TransitionKind::Cut && trans.duration_ms > 0 {
                let prev_primary = self.last_raw_primary.load_full();
                let prev_portrait = self.last_raw_portrait.load_full();
                let old_id = self.active_scene_id.read().clone();
                let prev_layers = self
                    .scenes
                    .read()
                    .iter()
                    .find(|s| s.id == old_id)
                    .map(|s| s.layers.iter().filter(|l| l.enabled).cloned().collect())
                    .unwrap_or_default();
                *self.transition_state.lock() = Some(ActiveTransition {
                    started_at: Instant::now(),
                    prev_primary,
                    prev_portrait,
                    prev_layers,
                });
            }
            *self.active_scene_id.write() = scene_id.to_string();
            self.sync_webcam_sessions();
            self.sync_media_sessions();
            self.save_profile();
        }
    }

    pub fn add_scene(&self, name: &str) -> Scene {
        self.push_undo_snapshot();
        let clean_name = if name.trim().is_empty() {
            format!("Adegan {}", self.scenes.read().len() + 1)
        } else {
            name.trim().to_string()
        };
        let id = format!("scene-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let scene = Scene {
            id: id.clone(),
            name: clean_name,
            layers: vec![SceneLayer {
                id: format!("layer-bg-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]),
                name: "Latar Gradasi".to_string(),
                source_kind: SourceKind::ColorBackdrop {
                    color_a: [15, 23, 42, 255],
                    color_b: [49, 46, 129, 255],
                },
                enabled: true,
                visibility: LayerVisibility::Both,
                landscape: LayerTransform::full_canvas(),
                portrait: LayerTransform::full_canvas(),
                filter: LayerFilter::default(),
            }],
        };
        self.scenes.write().push(scene.clone());
        self.save_profile();
        scene
    }

    pub fn rename_scene(&self, scene_id: &str, next_name: &str) -> bool {
        let trimmed = next_name.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.push_undo_snapshot();
        let mut updated = false;
        if let Some(scene) = self.scenes.write().iter_mut().find(|s| s.id == scene_id) {
            scene.name = trimmed.to_string();
            updated = true;
        }
        if updated {
            self.save_profile();
        }
        updated
    }

    pub fn duplicate_scene(&self, scene_id: &str) -> Result<Scene> {
        self.push_undo_snapshot();
        let mut scenes = self.scenes.write();
        let idx = scenes
            .iter()
            .position(|s| s.id == scene_id)
            .ok_or_else(|| anyhow!("Scene '{scene_id}' not found"))?;
        let mut cloned = scenes[idx].clone();
        cloned.id = format!("scene-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        cloned.name = format!("{} (Salinan)", cloned.name);
        for layer in &mut cloned.layers {
            layer.id = format!("layer-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        }
        scenes.insert(idx + 1, cloned.clone());
        drop(scenes);
        self.save_profile();
        Ok(cloned)
    }

    pub fn remove_scene(&self, scene_id: &str) -> Result<()> {
        {
            let scenes = self.scenes.read();
            if scenes.len() <= 1 {
                anyhow::bail!("Minimal harus ada 1 adegan aktif");
            }
            if !scenes.iter().any(|s| s.id == scene_id) {
                anyhow::bail!("Scene '{scene_id}' not found");
            }
        }
        self.push_undo_snapshot();
        let remaining_first = {
            let mut scenes = self.scenes.write();
            scenes.retain(|s| s.id != scene_id);
            scenes[0].id.clone()
        };
        if *self.active_scene_id.read() == scene_id {
            *self.active_scene_id.write() = remaining_first.clone();
        }
        if *self.preview_scene_id.read() == scene_id {
            *self.preview_scene_id.write() = remaining_first;
        }
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
        Ok(())
    }

    pub fn reorder_scene(&self, scene_id: &str, delta: isize) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(idx) = scenes.iter().position(|s| s.id == scene_id) {
                let target =
                    (idx as isize + delta).clamp(0, scenes.len() as isize - 1) as usize;
                if target != idx {
                    let item = scenes.remove(idx);
                    scenes.insert(target, item);
                }
            }
        }
        self.save_profile();
    }

    pub fn set_transition_config(&self, next: TransitionConfig) {
        *self.transition.write() = next;
        self.save_profile();
    }

    pub fn push_undo_snapshot(&self) {
        let snap = self.scenes.read().clone();
        let mut undo = self.undo_stack.lock();
        if undo.len() >= 30 {
            undo.remove(0);
        }
        undo.push(snap);
        self.redo_stack.lock().clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.lock().is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.lock().is_empty()
    }

    fn ensure_valid_scene_ids(&self) {
        let scenes = self.scenes.read();
        let Some(first_id) = scenes.first().map(|s| s.id.clone()) else {
            return;
        };
        {
            let mut act = self.active_scene_id.write();
            if !scenes.iter().any(|s| s.id == *act) {
                *act = first_id.clone();
            }
        }
        {
            let mut prv = self.preview_scene_id.write();
            if !scenes.iter().any(|s| s.id == *prv) {
                *prv = first_id;
            }
        }
    }

    pub fn undo(&self) -> bool {
        let Some(prev) = self.undo_stack.lock().pop() else {
            return false;
        };
        let curr = self.scenes.read().clone();
        self.redo_stack.lock().push(curr);
        *self.scenes.write() = prev;
        self.ensure_valid_scene_ids();
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
        true
    }

    pub fn redo(&self) -> bool {
        let Some(next) = self.redo_stack.lock().pop() else {
            return false;
        };
        let curr = self.scenes.read().clone();
        self.undo_stack.lock().push(curr);
        *self.scenes.write() = next;
        self.ensure_valid_scene_ids();
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
        true
    }

    pub fn master_bus(&self) -> MasterBusConfig {
        self.master_bus.read().clone()
    }

    pub fn set_master_bus(&self, cfg: MasterBusConfig) {
        *self.master_bus.write() = cfg.clone();
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.set_master_bus(cfg);
        }
        self.save_profile();
    }

    pub fn master_lufs(&self) -> f32 {
        self.audio_engine
            .lock()
            .as_ref()
            .map(AudioEngine::master_lufs)
            .unwrap_or(DB_FLOOR)
    }

    pub fn is_privacy_shield_active(&self) -> bool {
        self.privacy_shield_active.load(Ordering::Relaxed)
    }

    pub fn toggle_privacy_shield(&self) -> bool {
        let next = !self.privacy_shield_active.load(Ordering::Relaxed);
        self.privacy_shield_active.store(next, Ordering::Relaxed);
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.set_privacy_mute(next);
        }
        next
    }

    pub fn health_alerts(&self) -> Vec<HealthAlert> {
        self.health_alerts.read().clone()
    }

    pub fn highlight_markers(&self) -> Vec<HighlightMarker> {
        self.highlight_markers.read().clone()
    }

    pub fn drop_highlight_marker(&self, label: &str) -> HighlightMarker {
        let rec_s = self.recording_stats();
        let st_s = self.stream_stats();
        let elapsed = if rec_s.is_recording {
            rec_s.elapsed_secs
        } else if st_s.is_streaming {
            st_s.elapsed_secs
        } else {
            0.0
        };
        let marker = HighlightMarker {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp_secs: elapsed.max(0.0).round() as u64,
            label: if label.trim().is_empty() {
                "Highlight".to_string()
            } else {
                label.trim().to_string()
            },
            created_at: chrono::Local::now().format("%H:%M:%S").to_string(),
        };
        let mut list = self.highlight_markers.write();
        if list.len() >= 200 {
            list.remove(0);
        }
        list.push(marker.clone());
        marker
    }

    pub fn clear_highlight_markers(&self) {
        self.highlight_markers.write().clear();
    }

    pub fn take_program_snapshot(&self) -> Result<PathBuf> {
        let raw = self
            .last_raw_primary
            .load_full()
            .ok_or_else(|| anyhow!("No composited program frame available yet"))?;
        let out_dir = PathBuf::from(&self.config.read().output_dir).join("Snapshots");
        fs::create_dir_all(&out_dir)?;
        let ts = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let path = out_dir.join(format!("KansoShot_{ts}.png"));
        let img = image::RgbaImage::from_raw(raw.width, raw.height, raw.rgba.clone())
            .ok_or_else(|| anyhow!("Program snapshot dimensions invalid"))?;
        img.save(&path)?;
        *self.last_snapshot_path.write() = Some(path.clone());
        Ok(path)
    }

    pub fn last_snapshot_path(&self) -> Option<PathBuf> {
        self.last_snapshot_path.read().clone()
    }

    pub fn set_canvas_mode(&self, preset: CanvasPreset) -> Result<()> {
        if self.recorder.lock().is_some() {
            anyhow::bail!("Stop active recording before changing canvas layout");
        }
        let (w, h) = preset.dimensions();
        {
            let mut cfg = self.config.write();
            cfg.canvas_mode = preset;
            cfg.width = w;
            cfg.height = h;
        }
        self.save_profile();
        Ok(())
    }

    pub fn add_layer(&self, scene_id: &str, layer: SceneLayer) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                scene.layers.push(layer);
            }
        }
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
    }

    pub fn remove_layer(&self, scene_id: &str, layer_id: &str) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                scene.layers.retain(|l| l.id != layer_id);
            }
        }
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
    }

    pub fn move_layer(&self, scene_id: &str, layer_id: &str, delta: isize) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                if let Some(idx) = scene.layers.iter().position(|l| l.id == layer_id) {
                    let target = (idx as isize + delta).clamp(0, scene.layers.len() as isize - 1)
                        as usize;
                    if target != idx {
                        let item = scene.layers.remove(idx);
                        scene.layers.insert(target, item);
                    }
                }
            }
        }
        self.save_profile();
    }

    pub fn toggle_layer_enabled(&self, scene_id: &str, layer_id: &str) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id) {
                    layer.enabled = !layer.enabled;
                }
            }
        }
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
    }

    pub fn set_layer_visibility(
        &self,
        scene_id: &str,
        layer_id: &str,
        visibility: LayerVisibility,
    ) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id) {
                    layer.visibility = visibility;
                }
            }
        }
        self.save_profile();
    }

    pub fn begin_layer_transform_edit(&self) {
        self.push_undo_snapshot();
    }

    pub fn commit_layer_transform_edit(&self) {
        self.save_profile();
    }

    pub fn update_layer_transform(
        &self,
        scene_id: &str,
        layer_id: &str,
        is_portrait: bool,
        transform: LayerTransform,
    ) {
        let mut scenes = self.scenes.write();
        if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
            if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id) {
                *layer.transform_for_mut(is_portrait) = transform;
            }
        }
    }

    pub fn update_layer_filter(&self, scene_id: &str, layer_id: &str, filter: LayerFilter) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id) {
                    layer.filter = filter;
                }
            }
        }
        self.save_profile();
    }

    pub fn update_layer_source(
        &self,
        scene_id: &str,
        layer_id: &str,
        source_kind: SourceKind,
        name: Option<String>,
    ) {
        self.push_undo_snapshot();
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                if let Some(layer) = scene.layers.iter_mut().find(|l| l.id == layer_id) {
                    layer.source_kind = source_kind;
                    if let Some(n) = name {
                        layer.name = n;
                    }
                }
            }
        }
        self.sync_webcam_sessions();
        self.sync_media_sessions();
        self.save_profile();
    }

    pub fn set_audio_channel(&self, id: &str, volume: f32, muted: bool) {
        if let Some(ref engine) = *self.audio_engine.lock() {
            engine.set_channel(id, volume, muted);
        }
    }

    pub fn audio_processes(&self) -> Vec<AudioProcessInfo> {
        self.audio_processes.read().clone()
    }

    pub fn refresh_audio_processes(&self) {
        *self.audio_processes.write() = list_audio_processes();
    }

    pub fn add_app_audio_channel(&self, pid: u32, process_name: String) -> Result<String> {
        let guard = self.audio_engine.lock();
        let ae = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Audio engine is unavailable"))?;
        ae.add_process_channel(pid, process_name)
    }

    pub fn remove_app_audio_channel(&self, id: &str) {
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.remove_process_channel(id);
        }
        self.channel_dsp.write().remove(id);
        self.save_profile();
    }

    pub fn set_channel_dsp(&self, id: &str, dsp: AudioDspConfig) {
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.set_channel_dsp(id, dsp.clone());
        }
        self.channel_dsp.write().insert(id.to_string(), dsp);
        self.save_profile();
    }

    pub fn hotkeys(&self) -> HotkeyConfig {
        self.hotkeys.read().clone()
    }

    pub fn update_hotkeys(&self, next: HotkeyConfig) {
        *self.hotkeys.write() = next.clone();
        if let Some(ref listener) = *self.hotkey_listener.lock() {
            listener.update_config(next);
        }
        self.save_profile();
    }

    pub fn update_recording_config(&self, next: RecordingConfig) -> Result<()> {
        if self.recorder.lock().is_some() {
            anyhow::bail!("Cannot update output settings while recording is active");
        }
        *self.config.write() = next;
        self.save_profile();
        Ok(())
    }

    pub fn run_auto_optimizer(&self) -> SystemCapabilities {
        let output_dir = self.config.read().output_dir.clone();
        let caps = scan_capabilities(output_dir);
        *self.capabilities.write() = caps.clone();
        caps
    }

    pub fn apply_recommended_config(&self) -> Result<()> {
        let rec = self.capabilities.read().recommended_config.clone();
        self.update_recording_config(rec)
    }

    pub fn start_recording(&self) -> Result<()> {
        if self.recorder.lock().is_some() {
            return Ok(());
        }

        let ffmpeg = self
            .capabilities
            .read()
            .ffmpeg_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("FFmpeg binary not found on system"))?;

        let cfg = self.config.read().clone();
        let pix_fmt = self.session_pixel_format();
        let rec_tracks: Vec<usize> = if cfg.audio_tracks.is_empty() {
            vec![0]
        } else {
            cfg.audio_tracks.iter().map(|&t| t.min(5)).collect()
        };
        let n_tracks = rec_tracks.len().clamp(1, 6);

        if cfg.canvas_mode == CanvasPreset::DualPreview {
            let mut cfg_land = cfg.clone();
            cfg_land.width = 1920;
            cfg_land.height = 1080;

            let mut cfg_port = cfg.clone();
            cfg_port.width = 1080;
            cfg_port.height = 1920;
            cfg_port.canvas_mode = CanvasPreset::Portrait1080p;

            let (rec_land, aud_land) = FfmpegRecorder::start_multi_track(
                &ffmpeg,
                &cfg_land,
                Some("16x9"),
                n_tracks,
                pix_fmt,
            )?;
            let (rec_port, aud_port) = match FfmpegRecorder::start_multi_track(
                &ffmpeg,
                &cfg_port,
                Some("9x16"),
                n_tracks,
                pix_fmt,
            ) {
                Ok(pair) => pair,
                Err(err) => {
                    drop(aud_land);
                    let _ = rec_land.stop(self.frame_slot.frames_captured());
                    return Err(err);
                }
            };

            let mut sinks = Vec::new();
            for (idx, sender) in aud_land.into_iter().enumerate() {
                sinks.push(TrackSink {
                    track_index: rec_tracks[idx],
                    sender,
                });
            }
            for (idx, sender) in aud_port.into_iter().enumerate() {
                sinks.push(TrackSink {
                    track_index: rec_tracks[idx],
                    sender,
                });
            }
            *self.rec_audio_sinks.lock() = sinks;

            let initial_stats = rec_land.stats(self.frame_slot.frames_captured(), cfg.fps as f32);
            *self.recorder.lock() = Some(ActiveRecording {
                primary: rec_land,
                secondary_portrait: Some(rec_port),
            });
            *self.last_stats.write() = initial_stats;
            self.sync_audio_sinks();
        } else {
            let (rec, aud_sinks) = FfmpegRecorder::start_multi_track(
                &ffmpeg,
                &cfg,
                None,
                n_tracks,
                pix_fmt,
            )?;
            let sinks = aud_sinks
                .into_iter()
                .enumerate()
                .map(|(idx, sender)| TrackSink {
                    track_index: rec_tracks[idx],
                    sender,
                })
                .collect();
            *self.rec_audio_sinks.lock() = sinks;

            let initial_stats = rec.stats(self.frame_slot.frames_captured(), cfg.fps as f32);
            *self.recorder.lock() = Some(ActiveRecording {
                primary: rec,
                secondary_portrait: None,
            });
            *self.last_stats.write() = initial_stats;
            self.sync_audio_sinks();
        }
        Ok(())
    }

    pub fn stop_recording(&self) -> Result<()> {
        self.rec_audio_sinks.lock().clear();
        self.sync_audio_sinks();

        let auto_remux = {
            let cfg = self.config.read();
            cfg.auto_remux_mkv && cfg.container == core_types::OutputContainer::Mkv
        };
        let active = self.recorder.lock().take();
        if let Some(rec) = active {
            let captured = self.frame_slot.frames_captured();
            let mut stats = rec.primary.stop(captured)?;
            if let Some(sec) = rec.secondary_portrait {
                let sec_stats = sec.stop(captured)?;
                stats.output_bytes += sec_stats.output_bytes;
                stats.frames_dropped += sec_stats.frames_dropped;
            }
            if auto_remux {
                if let Some(ref mkv) = stats.output_path {
                    if let Ok(mp4) = self.remux_recording_to_mp4(Some(PathBuf::from(mkv))) {
                        stats.remuxed_mp4_path = Some(mp4.to_string_lossy().into_owned());
                    }
                }
            }
            if stats.elapsed_secs >= 1.0 && self.streamer.lock().is_none() {
                let total = stats.frames_encoded + stats.frames_dropped;
                let drop_pct = if total > 0 {
                    (stats.frames_dropped as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                let cfg = self.config.read().clone();
                *self.last_session_recap.write() = Some(SessionRecap {
                    mode: "Rekaman".to_string(),
                    duration_secs: stats.elapsed_secs,
                    frames_total: stats.frames_encoded,
                    frames_dropped: stats.frames_dropped,
                    drop_pct,
                    final_bitrate_kbps: cfg.video_bitrate_kbps,
                    final_resolution: format!("{}x{}", cfg.width, cfg.height),
                    output_path: stats.remuxed_mp4_path.clone().or_else(|| stats.output_path.clone()),
                    highlight_count: self.highlight_markers.read().len(),
                });
            }
            *self.last_stats.write() = stats.clone();
            if let Some(ref out_path) = stats.output_path {
                if !out_path.is_empty() {
                    if let Some(ref sub) = *self.subtitle_service.lock() {
                        if !sub.cues().is_empty() {
                            let base = PathBuf::from(out_path);
                            let _ = sub.export_transcripts(&base);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn pause_recording(&self) -> Result<()> {
        let guard = self.recorder.lock();
        let rec = guard
            .as_ref()
            .ok_or_else(|| anyhow!("No active recording to pause"))?;
        rec.primary.set_paused(true);
        if let Some(ref sec) = rec.secondary_portrait {
            sec.set_paused(true);
        }
        Ok(())
    }

    pub fn resume_recording(&self) -> Result<()> {
        let guard = self.recorder.lock();
        let rec = guard
            .as_ref()
            .ok_or_else(|| anyhow!("No active recording to resume"))?;
        rec.primary.set_paused(false);
        if let Some(ref sec) = rec.secondary_portrait {
            sec.set_paused(false);
        }
        Ok(())
    }

    pub fn is_recording_paused(&self) -> bool {
        self.recorder
            .lock()
            .as_ref()
            .is_some_and(|rec| rec.primary.is_paused())
    }

    pub fn remux_recording_to_mp4(&self, input_path: Option<PathBuf>) -> Result<PathBuf> {
        let ffmpeg = self
            .capabilities
            .read()
            .ffmpeg_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("FFmpeg binary not found on system"))?;
        let mkv = input_path
            .or_else(|| self.last_stats.read().output_path.as_ref().map(PathBuf::from))
            .ok_or_else(|| anyhow!("No MKV recording path available to remux"))?;
        let mp4 = remux_mkv_to_mp4(&ffmpeg, &mkv)?;
        self.last_stats.write().remuxed_mp4_path = Some(mp4.to_string_lossy().into_owned());
        Ok(mp4)
    }

    // --- Live Streaming, Multistream & RAM Replay Buffer API ---

    pub fn add_stream_target(
        &self,
        name: String,
        platform: String,
        protocol: StreamProtocol,
        ingest_url: String,
        canvas_target: StreamCanvasTarget,
    ) -> Result<StreamTarget> {
        if self.streamer.lock().is_some() {
            anyhow::bail!("Stop active livestream before adding destinations");
        }
        let target = StreamTarget {
            id: format!("tgt-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
            name: if name.trim().is_empty() {
                "Custom Server".to_string()
            } else {
                name.trim().to_string()
            },
            platform: if platform.trim().is_empty() {
                "Custom".to_string()
            } else {
                platform.trim().to_string()
            },
            protocol,
            ingest_url: ingest_url.trim().to_string(),
            stream_key: String::new(),
            enabled: true,
            canvas_target,
            video_bitrate_kbps: None,
        };
        let mut scfg = self.stream_config.write();
        scfg.targets.push(target.clone());
        drop(scfg);
        self.save_profile();
        Ok(target)
    }

    pub fn remove_stream_target(&self, id: &str) -> Result<()> {
        if self.streamer.lock().is_some() {
            anyhow::bail!("Stop active livestream before removing destinations");
        }
        let mut scfg = self.stream_config.write();
        if scfg.targets.len() <= 1 {
            anyhow::bail!("Keep at least one stream destination");
        }
        scfg.targets.retain(|t| t.id != id);
        drop(scfg);
        self.save_profile();
        Ok(())
    }

    pub fn quick_fix_health_alert(&self, kind: HealthAlertKind) -> Result<String> {
        match kind {
            HealthAlertKind::MicMutedWhileSpeaking => {
                for ch in self.audio_channels() {
                    if matches!(ch.source_kind, core_types::AudioSourceKind::Microphone) && ch.muted {
                        self.set_audio_channel(&ch.id, ch.volume.max(0.8), false);
                    }
                }
                self.health_alerts
                    .write()
                    .retain(|a| a.kind != HealthAlertKind::MicMutedWhileSpeaking);
                Ok("Mikrofon di-unmute secara instan".to_string())
            }
            HealthAlertKind::SourceFrozen => {
                self.refresh_targets();
                if let Some(cur) = self.selected_target().or_else(|| self.capture_targets().first().cloned()) {
                    let _ = self.select_target(cur);
                }
                self.health_alerts
                    .write()
                    .retain(|a| a.kind != HealthAlertKind::SourceFrozen);
                Ok("Sumber capture di-refresh ulang".to_string())
            }
            HealthAlertKind::BlackScreen => {
                if self.is_privacy_shield_active() {
                    let _ = self.toggle_privacy_shield();
                }
                if self.selected_target().is_none() {
                    self.refresh_targets();
                    if let Some(first) = self.capture_targets().first().cloned() {
                        let _ = self.select_target(first);
                    }
                }
                self.health_alerts
                    .write()
                    .retain(|a| a.kind != HealthAlertKind::BlackScreen);
                Ok("Layar sumber dipulihkan".to_string())
            }
            HealthAlertKind::AudioClipping => {
                let mut mb = self.master_bus();
                mb.limiter_enabled = true;
                mb.ceiling_db = -1.0;
                self.set_master_bus(mb);
                for ch in self.audio_channels() {
                    if ch.volume > 0.90 {
                        self.set_audio_channel(&ch.id, 0.85, ch.muted);
                    }
                }
                self.health_alerts
                    .write()
                    .retain(|a| a.kind != HealthAlertKind::AudioClipping);
                Ok("Limiter -1 dB diaktifkan & level mix diturunkan".to_string())
            }
        }
    }

    pub fn stream_config(&self) -> StreamConfig {
        self.stream_config.read().clone()
    }

    pub fn update_stream_config(&self, next: StreamConfig) -> Result<()> {
        let cur = self.stream_config.read().clone();
        {
            let sup_guard = self.streamer.lock();
            if let Some(ref sup) = *sup_guard {
                if cur.targets != next.targets || cur.stream_delay_secs != next.stream_delay_secs {
                    anyhow::bail!("Stop active livestream before editing stream targets");
                }
                sup.update_live_config(next.clone());
            }
        }
        *self.stream_config.write() = next;
        self.save_profile();
        Ok(())
    }

    pub fn stream_stats(&self) -> StreamStats {
        if let Some(ref sup) = *self.streamer.lock() {
            return sup.stats();
        }
        self.last_stream_stats.read().clone()
    }

    pub fn start_streaming(&self) -> Result<()> {
        if self.streamer.lock().is_some() {
            return Ok(());
        }
        let ffmpeg = self
            .capabilities
            .read()
            .ffmpeg_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("FFmpeg binary not found on system"))?;

        let cfg = self.config.read().clone();
        let stream_cfg = self.stream_config.read().clone();
        let pix_fmt = self.session_pixel_format();
        let sup = StreamSupervisor::start(&ffmpeg, &cfg, &stream_cfg, pix_fmt)?;
        let initial = sup.stats();
        *self.streamer.lock() = Some(sup);
        *self.last_stream_stats.write() = initial;
        self.sync_audio_sinks();
        Ok(())
    }

    pub fn stop_streaming(&self) -> Result<()> {
        let active = self.streamer.lock().take();
        self.sync_audio_sinks();
        if let Some(sup) = active {
            let stats = sup.stop();
            if stats.elapsed_secs >= 1.0 {
                let total = stats.frames_sent + stats.frames_dropped;
                let drop_pct = if total > 0 {
                    (stats.frames_dropped as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                let res = if stats.active_output_width > 0 && stats.active_output_height > 0 {
                    format!("{}x{}", stats.active_output_width, stats.active_output_height)
                } else {
                    let c = self.config.read();
                    format!("{}x{}", c.width, c.height)
                };
                *self.last_session_recap.write() = Some(SessionRecap {
                    mode: "Livestream".to_string(),
                    duration_secs: stats.elapsed_secs,
                    frames_total: stats.frames_sent,
                    frames_dropped: stats.frames_dropped,
                    drop_pct,
                    final_bitrate_kbps: stats.active_bitrate_kbps,
                    final_resolution: res,
                    output_path: None,
                    highlight_count: self.highlight_markers.read().len(),
                });
            }
            *self.last_stream_stats.write() = stats;
        }
        Ok(())
    }

    pub fn replay_config(&self) -> ReplayBufferConfig {
        self.replay_config.read().clone()
    }

    pub fn update_replay_config(&self, next: ReplayBufferConfig) {
        *self.replay_config.write() = next;
        self.save_profile();
    }

    pub fn replay_stats(&self) -> ReplayBufferStats {
        if let Some(ref rep) = *self.replay_session.lock() {
            return rep.stats();
        }
        self.last_replay_stats.read().clone()
    }

    pub fn start_replay_buffer(&self) -> Result<()> {
        if self.replay_session.lock().is_some() {
            return Ok(());
        }
        let ffmpeg = self
            .capabilities
            .read()
            .ffmpeg_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("FFmpeg binary not found on system"))?;
        let cfg = self.config.read().clone();
        let dur = self.replay_config.read().duration_secs;
        let pix_fmt = self.session_pixel_format();
        let (session, aud_tx) = ReplayBufferSession::start(&ffmpeg, &cfg, dur, pix_fmt)?;
        let initial = session.stats();
        *self.replay_audio_sink.lock() = Some(aud_tx);
        *self.replay_session.lock() = Some(session);
        *self.last_replay_stats.write() = initial;
        self.sync_audio_sinks();
        Ok(())
    }

    pub fn stop_replay_buffer(&self) {
        self.replay_audio_sink.lock().take();
        self.sync_audio_sinks();
        if let Some(rep) = self.replay_session.lock().take() {
            let stats = rep.stats();
            rep.stop();
            let mut finalized = stats;
            finalized.is_running = false;
            *self.last_replay_stats.write() = finalized;
        }
    }

    pub fn save_replay_clip(&self) -> Result<PathBuf> {
        let ffmpeg = self
            .capabilities
            .read()
            .ffmpeg_path
            .as_ref()
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("FFmpeg binary not found on system"))?;
        let cfg = self.config.read().clone();
        let out_dir = PathBuf::from(&cfg.output_dir);
        let guard = self.replay_session.lock();
        let rep = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Start Replay Buffer first before saving a clip"))?;
        let path = rep.save_replay(&ffmpeg, &out_dir, cfg.container)?;
        *self.last_replay_stats.write() = rep.stats();
        Ok(path)
    }

    fn sync_audio_sinks(&self) {
        let mut sinks = self.rec_audio_sinks.lock().clone();
        if let Some(ref sup) = *self.streamer.lock() {
            for sender in sup.audio_sinks() {
                sinks.push(TrackSink {
                    track_index: 0,
                    sender,
                });
            }
        }
        if let Some(ref rep_aud) = *self.replay_audio_sink.lock() {
            sinks.push(TrackSink {
                track_index: 0,
                sender: rep_aud.clone(),
            });
        }
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.set_track_sinks(sinks);
        }
    }

    pub fn set_last_error(&self, err: String) {
        self.last_stats.write().last_error = Some(err);
    }

    pub fn open_output_folder(&self) {
        let dir = self.config.read().output_dir.clone();
        let _ = fs::create_dir_all(&dir);
        open_folder_in_os(&dir);
    }

    pub fn open_plugins_folder(&self) {
        let dir = self.plugin_manager.lock().plugins_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        open_folder_in_os(&dir);
    }

    // --- Plugin Manager API ---

    pub fn plugins(&self) -> Vec<PluginInfo> {
        self.plugin_manager.lock().list_plugins()
    }

    pub fn plugins_dir_display(&self) -> String {
        self.plugin_manager
            .lock()
            .plugins_dir()
            .to_string_lossy()
            .into_owned()
    }

    pub fn reload_plugins(&self) {
        self.plugin_manager.lock().reload_all();
    }

    pub fn set_plugin_enabled(&self, plugin_id: &str, enabled: bool) {
        self.plugin_manager.lock().set_enabled(plugin_id, enabled);
    }

    pub fn set_plugin_visibility(&self, plugin_id: &str, visibility: LayerVisibility) {
        self.plugin_manager
            .lock()
            .set_visibility(plugin_id, visibility);
    }

    pub fn render_plugin_ui(&self, plugin_id: &str) -> Vec<PluginUiItem> {
        let ctx = self.runtime_context();
        self.plugin_manager.lock().render_plugin_ui(plugin_id, &ctx)
    }

    pub fn dispatch_plugin_action(&self, plugin_id: &str, action_id: &str, payload: &str) {
        let ctx = self.runtime_context();
        self.plugin_manager
            .lock()
            .dispatch_action(plugin_id, action_id, payload, &ctx);
    }

    pub fn dispatch_plugin_toggle(&self, plugin_id: &str, key: &str, value: bool) {
        let ctx = self.runtime_context();
        self.plugin_manager
            .lock()
            .dispatch_toggle(plugin_id, key, value, &ctx);
    }

    pub fn create_user_plugin(&self, slug: &str, name: &str) -> Result<PathBuf> {
        self.plugin_manager.lock().create_user_plugin(slug, name)
    }

    pub fn pending_permissions(&self) -> Vec<PendingPermissionPrompt> {
        self.plugin_manager.lock().pending_permissions()
    }

    pub fn respond_permission(&self, plugin_id: &str, permission: &str, allow: bool) {
        self.plugin_manager
            .lock()
            .respond_permission(plugin_id, permission, allow);
    }

    pub fn install_plugin_package(&self, path: &Path, expected_sha256: Option<&str>) -> Result<PathBuf> {
        self.plugin_manager
            .lock()
            .install_package(path, expected_sha256)
    }

    pub fn pack_plugin(&self, plugin_id: &str, out_path: &Path) -> Result<String> {
        self.plugin_manager.lock().pack_plugin(plugin_id, out_path)
    }

    pub fn plugin_catalog(&self) -> Vec<PluginCatalogEntry> {
        self.plugin_manager.lock().catalog()
    }

    pub fn active_theme(&self) -> KansoTheme {
        if let Some(ref custom) = *self.custom_theme.read() {
            return custom.clone();
        }
        let target_name = self.theme_name.read().clone();
        let builtins = builtin_themes();
        builtins
            .iter()
            .find(|t| t.name == target_name)
            .cloned()
            .unwrap_or_else(|| builtins.into_iter().next().unwrap())
    }

    pub fn set_theme(&self, theme: KansoTheme) {
        let is_builtin = builtin_themes().iter().any(|b| b.name == theme.name);
        *self.theme_name.write() = theme.name.clone();
        *self.custom_theme.write() = if is_builtin { None } else { Some(theme) };
        self.save_profile();
    }

    pub fn load_custom_theme_file(&self, path: &Path) -> Result<KansoTheme> {
        let theme = load_kansotheme(path)?;
        self.set_theme(theme.clone());
        Ok(theme)
    }

    // --- Phase 6 Hardening, Onboarding & Updater APIs ---

    pub fn session_pixel_format(&self) -> InputPixelFormat {
        if self.capabilities.read().gpu.is_some() {
            InputPixelFormat::Nv12
        } else {
            InputPixelFormat::Rgba
        }
    }

    pub fn hardware_pipeline_summary(&self) -> String {
        probe_hardware_pipeline_summary()
    }

    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode.load(Ordering::Relaxed)
    }

    pub fn exit_safe_mode(&self) {
        self.safe_mode.store(false, Ordering::Relaxed);
        self.safe_mode_guard.mark_healthy();
        self.reload_plugins();
    }

    pub fn onboarding_completed(&self) -> bool {
        self.onboarding_completed.load(Ordering::Relaxed)
    }

    pub fn dismiss_onboarding(&self) {
        self.onboarding_completed.store(true, Ordering::Relaxed);
        self.save_profile();
    }

    pub fn complete_onboarding(&self, goal_preset: u8, enable_rnnoise: bool) {
        self.onboarding_completed.store(true, Ordering::Relaxed);
        {
            let mut cfg = self.capabilities.read().recommended_config.clone();
            match goal_preset {
                1 => {
                    cfg.audio_tracks = vec![0, 1];
                }
                2 => {
                    cfg.canvas_mode = CanvasPreset::DualPreview;
                }
                _ => {}
            }
            *self.config.write() = cfg;
        }
        if enable_rnnoise {
            let mut dsp = self
                .channel_dsp
                .read()
                .get("mic")
                .cloned()
                .unwrap_or_default();
            dsp.noise_suppression = true;
            dsp.limiter_enabled = true;
            self.set_channel_dsp("mic", dsp);
        } else {
            self.save_profile();
        }
    }

    pub fn export_diagnostics(&self) -> Result<PathBuf> {
        let caps_json = serde_json::to_string_pretty(&*self.capabilities.read())?;
        let alerts_json = serde_json::to_string_pretty(&self.health_alerts())?;
        let plugins_dir = self.plugin_manager.lock().plugins_dir().to_path_buf();
        export_diagnostic_bundle_with_alerts(
            &profile_file_path(),
            &plugins_dir,
            &caps_json,
            Some(&alerts_json),
        )
    }

    pub fn export_backup(&self, out_path: Option<PathBuf>) -> Result<PathBuf> {
        self.save_profile();
        let target = out_path.unwrap_or_else(default_backup_path);
        let plugins_dir = self.plugin_manager.lock().plugins_dir().to_path_buf();
        export_studio_backup(&target, &profile_file_path(), &plugins_dir)
    }

    pub fn import_backup(&self, archive_path: &Path) -> Result<usize> {
        let plugins_dir = self.plugin_manager.lock().plugins_dir().to_path_buf();
        let count = import_studio_backup(archive_path, &profile_file_path(), &plugins_dir)?;
        if let Some(saved) = load_profile_from_disk() {
            self.apply_profile_snapshot(saved);
        }
        *self.overlay_packs.write() = load_overlay_packs_merged(&overlay_packs_file_path());
        self.plugin_manager.lock().reload_all();
        Ok(count)
    }

    pub fn open_crashes_folder(&self) {
        let dir = crashes_dir();
        let _ = fs::create_dir_all(&dir);
        open_folder_in_os(&dir);
    }

    pub fn update_status(&self) -> UpdateStatus {
        self.update_status.read().clone()
    }

    pub fn open_update_download_url(&self) -> Result<String> {
        match self.update_status() {
            UpdateStatus::UpdateAvailable { download_url, .. } => {
                if download_url.trim().is_empty() {
                    anyhow::bail!("Tautan unduhan rilis tidak tersedia.");
                }
                if !is_trusted_release_url(&download_url) {
                    anyhow::bail!("URL rilis di luar repositori resmi diblokir demi keamanan.");
                }
                spawn_os_url_open(&download_url);
                Ok(download_url)
            }
            _ => anyhow::bail!("Belum ada pembaruan yang tersedia untuk diunduh."),
        }
    }

    pub fn check_updates_async(self: &Arc<Self>) {
        *self.update_status.write() = UpdateStatus::Checking;
        let ctrl = self.clone();
        let feed_url = std::env::var("KANSO_UPDATE_FEED").unwrap_or_else(|_| {
            "https://api.github.com/repos/hayoguyshehe/kanso-cast/releases/latest".to_string()
        });
        let _ = thread::Builder::new()
            .name("kanso-updater".to_string())
            .spawn(move || {
                let st = check_for_updates(&feed_url, env!("CARGO_PKG_VERSION"));
                *ctrl.update_status.write() = st;
            });
    }

    fn sync_webcam_sessions(&self) {
        let needed_indices: Vec<usize> = {
            let scenes = self.scenes.read();
            let active_id = self.active_scene_id.read();
            let studio_on = self.is_studio_mode();
            let preview_id = self.preview_scene_id.read();
            let mut list = Vec::new();
            for scene in scenes.iter() {
                if scene.id != *active_id && !(studio_on && scene.id == *preview_id) {
                    continue;
                }
                for layer in &scene.layers {
                    if layer.enabled {
                        if let SourceKind::Webcam { device_index, .. } = layer.source_kind {
                            if !list.contains(&device_index) {
                                list.push(device_index);
                            }
                        }
                    }
                }
            }
            list
        };

        let mut sessions = self.webcam_sessions.lock();
        let existing_keys: Vec<usize> = sessions.keys().copied().collect();
        for key in existing_keys {
            if !needed_indices.contains(&key) {
                if let Some((sess, _slot)) = sessions.remove(&key) {
                    sess.stop();
                }
            }
        }

        for idx in needed_indices {
            if sessions.contains_key(&idx) {
                continue;
            }
            let slot = LatestFrameSlot::new();
            match WebcamSession::start(idx, slot.clone()) {
                Ok(sess) => {
                    sessions.insert(idx, (sess, slot));
                }
                Err(err) => {
                    warn!("Unable to start webcam #{idx}: {err}");
                    self.set_last_error(format!("Webcam #{idx}: {err}"));
                }
            }
        }
    }

    fn sync_media_sessions(&self) {
        let ffmpeg_opt = self.capabilities.read().ffmpeg_path.as_ref().map(PathBuf::from);
        let needed: Vec<(String, String, bool, bool)> = {
            let scenes = self.scenes.read();
            let active_id = self.active_scene_id.read();
            let studio_on = self.is_studio_mode();
            let preview_id = self.preview_scene_id.read();
            let mut list = Vec::new();
            for scene in scenes.iter() {
                if scene.id != *active_id && !(studio_on && scene.id == *preview_id) {
                    continue;
                }
                for layer in &scene.layers {
                    if layer.enabled {
                        if let SourceKind::MediaVideo {
                            ref path,
                            looping,
                            playing,
                        } = layer.source_kind
                        {
                            if !path.trim().is_empty()
                                && !list.iter().any(|(lid, ..): &(String, _, _, _)| lid == &layer.id)
                            {
                                list.push((layer.id.clone(), path.clone(), looping, playing));
                            }
                        }
                    }
                }
            }
            list
        };

        let mut sessions = self.media_sessions.lock();
        let existing: Vec<String> = sessions.keys().cloned().collect();
        for lid in existing {
            let keep = needed.iter().find(|(id, path, looping, _)| {
                id == &lid && sessions.get(&lid).is_some_and(|(s, _)| s.matches(path, *looping))
            });
            if keep.is_none() {
                if let Some((sess, _)) = sessions.remove(&lid) {
                    sess.stop();
                }
            }
        }

        let Some(ffmpeg) = ffmpeg_opt else {
            return;
        };

        for (lid, path, looping, playing) in needed {
            if let Some((sess, _)) = sessions.get(&lid) {
                sess.set_playing(playing);
                continue;
            }
            let slot = LatestFrameSlot::new();
            match VideoMediaSession::start(&ffmpeg, &path, looping, playing, slot.clone()) {
                Ok(sess) => {
                    sessions.insert(lid, (sess, slot));
                }
                Err(err) => {
                    warn!("Unable to start media video '{path}': {err}");
                }
            }
        }
    }

    fn resolve_layer_frame(&self, layer: &SceneLayer) -> Option<Arc<CapturedFrame>> {
        match &layer.source_kind {
            SourceKind::DisplayCapture | SourceKind::WindowCapture => self.frame_slot.latest(),
            SourceKind::Webcam { device_index, .. } => self
                .webcam_sessions
                .lock()
                .get(device_index)
                .and_then(|(_, slot)| slot.latest()),
            SourceKind::Image { path } => {
                let key = format!("img:{path}");
                let mut cache = self.static_media_cache.lock();
                if let Some(frame) = cache.get(&key) {
                    return Some(frame.clone());
                }
                match load_image_rgba(path) {
                    Ok(frame) => {
                        let arc = Arc::new(frame);
                        cache.insert(key, arc.clone());
                        Some(arc)
                    }
                    Err(err) => {
                        warn!("Failed to load image source '{path}': {err}");
                        None
                    }
                }
            }
            SourceKind::MediaVideo { .. } => self
                .media_sessions
                .lock()
                .get(&layer.id)
                .and_then(|(_, slot)| slot.latest()),
            SourceKind::Text {
                content,
                font_size,
                color,
                bg_color,
            } => {
                let key = format!(
                    "txt:{content}:{font_size:.1}:{color:?}:{bg_color:?}"
                );
                let mut cache = self.static_media_cache.lock();
                if let Some(frame) = cache.get(&key) {
                    return Some(frame.clone());
                }
                let arc = Arc::new(render_text_rgba(content, *font_size, *color, *bg_color));
                cache.insert(key, arc.clone());
                Some(arc)
            }
            SourceKind::ColorBackdrop { color_a, color_b } => {
                let key = format!("grad:{color_a:?}:{color_b:?}");
                let mut cache = self.static_media_cache.lock();
                if let Some(frame) = cache.get(&key) {
                    return Some(frame.clone());
                }
                let arc = Arc::new(render_gradient_rgba(256, 256, *color_a, *color_b));
                cache.insert(key, arc.clone());
                Some(arc)
            }
            SourceKind::AlertOverlay | SourceKind::ChatOverlay => None,
            SourceKind::ModuleFeed { module_id, feed_id } => self
                .module_feeds
                .read()
                .get(&(module_id.clone(), feed_id.clone()))
                .and_then(|slot| slot.latest()),
        }
    }

    pub fn module_catalog(&self) -> Vec<ModuleDescriptor> {
        self.module_manager.lock().list_modules()
    }

    pub fn is_module_installed(&self, id: &str) -> bool {
        self.module_manager.lock().is_installed(id)
    }

    pub fn install_module(&self, id: &str) -> Result<()> {
        {
            let mut mgr = self.module_manager.lock();
            mgr.install_module(id)?;
        }
        self.start_module_runtime(id)?;
        self.save_profile();
        Ok(())
    }

    pub fn uninstall_module(&self, id: &str) -> Result<()> {
        self.stop_module_runtime(id);
        {
            let mut mgr = self.module_manager.lock();
            mgr.uninstall_module(id)?;
        }
        self.save_profile();
        Ok(())
    }

    pub fn download_module_asset(&self, module_id: &str, asset_id: &str) -> Result<PathBuf> {
        let mgr = self.module_manager.lock();
        mgr.download_runtime_asset(module_id, asset_id, |_got, _total| {})
    }

    pub fn ensure_module_feed(&self, module_id: &str, feed_id: &str) -> LatestFrameSlot {
        let key = (module_id.to_string(), feed_id.to_string());
        if let Some(existing) = self.module_feeds.read().get(&key) {
            return existing.clone();
        }
        let slot = LatestFrameSlot::new();
        self.module_feeds.write().insert(key, slot.clone());
        slot
    }

    fn activate_installed_modules_on_boot(&self) {
        let ids = self.module_manager.lock().installed_ids();
        for id in ids {
            if let Err(err) = self.start_module_runtime(&id) {
                warn!("Failed starting installed module '{id}': {err}");
            }
        }
    }

    fn start_module_runtime(&self, id: &str) -> Result<()> {
        match id {
            "mod.stream-deck" => {
                let mut guard = self.deck_service.lock();
                if guard.is_none() {
                    let srv = StreamDeckService::start(39200, default_deck_buttons())
                        .or_else(|_| StreamDeckService::start(0, default_deck_buttons()))?;
                    *guard = Some(srv);
                }
            }
            "mod.cast-device" => {
                let w_slot = self.ensure_module_feed("mod.cast-device", "wireless");
                let n_slot = self.ensure_module_feed("mod.cast-device", "network");
                let runtime_dir = self
                    .module_manager
                    .lock()
                    .module_dir("mod.cast-device")
                    .join("runtime");
                let mut guard = self.cast_service.lock();
                if guard.is_none() {
                    let srv = CastDeviceService::start(39210, w_slot, n_slot, runtime_dir.clone())
                        .or_else(|_| CastDeviceService::start(0, self.ensure_module_feed("mod.cast-device", "wireless"), self.ensure_module_feed("mod.cast-device", "network"), runtime_dir))?;
                    *guard = Some(srv);
                }
            }
            "mod.ai-seo" => {
                let path = self
                    .module_manager
                    .lock()
                    .module_dir("mod.ai-seo")
                    .join("config.json");
                *self.ai_config.write() = load_ai_config(&path);
            }
            "mod.overlay-builder" => {
                let mut guard = self.overlay_template_server.lock();
                if guard.is_none() {
                    let user_dir = default_user_templates_dir();
                    let bundled_dir = resolve_bundled_templates_dir();
                    let srv = OverlayTemplateServer::start(39245, user_dir.clone(), bundled_dir.clone())
                        .or_else(|_| OverlayTemplateServer::start(0, user_dir, bundled_dir))?;
                    *guard = Some(srv);
                }
            }
            "mod.live-chat-pro" => {
                let mut guard = self.chat_service.lock();
                if guard.is_none() {
                    *guard = Some(LiveChatProService::new());
                }
            }
            "mod.auto-subtitle" => {
                let mut guard = self.subtitle_service.lock();
                if guard.is_none() {
                    let runtime_dir = self
                        .module_manager
                        .lock()
                        .module_dir("mod.auto-subtitle")
                        .join("runtime");
                    let (svc, tap) = AutoSubtitleService::start(SubtitleConfig::default(), runtime_dir)?;
                    if let Some(ref ae) = *self.audio_engine.lock() {
                        ae.set_subtitle_tap(Some(tap));
                    }
                    *guard = Some(svc);
                }
            }
            "mod.pngtuber" => {
                let slot = self.ensure_module_feed("mod.pngtuber", "avatar");
                let mut guard = self.pngtuber_service.lock();
                if guard.is_none() {
                    *guard = Some(PngTuberService::start(PngTuberConfig::default(), slot)?);
                }
            }
            "mod.vrm-vtuber" => {
                let slot = self.ensure_module_feed("mod.vrm-vtuber", "avatar");
                let mut guard = self.vrm_service.lock();
                if guard.is_none() {
                    *guard = Some(VrmVtuberService::start(VrmConfig::default(), slot)?);
                }
            }
            "mod.live2d-vtuber" => {
                let mod_dir = self.module_manager.lock().module_dir("mod.live2d-vtuber");
                let mut guard = self.live2d_service.lock();
                if guard.is_none() {
                    *guard = Some(Live2dHybridService::new(mod_dir));
                }
            }
            "mod.clip-trimmer" => {
                let mut guard = self.clip_trimmer_service.lock();
                if guard.is_none() {
                    *guard = Some(ClipTrimmerService::new());
                }
            }
            "mod.soundboard-tts" => {
                let mod_dir = self.module_manager.lock().module_dir("mod.soundboard-tts");
                let mut guard = self.soundboard_service.lock();
                if guard.is_none() {
                    *guard = Some(SoundboardTtsService::new(mod_dir));
                }
            }
            "mod.auto-switcher" => {
                let mod_dir = self.module_manager.lock().module_dir("mod.auto-switcher");
                let mut guard = self.auto_switcher_service.lock();
                if guard.is_none() {
                    *guard = Some(AutoSceneSwitcherService::start(mod_dir));
                }
            }
            "mod.virtual-camera" => {
                let mut guard = self.virtual_cam_service.lock();
                if guard.is_none() {
                    let srv = VirtualCamService::start(39220)
                        .or_else(|_| VirtualCamService::start(0))?;
                    *guard = Some(srv);
                }
            }
            "mod.browser-source" => {
                let slot = self.ensure_module_feed("mod.browser-source", "web");
                let mut guard = self.browser_source_service.lock();
                if guard.is_none() {
                    *guard = Some(BrowserSourceService::start(
                        BrowserSourceConfig::default(),
                        slot,
                    ));
                }
            }
            "mod.guest-collab" => {
                let slots = (1..=MAX_GUEST_SLOTS)
                    .map(|idx| self.ensure_module_feed("mod.guest-collab", &format!("guest-{idx}")))
                    .collect();
                let mut guard = self.guest_collab_service.lock();
                if guard.is_none() {
                    let srv = GuestCollabService::start(39230, slots)
                        .or_else(|_| {
                            let retry_slots = (1..=MAX_GUEST_SLOTS)
                                .map(|idx| {
                                    self.ensure_module_feed(
                                        "mod.guest-collab",
                                        &format!("guest-{idx}"),
                                    )
                                })
                                .collect();
                            GuestCollabService::start(0, retry_slots)
                        })?;
                    *guard = Some(srv);
                }
            }
            "mod.kanso-island" => {
                let mut guard = self.island_service.lock();
                if guard.is_none() {
                    let dir = {
                        let mgr = self.module_manager.lock();
                        mgr.root_dir()
                            .parent()
                            .unwrap_or_else(|| mgr.root_dir())
                            .join("kanso-island")
                    };
                    *guard = Some(IslandService::open(&dir));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn stop_module_runtime(&self, id: &str) {
        match id {
            "mod.stream-deck" => {
                if let Some(mut s) = self.deck_service.lock().take() {
                    s.stop();
                }
            }
            "mod.cast-device" => {
                if let Some(mut s) = self.cast_service.lock().take() {
                    s.stop();
                }
                let mut feeds = self.module_feeds.write();
                feeds.remove(&("mod.cast-device".into(), "wireless".into()));
                feeds.remove(&("mod.cast-device".into(), "network".into()));
            }
            "mod.overlay-builder" => {
                *self.active_overlay_pack_id.write() = None;
                if let Some(mut s) = self.overlay_template_server.lock().take() {
                    s.stop();
                }
            }
            "mod.live-chat-pro" => {
                if let Some(mut c) = self.chat_service.lock().take() {
                    c.stop_all();
                }
            }
            "mod.auto-subtitle" => {
                if let Some(ref ae) = *self.audio_engine.lock() {
                    ae.set_subtitle_tap(None);
                }
                if let Some(mut s) = self.subtitle_service.lock().take() {
                    s.stop();
                }
            }
            "mod.pngtuber" => {
                if let Some(mut s) = self.pngtuber_service.lock().take() {
                    s.stop();
                }
                self.module_feeds
                    .write()
                    .remove(&("mod.pngtuber".into(), "avatar".into()));
            }
            "mod.vrm-vtuber" => {
                if let Some(mut s) = self.vrm_service.lock().take() {
                    s.stop();
                }
                self.module_feeds
                    .write()
                    .remove(&("mod.vrm-vtuber".into(), "avatar".into()));
            }
            "mod.live2d-vtuber" => {
                self.live2d_service.lock().take();
            }
            "mod.clip-trimmer" => {
                self.clip_trimmer_service.lock().take();
            }
            "mod.soundboard-tts" => {
                self.soundboard_service.lock().take();
            }
            "mod.auto-switcher" => {
                if let Some(mut s) = self.auto_switcher_service.lock().take() {
                    s.stop();
                }
            }
            "mod.virtual-camera" => {
                if let Some(mut s) = self.virtual_cam_service.lock().take() {
                    s.stop();
                }
            }
            "mod.browser-source" => {
                if let Some(mut s) = self.browser_source_service.lock().take() {
                    s.stop();
                }
                self.module_feeds
                    .write()
                    .remove(&("mod.browser-source".into(), "web".into()));
            }
            "mod.guest-collab" => {
                if let Some(mut s) = self.guest_collab_service.lock().take() {
                    s.stop();
                }
                let mut feeds = self.module_feeds.write();
                for idx in 1..=MAX_GUEST_SLOTS {
                    feeds.remove(&("mod.guest-collab".into(), format!("guest-{idx}")));
                }
            }
            "mod.kanso-island" => {
                *self.island_service.lock() = None;
            }
            _ => {}
        }
    }

    pub fn dispatch_deck_action(&self, action: DeckAction) {
        match action {
            DeckAction::SwitchScene(id) => self.set_active_scene(&id),
            DeckAction::ToggleRecord => {
                let res = if self.recorder.lock().is_some() {
                    self.stop_recording()
                } else {
                    self.start_recording()
                };
                if let Err(err) = res {
                    self.set_last_error(err.to_string());
                }
            }
            DeckAction::ToggleStream => {
                let res = if self.streamer.lock().is_some() {
                    self.stop_streaming()
                } else {
                    self.start_streaming()
                };
                if let Err(err) = res {
                    self.set_last_error(err.to_string());
                }
            }
            DeckAction::SaveReplay => {
                if let Err(err) = self.save_replay_clip() {
                    self.set_last_error(err.to_string());
                }
            }
            DeckAction::ToggleMute(ch_id) => {
                let channels = self.audio_channels();
                if let Some(ch) = channels.iter().find(|c| c.id == ch_id) {
                    self.set_audio_channel(&ch_id, ch.volume, !ch.muted);
                }
            }
            DeckAction::TriggerPluginAction { plugin_id, action } => {
                self.dispatch_plugin_action(&plugin_id, &action, "");
            }
            DeckAction::TriggerVtuberExpression(expr) => {
                if let Some(ref p) = *self.pngtuber_service.lock() {
                    p.trigger_expression(&expr);
                }
                if let Some(ref v) = *self.vrm_service.lock() {
                    v.trigger_expression(&expr);
                }
                if let Some(ref l) = *self.live2d_service.lock() {
                    let _ = l.trigger_vts_hotkey(&expr);
                }
            }
            DeckAction::PlaySfx(_name) => {
                if let Some(ref ae) = *self.audio_engine.lock() {
                    ae.play_sfx_tone(880.0, 140);
                }
            }
            DeckAction::TogglePrivacyShield => {
                let _ = self.toggle_privacy_shield();
            }
            DeckAction::TakeSnapshot => {
                if let Err(err) = self.take_program_snapshot() {
                    self.set_last_error(err.to_string());
                }
            }
            DeckAction::DropMarker(label) => {
                let _ = self.drop_highlight_marker(&label);
            }
            DeckAction::PlaySoundPad(pad_id) => {
                if self.soundboard_play_pad(&pad_id).is_err() {
                    if let Some(ref ae) = *self.audio_engine.lock() {
                        ae.play_sfx_tone(660.0, 180);
                    }
                }
            }
        }
    }

    pub fn clip_list_media(&self) -> Vec<ClipFileEntry> {
        let out_dir = PathBuf::from(&self.config.read().output_dir);
        list_media_clips(&out_dir)
    }

    pub fn clip_job_status(&self) -> ClipJobStatus {
        self.clip_trimmer_service
            .lock()
            .as_ref()
            .map(ClipTrimmerService::status)
            .unwrap_or_default()
    }

    pub fn clip_export_async(
        &self,
        input_path: PathBuf,
        start_secs: f32,
        end_secs: f32,
        mode: ClipExportMode,
        title: String,
    ) {
        let out_dir = PathBuf::from(&self.config.read().output_dir).join("Clips");
        if let Some(ref srv) = *self.clip_trimmer_service.lock() {
            srv.export_async(ClipExportRequest {
                input_path,
                output_dir: out_dir,
                start_secs,
                end_secs,
                mode,
                title,
            });
        }
    }

    pub fn soundboard_pads(&self) -> Vec<SoundPad> {
        self.soundboard_service
            .lock()
            .as_ref()
            .map(SoundboardTtsService::pads)
            .unwrap_or_default()
    }

    pub fn soundboard_play_pad(&self, pad_id: &str) -> Result<()> {
        let (pcm, vol) = {
            let guard = self.soundboard_service.lock();
            let srv = guard
                .as_ref()
                .ok_or_else(|| anyhow!("Soundboard module is not active"))?;
            srv.render_pad_pcm(pad_id)?
        };
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.play_pcm_clip(pcm, 2, vol);
        }
        Ok(())
    }

    pub fn soundboard_speak_tts(&self, text: &str, rate: i32) -> Result<()> {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            anyhow::bail!("Enter text to speak via Windows SAPI TTS");
        }
        let srv_ref = self.audio_engine.lock();
        let has_audio = srv_ref.is_some();
        drop(srv_ref);
        if !has_audio {
            anyhow::bail!("AudioEngine unavailable");
        }
        // Generate SAPI WAV on short worker thread so UI stays 60fps; pass PCM directly when complete.
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(1);
        thread::Builder::new()
            .name("kanso-tts-worker".to_string())
            .spawn(move || {
                if let Ok(pcm) = synthesize_windows_tts_48k_stereo(&trimmed, rate) {
                    let _ = tx.try_send(pcm);
                }
            })?;
        if let Ok(pcm) = rx.recv_timeout(Duration::from_secs(4)) {
            if let Some(ref ae) = *self.audio_engine.lock() {
                ae.play_pcm_clip(pcm, 2, 0.9);
            }
        }
        Ok(())
    }

    pub fn auto_switcher_state(
        &self,
    ) -> Option<(bool, ForegroundWindowInfo, Vec<SceneSwitchRule>)> {
        let guard = self.auto_switcher_service.lock();
        guard
            .as_ref()
            .map(|s| (s.is_enabled(), s.last_foreground(), s.rules()))
    }

    pub fn auto_switcher_set_enabled(&self, enabled: bool) {
        if let Some(ref srv) = *self.auto_switcher_service.lock() {
            srv.set_enabled(enabled);
        }
    }

    pub fn auto_switcher_set_rules(&self, rules: Vec<SceneSwitchRule>) {
        if let Some(ref srv) = *self.auto_switcher_service.lock() {
            srv.set_rules(rules);
        }
    }

    pub fn virtual_cam_status(&self) -> Option<(VirtualCamStats, Option<(usize, Vec<bool>)>)> {
        let guard = self.virtual_cam_service.lock();
        guard.as_ref().map(|s| (s.stats(), s.qr_matrix().ok()))
    }

    pub fn browser_source_info(
        &self,
    ) -> Option<(BrowserSourceConfig, String, Option<String>, u64)> {
        let guard = self.browser_source_service.lock();
        guard
            .as_ref()
            .map(|s| (s.config(), s.status(), s.detected_browser(), s.frame_count()))
    }

    pub fn browser_source_set_config(&self, cfg: BrowserSourceConfig) {
        if let Some(ref srv) = *self.browser_source_service.lock() {
            srv.set_config(cfg);
        }
    }

    pub fn guest_collab_info(
        &self,
    ) -> Option<(
        String,
        Option<(usize, Vec<bool>)>,
        Vec<GuestSlotStatus>,
        Vec<AsioDriverInfo>,
    )> {
        let guard = self.guest_collab_service.lock();
        guard.as_ref().map(|s| {
            (
                s.invite_url(1),
                s.qr_matrix(1).ok(),
                s.slot_statuses(),
                s.asio_drivers().to_vec(),
            )
        })
    }

    pub fn guest_collab_invite_url(&self, slot: usize) -> Option<String> {
        self.guest_collab_service
            .lock()
            .as_ref()
            .map(|s| s.invite_url(slot))
    }

    pub fn guest_collab_start_srt(&self, slot: usize, url: &str) -> Result<()> {
        let mut guard = self.guest_collab_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Guest Collab module is not active"))?;
        srv.start_srt_guest(slot, url)
    }

    pub fn guest_collab_stop_srt(&self) {
        if let Some(ref mut srv) = *self.guest_collab_service.lock() {
            srv.stop_srt_guest();
        }
    }

    pub fn refresh_asio_drivers(&self) -> Vec<AsioDriverInfo> {
        probe_asio_drivers()
    }

    pub fn deck_status(&self) -> Option<(String, u16, Option<(usize, Vec<bool>)>, Option<usize>)> {
        let guard = self.deck_service.lock();
        guard.as_ref().map(|s| {
            (
                s.lan_url(),
                s.port(),
                s.qr_matrix().ok(),
                s.secondary_keyboard_active(),
            )
        })
    }

    pub fn deck_buttons(&self) -> Vec<DeckButton> {
        self.deck_service
            .lock()
            .as_ref()
            .map(StreamDeckService::buttons)
            .unwrap_or_default()
    }

    pub fn deck_bind_keyboard(&self, handle_id: usize) -> Result<()> {
        let mut guard = self.deck_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Stream Deck module is not active"))?;
        srv.start_secondary_keyboard(handle_id)
    }

    pub fn deck_unbind_keyboard(&self) {
        if let Some(ref mut srv) = *self.deck_service.lock() {
            srv.stop_secondary_keyboard();
        }
    }

    pub fn cast_status(&self) -> Option<(String, Option<(usize, Vec<bool>)>, CastStats)> {
        let guard = self.cast_service.lock();
        guard
            .as_ref()
            .map(|s| (s.lan_url(), s.qr_matrix().ok(), s.stats()))
    }

    pub fn cast_start_network_pull(&self, url: &str) -> Result<()> {
        let mut guard = self.cast_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Cast Device module is not active"))?;
        srv.start_network_pull(url, 1280, 720)
    }

    pub fn cast_stop_network_pull(&self) {
        if let Some(ref mut srv) = *self.cast_service.lock() {
            srv.stop_network_pull();
        }
    }

    pub fn cast_launch_android_scrcpy(&self, serial: Option<&str>) -> Result<()> {
        let mut guard = self.cast_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Cast Device module is not active"))?;
        srv.launch_android_usb_scrcpy(serial)
    }

    pub fn cast_webcam_urls(&self) -> Option<(String, String, Option<(usize, Vec<bool>)>)> {
        let guard = self.cast_service.lock();
        guard
            .as_ref()
            .map(|s| (s.webcam_lan_url(), s.webcam_usb_url(), s.webcam_qr_matrix().ok()))
    }

    pub fn cast_start_usb_webcam(&self, serial: Option<&str>) -> Result<String> {
        let mut guard = self.cast_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Aktifkan modul Webcam HP & Cast terlebih dahulu"))?;
        srv.start_android_usb_webcam(serial, true)
    }

    pub fn cast_stop_usb_webcam(&self) {
        if let Some(ref mut srv) = *self.cast_service.lock() {
            srv.stop_android_usb_webcam();
        }
    }

    pub fn cast_launch_android_camera_scrcpy(
        &self,
        serial: Option<&str>,
        facing_front: bool,
    ) -> Result<()> {
        let mut guard = self.cast_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Aktifkan modul Webcam HP & Cast terlebih dahulu"))?;
        srv.launch_android_usb_camera_scrcpy(serial, facing_front)
    }

    /// Auto-installs `mod.cast-device` and adds a Phone Webcam layer (PiP) onto the active scene.
    pub fn add_mobile_webcam_layer(&self, use_network_feed: bool) -> Result<String> {
        if !self.is_module_installed("mod.cast-device") {
            self.install_module("mod.cast-device")?;
        }
        let feed_id = if use_network_feed { "network" } else { "wireless" };
        let layer_name = if use_network_feed {
            "Webcam HP (DroidCam / IP LAN)".to_string()
        } else {
            "Webcam HP (USB / Wi-Fi)".to_string()
        };
        let scene_id = self.active_scene_id();
        let existing_id = self.scenes.read().iter().find(|s| s.id == scene_id).and_then(|s| {
            s.layers.iter().find_map(|l| match &l.source_kind {
                SourceKind::ModuleFeed {
                    module_id,
                    feed_id: fid,
                } if module_id == "mod.cast-device" && fid == feed_id => Some(l.id.clone()),
                _ => None,
            })
        });
        if let Some(id) = existing_id {
            return Ok(id);
        }
        let layer_id = format!("mobcam-{}", uuid::Uuid::new_v4().simple());
        let mut tr = LayerTransform::pip_bottom_right();
        tr.corner_radius = 14.0;
        self.add_layer(
            &scene_id,
            SceneLayer {
                id: layer_id.clone(),
                name: layer_name,
                source_kind: SourceKind::ModuleFeed {
                    module_id: "mod.cast-device".to_string(),
                    feed_id: feed_id.to_string(),
                },
                enabled: true,
                visibility: LayerVisibility::Both,
                landscape: tr.clone(),
                portrait: tr,
                filter: LayerFilter::default(),
            },
        );
        Ok(layer_id)
    }

    pub fn ai_config(&self) -> AiByokConfig {
        self.ai_config.read().clone()
    }

    pub fn set_ai_config(&self, cfg: AiByokConfig) {
        *self.ai_config.write() = cfg.clone();
        if self.is_module_installed("mod.ai-seo") {
            let path = self
                .module_manager
                .lock()
                .module_dir("mod.ai-seo")
                .join("config.json");
            let _ = save_ai_config(&path, &cfg);
        }
    }

    pub fn run_ai_seo(&self, req: &AiSeoRequest, use_ai_api: bool) -> Result<AiSeoResult> {
        let res = if use_ai_api {
            let cfg = self.ai_config.read().clone();
            generate_seo(&cfg, req)?
        } else {
            generate_seo_offline_template(req)
        };
        *self.ai_seo_last.write() = Some(res.clone());
        Ok(res)
    }

    pub fn last_ai_seo(&self) -> Option<AiSeoResult> {
        self.ai_seo_last.read().clone()
    }

    pub fn overlay_packs(&self) -> Vec<CustomOverlayPack> {
        self.overlay_packs.read().clone()
    }

    pub fn active_overlay_pack_id(&self) -> Option<String> {
        self.active_overlay_pack_id.read().clone()
    }

    pub fn set_active_overlay_pack(&self, id: Option<String>) {
        *self.active_overlay_pack_id.write() = id;
    }

    pub fn upsert_overlay_pack(&self, pack: CustomOverlayPack) {
        let mut packs = self.overlay_packs.write();
        if let Some(idx) = packs.iter().position(|p| p.id == pack.id) {
            packs[idx] = pack;
        } else {
            packs.push(pack);
        }
        let _ = save_overlay_packs(&packs, &overlay_packs_file_path());
    }

    pub fn reset_overlay_pack_to_default(&self, pack_id: &str) -> Result<CustomOverlayPack> {
        let builtin = builtin_overlay_presets()
            .into_iter()
            .find(|p| p.id == pack_id)
            .ok_or_else(|| anyhow::anyhow!("Preset bawaan '{pack_id}' tidak ditemukan"))?;
        self.upsert_overlay_pack(builtin.clone());
        Ok(builtin)
    }

    pub fn duplicate_overlay_pack(&self, pack_id: &str) -> Result<CustomOverlayPack> {
        let src = self
            .overlay_packs
            .read()
            .iter()
            .find(|p| p.id == pack_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Overlay pack '{pack_id}' tidak ditemukan"))?;
        let new_id = format!("pack-custom-{}", uuid::Uuid::new_v4().simple());
        let copy = CustomOverlayPack {
            id: new_id.clone(),
            name: format!("{} (Custom)", src.name),
            author: "Creator".to_string(),
            widgets: src.widgets,
        };
        self.upsert_overlay_pack(copy.clone());
        self.set_active_overlay_pack(Some(new_id));
        Ok(copy)
    }

    pub fn delete_custom_overlay_pack(&self, pack_id: &str) -> Result<()> {
        if is_builtin_overlay_pack_id(pack_id) {
            return Err(anyhow::anyhow!(
                "Preset overlay bawaan tidak dapat dihapus (gunakan Reset Bawaan)."
            ));
        }
        {
            let mut packs = self.overlay_packs.write();
            let before = packs.len();
            packs.retain(|p| p.id != pack_id);
            if packs.len() == before {
                return Err(anyhow::anyhow!("Pack kustom '{pack_id}' tidak ditemukan"));
            }
            let _ = save_overlay_packs(&packs, &overlay_packs_file_path());
        }
        if self.active_overlay_pack_id.read().as_deref() == Some(pack_id) {
            *self.active_overlay_pack_id.write() = None;
        }
        Ok(())
    }

    pub fn ensure_overlay_template_server(&self) -> Result<String> {
        if !self.is_module_installed("mod.overlay-builder") {
            let _ = self.install_module("mod.overlay-builder");
        } else {
            self.start_module_runtime("mod.overlay-builder")?;
        }
        self.overlay_templates_base_url()
            .ok_or_else(|| anyhow::anyhow!("Server template overlay lokal tidak berjalan"))
    }

    pub fn overlay_templates_base_url(&self) -> Option<String> {
        self.overlay_template_server
            .lock()
            .as_ref()
            .map(OverlayTemplateServer::base_url)
    }

    pub fn html_overlay_templates(&self) -> Vec<HtmlOverlayTemplate> {
        let user_dir = default_user_templates_dir();
        let bundled = resolve_bundled_templates_dir();
        let _ = seed_html_templates(bundled.as_deref(), &user_dir);
        list_available_html_templates(&user_dir)
    }

    pub fn open_overlay_templates_hub(&self) -> Result<String> {
        let base = self.ensure_overlay_template_server()?;
        let url = format!("{base}/index.html");
        open_url_in_os(&url);
        Ok(url)
    }

    pub fn open_html_overlay_template(&self, filename: &str) -> Result<String> {
        let base = self.ensure_overlay_template_server()?;
        let clean = filename.trim_start_matches('/');
        let url = format!("{base}/{clean}");
        open_url_in_os(&url);
        Ok(url)
    }

    pub fn open_overlay_templates_folder(&self) {
        let user_dir = default_user_templates_dir();
        let bundled = resolve_bundled_templates_dir();
        let _ = seed_html_templates(bundled.as_deref(), &user_dir);
        open_folder_in_os(&user_dir);
    }

    pub fn duplicate_html_overlay_template(
        &self,
        filename: &str,
        custom_label: &str,
    ) -> Result<HtmlOverlayTemplate> {
        let user_dir = default_user_templates_dir();
        let bundled = resolve_bundled_templates_dir();
        let _ = seed_html_templates(bundled.as_deref(), &user_dir);
        duplicate_html_template(&user_dir, filename, custom_label)
    }

    pub fn reset_html_overlay_template(&self, filename: &str) -> Result<()> {
        let user_dir = default_user_templates_dir();
        let bundled = resolve_bundled_templates_dir()
            .ok_or_else(|| anyhow::anyhow!("Folder sumber template bawaan tidak ditemukan"))?;
        reset_html_template_to_default(&bundled, &user_dir, filename)
    }

    pub fn delete_custom_html_overlay_template(&self, filename: &str) -> Result<()> {
        let user_dir = default_user_templates_dir();
        delete_custom_html_template(&user_dir, filename)
    }

    pub fn active_html_template_filename(&self) -> Option<String> {
        let (cfg, _, _, _) = self.browser_source_info()?;
        let base_match = self
            .overlay_templates_base_url()
            .is_some_and(|b| cfg.url.starts_with(&b));
        if !base_match && !cfg.url.starts_with("http://127.0.0.1:") {
            return None;
        }
        let target_scene_id = if self.is_studio_mode() {
            self.preview_scene_id()
        } else {
            self.active_scene_id()
        };
        let has_enabled_layer = self.scenes.read().iter().any(|s| {
            s.id == target_scene_id
                && s.layers.iter().any(|l| {
                    l.enabled
                        && matches!(
                            &l.source_kind,
                            SourceKind::ModuleFeed { module_id, feed_id }
                                if module_id == "mod.browser-source" && feed_id == "web"
                        )
                })
        });
        if !has_enabled_layer {
            return None;
        }
        let raw_tail = cfg.url.rsplit('/').next()?.split('?').next()?.trim();
        if raw_tail.ends_with(".html") || raw_tail.ends_with(".htm") {
            Some(raw_tail.to_string())
        } else {
            None
        }
    }

    pub fn deactivate_html_template_on_scene(&self, scene_id: &str) -> bool {
        let has_target = self.scenes.read().iter().any(|s| {
            s.id == scene_id
                && s.layers.iter().any(|l| {
                    matches!(
                        &l.source_kind,
                        SourceKind::ModuleFeed { module_id, feed_id }
                            if module_id == "mod.browser-source" && feed_id == "web"
                    )
                })
        });
        if !has_target {
            return false;
        }
        self.push_undo_snapshot();
        let mut changed = false;
        {
            let mut scenes = self.scenes.write();
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == scene_id) {
                let orig_len = scene.layers.len();
                scene.layers.retain(|l| {
                    !(l.name.starts_with("Overlay:")
                        && matches!(
                            &l.source_kind,
                            SourceKind::ModuleFeed { module_id, feed_id }
                                if module_id == "mod.browser-source" && feed_id == "web"
                        ))
                });
                if scene.layers.len() != orig_len {
                    changed = true;
                }
                for layer in &mut scene.layers {
                    if layer.enabled
                        && matches!(
                            &layer.source_kind,
                            SourceKind::ModuleFeed { module_id, feed_id }
                                if module_id == "mod.browser-source" && feed_id == "web"
                        )
                    {
                        layer.enabled = false;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.save_profile();
        }
        changed
    }

    pub fn apply_html_template_to_browser_source(
        &self,
        filename: &str,
        _title: &str,
    ) -> Result<String> {
        let base = self.ensure_overlay_template_server()?;
        let clean = filename.trim_start_matches('/');
        let url = format!("{base}/{clean}");
        if !self.is_module_installed("mod.browser-source") {
            self.install_module("mod.browser-source")?;
        } else {
            self.start_module_runtime("mod.browser-source")?;
        }
        let cfg = BrowserSourceConfig {
            url: url.clone(),
            width: 1280,
            height: 720,
            refresh_ms: 1500,
            use_headless_browser: detect_system_edge_or_chrome().is_some(),
        };
        self.browser_source_set_config(cfg);
        Ok(url)
    }

    pub fn generate_overlay_with_ai(&self, prompt: &str) -> Result<CustomOverlayPack> {
        let cfg = self.ai_config.read().clone();
        let pack = generate_pack_with_ai(&cfg, prompt)?;
        let id = pack.id.clone();
        self.upsert_overlay_pack(pack.clone());
        self.set_active_overlay_pack(Some(id));
        Ok(pack)
    }

    pub fn chat_pro_status(&self) -> ChatConnectorStatus {
        self.chat_service
            .lock()
            .as_ref()
            .map(LiveChatProService::status)
            .unwrap_or_default()
    }

    pub fn chat_pro_messages(&self) -> Vec<UnifiedChatMessage> {
        self.chat_service
            .lock()
            .as_ref()
            .map(LiveChatProService::messages)
            .unwrap_or_default()
    }

    pub fn chat_pro_theme(&self) -> ChatUiTheme {
        self.chat_service
            .lock()
            .as_ref()
            .map(LiveChatProService::theme)
            .unwrap_or_default()
    }

    pub fn set_chat_pro_theme(&self, theme: ChatUiTheme) {
        if let Some(ref srv) = *self.chat_service.lock() {
            srv.set_theme(theme);
        }
    }

    pub fn chat_pro_overlay_visible(&self) -> bool {
        self.chat_overlay_visible.load(Ordering::Relaxed)
    }

    pub fn set_chat_pro_overlay_visible(&self, visible: bool) {
        self.chat_overlay_visible.store(visible, Ordering::Relaxed);
    }

    pub fn chat_pro_connect_twitch(&self, ch: &str) -> Result<()> {
        let mut guard = self.chat_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Live Chat Pro module is not active"))?;
        srv.connect_twitch(ch)
    }

    pub fn chat_pro_connect_youtube(&self, video: &str, api_key: &str) -> Result<()> {
        let mut guard = self.chat_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Live Chat Pro module is not active"))?;
        srv.connect_youtube(video, api_key)
    }

    pub fn chat_pro_connect_tiktok(&self, ws_url: &str, handle: &str) -> Result<()> {
        let mut guard = self.chat_service.lock();
        let srv = guard
            .as_mut()
            .ok_or_else(|| anyhow!("Live Chat Pro module is not active"))?;
        srv.connect_tiktok_bridge(ws_url, handle)
    }

    pub fn chat_pro_push_test(&self, platform: ChatPlatform, author: &str, text: &str) {
        if let Some(ref srv) = *self.chat_service.lock() {
            srv.push_message(UnifiedChatMessage {
                id: uuid::Uuid::new_v4().to_string(),
                platform,
                author: author.to_string(),
                badge: "TEST".to_string(),
                text: text.to_string(),
                timestamp: chrono::Local::now().format("%H:%M").to_string(),
                is_donation: false,
                donation_label: String::new(),
            });
        }
    }

    pub fn chat_pro_disconnect_all(&self) {
        if let Some(ref mut srv) = *self.chat_service.lock() {
            srv.stop_all();
        }
    }

    pub fn subtitle_config(&self) -> SubtitleConfig {
        self.subtitle_service
            .lock()
            .as_ref()
            .map(AutoSubtitleService::config)
            .unwrap_or_default()
    }

    pub fn set_subtitle_config(&self, cfg: SubtitleConfig) {
        if let Some(ref sub) = *self.subtitle_service.lock() {
            sub.set_config(cfg);
        }
    }

    pub fn subtitle_status(&self) -> String {
        self.subtitle_service
            .lock()
            .as_ref()
            .map(AutoSubtitleService::status)
            .unwrap_or_else(|| "Inactive".to_string())
    }

    pub fn subtitle_cues(&self) -> Vec<SubtitleCue> {
        self.subtitle_service
            .lock()
            .as_ref()
            .map(AutoSubtitleService::cues)
            .unwrap_or_default()
    }

    pub fn subtitle_push_test_cue(&self, text: &str) {
        if let Some(ref sub) = *self.subtitle_service.lock() {
            sub.push_manual_cue(text, 0, 2500);
        }
    }

    pub fn subtitle_export_now(&self) -> Result<(PathBuf, PathBuf)> {
        let out_dir = PathBuf::from(&self.config.read().output_dir);
        let ts = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let base = out_dir.join(format!("KansoTranscript_{ts}"));
        let guard = self.subtitle_service.lock();
        let sub = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Auto-Subtitle module is not active"))?;
        sub.export_transcripts(&base)
    }

    pub fn subtitle_clear(&self) {
        if let Some(ref sub) = *self.subtitle_service.lock() {
            sub.clear();
        }
    }

    pub fn pngtuber_config(&self) -> PngTuberConfig {
        self.pngtuber_service
            .lock()
            .as_ref()
            .map(PngTuberService::config)
            .unwrap_or_default()
    }

    pub fn set_pngtuber_config(&self, cfg: PngTuberConfig) {
        if let Some(ref p) = *self.pngtuber_service.lock() {
            p.set_config(cfg);
        }
    }

    pub fn pngtuber_state(&self) -> Option<PngTuberState> {
        self.pngtuber_service
            .lock()
            .as_ref()
            .map(PngTuberService::current_state)
    }

    pub fn pngtuber_trigger_expression(&self, name: &str) {
        if let Some(ref p) = *self.pngtuber_service.lock() {
            p.trigger_expression(name);
        }
    }

    pub fn vrm_config(&self) -> VrmConfig {
        self.vrm_service
            .lock()
            .as_ref()
            .map(VrmVtuberService::config)
            .unwrap_or_default()
    }

    pub fn set_vrm_config(&self, cfg: VrmConfig) {
        if let Some(ref v) = *self.vrm_service.lock() {
            v.set_config(cfg);
        }
    }

    pub fn vrm_load_model(&self, path: &Path) -> Result<String> {
        let guard = self.vrm_service.lock();
        let v = guard
            .as_ref()
            .ok_or_else(|| anyhow!("VRM 3D module is not active"))?;
        v.load_model_file(path)
    }

    pub fn vrm_clear_model(&self) {
        if let Some(ref v) = *self.vrm_service.lock() {
            v.clear_custom_model();
        }
    }

    pub fn vrm_status(&self) -> Option<(u16, String, VmcTrackingState)> {
        self.vrm_service
            .lock()
            .as_ref()
            .map(|v| (v.vmc_port(), v.active_model_label(), v.tracking_snapshot()))
    }

    pub fn live2d_vts_url(&self) -> String {
        self.live2d_service
            .lock()
            .as_ref()
            .map(Live2dHybridService::vts_url)
            .unwrap_or_else(|| "ws://127.0.0.1:8001".to_string())
    }

    pub fn set_live2d_vts_url(&self, url: &str) {
        if let Some(ref l) = *self.live2d_service.lock() {
            l.set_vts_url(url);
        }
    }

    pub fn live2d_vts_status(&self) -> String {
        self.live2d_service
            .lock()
            .as_ref()
            .map(Live2dHybridService::vts_status)
            .unwrap_or_else(|| "Inactive".to_string())
    }

    pub fn live2d_sync_hotkeys(&self) -> Result<Vec<VtsHotkeyInfo>> {
        let guard = self.live2d_service.lock();
        let l = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Live2D module is not active"))?;
        l.sync_vts_hotkeys()
    }

    pub fn live2d_hotkeys(&self) -> Vec<VtsHotkeyInfo> {
        self.live2d_service
            .lock()
            .as_ref()
            .map(Live2dHybridService::hotkeys)
            .unwrap_or_default()
    }

    pub fn live2d_trigger_hotkey(&self, id: &str) -> Result<()> {
        let guard = self.live2d_service.lock();
        let l = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Live2D module is not active"))?;
        l.trigger_vts_hotkey(id)
    }

    pub fn live2d_probe_sdk(&self) -> Option<CubismSdkProbeResult> {
        self.live2d_service
            .lock()
            .as_ref()
            .map(Live2dHybridService::probe_cubism_sdk)
    }

    pub fn live2d_inspect_model3(&self, path: &Path) -> Result<Model3Summary> {
        parse_model3_json(path)
    }

    pub fn last_session_recap(&self) -> Option<SessionRecap> {
        self.last_session_recap.read().clone()
    }

    pub fn clear_session_recap(&self) {
        *self.last_session_recap.write() = None;
    }

    pub fn start_mic_loopback_test(&self, duration_secs: u32) {
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.start_mic_loopback_test(duration_secs);
        }
    }

    pub fn stop_mic_loopback_test(&self) {
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.stop_mic_loopback_test();
        }
    }

    pub fn mic_loopback_status(&self) -> (bool, bool, f32, f32) {
        self.audio_engine
            .lock()
            .as_ref()
            .map(AudioEngine::mic_loopback_status)
            .unwrap_or((false, false, 0.0, DB_FLOOR))
    }

    pub fn mic_loopback_outcome(&self) -> MicLoopbackOutcome {
        self.audio_engine
            .lock()
            .as_ref()
            .map(AudioEngine::mic_loopback_outcome)
            .unwrap_or(MicLoopbackOutcome::Idle)
    }

    pub fn has_echo_risk(&self) -> bool {
        self.audio_engine
            .lock()
            .as_ref()
            .map(AudioEngine::has_echo_risk)
            .unwrap_or(false)
    }

    pub fn run_preflight_check(&self, probe_network: bool) -> PreFlightReport {
        let scenes = self.scenes();
        let active_id = self.active_scene_id();
        let active_scene = scenes.iter().find(|s| s.id == active_id);
        let has_capture_source = self.selected_target().is_some()
            || active_scene
                .map(|s| {
                    s.layers.iter().any(|l| {
                        l.enabled
                            && matches!(
                                l.source_kind,
                                SourceKind::DisplayCapture
                                    | SourceKind::WindowCapture
                                    | SourceKind::Webcam { .. }
                                    | SourceKind::ModuleFeed { .. }
                                    | SourceKind::MediaVideo { .. }
                                    | SourceKind::Image { .. }
                            )
                    })
                })
                .unwrap_or(false);

        let scfg = self.stream_config();
        let enabled_targets: Vec<StreamTarget> = scfg
            .targets
            .iter()
            .filter(|t| t.enabled && !t.ingest_url.trim().is_empty())
            .cloned()
            .collect();
        let has_enabled_stream_target = !enabled_targets.is_empty();
        let has_stream_key = enabled_targets
            .iter()
            .any(|t| !t.stream_key.trim().is_empty() || matches!(t.protocol, StreamProtocol::Srt | StreamProtocol::Whip));

        let channels = self.audio_channels();
        let mic = channels.iter().find(|c| {
            matches!(c.source_kind, core_types::AudioSourceKind::Microphone)
                || c.id.to_ascii_lowercase().contains("mic")
        });
        let mic_ready = mic.map(|c| c.active).unwrap_or(false);
        let mic_muted = mic.map(|c| c.muted).unwrap_or(false);
        let rnnoise_enabled = mic.map(|c| c.dsp.noise_suppression).unwrap_or(false);
        let echo_risk = self.has_echo_risk();

        let (network_reachable, network_rtt_ms, estimated_upload_kbps) = if probe_network {
            probe_stream_endpoint_rtt(enabled_targets.first())
        } else {
            (false, None, None)
        };

        let est = estimated_upload_kbps.unwrap_or_else(|| self.config.read().video_bitrate_kbps.saturating_add(1500));
        let (rec_br, rec_size, rec_lbl) = recommend_stream_profile_for_upload(est);

        PreFlightReport {
            has_capture_source,
            has_enabled_stream_target,
            has_stream_key,
            mic_ready,
            mic_muted,
            rnnoise_enabled,
            echo_risk,
            network_reachable,
            network_rtt_ms,
            estimated_upload_kbps,
            recommended_bitrate_kbps: rec_br,
            recommended_size: rec_size,
            recommendation_label: rec_lbl.to_string(),
        }
    }

    pub fn apply_preflight_recommendations(
        &self,
        bitrate_kbps: u32,
        size: StreamOutputSize,
        enable_auto: bool,
    ) -> Result<()> {
        let mut next = self.stream_config();
        next.dynamic_bitrate = enable_auto;
        next.auto_stream_size = enable_auto;
        next.max_bitrate_kbps = bitrate_kbps.clamp(500, 12_000);
        next.stream_output_size = size;
        next.min_bitrate_kbps = next.min_bitrate_kbps.min(next.max_bitrate_kbps.saturating_sub(300).max(500));
        self.update_stream_config(next)
    }

    /// 1-click beginner audio balance: Podcast voice clarity on Mic + Auto-Ducking on Desktop + -1 dB Master Limiter.
    pub fn apply_beginner_audio_balance(&self) -> String {
        let channels = self.audio_channels();
        let mut updated_mic = 0usize;
        for ch in channels {
            let is_mic = matches!(ch.source_kind, core_types::AudioSourceKind::Microphone)
                || ch.id.to_ascii_lowercase().contains("mic");
            let mut dsp = ch.dsp.clone();
            if is_mic {
                dsp.noise_suppression = true;
                dsp.noise_gate_enabled = true;
                dsp.noise_gate_threshold_db = -45.0;
                dsp.compressor_enabled = true;
                dsp.compressor_threshold_db = -18.0;
                dsp.compressor_ratio = 4.0;
                dsp.limiter_enabled = true;
                dsp.limiter_ceiling_db = -1.0;
                dsp.monitor_enabled = false;
                dsp.enhance.preset = "Podcast".to_string();
                dsp.enhance.deesser_enabled = true;
                self.set_channel_dsp(&ch.id, dsp);
                if ch.muted || ch.volume < 0.85 {
                    self.set_audio_channel(&ch.id, ch.volume.max(1.0), false);
                }
                updated_mic += 1;
            } else {
                dsp.enhance.auto_duck_enabled = true;
                dsp.enhance.auto_duck_db = -8.0;
                self.set_channel_dsp(&ch.id, dsp);
                if ch.volume > 0.80 {
                    self.set_audio_channel(&ch.id, 0.78, ch.muted);
                }
            }
        }
        let mut mb = self.master_bus();
        mb.limiter_enabled = true;
        mb.ceiling_db = -1.0;
        mb.target_lufs = -14.0;
        self.set_master_bus(mb);
        format!("Audio Seimbang Aktif ({updated_mic} Mic: RNNoise+Comp+Auto-Duck ON, Monitor OFF)")
    }

    /// 1-click Starter Scene Pack: populates 5 ready-to-live scenes cleanly (undoable with Ctrl+Z).
    pub fn apply_starter_scene_pack(&self, kind: StarterScenePackKind) -> Result<usize> {
        self.push_undo_snapshot();
        match kind {
            StarterScenePackKind::MobileGamingCast => {
                if !self.is_module_installed("mod.cast-device") {
                    self.install_module("mod.cast-device")?;
                }
            }
            StarterScenePackKind::VtuberPngTuber => {
                if !self.is_module_installed("mod.pngtuber") {
                    self.install_module("mod.pngtuber")?;
                }
            }
            _ => {}
        }

        let cams = self.webcams();
        let cam_src = cams
            .first()
            .map(|w| SourceKind::Webcam {
                device_index: w.index,
                device_name: w.name.clone(),
            });

        let stamp = uuid::Uuid::new_v4().simple().to_string();
        let mk_id = |tag: &str| format!("pack-{tag}-{}", &stamp[..6]);
        let make_text = |id: &str, name: &str, txt: &str, y: f32| SceneLayer {
            id: id.to_string(),
            name: name.to_string(),
            source_kind: SourceKind::Text {
                content: txt.to_string(),
                font_size: 40.0,
                color: [248, 250, 252, 255],
                bg_color: Some([15, 23, 42, 210]),
            },
            enabled: true,
            visibility: LayerVisibility::Both,
            landscape: LayerTransform {
                x: 0.14,
                y,
                w: 0.72,
                h: 0.18,
                ..LayerTransform::full_canvas()
            },
            portrait: LayerTransform {
                x: 0.08,
                y,
                w: 0.84,
                h: 0.16,
                ..LayerTransform::full_canvas()
            },
            filter: LayerFilter::default(),
        };
        let make_bg = |id: &str, a: [u8; 4], b: [u8; 4]| SceneLayer {
            id: id.to_string(),
            name: "Latar Gradasi".to_string(),
            source_kind: SourceKind::ColorBackdrop { color_a: a, color_b: b },
            enabled: true,
            visibility: LayerVisibility::Both,
            landscape: LayerTransform::full_canvas(),
            portrait: LayerTransform::full_canvas(),
            filter: LayerFilter::default(),
        };

        let mut main_layers = Vec::new();
        let main_name = match kind {
            StarterScenePackKind::GamingPc => {
                main_layers.push(SceneLayer {
                    id: mk_id("gamecap"),
                    name: "Layar Game / PC".to_string(),
                    source_kind: SourceKind::DisplayCapture,
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                });
                if let Some(csrc) = cam_src.clone() {
                    let mut tr = LayerTransform::pip_bottom_right();
                    tr.corner_radius = 12.0;
                    main_layers.push(SceneLayer {
                        id: mk_id("cam"),
                        name: "Kamera Facecam".to_string(),
                        source_kind: csrc,
                        enabled: true,
                        visibility: LayerVisibility::Both,
                        landscape: tr.clone(),
                        portrait: tr,
                        filter: LayerFilter::default(),
                    });
                }
                "Gameplay + Facecam"
            }
            StarterScenePackKind::MobileGamingCast => {
                main_layers.push(SceneLayer {
                    id: mk_id("mobcast"),
                    name: "Layar HP (Cast Device)".to_string(),
                    source_kind: SourceKind::ModuleFeed {
                        module_id: "mod.cast-device".to_string(),
                        feed_id: "wireless".to_string(),
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                });
                if let Some(csrc) = cam_src.clone() {
                    let mut tr = LayerTransform::pip_bottom_right();
                    tr.corner_radius = 12.0;
                    main_layers.push(SceneLayer {
                        id: mk_id("mcam"),
                        name: "Kamera Facecam".to_string(),
                        source_kind: csrc,
                        enabled: true,
                        visibility: LayerVisibility::Both,
                        landscape: tr.clone(),
                        portrait: tr,
                        filter: LayerFilter::default(),
                    });
                }
                "Mobile Game (Cast HP)"
            }
            StarterScenePackKind::JustChattingPodcast => {
                main_layers.push(make_bg(&mk_id("chatbg"), [19, 24, 38, 255], [45, 27, 78, 255]));
                if let Some(csrc) = cam_src.clone() {
                    let mut tr = LayerTransform {
                        x: 0.08,
                        y: 0.08,
                        w: 0.84,
                        h: 0.84,
                        corner_radius: 16.0,
                        ..LayerTransform::full_canvas()
                    };
                    tr.corner_radius = 16.0;
                    main_layers.push(SceneLayer {
                        id: mk_id("fullcam"),
                        name: "Kamera Ngobrol Utama".to_string(),
                        source_kind: csrc,
                        enabled: true,
                        visibility: LayerVisibility::Both,
                        landscape: tr.clone(),
                        portrait: tr,
                        filter: LayerFilter::default(),
                    });
                } else {
                    main_layers.push(make_text(&mk_id("chattxt"), "Banner Ngobrol", "JUST CHATTING — MARI NGOBROL!", 0.40));
                }
                "Ngobrol Utama (Full Cam)"
            }
            StarterScenePackKind::VtuberPngTuber => {
                main_layers.push(SceneLayer {
                    id: mk_id("vtcap"),
                    name: "Layar Konten / Game".to_string(),
                    source_kind: SourceKind::DisplayCapture,
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: LayerTransform::full_canvas(),
                    portrait: LayerTransform::full_canvas(),
                    filter: LayerFilter::default(),
                });
                let mut tr = LayerTransform::pip_bottom_right();
                tr.corner_radius = 14.0;
                main_layers.push(SceneLayer {
                    id: mk_id("pngav"),
                    name: "Avatar PNGTuber".to_string(),
                    source_kind: SourceKind::ModuleFeed {
                        module_id: "mod.pngtuber".to_string(),
                        feed_id: "avatar".to_string(),
                    },
                    enabled: true,
                    visibility: LayerVisibility::Both,
                    landscape: tr.clone(),
                    portrait: tr,
                    filter: LayerFilter::default(),
                });
                "VTuber Stage + PNGTuber"
            }
        };

        let chat_overlay = SceneLayer {
            id: mk_id("chatov"),
            name: "Live Chat Overlay".to_string(),
            source_kind: SourceKind::ChatOverlay,
            enabled: true,
            visibility: LayerVisibility::StreamOnly,
            landscape: LayerTransform {
                x: 0.03,
                y: 0.56,
                w: 0.30,
                h: 0.36,
                ..LayerTransform::full_canvas()
            },
            portrait: LayerTransform {
                x: 0.04,
                y: 0.62,
                w: 0.92,
                h: 0.24,
                ..LayerTransform::full_canvas()
            },
            filter: LayerFilter::default(),
        };
        main_layers.push(chat_overlay);

        let main_id = mk_id("main");
        let built = vec![
            Scene {
                id: mk_id("start"),
                name: "1. Starting Soon".to_string(),
                layers: vec![
                    make_bg(&mk_id("sbg"), [15, 23, 42, 255], [30, 58, 138, 255]),
                    make_text(&mk_id("stxt"), "Teks Mulai", "STREAM SEGERA DIMULAI — SIAPKAN CEMILAN!", 0.38),
                ],
            },
            Scene {
                id: mk_id("chat"),
                name: "2. Just Chatting".to_string(),
                layers: {
                    let mut ls = vec![
                        make_bg(&mk_id("jbg"), [20, 20, 34, 255], [67, 20, 70, 255]),
                        make_text(&mk_id("jtxt"), "Lower Third", "SAPA PENONTON & CEK CHAT DULU", 0.78),
                    ];
                    if let Some(csrc) = cam_src {
                        let mut tr = LayerTransform {
                            x: 0.14,
                            y: 0.10,
                            w: 0.72,
                            h: 0.64,
                            corner_radius: 16.0,
                            ..LayerTransform::full_canvas()
                        };
                        tr.corner_radius = 16.0;
                        ls.push(SceneLayer {
                            id: mk_id("jcam"),
                            name: "Kamera Ngobrol".to_string(),
                            source_kind: csrc,
                            enabled: true,
                            visibility: LayerVisibility::Both,
                            landscape: tr.clone(),
                            portrait: tr,
                            filter: LayerFilter::default(),
                        });
                    }
                    ls
                },
            },
            Scene {
                id: main_id.clone(),
                name: format!("3. {main_name}"),
                layers: main_layers,
            },
            Scene {
                id: mk_id("brb"),
                name: "4. BRB (Istirahat)".to_string(),
                layers: vec![
                    make_bg(&mk_id("bbg"), [18, 24, 32, 255], [15, 118, 110, 255]),
                    make_text(&mk_id("btxt"), "Teks BRB", "SEBENTAR YA (BRB) — JANGAN KE MANA-MANA!", 0.40),
                ],
            },
            Scene {
                id: mk_id("end"),
                name: "5. Stream Ending".to_string(),
                layers: vec![
                    make_bg(&mk_id("ebg"), [24, 24, 37, 255], [131, 24, 67, 255]),
                    make_text(&mk_id("etxt"), "Teks Penutup", "TERIMA KASIH SUDAH MENONTON! SAMPAI JUMPA!", 0.40),
                ],
            },
        ];
        let count = built.len();
        {
            let mut sc = self.scenes.write();
            *sc = built;
        }
        self.set_active_scene(&main_id);
        self.sync_webcam_sessions();
        Ok(count)
    }

    /// 1-column Donation Alert Wizard (Saweria / Trakteer / Sociabuzz / Bagibagi / StreamElements).
    pub fn setup_donation_alert_url(
        &self,
        provider_label: &str,
        overlay_url: &str,
    ) -> Result<String> {
        let trimmed = overlay_url.trim();
        let low = trimmed.to_ascii_lowercase();
        if !low.starts_with("http://") && !low.starts_with("https://") {
            anyhow::bail!("Masukkan URL overlay alert yang valid diawali https:// atau http://");
        }
        if !self.is_module_installed("mod.browser-source") {
            self.install_module("mod.browser-source")?;
        } else {
            self.start_module_runtime("mod.browser-source")?;
        }
        self.browser_source_set_config(BrowserSourceConfig {
            url: trimmed.to_string(),
            width: 800,
            height: 280,
            refresh_ms: 1200,
            use_headless_browser: detect_system_edge_or_chrome().is_some(),
        });
        let scene_id = self.active_scene_id();
        let already = self.scenes.read().iter().any(|s| {
            s.id == scene_id
                && s.layers.iter().any(|l| {
                    matches!(
                        &l.source_kind,
                        SourceKind::ModuleFeed { module_id, feed_id }
                            if module_id == "mod.browser-source" && feed_id == "web"
                    )
                })
        });
        if !already {
            let tr = LayerTransform {
                x: 0.25,
                y: 0.04,
                w: 0.50,
                h: 0.24,
                ..LayerTransform::full_canvas()
            };
            self.add_layer(
                &scene_id,
                SceneLayer {
                    id: format!("donasi-{}", &uuid::Uuid::new_v4().simple().to_string()[..6]),
                    name: format!("Alert Donasi ({provider_label})"),
                    source_kind: SourceKind::ModuleFeed {
                        module_id: "mod.browser-source".to_string(),
                        feed_id: "web".to_string(),
                    },
                    enabled: true,
                    visibility: LayerVisibility::StreamOnly,
                    landscape: tr.clone(),
                    portrait: LayerTransform {
                        x: 0.08,
                        y: 0.06,
                        w: 0.84,
                        h: 0.20,
                        ..LayerTransform::full_canvas()
                    },
                    filter: LayerFilter::default(),
                },
            );
        }
        self.save_profile();
        Ok(format!("Overlay alert {provider_label} terpasang di adegan aktif"))
    }

    pub fn simulate_test_donation_alert(&self, donor: &str, amount: &str, message: &str) {
        if let Some(ref ae) = *self.audio_engine.lock() {
            ae.play_sfx_tone(880.0, 220);
        }
        let payload = serde_json::json!({
            "donor": donor,
            "amount": amount,
            "message": message,
        })
        .to_string();
        self.dispatch_plugin_action("id-donations", "test_donation", &payload);
        self.dispatch_plugin_action("stream-alerts", "test_alert", &payload);
        if self.is_module_installed("mod.live-chat-pro") {
            self.chat_pro_push_test(
                ChatPlatform::YouTube,
                donor,
                &format!("[TEST DONASI {amount}] {message}"),
            );
        }
    }

    pub fn is_island_active(&self) -> bool {
        if !self.is_module_installed("mod.kanso-island") {
            return false;
        }
        self.island_service
            .lock()
            .as_ref()
            .map(|s| s.config().enabled)
            .unwrap_or(false)
    }

    pub fn set_island_enabled(&self, enabled: bool) -> Result<()> {
        if enabled {
            if !self.is_module_installed("mod.kanso-island") {
                self.install_module("mod.kanso-island")?;
            }
            if let Some(ref srv) = *self.island_service.lock() {
                let mut cfg = srv.config();
                cfg.enabled = true;
                srv.set_config(cfg);
            }
        } else {
            if let Some(ref srv) = *self.island_service.lock() {
                let cfg = srv.config();
                srv.set_config(cfg);
            }
            if self.is_module_installed("mod.kanso-island") {
                self.uninstall_module("mod.kanso-island")?;
            }
        }
        Ok(())
    }

    pub fn island_config(&self) -> IslandConfig {
        self.island_service
            .lock()
            .as_ref()
            .map(IslandService::config)
            .unwrap_or_default()
    }

    pub fn set_island_config(&self, cfg: IslandConfig) {
        let want_enabled = cfg.enabled;
        let mut persist_cfg = cfg;
        persist_cfg.enabled = true;
        if let Some(ref srv) = *self.island_service.lock() {
            srv.set_config(persist_cfg.clone());
        }
        if !want_enabled {
            let _ = self.set_island_enabled(false);
        } else if !self.is_module_installed("mod.kanso-island") {
            if self.install_module("mod.kanso-island").is_ok() {
                if let Some(ref srv) = *self.island_service.lock() {
                    srv.set_config(persist_cfg);
                }
            }
        }
    }

    pub fn island_snapshot_context(&self) -> StudioContextSnapshot {
        let rec_cfg = self.config();
        let rec_stats = self.recording_stats();
        let stream_stats = self.stream_stats();
        let replay_stats = self.replay_stats();
        let scenes_vec = self.scenes();
        let active_scene_id = self.active_scene_id();
        let active_scene_name = scenes_vec
            .iter()
            .find(|s| s.id == active_scene_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| active_scene_id.clone());

        let channels = self.audio_channels();
        let mic = channels.iter().find(|c| {
            matches!(c.source_kind, core_types::AudioSourceKind::Microphone)
                || c.id.to_ascii_lowercase().contains("mic")
        });

        let (fps, drop_pct, bitrate_kbps) = if stream_stats.is_streaming {
            let fps = if stream_stats.current_fps > 0.0 {
                stream_stats.current_fps.round() as u32
            } else {
                rec_cfg.fps
            };
            let total = stream_stats.frames_sent + stream_stats.frames_dropped;
            let drop = if total > 0 {
                (stream_stats.frames_dropped as f32 / total as f32) * 100.0
            } else {
                0.0
            };
            let bitrate = if stream_stats.active_bitrate_kbps > 0 {
                stream_stats.active_bitrate_kbps
            } else {
                rec_cfg.video_bitrate_kbps
            };
            (fps, drop, bitrate)
        } else {
            let fps = if rec_stats.is_recording && rec_stats.current_fps > 0.0 {
                rec_stats.current_fps.round() as u32
            } else {
                rec_cfg.fps
            };
            let total = rec_stats.frames_encoded + rec_stats.frames_dropped;
            let drop = if total > 0 {
                (rec_stats.frames_dropped as f32 / total as f32) * 100.0
            } else {
                0.0
            };
            (fps, drop, rec_cfg.video_bitrate_kbps)
        };

        let recent_chat = self
            .chat_pro_messages()
            .into_iter()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| format!("{}: {}", m.author, m.text))
            .collect();

        StudioContextSnapshot {
            is_streaming: stream_stats.is_streaming,
            is_recording: rec_stats.is_recording,
            is_paused: rec_stats.is_paused,
            replay_running: replay_stats.is_running,
            studio_mode: self.is_studio_mode(),
            privacy_shield: self.is_privacy_shield_active(),
            fps,
            drop_pct,
            bitrate_kbps,
            encoder_name: format!("{:?}", rec_cfg.encoder),
            canvas_label: format!("{}x{}", rec_cfg.width, rec_cfg.height),
            active_scene_id,
            active_scene_name,
            scenes: scenes_vec.into_iter().map(|s| (s.id, s.name)).collect(),
            mic_muted: mic.map(|c| c.muted).unwrap_or(false),
            mic_rnnoise: mic.map(|c| c.dsp.noise_suppression).unwrap_or(false),
            mic_compressor: mic.map(|c| c.dsp.compressor_enabled).unwrap_or(false),
            master_lufs: self.master_lufs(),
            health_alerts: self.health_alerts(),
            active_overlay: self
                .active_html_template_filename()
                .or_else(|| self.active_overlay_pack_id()),
            recent_chat,
        }
    }

    pub fn island_ask_assistant(&self, query: &str, force_ai: bool) -> IslandAssistantReply {
        let ctx = self.island_snapshot_context();
        let ai_cfg = self.ai_config();
        let now = IslandService::now_hhmm();
        if let Some(ref srv) = *self.island_service.lock() {
            srv.push_history(IslandChatEntry {
                role: "user".to_string(),
                text: query.trim().to_string(),
                source: String::new(),
                actions: Vec::new(),
                timestamp: now.clone(),
            });
        }
        let reply = ask_island_assistant(query, &ctx, &ai_cfg, force_ai);
        if let Some(ref srv) = *self.island_service.lock() {
            srv.push_history(IslandChatEntry {
                role: "assistant".to_string(),
                text: reply.reply.clone(),
                source: if reply.used_ai { "AI" } else { "Lokal 0ms" }.to_string(),
                actions: reply.actions.clone(),
                timestamp: IslandService::now_hhmm(),
            });
        }
        reply
    }

    pub fn island_execute_action(&self, action: IslandToolAction) -> Result<String> {
        match action {
            IslandToolAction::SwitchScene {
                scene_id,
                scene_name,
            } => {
                let scenes = self.scenes();
                let found = scenes
                    .iter()
                    .find(|s| s.id == scene_id)
                    .or_else(|| {
                        let name_low = scene_name.to_ascii_lowercase();
                        scenes
                            .iter()
                            .find(|s| s.name.to_ascii_lowercase() == name_low || s.name.to_ascii_lowercase().contains(&name_low))
                    })
                    .cloned()
                    .ok_or_else(|| anyhow!("Adegan '{}' tidak ditemukan", scene_name))?;
                self.set_active_scene(&found.id);
                Ok(format!("Pindah ke adegan '{}'", found.name))
            }
            IslandToolAction::ToggleMicMute { muted } => {
                let channels = self.audio_channels();
                let mics: Vec<_> = channels
                    .into_iter()
                    .filter(|c| {
                        matches!(c.source_kind, core_types::AudioSourceKind::Microphone)
                            || c.id.to_ascii_lowercase().contains("mic")
                    })
                    .collect();
                if mics.is_empty() {
                    anyhow::bail!("Kanal mikrofon tidak ditemukan");
                }
                for ch in mics {
                    self.set_audio_channel(&ch.id, ch.volume, muted);
                }
                Ok(if muted {
                    "Mikrofon dibisukan".to_string()
                } else {
                    "Mikrofon dibuka (unmute)".to_string()
                })
            }
            IslandToolAction::ToggleMicRnnoise { enabled } => {
                let channels = self.audio_channels();
                let mics: Vec<_> = channels
                    .into_iter()
                    .filter(|c| {
                        matches!(c.source_kind, core_types::AudioSourceKind::Microphone)
                            || c.id.to_ascii_lowercase().contains("mic")
                    })
                    .collect();
                if mics.is_empty() {
                    anyhow::bail!("Kanal mikrofon tidak ditemukan");
                }
                for ch in mics {
                    let mut dsp = ch.dsp.clone();
                    dsp.noise_suppression = enabled;
                    self.set_channel_dsp(&ch.id, dsp);
                }
                Ok(if enabled {
                    "RNNoise mikrofon diaktifkan".to_string()
                } else {
                    "RNNoise mikrofon dimatikan".to_string()
                })
            }
            IslandToolAction::ToggleMicCompressor { enabled } => {
                let channels = self.audio_channels();
                let mics: Vec<_> = channels
                    .into_iter()
                    .filter(|c| {
                        matches!(c.source_kind, core_types::AudioSourceKind::Microphone)
                            || c.id.to_ascii_lowercase().contains("mic")
                    })
                    .collect();
                if mics.is_empty() {
                    anyhow::bail!("Kanal mikrofon tidak ditemukan");
                }
                for ch in mics {
                    let mut dsp = ch.dsp.clone();
                    dsp.compressor_enabled = enabled;
                    self.set_channel_dsp(&ch.id, dsp);
                }
                Ok(if enabled {
                    "Compressor mikrofon diaktifkan".to_string()
                } else {
                    "Compressor mikrofon dimatikan".to_string()
                })
            }
            IslandToolAction::QuickFixHealthAlert { kind } => self.quick_fix_health_alert(kind),
            IslandToolAction::TogglePrivacyShield => {
                let active = self.toggle_privacy_shield();
                Ok(if active {
                    "Mode Privasi diaktifkan".to_string()
                } else {
                    "Mode Privasi dimatikan".to_string()
                })
            }
            IslandToolAction::SaveReplayClip => {
                let path = self.save_replay_clip()?;
                Ok(format!("Klip replay tersimpan: {}", path.display()))
            }
            IslandToolAction::DropHighlightMarker { label } => {
                let marker = self.drop_highlight_marker(&label);
                Ok(format!("Highlight '{}' ditandai", marker.label))
            }
            IslandToolAction::TakeSnapshot => {
                let path = self.take_program_snapshot()?;
                Ok(format!("Snapshot tersimpan: {}", path.display()))
            }
            IslandToolAction::StartRecording => {
                self.start_recording()?;
                Ok("Rekaman dimulai".to_string())
            }
            IslandToolAction::StopRecording => {
                self.stop_recording()?;
                Ok("Rekaman dihentikan".to_string())
            }
            IslandToolAction::StartLive => {
                self.start_streaming()?;
                Ok("Livestream dimulai".to_string())
            }
            IslandToolAction::StopLive => {
                self.stop_streaming()?;
                Ok("Livestream dihentikan".to_string())
            }
            IslandToolAction::ToggleStudioMode => {
                let next = !self.is_studio_mode();
                self.set_studio_mode(next);
                Ok(if next {
                    "Studio Mode diaktifkan".to_string()
                } else {
                    "Studio Mode dimatikan".to_string()
                })
            }
            IslandToolAction::SetCanvasPreset { preset } => {
                self.set_canvas_mode(preset)?;
                Ok(format!("Preset kanvas diubah ke {:?}", preset))
            }
            IslandToolAction::DeactivateOverlay => {
                let scene_id = self.active_scene_id();
                let removed = self.deactivate_html_template_on_scene(&scene_id);
                self.set_active_overlay_pack(None);
                Ok(if removed {
                    "Overlay adegan dinonaktifkan".to_string()
                } else {
                    "Overlay aktif dibersihkan".to_string()
                })
            }
            IslandToolAction::StartTimer { label, minutes } => {
                let secs = u64::from(minutes.max(1)) * 60;
                self.island_start_timer(&label, secs);
                Ok(format!("Timer '{}' {} menit dimulai", label, minutes.max(1)))
            }
            IslandToolAction::AddNote { text } => {
                self.island_add_note(&text);
                Ok(format!("Catatan ditambahkan: {}", text.trim()))
            }
        }
    }

    pub fn island_history(&self) -> Vec<IslandChatEntry> {
        self.island_service
            .lock()
            .as_ref()
            .map(IslandService::history)
            .unwrap_or_default()
    }

    pub fn island_clear_history(&self) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.clear_history();
        }
    }

    pub fn island_notes(&self) -> Vec<IslandNoteItem> {
        self.island_service
            .lock()
            .as_ref()
            .map(IslandService::notes)
            .unwrap_or_default()
    }

    pub fn island_add_note(&self, text: &str) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.add_note(text);
        }
    }

    pub fn island_toggle_note(&self, id: &str) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.toggle_note(id);
        }
    }

    pub fn island_delete_note(&self, id: &str) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.delete_note(id);
        }
    }

    pub fn island_timer(&self) -> IslandTimerState {
        self.island_service
            .lock()
            .as_ref()
            .map(IslandService::timer)
            .unwrap_or_default()
    }

    pub fn island_start_timer(&self, label: &str, secs: u64) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.start_timer(label, secs);
        }
    }

    pub fn island_stop_timer(&self) {
        if let Some(ref srv) = *self.island_service.lock() {
            srv.stop_timer();
        }
    }

    pub fn island_tick_timer(&self) -> Option<String> {
        self.island_service
            .lock()
            .as_ref()
            .and_then(IslandService::tick_timer)
    }

    pub fn island_check_hydration(&self) -> Option<String> {
        self.island_service
            .lock()
            .as_ref()
            .and_then(IslandService::check_hydration_nudge)
    }

    pub fn shutdown(&self) {
        if self.shutdown_flag.swap(true, Ordering::SeqCst) {
            return;
        }
        info!("Shutting down KansoCast Controller");
        self.safe_mode_guard.mark_healthy();
        self.save_profile();
        self.stop_module_runtime("mod.stream-deck");
        self.stop_module_runtime("mod.cast-device");
        self.stop_module_runtime("mod.overlay-builder");
        self.stop_module_runtime("mod.live-chat-pro");
        self.stop_module_runtime("mod.auto-subtitle");
        self.stop_module_runtime("mod.pngtuber");
        self.stop_module_runtime("mod.vrm-vtuber");
        self.stop_module_runtime("mod.live2d-vtuber");
        self.stop_module_runtime("mod.clip-trimmer");
        self.stop_module_runtime("mod.soundboard-tts");
        self.stop_module_runtime("mod.auto-switcher");
        self.stop_module_runtime("mod.virtual-camera");
        self.stop_module_runtime("mod.browser-source");
        self.stop_module_runtime("mod.guest-collab");
        self.stop_module_runtime("mod.kanso-island");
        self.plugin_manager.lock().shutdown();
        if let Err(err) = self.stop_streaming() {
            warn!("Error stopping livestream on shutdown: {err}");
        }
        self.stop_replay_buffer();
        if let Err(err) = self.stop_recording() {
            warn!("Error finalizing active recording on shutdown: {err}");
        }
        self.stop_capture();
        {
            let mut webcams = self.webcam_sessions.lock();
            for (_idx, (sess, _slot)) in webcams.drain() {
                sess.stop();
            }
        }
        {
            let mut media = self.media_sessions.lock();
            for (_id, (sess, _slot)) in media.drain() {
                sess.stop();
            }
        }
        if let Some(mut hl) = self.hotkey_listener.lock().take() {
            hl.stop();
        }
        if let Some(mut ae) = self.audio_engine.lock().take() {
            ae.shutdown();
        }
        if let Some(handle) = self.loop_handle.lock().take() {
            let _ = handle.join();
        }
    }
}

fn profile_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KansoCast")
        .join("profile.json")
}

fn overlay_packs_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KansoCast")
        .join("overlay_packs.json")
}

fn profiles_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("KansoCast")
        .join("profiles")
}

fn sanitize_profile_name(raw: &str) -> Result<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() || raw.contains("..") || raw.contains('/') || raw.contains('\\') {
        anyhow::bail!("Invalid profile name '{raw}'");
    }
    Ok(trimmed.to_string())
}

fn list_named_profiles_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
        .filter_map(|e| e.path().file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
        .collect();
    names.sort();
    names
}

fn load_profile_from_disk() -> Option<StudioProfile> {
    let raw = fs::read_to_string(profile_file_path()).ok()?;
    let mut profile = serde_json::from_str::<StudioProfile>(&raw).ok()?;
    crate::secrets::unprotect_profile_secrets(&mut profile);
    Some(profile)
}

fn scan_capabilities(default_output_dir: String) -> SystemCapabilities {
    let gpu = detect_gpu();
    let ffmpeg = find_ffmpeg();
    let available_encoders = ffmpeg.as_deref().map(probe_encoders).unwrap_or_default();
    let recommended_config = auto_optimize(gpu.as_ref(), &available_encoders, default_output_dir);

    SystemCapabilities {
        gpu,
        available_encoders,
        ffmpeg_path: ffmpeg.map(|p| p.to_string_lossy().into_owned()),
        recommended_config,
    }
}

fn run_frame_clock(ctrl: Arc<StudioController>, on_repaint: Arc<dyn Fn() + Send + Sync>) {
    let mut gpu_compositor = match GpuCompositor::new() {
        Ok(gpu) => {
            info!("wgpu multi-layer GPU shader compositor initialized");
            Some(gpu)
        }
        Err(err) => {
            warn!("GpuCompositor unavailable ({err}); falling back to SoftwareCompositor");
            None
        }
    };
    let mut sw_fallback = SoftwareCompositor::new();
    let frame_sleeper = spin_sleep::SpinSleeper::default();
    let started_at = Instant::now();
    let mut marked_healthy = false;
    let mut next_tick = Instant::now();
    let mut last_tick_time = Instant::now();
    let mut last_preview_update = Instant::now() - Duration::from_secs(1);
    let mut last_health_check = Instant::now();
    let mut last_capture_seq: u64 = 0;
    let mut last_capture_change = Instant::now();
    let mut black_since: Option<Instant> = None;

    while !ctrl.shutdown_flag.load(Ordering::Relaxed) {
        if !marked_healthy && started_at.elapsed() >= Duration::from_secs(3) {
            ctrl.safe_mode_guard.mark_healthy();
            marked_healthy = true;
        }
        let now = Instant::now();
        let dt_secs = (now - last_tick_time).as_secs_f32().clamp(0.001, 0.25);
        last_tick_time = now;

        let cfg = ctrl.config.read().clone();
        let is_recording = ctrl.recorder.lock().is_some();
        let is_streaming = ctrl.streamer.lock().is_some();
        let is_replay = ctrl.replay_session.lock().is_some();
        let stream_needs_portrait = ctrl
            .streamer
            .lock()
            .as_ref()
            .is_some_and(StreamSupervisor::needs_portrait_frames);

        let target_hz = if is_recording || is_streaming || is_replay {
            cfg.fps.clamp(15, 120)
        } else {
            24
        };
        let tick_dur = Duration::from_nanos(1_000_000_000 / u64::from(target_hz));
        next_tick += tick_dur;

        let runtime_ctx = ctrl.runtime_context();

        // Poll Global Windows Hotkeys & forward Push-to-Talk / Push-to-Mute to AudioEngine
        let hk_events = if let Some(ref hl) = *ctrl.hotkey_listener.lock() {
            let (cfg, held, mute) = hl.ptt_state();
            if let Some(ref ae) = *ctrl.audio_engine.lock() {
                ae.set_ptt_ptm_state(cfg, held, mute);
            }
            hl.drain_events()
        } else {
            Vec::new()
        };
        for ev in hk_events {
            match ev {
                HotkeyEvent::SaveReplay => {
                    let c = ctrl.clone();
                    let _ = thread::Builder::new()
                        .name("kanso-replay-save".to_string())
                        .spawn(move || {
                            if let Err(err) = c.save_replay_clip() {
                                c.set_last_error(err.to_string());
                            }
                        });
                }
                HotkeyEvent::ToggleRecord => {
                    let res = if ctrl.recorder.lock().is_some() {
                        ctrl.stop_recording()
                    } else {
                        ctrl.start_recording()
                    };
                    if let Err(err) = res {
                        ctrl.set_last_error(err.to_string());
                    }
                }
                HotkeyEvent::ToggleStream => {
                    let res = if ctrl.streamer.lock().is_some() {
                        ctrl.stop_streaming()
                    } else {
                        ctrl.start_streaming()
                    };
                    if let Err(err) = res {
                        ctrl.set_last_error(err.to_string());
                    }
                }
                HotkeyEvent::TogglePrivacyShield => {
                    let _ = ctrl.toggle_privacy_shield();
                }
                HotkeyEvent::StudioTransition => {
                    ctrl.transition_preview_to_program();
                }
                HotkeyEvent::SwitchScene(ref sid) => {
                    ctrl.set_active_scene(sid);
                }
            }
        }

        let (mut overlays, sfx_list) = if ctrl.is_safe_mode() {
            (Vec::new(), Vec::new())
        } else {
            let mut mgr = ctrl.plugin_manager.lock();
            let ov = mgr.tick_and_collect_overlays(&runtime_ctx, dt_secs);
            let sfx = mgr.take_sfx_triggers();
            (ov, sfx)
        };
        if !ctrl.is_safe_mode() {
            if let Some(ref png) = *ctrl.pngtuber_service.lock() {
                png.update_mic_db(runtime_ctx.mic_peak_db);
            }
            if let Some(ref vrm) = *ctrl.vrm_service.lock() {
                vrm.update_mic_db(runtime_ctx.mic_peak_db);
            }
            let deck_actions = ctrl
                .deck_service
                .lock()
                .as_ref()
                .map(StreamDeckService::poll_actions)
                .unwrap_or_default();
            for act in deck_actions {
                ctrl.dispatch_deck_action(act);
            }
            if let Some(pack_id) = ctrl.active_overlay_pack_id() {
                if let Some(pack) = ctrl.overlay_packs.read().iter().find(|p| p.id == pack_id) {
                    overlays.push(compile_to_overlay_batch(
                        pack,
                        LayerVisibility::Both,
                        ctrl.started_at.elapsed().as_secs_f64(),
                    ));
                }
            }
            if ctrl.chat_overlay_visible.load(Ordering::Relaxed) {
                if let Some(ref srv) = *ctrl.chat_service.lock() {
                    let batch = srv.overlay_batch(LayerVisibility::Both);
                    if !batch.commands.is_empty() {
                        overlays.push(batch);
                    }
                }
            }
            if let Some(ref sub) = *ctrl.subtitle_service.lock() {
                let batch = sub.overlay_batch(LayerVisibility::Both);
                if !batch.commands.is_empty() {
                    overlays.push(batch);
                }
            }
            let auto_target = ctrl
                .auto_switcher_service
                .lock()
                .as_ref()
                .and_then(|s| s.take_pending_scene_switch());
            if let Some(scene_id) = auto_target {
                ctrl.set_active_scene(&scene_id);
            }
        }
        if !sfx_list.is_empty() {
            if let Some(ref ae) = *ctrl.audio_engine.lock() {
                for (freq, dur_ms) in sfx_list {
                    ae.play_sfx_tone(freq, dur_ms);
                }
            }
        }
        *ctrl.latest_overlays.write() = overlays.clone();

        // Snapshot active scene layers & resolve source frames without holding scenes lock during GPU pass
        let mut active_layers: Vec<SceneLayer> = {
            let scenes = ctrl.scenes.read();
            let active_id = ctrl.active_scene_id.read();
            scenes
                .iter()
                .find(|s| s.id == *active_id)
                .map(|s| s.layers.iter().filter(|l| l.enabled).cloned().collect())
                .unwrap_or_default()
        };

        let trans_cfg = ctrl.transition.read().clone();
        if trans_cfg.kind == TransitionKind::MoveMorph && trans_cfg.duration_ms > 0 {
            if let Some(ref active_t) = *ctrl.transition_state.lock() {
                let dur = Duration::from_millis(u64::from(trans_cfg.duration_ms.max(1)));
                let t = (active_t.started_at.elapsed().as_secs_f32() / dur.as_secs_f32())
                    .clamp(0.0, 1.0);
                for layer in active_layers.iter_mut() {
                    let prev_match = active_t
                        .prev_layers
                        .iter()
                        .find(|p| p.id == layer.id)
                        .or_else(|| {
                            active_t.prev_layers.iter().find(|p| {
                                std::mem::discriminant(&p.source_kind)
                                    == std::mem::discriminant(&layer.source_kind)
                            })
                        });
                    if let Some(prev) = prev_match {
                        layer.landscape =
                            interpolate_layer_transform(&prev.landscape, &layer.landscape, t);
                        layer.portrait =
                            interpolate_layer_transform(&prev.portrait, &layer.portrait, t);
                    } else {
                        layer.landscape.opacity *= t;
                        layer.portrait.opacity *= t;
                    }
                }
            }
        }

        let privacy_shield = ctrl.is_privacy_shield_active();

        let resolved: Vec<(SceneLayer, Arc<CapturedFrame>)> = if privacy_shield {
            Vec::new()
        } else {
            active_layers
                .into_iter()
                .filter_map(|layer| ctrl.resolve_layer_frame(&layer).map(|frame| (layer, frame)))
                .collect()
        };

        let has_split_layers = resolved
            .iter()
            .any(|(l, _)| l.visibility != LayerVisibility::Both);

        let is_dual = cfg.canvas_mode == CanvasPreset::DualPreview;
        let render_portrait = is_dual || stream_needs_portrait;
        let primary_portrait = cfg.canvas_mode.is_portrait();
        let (pri_w, pri_h) = if is_dual {
            (1920, 1080)
        } else {
            (cfg.width, cfg.height)
        };
        let want_nv12 = ctrl.session_pixel_format() == InputPixelFormat::Nv12
            && gpu_compositor.is_some();
        let has_active_transition = ctrl.transition_state.lock().is_some();
        let need_preview = last_preview_update.elapsed() >= Duration::from_millis(38);
        let stream_has_overlays = overlays
            .iter()
            .any(|b| should_include_visibility(b.visibility, PassKind::StreamPass));
        let rec_has_overlays = overlays
            .iter()
            .any(|b| should_include_visibility(b.visibility, PassKind::RecordPass));

        let (mut primary_rgba, gpu_pri_nv12) = if want_nv12
            && !privacy_shield
            && !has_split_layers
            && !has_active_transition
            && (is_recording || is_streaming || is_replay)
            && !stream_has_overlays
            && !rec_has_overlays
        {
            let (nv12, rgba_opt) = render_canvas_nv12(
                gpu_compositor.as_mut().unwrap(),
                &resolved,
                pri_w,
                pri_h,
                primary_portrait,
                need_preview || is_dual,
            )
            .unwrap_or_else(|_| {
                let r = render_canvas(
                    gpu_compositor.as_mut(),
                    &mut sw_fallback,
                    &resolved,
                    pri_w,
                    pri_h,
                    primary_portrait,
                );
                let n = rgba_to_nv12_bt709(&r, pri_w, pri_h);
                (n, Some(r))
            });
            (rgba_opt.unwrap_or_default(), Some(nv12))
        } else {
            (
                render_canvas(
                    gpu_compositor.as_mut(),
                    &mut sw_fallback,
                    &resolved,
                    pri_w,
                    pri_h,
                    primary_portrait,
                ),
                None,
            )
        };

        let (mut portrait_rgba, gpu_port_nv12) = if render_portrait {
            if want_nv12
                && !privacy_shield
                && !has_split_layers
                && !has_active_transition
                && (is_recording || is_streaming)
                && !stream_has_overlays
                && !rec_has_overlays
            {
                let (nv12, rgba_opt) = render_canvas_nv12(
                    gpu_compositor.as_mut().unwrap(),
                    &resolved,
                    1080,
                    1920,
                    true,
                    need_preview,
                )
                .unwrap_or_else(|_| {
                    let r = render_canvas(
                        gpu_compositor.as_mut(),
                        &mut sw_fallback,
                        &resolved,
                        1080,
                        1920,
                        true,
                    );
                    let n = rgba_to_nv12_bt709(&r, 1080, 1920);
                    (n, Some(r))
                });
                (rgba_opt, Some(nv12))
            } else {
                (
                    Some(render_canvas(
                        gpu_compositor.as_mut(),
                        &mut sw_fallback,
                        &resolved,
                        1080,
                        1920,
                        true,
                    )),
                    None,
                )
            }
        } else {
            (None, None)
        };

        // Apply active Scene Transition if running
        let mut clear_transition = false;
        {
            let mut t_guard = ctrl.transition_state.lock();
            if let Some(ref active_t) = *t_guard {
                let dur = Duration::from_millis(u64::from(trans_cfg.duration_ms.max(1)));
                let t = (active_t.started_at.elapsed().as_secs_f32() / dur.as_secs_f32())
                    .clamp(0.0, 1.0);
                if let Some(ref prev_p) = active_t.prev_primary {
                    if trans_cfg.kind != TransitionKind::MoveMorph
                        && prev_p.width == pri_w
                        && prev_p.height == pri_h
                    {
                        primary_rgba = blend_transition_frames(
                            &prev_p.rgba,
                            &primary_rgba,
                            pri_w,
                            pri_h,
                            trans_cfg.kind,
                            t,
                        );
                    }
                }
                if let (Some(ref mut port_buf), Some(ref prev_v)) =
                    (&mut portrait_rgba, &active_t.prev_portrait)
                {
                    if trans_cfg.kind != TransitionKind::MoveMorph
                        && prev_v.width == 1080
                        && prev_v.height == 1920
                    {
                        *port_buf = blend_transition_frames(
                            &prev_v.rgba,
                            port_buf,
                            1080,
                            1920,
                            trans_cfg.kind,
                            t,
                        );
                    }
                }
                if t >= 1.0 {
                    clear_transition = true;
                }
            }
            if clear_transition {
                *t_guard = None;
            }
        }

        // Privacy Panic Shield: guarantee dark matte BRB frame + audio mute across stream, record & preview.
        if privacy_shield {
            let privacy_batch = [PluginOverlayBatch {
                plugin_id: "kanso.privacy_shield".to_string(),
                visibility: LayerVisibility::Both,
                commands: vec![
                    OverlayCommand::Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 1.0,
                        h: 1.0,
                        color: [10, 14, 24, 255],
                        radius: 0.0,
                    },
                    OverlayCommand::Badge {
                        x: 0.28,
                        y: 0.42,
                        title: "PRIVACY SHIELD ACTIVE".to_string(),
                        subtitle: "Audio Muted • Screen Hidden • Be Right Back".to_string(),
                        accent: [244, 63, 94, 255],
                    },
                ],
            }];
            if primary_rgba.len() != (pri_w as usize) * (pri_h as usize) * 4 {
                primary_rgba.resize((pri_w as usize) * (pri_h as usize) * 4, 0);
            }
            composite_overlays_for_pass(
                &mut primary_rgba,
                pri_w,
                pri_h,
                &privacy_batch,
                PassKind::StreamPass,
            );
            if let Some(ref mut port_buf) = portrait_rgba {
                if port_buf.len() != 1080 * 1920 * 4 {
                    port_buf.resize(1080 * 1920 * 4, 0);
                }
                composite_overlays_for_pass(
                    port_buf,
                    1080,
                    1920,
                    &privacy_batch,
                    PassKind::StreamPass,
                );
            }
        }

        // Live Health Guard (checked every 500 ms)
        if last_health_check.elapsed() >= Duration::from_millis(500) {
            last_health_check = Instant::now();
            let mb = ctrl.master_bus.read().clone();
            let mut next_alerts = Vec::new();

            if mb.mute_mic_warning_enabled && !privacy_shield {
                let channels = ctrl.audio_channels();
                let mic_muted = channels.iter().any(|c| {
                    matches!(c.source_kind, core_types::AudioSourceKind::Microphone) && c.muted
                });
                let pre_mute_db = ctrl
                    .audio_engine
                    .lock()
                    .as_ref()
                    .map(|ae| ae.mic_pre_mute_peak_db())
                    .unwrap_or(DB_FLOOR);
                if mic_muted && pre_mute_db > -30.0 {
                    next_alerts.push(HealthAlert {
                        kind: HealthAlertKind::MicMutedWhileSpeaking,
                        message: "Mikrofon BISU saat Anda berbicara — klik Perbaiki untuk membuka mute.".to_string(),
                        active: true,
                    });
                }
            }

            if mb.frozen_source_warning_enabled
                && !privacy_shield
                && ctrl.selected_target.read().is_some()
                && (is_streaming || is_recording)
            {
                if let Some(latest_cap) = ctrl.frame_slot.latest() {
                    if latest_cap.seq != last_capture_seq {
                        last_capture_seq = latest_cap.seq;
                        last_capture_change = Instant::now();
                    } else if should_flag_source_frozen(
                        is_streaming,
                        is_recording,
                        last_capture_change.elapsed(),
                    ) {
                        next_alerts.push(HealthAlert {
                            kind: HealthAlertKind::SourceFrozen,
                            message: "Sumber capture tampak terhenti (>15d tanpa frame baru)."
                                .to_string(),
                            active: true,
                        });
                    }
                }
            } else {
                last_capture_change = Instant::now();
            }

            if !privacy_shield && !primary_rgba.is_empty() {
                let step = (primary_rgba.len() / 4 / 64).max(1) * 4;
                let max_luma = primary_rgba
                    .chunks_exact(4)
                    .step_by(step / 4)
                    .map(|px| px[0].max(px[1]).max(px[2]))
                    .max()
                    .unwrap_or(0);
                if max_luma <= 4 {
                    let started_black = black_since.get_or_insert_with(Instant::now);
                    if started_black.elapsed() >= Duration::from_secs(3) {
                        next_alerts.push(HealthAlert {
                            kind: HealthAlertKind::BlackScreen,
                            message: "Kanvas output tampak hitam sepenuhnya — periksa sumber atau Privacy Shield.".to_string(),
                            active: true,
                        });
                    }
                } else {
                    black_since = None;
                }
            } else {
                black_since = None;
            }

            if ctrl.master_lufs() > -4.0 && !privacy_shield {
                next_alerts.push(HealthAlert {
                    kind: HealthAlertKind::AudioClipping,
                    message: format!(
                        "Level audio terlalu keras ({:.1} LUFS > -4 LUFS) — rawan pecah.",
                        ctrl.master_lufs()
                    ),
                    active: true,
                });
            }

            *ctrl.health_alerts.write() = next_alerts;
        }

        // True Selective Recording 2-Pass with Zero-swscale BT.709 NV12 GPU fast-path
        if is_streaming {
            let stream_pri_payload = if let Some(ref nv12) = gpu_pri_nv12 {
                nv12.clone()
            } else {
                let mut stream_pri = if has_split_layers {
                    let s_layers: Vec<_> = resolved
                        .iter()
                        .filter(|(l, _)| {
                            should_include_visibility(l.visibility, PassKind::StreamPass)
                        })
                        .cloned()
                        .collect();
                    render_canvas(
                        gpu_compositor.as_mut(),
                        &mut sw_fallback,
                        &s_layers,
                        pri_w,
                        pri_h,
                        primary_portrait,
                    )
                } else {
                    primary_rgba.clone()
                };
                composite_overlays_for_pass(
                    &mut stream_pri,
                    pri_w,
                    pri_h,
                    &overlays,
                    PassKind::StreamPass,
                );
                if ctrl.session_pixel_format() == InputPixelFormat::Nv12 {
                    rgba_to_nv12_bt709(&stream_pri, pri_w, pri_h)
                } else {
                    stream_pri
                }
            };

            let stream_port_payload = if stream_needs_portrait {
                if let Some(ref nv12_p) = gpu_port_nv12 {
                    Some(nv12_p.clone())
                } else {
                    let mut sp = if has_split_layers {
                        let s_layers: Vec<_> = resolved
                            .iter()
                            .filter(|(l, _)| {
                                should_include_visibility(l.visibility, PassKind::StreamPass)
                            })
                            .cloned()
                            .collect();
                        render_canvas(
                            gpu_compositor.as_mut(),
                            &mut sw_fallback,
                            &s_layers,
                            1080,
                            1920,
                            true,
                        )
                    } else {
                        portrait_rgba.clone().unwrap_or_default()
                    };
                    if !sp.is_empty() {
                        composite_overlays_for_pass(
                            &mut sp,
                            1080,
                            1920,
                            &overlays,
                            PassKind::StreamPass,
                        );
                        if ctrl.session_pixel_format() == InputPixelFormat::Nv12 {
                            Some(rgba_to_nv12_bt709(&sp, 1080, 1920))
                        } else {
                            Some(sp)
                        }
                    } else {
                        None
                    }
                }
            } else {
                None
            };

            if let Some(ref sup) = *ctrl.streamer.lock() {
                if sup.needs_landscape_frames() {
                    sup.push_video_frame(false, stream_pri_payload);
                }
                if let Some(sp) = stream_port_payload {
                    sup.push_video_frame(true, sp);
                }
            }
        }

        if is_recording || is_replay {
            let rec_pri_payload = if let Some(ref nv12) = gpu_pri_nv12 {
                nv12.clone()
            } else {
                let mut rec_pri = if has_split_layers {
                    let r_layers: Vec<_> = resolved
                        .iter()
                        .filter(|(l, _)| {
                            should_include_visibility(l.visibility, PassKind::RecordPass)
                        })
                        .cloned()
                        .collect();
                    render_canvas(
                        gpu_compositor.as_mut(),
                        &mut sw_fallback,
                        &r_layers,
                        pri_w,
                        pri_h,
                        primary_portrait,
                    )
                } else {
                    primary_rgba.clone()
                };
                composite_overlays_for_pass(
                    &mut rec_pri,
                    pri_w,
                    pri_h,
                    &overlays,
                    PassKind::RecordPass,
                );
                if ctrl.session_pixel_format() == InputPixelFormat::Nv12 {
                    rgba_to_nv12_bt709(&rec_pri, pri_w, pri_h)
                } else {
                    rec_pri
                }
            };

            if is_recording {
                let rec_port_payload = if let Some(ref nv12_p) = gpu_port_nv12 {
                    Some(nv12_p.clone())
                } else {
                    portrait_rgba.as_ref().map(|p_buf| {
                        let mut cloned = if has_split_layers {
                            let r_layers: Vec<_> = resolved
                                .iter()
                                .filter(|(l, _)| {
                                    should_include_visibility(l.visibility, PassKind::RecordPass)
                                })
                                .cloned()
                                .collect();
                            render_canvas(
                                gpu_compositor.as_mut(),
                                &mut sw_fallback,
                                &r_layers,
                                1080,
                                1920,
                                true,
                            )
                        } else {
                            p_buf.clone()
                        };
                        composite_overlays_for_pass(
                            &mut cloned,
                            1080,
                            1920,
                            &overlays,
                            PassKind::RecordPass,
                        );
                        if ctrl.session_pixel_format() == InputPixelFormat::Nv12 {
                            rgba_to_nv12_bt709(&cloned, 1080, 1920)
                        } else {
                            cloned
                        }
                    })
                };

                if let Some(ref rec) = *ctrl.recorder.lock() {
                    rec.primary.push_video_frame(rec_pri_payload.clone());
                    if let (Some(ref sec), Some(port_frame)) =
                        (&rec.secondary_portrait, rec_port_payload)
                    {
                        sec.push_video_frame(port_frame);
                    }
                }
            }

            if is_replay {
                if let Some(ref rep) = *ctrl.replay_session.lock() {
                    rep.push_video_frame(rec_pri_payload);
                }
            }
        }

        if !primary_rgba.is_empty() {
            if let Some(ref vcam) = *ctrl.virtual_cam_service.lock() {
                if vcam.stats().connected_clients > 0 {
                    let (vcam_rgba, vw, vh) = downscale_rgba(&primary_rgba, pri_w, pri_h, 960);
                    vcam.push_rgba_frame(&vcam_rgba, vw, vh);
                }
            }
        }

        if need_preview && !primary_rgba.is_empty() {
            last_preview_update = Instant::now();
            let (preview_rgba, pw, ph) = downscale_rgba(&primary_rgba, pri_w, pri_h, 960);
            if pw > 0 && ph > 0 {
                let seq = ctrl.preview_seq.fetch_add(1, Ordering::Relaxed) + 1;
                ctrl.latest_preview.store(Some(Arc::new(PreviewFrameBuffer {
                    rgba: preview_rgba,
                    width: pw,
                    height: ph,
                    fps: target_hz as f32,
                    seq,
                })));
            }

            if let Some(ref port_buf) = portrait_rgba {
                let (port_rgba, vw, vh) = downscale_rgba(port_buf, 1080, 1920, 720);
                if vw > 0 && vh > 0 {
                    let seq = ctrl.portrait_seq.fetch_add(1, Ordering::Relaxed) + 1;
                    ctrl.latest_preview_portrait.store(Some(Arc::new(PreviewFrameBuffer {
                        rgba: port_rgba,
                        width: vw,
                        height: vh,
                        fps: target_hz as f32,
                        seq,
                    })));
                }
            }

            if ctrl.is_studio_mode() {
                let prog_id = ctrl.active_scene_id();
                let prev_id = ctrl.preview_scene_id();
                let studio_buf = if prev_id == prog_id {
                    let (p_rgba, sw, sh) = downscale_rgba(&primary_rgba, pri_w, pri_h, 640);
                    Some((p_rgba, sw, sh))
                } else {
                    let prev_layers: Vec<SceneLayer> = ctrl
                        .scenes
                        .read()
                        .iter()
                        .find(|s| s.id == prev_id)
                        .map(|s| s.layers.iter().filter(|l| l.enabled).cloned().collect())
                        .unwrap_or_default();
                    let prev_resolved: Vec<(SceneLayer, Arc<CapturedFrame>)> = prev_layers
                        .into_iter()
                        .filter_map(|l| ctrl.resolve_layer_frame(&l).map(|f| (l, f)))
                        .collect();
                    let (spw, sph) = if primary_portrait { (360, 640) } else { (640, 360) };
                    let rendered = render_canvas(
                        gpu_compositor.as_mut(),
                        &mut sw_fallback,
                        &prev_resolved,
                        spw,
                        sph,
                        primary_portrait,
                    );
                    Some((rendered, spw, sph))
                };
                if let Some((rgba, sw, sh)) = studio_buf {
                    if sw > 0 && sh > 0 {
                        let seq = ctrl.studio_preview_seq.fetch_add(1, Ordering::Relaxed) + 1;
                        ctrl.latest_studio_preview.store(Some(Arc::new(PreviewFrameBuffer {
                            rgba,
                            width: sw,
                            height: sh,
                            fps: target_hz as f32,
                            seq,
                        })));
                    }
                }
            }

            (on_repaint)();
        }

        if !primary_rgba.is_empty() {
            ctrl.last_raw_primary.store(Some(Arc::new(RawFrameBuffer {
                rgba: primary_rgba,
                width: pri_w,
                height: pri_h,
            })));
        }
        if let Some(p_buf) = portrait_rgba {
            ctrl.last_raw_portrait.store(Some(Arc::new(RawFrameBuffer {
                rgba: p_buf,
                width: 1080,
                height: 1920,
            })));
        }

        let after = Instant::now();
        if next_tick > after {
            frame_sleeper.sleep(next_tick - after);
        } else if after.duration_since(next_tick) > Duration::from_millis(120) {
            next_tick = after;
        }
    }
}

fn render_canvas(
    gpu: Option<&mut GpuCompositor>,
    sw_fallback: &mut SoftwareCompositor,
    resolved: &[(SceneLayer, Arc<CapturedFrame>)],
    out_w: u32,
    out_h: u32,
    is_portrait: bool,
) -> Vec<u8> {
    if let Some(gpu_comp) = gpu {
        let inputs: Vec<GpuLayerInput<'_>> = resolved
            .iter()
            .map(|(layer, frame)| GpuLayerInput {
                id: &layer.id,
                rgba: &frame.rgba,
                src_w: frame.width,
                src_h: frame.height,
                seq: frame.seq,
                transform: layer.transform_for(is_portrait),
                filter: &layer.filter,
            })
            .collect();

        match gpu_comp.render_layers(out_w, out_h, &inputs) {
            Ok(out) => return out,
            Err(err) => {
                warn!("GpuCompositor frame render error: {err}");
            }
        }
    }

    let first_src = resolved
        .last()
        .map(|(_, f)| (f.rgba.as_slice(), f.width, f.height));
    let fit = if is_portrait {
        FitMode::Cover
    } else {
        FitMode::Contain
    };
    sw_fallback.compose_frame(first_src, out_w, out_h, fit).to_vec()
}

fn render_canvas_nv12(
    gpu: &mut GpuCompositor,
    resolved: &[(SceneLayer, Arc<CapturedFrame>)],
    out_w: u32,
    out_h: u32,
    is_portrait: bool,
    also_rgba: bool,
) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    let inputs: Vec<GpuLayerInput<'_>> = resolved
        .iter()
        .map(|(layer, frame)| GpuLayerInput {
            id: &layer.id,
            rgba: &frame.rgba,
            src_w: frame.width,
            src_h: frame.height,
            seq: frame.seq,
            transform: layer.transform_for(is_portrait),
            filter: &layer.filter,
        })
        .collect();
    gpu.render_layers_nv12(out_w, out_h, &inputs, also_rgba)
}

fn probe_stream_endpoint_rtt(target: Option<&StreamTarget>) -> (bool, Option<u32>, Option<u32>) {
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};

    let host_port: String = target
        .and_then(|t| {
            let clean = t.ingest_url.trim();
            let rest = clean.split("://").nth(1)?;
            let host_part = rest.split('/').next()?.split('?').next()?.trim();
            if host_part.contains(':') {
                Some(host_part.to_string())
            } else if clean.starts_with("rtmps://") || clean.starts_with("https://") {
                Some(format!("{host_part}:443"))
            } else if clean.starts_with("rtmp://") {
                Some(format!("{host_part}:1935"))
            } else if clean.starts_with("srt://") {
                Some(format!("{host_part}:9000"))
            } else {
                Some(format!("{host_part}:1935"))
            }
        })
        .unwrap_or_else(|| "a.rtmp.youtube.com:1935".to_string());

    let Ok(addrs) = host_port.to_socket_addrs() else {
        return (false, None, None);
    };
    let addrs: Vec<SocketAddr> = addrs.take(2).collect();
    if addrs.is_empty() {
        return (false, None, None);
    }
    let start = Instant::now();
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_ok() {
            let rtt_ms = start.elapsed().as_millis().max(1) as u32;
            let est_upload_kbps = if rtt_ms <= 35 {
                9000
            } else if rtt_ms <= 85 {
                5500
            } else if rtt_ms <= 160 {
                3200
            } else {
                1800
            };
            return (true, Some(rtt_ms), Some(est_upload_kbps));
        }
    }
    (false, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_release_url_validation() {
        assert!(is_trusted_release_url(
            "https://github.com/hayoguyshehe/kanso-cast"
        ));
        assert!(is_trusted_release_url(
            "https://github.com/hayoguyshehe/kanso-cast/releases/tag/v2.5.0"
        ));
        assert!(!is_trusted_release_url(
            "http://github.com/hayoguyshehe/kanso-cast/releases"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/hayoguyshehe/kanso-cast-evil/releases"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/hayoguyshehe/kanso-cast/releases?q=a&b=1"
        ));
        assert!(!is_trusted_release_url("https://example.com/release"));
    }

    #[test]
    fn source_frozen_guard_avoids_idle_false_positives() {
        assert!(!should_flag_source_frozen(false, false, Duration::from_secs(30)));
        assert!(!should_flag_source_frozen(true, false, Duration::from_secs(10)));
        assert!(should_flag_source_frozen(true, false, Duration::from_secs(16)));
        assert!(should_flag_source_frozen(false, true, Duration::from_secs(15)));
    }
}
