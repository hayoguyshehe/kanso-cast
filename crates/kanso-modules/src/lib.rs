pub mod ai_seo;
pub mod auto_subtitle;
pub mod auto_switcher;
pub mod browser_source;
pub mod cast_device;
pub mod clip_trimmer;
pub mod guest_collab;
pub mod island_assistant;
pub mod kanso_island;
pub mod live2d_vtuber;
pub mod live_chat_pro;
pub mod locale_packs;
pub(crate) mod net_auth;
pub mod overlay_builder;
pub mod pngtuber;
pub mod registry;
pub mod soundboard_tts;
pub mod stream_deck;
pub mod virtual_camera;
pub mod vrm_vtuber;

pub use ai_seo::{
    generate_seo, generate_seo_offline_template, load_ai_config, save_ai_config, AiByokConfig,
};
pub use auto_subtitle::{
    encode_wav_16k_mono, export_transcript_files, format_srt, format_vtt, AutoSubtitleService,
    SubtitleBackend, SubtitleConfig, SubtitleCue,
};
pub use auto_switcher::{
    evaluate_switch_rules, query_foreground_window, AutoSceneSwitcherService,
    ForegroundWindowInfo, SceneSwitchRule,
};
pub use browser_source::{
    detect_system_edge_or_chrome, BrowserSourceConfig, BrowserSourceService,
};
pub use cast_device::{CastDeviceService, CastStats};
pub use clip_trimmer::{
    build_ffmpeg_clip_args, list_media_clips, trim_and_export_clip, ClipExportMode,
    ClipExportRequest, ClipFileEntry, ClipJobStatus, ClipTrimmerService,
};
pub use guest_collab::{
    probe_asio_drivers, AsioDriverInfo, GuestCollabService, GuestSlotStatus, MAX_GUEST_SLOTS,
};
pub use island_assistant::{
    ask_island_assistant, build_copilot_prompt, parse_ai_copilot_json, parse_offline_intent,
    IslandAssistantReply, IslandSuggestedAction, IslandToolAction, StudioContextSnapshot,
};
pub use kanso_island::{
    apply_island_window_stealth, is_other_app_fullscreen, position_island_window_top_center,
    IslandChatEntry, IslandConfig, IslandNoteItem, IslandService, IslandTimerState,
};
pub use live2d_vtuber::{
    parse_model3_json, probe_cubism_core_dll, CubismSdkProbeResult, Live2dHybridService,
    Model3Summary, VtsHotkeyInfo,
};
pub use live_chat_pro::{ChatConnectorStatus, LiveChatProService};
pub use locale_packs::{
    builtin_en_pack, builtin_id_pack, builtin_locale_catalog, format_pack_size,
    LanguagePackFile, LocalePackDescriptor, LocalePackDownloadResult, LocalePackManager,
};
pub use overlay_builder::{
    builtin_html_overlay_templates, builtin_overlay_presets, compile_to_overlay_batch,
    default_user_templates_dir, delete_custom_html_template, duplicate_html_template,
    generate_pack_with_ai, is_builtin_overlay_pack_id, list_available_html_templates,
    load_overlay_pack, load_overlay_packs_merged, offline_pack_from_prompt,
    reset_html_template_to_default, resolve_bundled_templates_dir, save_overlay_pack,
    save_overlay_packs, seed_html_templates, HtmlOverlayTemplate, OverlayTemplateServer,
};
pub use pngtuber::{PngTuberConfig, PngTuberService, PngTuberState};
pub use registry::{
    builtin_module_catalog, detect_local_lan_ip, qr_matrix, ModuleManager,
};
pub use soundboard_tts::{
    decode_audio_file_to_48k_stereo, default_sound_pads, parse_pcm_wav_to_48k_stereo,
    synthesize_builtin_pad_48k_stereo, synthesize_windows_tts_48k_stereo, SoundPad,
    SoundboardTtsService,
};
pub use stream_deck::{
    default_deck_buttons, list_hid_keyboards, HidKeyboardInfo, MultiKeyboardListener,
    StreamDeckService,
};
pub use virtual_camera::{probe_directshow_virtual_cams, VirtualCamService, VirtualCamStats};
pub use vrm_vtuber::{VmcTrackingState, VrmConfig, VrmVtuberService};
