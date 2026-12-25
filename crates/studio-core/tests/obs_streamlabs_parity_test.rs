use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use compositor_gpu::{interpolate_layer_transform, rgba_to_nv12_bt709};
use core_types::{
    AiSeoRequest, AudioDspConfig, ChatPlatform, HealthAlertKind, HotkeyConfig, InputPixelFormat,
    LayerFilter, LayerTransform, LayerVisibility, MasterBusConfig, ModuleInstallState,
    OutputContainer, RateControlMode, ReplayBufferConfig, SceneLayer, SourceKind,
    StreamCanvasTarget, StreamProtocol, StudioProfile, TransitionConfig, TransitionKind,
    VideoEncoderKind, WebcamEnhanceConfig,
};
use encoder_output::{build_ffmpeg_args_multi, find_ffprobe, remux_mkv_to_mp4, FfmpegRecorder};
use kanso_modules::auto_switcher::SceneSwitchRule;
use kanso_modules::browser_source::BrowserSourceConfig;
use kanso_modules::IslandToolAction;
use studio_core::controller::StudioController;
use studio_core::hardening::import_studio_backup;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn temp_dir_for(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("kanso_parity_{tag}_{nanos}"));
    let _ = fs::create_dir_all(&dir);
    dir
}

struct ControllerGuard {
    ctrl: Arc<StudioController>,
    orig: StudioProfile,
}

impl ControllerGuard {
    fn acquire() -> (std::sync::MutexGuard<'static, ()>, Self) {
        let lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ctrl = StudioController::initialize();
        let orig = ctrl.build_profile_snapshot();
        (lock, Self { ctrl, orig })
    }
}

impl Drop for ControllerGuard {
    fn drop(&mut self) {
        if self.ctrl.is_privacy_shield_active() {
            let _ = self.ctrl.toggle_privacy_shield();
        }
        self.ctrl.clear_highlight_markers();

        let cur_installed: Vec<String> = self
            .ctrl
            .module_catalog()
            .into_iter()
            .filter(|m| m.install_state != ModuleInstallState::NotInstalled)
            .map(|m| m.id)
            .collect();
        for id in cur_installed {
            if !self.orig.installed_modules.contains(&id) {
                let _ = self.ctrl.uninstall_module(&id);
            }
        }
        for id in &self.orig.installed_modules {
            if !self.ctrl.is_module_installed(id) {
                let _ = self.ctrl.install_module(id);
            }
        }

        self.ctrl.apply_profile_snapshot(self.orig.clone());
        self.ctrl.save_profile();
        self.ctrl.shutdown();
    }
}

#[test]
fn test_obs_scene_crud_and_undo_redo() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let initial_count = c.scenes().len();
    let created = c.add_scene("Parity Scene A");
    assert_eq!(c.scenes().len(), initial_count + 1);
    assert!(c.rename_scene(&created.id, "Parity Scene Renamed"));
    assert!(c
        .scenes()
        .iter()
        .any(|s| s.id == created.id && s.name == "Parity Scene Renamed"));

    let dup = c.duplicate_scene(&created.id).expect("duplicate scene");
    assert_eq!(c.scenes().len(), initial_count + 2);
    c.reorder_scene(&dup.id, -1);

    assert!(c.can_undo());
    assert!(c.undo());
    assert!(c.can_redo());
    assert!(c.redo());

    c.remove_scene(&dup.id).expect("remove duplicated scene");
    c.remove_scene(&created.id).expect("remove created scene");

    // Remove all extra scenes down to the last 1 scene and verify last-scene guard triggers.
    while c.scenes().len() > 1 {
        let rm_id = c.scenes().last().unwrap().id.clone();
        c.remove_scene(&rm_id).expect("remove non-last scene");
    }
    let last_id = c.scenes()[0].id.clone();
    assert!(
        c.remove_scene(&last_id).is_err(),
        "OBS parity guard must block removing the final remaining scene"
    );
}

