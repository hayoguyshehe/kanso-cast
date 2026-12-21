use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use compositor_gpu::{FitMode, SoftwareCompositor};
use core_types::{
    hide_console_window, GpuInfo, InputPixelFormat, ModuleInstallState, OutputContainer,
    RecordingConfig, VideoEncoderKind,
};
use encoder_output::{auto_optimize, build_ffmpeg_args_multi, find_ffmpeg, find_ffprobe, FfmpegRecorder};
use kanso_modules::ModuleManager;

#[test]
fn hardware_compatibility_matrix_selects_vendor_encoders_and_x264_fallback() {
    let dir = r"C:\Temp\KansoTest".to_string();

    // 1. Simulated NVIDIA PC
    let nv_gpu = GpuInfo {
        name: "NVIDIA GeForce GTX 1650".into(),
        backend: "Vulkan".into(),
        device_type: "DiscreteGpu".into(),
        driver: "NVIDIA".into(),
        driver_info: "610.88".into(),
    };
    let nv_cfg = auto_optimize(
        Some(&nv_gpu),
        &[VideoEncoderKind::NvencH264, VideoEncoderKind::X264],
        dir.clone(),
    );
    assert_eq!(nv_cfg.encoder, VideoEncoderKind::NvencH264);
    assert_eq!((nv_cfg.width, nv_cfg.height, nv_cfg.fps), (1920, 1080, 60));

    // 2. Simulated AMD Radeon PC (AMF)
    let amd_gpu = GpuInfo {
        name: "AMD Radeon RX 6600".into(),
        backend: "Vulkan".into(),
        device_type: "DiscreteGpu".into(),
        driver: "AMD".into(),
        driver_info: "Adrenalin".into(),
    };
    let amd_cfg = auto_optimize(
        Some(&amd_gpu),
        &[VideoEncoderKind::AmfH264, VideoEncoderKind::X264],
        dir.clone(),
    );
    assert_eq!(amd_cfg.encoder, VideoEncoderKind::AmfH264);
    assert_eq!((amd_cfg.width, amd_cfg.height, amd_cfg.fps), (1920, 1080, 60));

    // 3. Simulated Intel Arc / QuickSync PC
    let intel_gpu = GpuInfo {
        name: "Intel Iris Xe Graphics".into(),
        backend: "Dx12".into(),
        device_type: "IntegratedGpu".into(),
        driver: "Intel".into(),
        driver_info: "31.0".into(),
    };
    let intel_cfg = auto_optimize(
        Some(&intel_gpu),
        &[VideoEncoderKind::QsvH264, VideoEncoderKind::X264],
        dir.clone(),
    );
    assert_eq!(intel_cfg.encoder, VideoEncoderKind::QsvH264);

    // 4. Simulated Apple Silicon Mac (VideoToolbox + Metal)
    let apple_gpu = GpuInfo {
        name: "Apple M3 Pro".into(),
        backend: "Metal".into(),
        device_type: "IntegratedGpu".into(),
        driver: "Apple".into(),
        driver_info: "Metal 3".into(),
    };
    let apple_cfg = auto_optimize(
        Some(&apple_gpu),
        &[
            VideoEncoderKind::VideoToolboxH264,
            VideoEncoderKind::VideoToolboxHevc,
            VideoEncoderKind::X264,
        ],
        dir.clone(),
    );
    assert_eq!(apple_cfg.encoder, VideoEncoderKind::VideoToolboxH264);
    assert_eq!((apple_cfg.width, apple_cfg.height, apple_cfg.fps), (1920, 1080, 60));

    // 5. Simulated No-GPU / CPU-Only fallback PC (safe 720p30 x264)
    let cpu_cfg = auto_optimize(None, &[VideoEncoderKind::X264], dir);
    assert_eq!(cpu_cfg.encoder, VideoEncoderKind::X264);
    assert_eq!((cpu_cfg.width, cpu_cfg.height, cpu_cfg.fps), (1280, 720, 30));

    // 6. Verify FFmpeg CLI arguments across all VideoEncoderKind variants
    let cases = [
        (VideoEncoderKind::NvencH264, "h264_nvenc"),
        (VideoEncoderKind::NvencHevc, "hevc_nvenc"),
        (VideoEncoderKind::AmfH264, "h264_amf"),
        (VideoEncoderKind::QsvH264, "h264_qsv"),
        (VideoEncoderKind::VideoToolboxH264, "h264_videotoolbox"),
        (VideoEncoderKind::VideoToolboxHevc, "hevc_videotoolbox"),
        (VideoEncoderKind::VaapiH264, "h264_vaapi"),
        (VideoEncoderKind::X264, "libx264"),
    ];
    for (enc, expected_flag) in cases {
        let cfg = RecordingConfig {
            encoder: enc,
            ..Default::default()
        };
        let args = build_ffmpeg_args_multi(
            &cfg,
            &[r"\\.\pipe\kanso_test_aud".to_string()],
            &PathBuf::from("out.mkv"),
            InputPixelFormat::Nv12,
        );
        assert!(
            args.iter().any(|a| a == expected_flag),
            "Missing {expected_flag} in {:?}",
            args
        );
    }
}

