use std::f32::consts::TAU;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use compositor_gpu::{GpuCompositor, GpuLayerInput};
use core_types::{
    CanvasPreset, InputPixelFormat, LayerFilter, LayerTransform, OutputContainer, RecordingConfig,
    StreamCanvasTarget, StreamProtocol, StreamTarget, VideoEncoderKind,
};
use encoder_output::{
    find_ffmpeg, find_ffprobe, probe_encoders, FfmpegRecorder, FfmpegStreamer, ReplayBufferSession,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn accelerated_5sec_soak_gpu_nv12_nvenc_replay_and_multistream() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be installed");
    let mut gpu = GpuCompositor::new().expect("wgpu GPU must be available on host");

    let temp_dir =
        std::env::temp_dir().join(format!("kanso_soak_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create soak temp dir");

    // 1. Start 2-endpoint local MPEG-TS tee multistream sink servers
    let l1 = TcpListener::bind("127.0.0.1:0").unwrap();
    let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p1 = l1.local_addr().unwrap().port();
    let p2 = l2.local_addr().unwrap().port();
    let ts1 = temp_dir.join("soak_live1.ts");
    let ts2 = temp_dir.join("soak_live2.ts");

    let ts1_c = ts1.clone();
    let h1 = thread::spawn(move || {
        let (mut s, _) = l1.accept().unwrap();
        let mut f = File::create(&ts1_c).unwrap();
        let mut buf = [0u8; 16384];
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = f.write_all(&buf[..n]);
        }
    });
    let ts2_c = ts2.clone();
    let h2 = thread::spawn(move || {
        let (mut s, _) = l2.accept().unwrap();
        let mut f = File::create(&ts2_c).unwrap();
        let mut buf = [0u8; 16384];
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = f.write_all(&buf[..n]);
        }
    });

    let stream_targets = vec![
        StreamTarget {
            id: "s1".to_string(),
            name: "Local TS 1".to_string(),
            platform: "Custom".to_string(),
            protocol: StreamProtocol::Srt,
            ingest_url: format!("tcp://127.0.0.1:{p1}"),
            stream_key: String::new(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: None,
        },
        StreamTarget {
            id: "s2".to_string(),
            name: "Local TS 2".to_string(),
            platform: "Custom".to_string(),
            protocol: StreamProtocol::Srt,
            ingest_url: format!("tcp://127.0.0.1:{p2}"),
            stream_key: String::new(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: None,
        },
    ];

    let w = 640u32;
    let h = 360u32;
    let encoder = if probe_encoders(&ffmpeg).contains(&VideoEncoderKind::NvencH264) {
        VideoEncoderKind::NvencH264
    } else {
        VideoEncoderKind::X264
    };

    let rec_cfg = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder,
        width: w,
        height: h,
        fps: 30,
        video_bitrate_kbps: 2500,
        audio_bitrate_kbps: 128,
        audio_tracks: vec![0, 1, 2],
        canvas_mode: CanvasPreset::Landscape720p,
        ..Default::default()
    };

    // 2. Start 3-Track NV12 NVENC Recorder + Replay Buffer + Multistreamer concurrently
    let (recorder, rec_audio_sinks) =
        FfmpegRecorder::start_multi_track(&ffmpeg, &rec_cfg, Some("soak"), 3, InputPixelFormat::Nv12)
            .expect("start 3-track NV12 recorder");
    let rec_path = recorder.output_path().to_path_buf();

    let (replay, rep_audio) =
        ReplayBufferSession::start(&ffmpeg, &rec_cfg, 10, InputPixelFormat::Nv12)
            .expect("start NV12 replay");

    let (streamer, str_audio) = FfmpegStreamer::start(
        &ffmpeg,
        encoder,
        w,
        h,
        30,
        2000,
        128,
        InputPixelFormat::Nv12,
        &stream_targets,
    )
    .expect("start NV12 tee multistreamer");

    // Source layer textures (Backdrop + Moving Foreground with Chroma Key)
    let bg = vec![20u8, 40, 140, 255].repeat(64 * 64);
    let mut fg = vec![0u8, 240, 0, 255].repeat(64 * 64);
    for py in 16..48 {
        for px in 16..48 {
            let i = (py * 64 + px) * 4;
            fg[i] = 240;
            fg[i + 1] = 180;
            fg[i + 2] = 40;
            fg[i + 3] = 255;
        }
    }
    let f_plain = LayerFilter::default();
    let f_chroma = LayerFilter {
        chroma_key_enabled: true,
        chroma_key_color: [0, 240, 0],
        ..Default::default()
    };
    let t_bg = LayerTransform::full_canvas();

    let total_frames = 150usize; // 5.0 seconds @ 30 fps
    let mut gpu_ns_sum = 0u128;
    let mut sample_idx = 0usize;

    for f in 0..total_frames {
        let t_fg = LayerTransform {
            x: 0.1 + ((f % 60) as f32) * 0.008,
            y: 0.15,
            w: 0.35,
            h: 0.35,
            corner_radius: 12.0,
            ..LayerTransform::full_canvas()
        };
        let t0 = Instant::now();
        let (nv12, _) = gpu
            .render_layers_nv12(
                w,
                h,
                &[
                    GpuLayerInput {
                        id: "soak-bg",
                        rgba: &bg,
                        src_w: 64,
                        src_h: 64,
                        seq: 1,
                        transform: &t_bg,
                        filter: &f_plain,
                    },
                    GpuLayerInput {
                        id: "soak-fg",
                        rgba: &fg,
                        src_w: 64,
                        src_h: 64,
                        seq: 1,
                        transform: &t_fg,
                        filter: &f_chroma,
                    },
                ],
                false,
            )
            .expect("GPU NV12 render");
        gpu_ns_sum += t0.elapsed().as_nanos();

        recorder.push_video_frame(nv12.clone());
        replay.push_video_frame(nv12.clone());
        streamer.push_video_frame(nv12);

        let chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..chunks {
            let mut bytes = Vec::with_capacity(960 * 4);
            for s_i in 0..480 {
                let tm = (sample_idx + s_i) as f32 / 48_000.0;
                let s = 0.2 * (TAU * 440.0 * tm).sin();
                bytes.extend_from_slice(&s.to_le_bytes());
                bytes.extend_from_slice(&s.to_le_bytes());
            }
            sample_idx += 480;
            for tx in &rec_audio_sinks {
                let _ = tx.send(bytes.clone());
            }
            let _ = rep_audio.send(bytes.clone());
            let _ = str_audio.send(bytes);
        }

        thread::sleep(Duration::from_millis(33));
    }

    let avg_gpu_ms = (gpu_ns_sum as f64 / total_frames as f64) / 1_000_000.0;
    println!("5s Accelerated Soak Average GPU NV12 Render: {avg_gpu_ms:.2} ms/frame");

    thread::sleep(Duration::from_millis(200));
    let clip_path = replay
        .save_replay(&ffmpeg, &temp_dir, OutputContainer::Mkv)
        .expect("save soak replay");

    drop(rec_audio_sinks);
    drop(rep_audio);
    drop(str_audio);
    thread::sleep(Duration::from_millis(120));

    let rec_stats = recorder.stop(total_frames as u64).expect("stop rec");
    let stream_dropped = streamer.frames_dropped();
    streamer.stop();
    replay.stop();
    let _ = h1.join();
    let _ = h2.join();

    assert!(
        rec_stats.frames_dropped < 10,
        "Too many dropped recording frames in soak: {}",
        rec_stats.frames_dropped
    );
    assert!(
        stream_dropped < 10,
        "Too many dropped stream frames in soak: {stream_dropped}"
    );
    assert!(rec_stats.output_bytes > 20_000);
    assert!(fs::metadata(&clip_path).unwrap().len() > 10_000);
    assert!(fs::metadata(&ts1).unwrap().len() > 10_000);
    assert!(fs::metadata(&ts2).unwrap().len() > 10_000);

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        for p in [&rec_path, &clip_path, &ts1, &ts2] {
            let probe = Command::new(&ffprobe)
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_type,codec_name",
                    "-of",
                    "default=noprint_wrappers=1",
                ])
                .arg(p)
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .expect("ffprobe soak output");
            assert!(probe.status.success());
            let txt = String::from_utf8_lossy(&probe.stdout);
            assert!(txt.contains("codec_name=h264"), "Missing h264 in {:?}", p);
            assert!(txt.contains("codec_name=aac"), "Missing aac in {:?}", p);
        }
    }

    let _ = fs::remove_dir_all(&temp_dir);
}