#[test]
fn test_obs_studio_mode_preview_program_transition() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let sc_a = c.add_scene("Program Live Scene");
    let sc_b = c.add_scene("Queued Preview Scene");
    c.set_active_scene(&sc_a.id);

    c.set_studio_mode(true);
    assert!(c.is_studio_mode());

    c.set_preview_scene(&sc_b.id);
    assert_eq!(c.preview_scene_id(), sc_b.id);
    assert_eq!(
        c.active_scene_id(),
        sc_a.id,
        "Studio Mode preview change must not alter live Program scene until Transition"
    );

    c.set_transition_config(TransitionConfig {
        kind: TransitionKind::MoveMorph,
        duration_ms: 450,
    });
    assert_eq!(c.transition_config().kind, TransitionKind::MoveMorph);

    c.transition_preview_to_program();
    assert_eq!(c.active_scene_id(), sc_b.id);

    c.set_studio_mode(false);
    assert!(!c.is_studio_mode());
}

#[test]
fn test_obs_named_profiles_round_trip() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;
    let dir = temp_dir_for("profiles");

    let custom = c.add_scene("Turnamen Valorant");
    c.set_active_scene(&custom.id);
    c.save_named_profile_in(&dir, "Turnamen")
        .expect("save named profile");
    assert!(c
        .list_named_profiles_in(&dir)
        .iter()
        .any(|p| p == "Turnamen"));

    c.remove_scene(&custom.id).expect("mutate scenes");
    assert!(!c.scenes().iter().any(|s| s.id == custom.id));

    c.load_named_profile_in(&dir, "Turnamen")
        .expect("load named profile");
    assert!(
        c.scenes().iter().any(|s| s.id == custom.id),
        "loading named profile must restore saved scenes"
    );

    c.delete_named_profile_in(&dir, "Turnamen")
        .expect("delete named profile");
    assert!(!c
        .list_named_profiles_in(&dir)
        .iter()
        .any(|p| p == "Turnamen"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_obs_gpu_transforms_flip_rotate_and_filters() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let sid = c.active_scene_id();
    let lid = format!("layer-xform-{}", std::process::id());
    c.add_layer(
        &sid,
        SceneLayer {
            id: lid.clone(),
            name: "Media Video Clip".to_string(),
            source_kind: SourceKind::MediaVideo {
                path: "nonexistent_demo.mp4".to_string(),
                looping: true,
                playing: true,
            },
            enabled: true,
            visibility: LayerVisibility::Both,
            landscape: LayerTransform {
                flip_h: true,
                flip_v: true,
                rotation_deg: 90.0,
                crop_left: 0.1,
                crop_right: 0.1,
                corner_radius: 12.0,
                ..LayerTransform::pip_bottom_right()
            },
            portrait: LayerTransform::portrait_top_webcam(),
            filter: LayerFilter {
                chroma_key_enabled: true,
                chroma_key_color: [0, 255, 0],
                brightness: 0.08,
                contrast: 1.15,
                saturation: 1.2,
                enhance: WebcamEnhanceConfig {
                    enabled: true,
                    skin_smooth: 0.4,
                    lut_preset: 2,
                    bg_blur_strength: 0.5,
                    ..WebcamEnhanceConfig::default()
                },
                ..LayerFilter::default()
            },
        },
    );

    let interp = interpolate_layer_transform(
        &LayerTransform::full_canvas(),
        &LayerTransform {
            rotation_deg: 180.0,
            flip_h: true,
            ..LayerTransform::full_canvas()
        },
        0.5,
    );
    assert!((interp.rotation_deg - 90.0).abs() < 1e-3);
    assert!(interp.flip_h);

    // BT.709 NV12 conversion must yield exact Y + UV size = w * h * 3 / 2.
    let rgba = vec![180u8; 320 * 180 * 4];
    let nv12 = rgba_to_nv12_bt709(&rgba, 320, 180);
    assert_eq!(nv12.len(), 320 * 180 * 3 / 2);

    c.remove_layer(&sid, &lid);
}

#[test]
fn test_obs_recording_pause_resume_and_lossless_mkv_remux() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;
    let dir = temp_dir_for("rec_remux");

    let mut cfg = c.config();
    cfg.output_dir = dir.to_string_lossy().into_owned();
    cfg.width = 320;
    cfg.height = 180;
    cfg.fps = 15;
    cfg.encoder = VideoEncoderKind::X264;
    cfg.container = OutputContainer::Mkv;
    cfg.rate_control = RateControlMode::Cbr;
    cfg.keyframe_interval_secs = 2;
    cfg.video_bitrate_kbps = 1200;

    let nv_cfg = core_types::RecordingConfig {
        encoder: VideoEncoderKind::NvencH264,
        fps: 30,
        keyframe_interval_secs: 2,
        rate_control: RateControlMode::Cbr,
        ..cfg.clone()
    };
    let args = build_ffmpeg_args_multi(
        &nv_cfg,
        &[r"\\.\pipe\dummy_audio".to_string()],
        &dir.join("out.mkv"),
        InputPixelFormat::Nv12,
    );
    assert!(args.windows(2).any(|w| w == ["-g", "60"]));
    assert!(args.windows(2).any(|w| w == ["-rc", "cbr"]));

    let cqp_cfg = core_types::RecordingConfig {
        rate_control: RateControlMode::Cqp,
        ..cfg.clone()
    };
    let cqp_args = build_ffmpeg_args_multi(
        &cqp_cfg,
        &[r"\\.\pipe\dummy_audio".to_string()],
        &dir.join("cqp.mkv"),
        InputPixelFormat::Rgba,
    );
    assert!(cqp_args.windows(2).any(|w| w == ["-qp", "20"]));

    if let Some(ref ffmpeg_str) = c.capabilities().ffmpeg_path {
        let ffmpeg = PathBuf::from(ffmpeg_str);
        let (rec, audio_tx) = FfmpegRecorder::start_with_format(
            &ffmpeg,
            &cfg,
            Some("parity"),
            InputPixelFormat::Rgba,
        )
        .expect("start real FFmpeg MKV recording");

        let mkv_path = rec.output_path().to_path_buf();
        let frame = vec![96u8; (cfg.width * cfg.height * 4) as usize];
        let audio_chunk = vec![0u8; 48_000 * 2 * 4 / 15];

        for _ in 0..16 {
            rec.push_video_frame(frame.clone());
            let _ = audio_tx.try_send(audio_chunk.clone());
            std::thread::sleep(Duration::from_millis(20));
        }

        rec.set_paused(true);
        assert!(rec.is_paused());
        for _ in 0..4 {
            rec.push_video_frame(frame.clone());
        }
        rec.set_paused(false);
        assert!(!rec.is_paused());

        for _ in 0..10 {
            rec.push_video_frame(frame.clone());
            let _ = audio_tx.try_send(audio_chunk.clone());
            std::thread::sleep(Duration::from_millis(20));
        }

        // Release audio pipe sender so run_audio_pipe_writer closes cleanly before FFmpeg finalizes.
        drop(audio_tx);
        let stats = rec.stop(26).expect("stop recording cleanly");
        assert!(mkv_path.exists());
        assert!(stats.output_bytes > 0 || fs::metadata(&mkv_path).unwrap().len() > 0);

        let mp4_path = remux_mkv_to_mp4(&ffmpeg, &mkv_path).expect("lossless MKV -> MP4 remux");
        assert!(mp4_path.exists());
        assert!(fs::metadata(&mp4_path).unwrap().len() > 0);

        if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
            let probe = Command::new(ffprobe)
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_name",
                    "-of",
                    "default=noprint_wrappers=1",
                ])
                .arg(&mp4_path)
                .output()
                .expect("run ffprobe on remuxed mp4");
            assert!(probe.status.success());
            let stdout = String::from_utf8_lossy(&probe.stdout);
            assert!(stdout.contains("h264"), "unexpected ffprobe output: {stdout}");
        }
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_streamlabs_multistream_delay_and_replay_config() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let added = c
        .add_stream_target(
            "Kick Live".to_string(),
            "Kick".to_string(),
            StreamProtocol::Rtmps,
            "rtmps://fa723fc1b171.global-contribute.live-video.net/app/".to_string(),
            StreamCanvasTarget::Primary16x9,
        )
        .expect("add custom stream target");
    assert_eq!(
        added.protocol,
        StreamProtocol::Rtmps,
        "RTMPS protocol must persist"
    );

    let mut scfg = c.stream_config();
    scfg.stream_delay_secs = 30;
    scfg.auto_reconnect = true;
    scfg.dynamic_bitrate = true;
    if let Some(item) = scfg.targets.iter_mut().find(|t| t.id == added.id) {
        item.stream_key = "/sk_demo_123".to_string();
        assert_eq!(
            item.full_endpoint_url(),
            "rtmps://fa723fc1b171.global-contribute.live-video.net/app/sk_demo_123"
        );
    }
    c.update_stream_config(scfg).expect("update stream config");
    assert_eq!(c.stream_config().stream_delay_secs, 30);

    c.update_replay_config(ReplayBufferConfig {
        enabled: true,
        duration_secs: 60,
        hotkey_label: "F10".to_string(),
    });
    assert_eq!(c.replay_config().duration_secs, 60);

    c.remove_stream_target(&added.id)
        .expect("remove added target");
    while c.stream_config().targets.len() > 1 {
        let rm_id = c.stream_config().targets.last().unwrap().id.clone();
        c.remove_stream_target(&rm_id)
            .expect("remove extra stream target");
    }
    let final_id = c.stream_config().targets[0].id.clone();
    assert!(c.remove_stream_target(&final_id).is_err());
}