#[test]
fn software_fallback_compositor_x264_and_zero_bloat_modules_work_without_nvidia() {
    // Verify SoftwareCompositor produces valid frames without touching any GPU driver.
    let mut sw = SoftwareCompositor::new();
    let src = vec![34u8, 211, 238, 255].repeat(320 * 180);
    let out = sw.compose_frame(Some((&src, 320, 180)), 320, 180, FitMode::Contain);
    assert_eq!(out.len(), 320 * 180 * 4);
    assert_eq!(out[3], 255);

    // Verify clean ModuleManager has 0 installed modules & 0 disk footprint by default.
    let mod_root =
        std::env::temp_dir().join(format!("kanso_compat_mod_{}", uuid::Uuid::new_v4().simple()));
    let mgr = ModuleManager::open_at(mod_root.clone());
    let catalog = mgr.list_modules();
    assert_eq!(catalog.len(), 18);
    assert!(catalog
        .iter()
        .all(|m| m.install_state == ModuleInstallState::NotInstalled && m.disk_bytes == 0));
    let _ = fs::remove_dir_all(&mod_root);

    // Verify real CPU `libx264` fallback recording if FFmpeg is installed on runner/PC.
    let Some(ffmpeg) = find_ffmpeg() else {
        return;
    };
    // Pre-warm FFmpeg binary (avoids Windows Defender first-launch cold-start delay on fresh VMs).
    let probed = encoder_output::probe_encoders(&ffmpeg);
    assert!(
        probed.contains(&VideoEncoderKind::X264),
        "Expected libx264 in probed encoders: {probed:?}"
    );
    let tmp =
        std::env::temp_dir().join(format!("kanso_x264_test_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&tmp).unwrap();
    let cfg = RecordingConfig {
        output_dir: tmp.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder: VideoEncoderKind::X264,
        width: 320,
        height: 180,
        fps: 30,
        video_bitrate_kbps: 800,
        audio_bitrate_kbps: 96,
        ..Default::default()
    };

    let (rec, aud_tx) = FfmpegRecorder::start_with_format(&ffmpeg, &cfg, Some("x264"), InputPixelFormat::Rgba)
        .expect("start x264 fallback recorder");
    let out_path = rec.output_path().to_path_buf();
    let frame = vec![90u8, 120, 200, 255].repeat(320 * 180);
    let mut sample_idx = 0usize;
    let push_audio_burst = |tx: &std::sync::mpsc::SyncSender<Vec<u8>>, idx: &mut usize| {
        for _ in 0..3 {
            let mut pcm = Vec::with_capacity(960 * 4);
            for _ in 0..480 {
                let s = 0.2 * (TAU * 440.0 * *idx as f32 / 48_000.0).sin();
                pcm.extend_from_slice(&s.to_le_bytes());
                pcm.extend_from_slice(&s.to_le_bytes());
                *idx += 1;
            }
            let _ = tx.send(pcm);
        }
    };

    // Prime 1 video frame + audio burst immediately so FFmpeg opens both pipe:0 and the POSIX audio FIFO,
    // then allow libx264 + AAC startup headroom on shared CI VMs before streaming the remaining frames.
    rec.push_video_frame(frame.clone());
    push_audio_burst(&aud_tx, &mut sample_idx);
    std::thread::sleep(Duration::from_millis(350));

    for _f in 0..29 {
        rec.push_video_frame(frame.clone());
        push_audio_burst(&aud_tx, &mut sample_idx);
        std::thread::sleep(Duration::from_millis(33));
    }
    drop(aud_tx);
    std::thread::sleep(Duration::from_millis(150));
    let stats = rec.stop(30).expect("stop x264 fallback");
    assert!(
        stats.frames_encoded >= 10 && stats.output_bytes > 1_000,
        "x264 fallback failed: stats={stats:?}, ffmpeg={ffmpeg:?}"
    );

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        let mut probe_cmd = Command::new(&ffprobe);
        probe_cmd
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&out_path);
        hide_console_window(&mut probe_cmd);
        let probe = probe_cmd.output().expect("ffprobe x264");
        let txt = String::from_utf8_lossy(&probe.stdout);
        assert!(txt.contains("h264") && txt.contains("aac"));
    }

    let _ = fs::remove_dir_all(&tmp);
}