#[test]
fn test_pro_audio_dsp_vod_tracks_and_hotkeys() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    c.set_audio_channel("mic", 1.15, false);
    let mut dsp = AudioDspConfig {
        noise_suppression: true,
        noise_gate_enabled: true,
        compressor_enabled: true,
        limiter_enabled: true,
        eq_low_db: 2.5,
        eq_mid_db: 1.0,
        eq_high_db: 3.0,
        sync_offset_ms: 75,
        monitor_enabled: false,
        tracks: [true, true, true, false, false, false],
        ..AudioDspConfig::default()
    };
    dsp.enhance.preset = "Broadcast".to_string();
    dsp.enhance.deesser_enabled = true;
    dsp.enhance.auto_duck_enabled = true;
    c.set_channel_dsp("mic", dsp.clone());

    let ch = c
        .audio_channels()
        .into_iter()
        .find(|x| x.id == "mic")
        .expect("mic channel");
    assert!(ch.dsp.noise_suppression);
    assert_eq!(ch.dsp.sync_offset_ms, 75);
    assert_eq!(ch.dsp.tracks, [true, true, true, false, false, false]);
    assert_eq!(ch.dsp.enhance.preset, "Broadcast");

    c.set_master_bus(MasterBusConfig {
        limiter_enabled: true,
        ceiling_db: -1.0,
        target_lufs: -14.0,
        mute_mic_warning_enabled: true,
        frozen_source_warning_enabled: true,
    });
    assert!((c.master_bus().target_lufs + 14.0).abs() < 1e-4);

    let mut hk = HotkeyConfig::default();
    hk.privacy_shield_vk = Some(0x7A);
    hk.studio_transition_vk = Some(0x7B);
    hk.scene_hotkeys.insert("gaming-main".to_string(), 0x70);
    c.update_hotkeys(hk.clone());
    assert_eq!(c.hotkeys().privacy_shield_vk, Some(0x7A));
    assert_eq!(c.hotkeys().studio_transition_vk, Some(0x7B));
}

#[test]
fn test_anti_blunder_privacy_markers_backup_and_plugins() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;
    let dir = temp_dir_for("backup_diag");

    assert!(!c.is_privacy_shield_active());
    assert!(c.toggle_privacy_shield());
    assert!(c.is_privacy_shield_active());
    assert!(!c.toggle_privacy_shield());

    let mk = c.drop_highlight_marker("Clutch Play");
    assert_eq!(mk.label, "Clutch Play");
    assert_eq!(c.highlight_markers().len(), 1);
    c.clear_highlight_markers();
    assert!(c.highlight_markers().is_empty());

    // Quick-fix muted mic health alert
    c.set_audio_channel("mic", 0.9, true);
    let _ = c
        .quick_fix_health_alert(HealthAlertKind::MicMutedWhileSpeaking)
        .expect("quick fix muted mic");
    let mic = c
        .audio_channels()
        .into_iter()
        .find(|x| x.id == "mic")
        .unwrap();
    assert!(!mic.muted);

    // Backup export + isolated restore + Zip-Slip rejection
    let backup_path = dir.join("studio_parity.kansobackup");
    let out_bak = c
        .export_backup(Some(backup_path.clone()))
        .expect("export backup");
    assert!(out_bak.exists() && fs::metadata(&out_bak).unwrap().len() > 0);

    let restored_dir = dir.join("restored");
    let restored_count = import_studio_backup(
        &out_bak,
        &restored_dir.join("profile.json"),
        &restored_dir.join("plugins"),
    )
    .expect("import clean backup into temp dir");
    assert!(restored_count >= 1);

    let evil_zip = dir.join("zipslip.kansobackup");
    {
        let f = File::create(&evil_zip).unwrap();
        let mut zw = ZipWriter::new(f);
        zw.start_file("../escape.txt", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(b"evil").unwrap();
        zw.finish().unwrap();
    }
    assert!(import_studio_backup(
        &evil_zip,
        &restored_dir.join("profile.json"),
        &restored_dir.join("plugins"),
    )
    .is_err());

    let diag_zip = c.export_diagnostics().expect("export diagnostics zip");
    assert!(diag_zip.exists() && fs::metadata(&diag_zip).unwrap().len() > 50);
    let _ = fs::remove_file(&diag_zip);

    assert!(!c.plugin_catalog().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_all_17_zero_bloat_modules_lifecycle() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let catalog = c.module_catalog();
    assert_eq!(catalog.len(), 18, "must expose all 18 Zero-Bloat modules");

    for desc in &catalog {
        if !c.is_module_installed(&desc.id) {
            c.install_module(&desc.id)
                .unwrap_or_else(|e| panic!("install {} failed: {e}", desc.id));
        }
        assert!(c.is_module_installed(&desc.id));
    }

    // Exercise live service endpoints across installed modules cleanly
    assert!(c.deck_status().is_some());
    assert!(!c.deck_buttons().is_empty());
    assert!(c.cast_status().is_some());
    assert!(c.virtual_cam_status().is_some());
    assert!(c.browser_source_info().is_some());
    c.browser_source_set_config(BrowserSourceConfig::default());
    assert!(c.guest_collab_info().is_some());
    assert!(c.guest_collab_invite_url(1).is_some());

    let seo = c
        .run_ai_seo(
            &AiSeoRequest {
                topic: "Ranked Match".to_string(),
                game_or_category: "FPS".to_string(),
                language: "id".to_string(),
                tone: "Santai".to_string(),
                target_platform: "YouTube".to_string(),
            },
            false,
        )
        .expect("offline AI SEO template");
    assert!(!seo.titles.is_empty());

    let pack = c
        .generate_overlay_with_ai("Cyber Neon")
        .expect("offline overlay pack");
    assert!(!pack.widgets.is_empty());

    c.chat_pro_push_test(ChatPlatform::Twitch, "Moderator", "Live Chat OK");
    assert!(!c.chat_pro_messages().is_empty());

    c.subtitle_push_test_cue("Halo dunia subtitle otomatis");
    assert!(!c.subtitle_cues().is_empty());

    c.pngtuber_trigger_expression("Joy");
    assert!(c.pngtuber_state().is_some());
    assert!(c.vrm_status().is_some());
    assert!(c.live2d_probe_sdk().is_some());
    assert!(!c.soundboard_pads().is_empty());

    c.auto_switcher_set_rules(vec![SceneSwitchRule {
        id: "r1".to_string(),
        pattern: "notepad".to_string(),
        match_process: false,
        target_scene_id: c.active_scene_id(),
        enabled: true,
    }]);
    assert!(c.auto_switcher_state().is_some());
    let _ = c.clip_list_media();

    // Cleanly uninstall all test-installed modules and verify Zero-Bloat cleanup.
    // Verify Kanso Island toggle + 0ms Co-Pilot lifecycle
    c.set_island_enabled(true)
        .expect("enabling Kanso Island succeeds");
    assert!(c.is_island_active());
    let island_diag = c.island_ask_assistant("diagnosa", false);
    assert!(!island_diag.reply.is_empty());
    c.set_island_enabled(false)
        .expect("disabling Kanso Island succeeds");
    assert!(!c.is_island_active());
    c.set_island_enabled(true)
        .expect("re-enabling Kanso Island succeeds");
    assert!(c.is_island_active());

    for desc in &catalog {
        if !guard.orig.installed_modules.contains(&desc.id) {
            c.uninstall_module(&desc.id)
                .unwrap_or_else(|e| panic!("uninstall {} failed: {e}", desc.id));
            assert!(!c.is_module_installed(&desc.id));
        }
    }
}

#[test]
fn test_kanso_island_on_off_notes_timer_and_copilot_actions() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    let _ = c.set_island_enabled(false);
    assert!(!c.is_island_active());

    c.set_island_enabled(true).expect("enable cleanly");
    assert!(c.is_island_active());

    let reply = c.island_ask_assistant("catat tes checklist island unik", false);
    assert!(!reply.used_ai);
    assert_eq!(reply.actions.len(), 1);
    let msg = c
        .island_execute_action(reply.actions[0].action.clone())
        .expect("add note action succeeds");
    assert!(msg.contains("Catatan"));
    assert!(
        c.island_notes()
            .iter()
            .any(|n| n.text.contains("tes checklist island unik"))
    );

    let timer_msg = c
        .island_execute_action(IslandToolAction::StartTimer {
            label: "BRB".to_string(),
            minutes: 5,
        })
        .expect("timer starts");
    assert!(timer_msg.contains("BRB"));
    assert!(c.island_timer().running);
    c.island_stop_timer();
    assert!(!c.island_timer().running);

    c.set_island_enabled(false).expect("turn off cleanly");
    assert!(!c.is_island_active());

    c.set_island_enabled(true).expect("re-enable cleanly");
    assert!(c.is_island_active());
    assert!(
        c.island_notes()
            .iter()
            .any(|n| n.text.contains("tes checklist island unik"))
    );

    let added_ids: Vec<String> = c
        .island_notes()
        .into_iter()
        .filter(|n| n.text.contains("tes checklist island unik"))
        .map(|n| n.id)
        .collect();
    for id in added_ids {
        c.island_delete_note(&id);
    }
    if !guard
        .orig
        .installed_modules
        .iter()
        .any(|id| id == "mod.kanso-island")
    {
        let _ = c.set_island_enabled(false);
    }
}

#[test]
fn test_beginner_toolkit_auto_stream_size_and_mobile_webcam() {
    let (_lock, guard) = ControllerGuard::acquire();
    let c = &guard.ctrl;

    // 1. Auto Bitrate & Auto Stream Size (ON/OFF + custom max/size persistence).
    let mut sc = c.stream_config();
    sc.dynamic_bitrate = true;
    sc.auto_stream_size = true;
    sc.max_bitrate_kbps = 4500;
    sc.stream_output_size = core_types::StreamOutputSize::P720;
    c.update_stream_config(sc).expect("update auto stream config");

    let saved = c.stream_config();
    assert!(saved.dynamic_bitrate);
    assert!(saved.auto_stream_size);
    assert_eq!(saved.max_bitrate_kbps, 4500);
    assert_eq!(saved.stream_output_size, core_types::StreamOutputSize::P720);
    assert_eq!(
        core_types::StreamOutputSize::P720.dimensions_for(1920, 1080),
        (1280, 720)
    );
    assert_eq!(
        core_types::StreamOutputSize::P540.dimensions_for(1080, 1920),
        (540, 960)
    );

    let mut manual = saved;
    manual.dynamic_bitrate = false;
    manual.auto_stream_size = false;
    manual.stream_output_size = core_types::StreamOutputSize::P540;
    c.update_stream_config(manual)
        .expect("turn off auto bitrate and auto size");
    let after_off = c.stream_config();
    assert!(!after_off.dynamic_bitrate);
    assert!(!after_off.auto_stream_size);
    assert_eq!(
        after_off.stream_output_size,
        core_types::StreamOutputSize::P540
    );

    // 2. Beginner audio auto-balance, echo detection & pre-flight check.
    let _msg = c.apply_beginner_audio_balance();
    assert!(
        !c.has_echo_risk(),
        "auto-balance should disable mic speaker monitoring"
    );
    let channels = c.audio_channels();
    for ch in channels.iter().filter(|ch| {
        matches!(ch.source_kind, core_types::AudioSourceKind::Microphone)
            || ch.id.to_ascii_lowercase().contains("mic")
    }) {
        assert!(ch.dsp.noise_suppression);
        assert!(ch.dsp.limiter_enabled);
        assert!(!ch.dsp.monitor_enabled);
        assert_eq!(ch.dsp.enhance.preset, "Podcast");
    }
    let report = c.run_preflight_check(false);
    assert!(!report.echo_risk);
    assert!(report.recommended_bitrate_kbps >= 1500);
    c.apply_preflight_recommendations(3500, core_types::StreamOutputSize::P720, true)
        .expect("apply preflight recommendations");
    let applied = c.stream_config();
    assert!(applied.dynamic_bitrate && applied.auto_stream_size);
    assert_eq!(applied.max_bitrate_kbps, 3500);
    assert_eq!(applied.stream_output_size, core_types::StreamOutputSize::P720);

    // 3. 1-click Starter Scene Pack (replaces scenes with 5 scenes) + Ctrl+Z undo + capture check.
    let orig_count = c.scenes().len();
    let created = c
        .apply_starter_scene_pack(studio_core::controller::StarterScenePackKind::GamingPc)
        .expect("apply gaming starter pack");
    assert_eq!(created, 5);
    assert_eq!(c.scenes().len(), 5);
    c.stop_capture();
    let intro_id = c.scenes()[0].id.clone();
    c.set_active_scene(&intro_id);
    assert!(
        !c.run_preflight_check(false).has_capture_source,
        "ColorBackdrop/Text-only intro scene should not count as visual capture source"
    );
    assert!(c.undo(), "starter scene pack should be undoable");
    assert_eq!(c.scenes().len(), orig_count);

    // 4. Local Donation Alert Setup & Simulator.
    assert!(
        c.setup_donation_alert_url("Saweria", "javascript:bad()")
            .is_err()
    );
    let alert_msg = c
        .setup_donation_alert_url(
            "Saweria",
            "http://127.0.0.1:9/widgets/alert?streamKey=test",
        )
        .expect("setup local donation overlay");
    assert!(alert_msg.contains("Saweria"));
    c.simulate_test_donation_alert("Andi", "Rp25.000", "Semangat live!");

    // 5. Mobile Phone as Webcam (Wired USB ADB URL & Wireless Wi-Fi QR + PiP layer ID).
    let layer_id = c
        .add_mobile_webcam_layer(false)
        .expect("add wireless/usb mobile webcam layer");
    assert!(layer_id.starts_with("mobcam-"), "expected layer ID, got {layer_id}");
    let same_id = c
        .add_mobile_webcam_layer(false)
        .expect("re-adding returns same layer ID");
    assert_eq!(layer_id, same_id);
    assert!(c.is_module_installed("mod.cast-device"));
    let (lan_url, usb_url, qr_opt) = c
        .cast_webcam_urls()
        .expect("cast webcam urls available");
    assert!(lan_url.contains("mode=webcam"));
    assert!(usb_url.starts_with("http://127.0.0.1:"));
    assert!(qr_opt.is_some());

    let lan_layer_id = c
        .add_mobile_webcam_layer(true)
        .expect("add network LAN camera layer");
    assert!(lan_layer_id.starts_with("mobcam-"));
    c.cast_stop_usb_webcam();
}
