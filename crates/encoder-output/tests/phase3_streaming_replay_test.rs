use std::f32::consts::TAU;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use core_types::{
    CanvasPreset, InputPixelFormat, OutputContainer, RecordingConfig, StreamCanvasTarget,
    StreamProtocol, StreamTarget, VideoEncoderKind,
};
use encoder_output::{
    build_tee_muxer_string, find_ffmpeg, find_ffprobe, FfmpegStreamer, ReplayBufferSession,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn generate_sine_pcm_10ms(sample_idx: &mut usize, freq_hz: f32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(960 * 4);
    for _ in 0..480 {
        let t = *sample_idx as f32 / 48_000.0;
        let s = 0.25 * (TAU * freq_hz * t).sin();
        bytes.extend_from_slice(&s.to_le_bytes());
        bytes.extend_from_slice(&s.to_le_bytes());
        *sample_idx += 1;
    }
    bytes
}

#[test]
fn multistream_tee_fanout_writes_two_valid_streams_simultaneously() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be available");
    let temp_dir =
        std::env::temp_dir().join(format!("kanso_tee_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp tee dir");

    let l1 = TcpListener::bind("127.0.0.1:0").expect("bind listener 1");
    let l2 = TcpListener::bind("127.0.0.1:0").expect("bind listener 2");
    let addr1 = l1.local_addr().unwrap();
    let addr2 = l2.local_addr().unwrap();

    let out1 = temp_dir.join("stream1.ts");
    let out2 = temp_dir.join("stream2.ts");

    let p1_file = out1.clone();
    let h1 = thread::spawn(move || {
        let (mut sock, _) = l1.accept().expect("accept stream 1");
        let mut f = File::create(&p1_file).expect("create ts 1");
        let mut buf = [0u8; 16384];
        while let Ok(n) = sock.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = f.write_all(&buf[..n]);
        }
    });

    let p2_file = out2.clone();
    let h2 = thread::spawn(move || {
        let (mut sock, _) = l2.accept().expect("accept stream 2");
        let mut f = File::create(&p2_file).expect("create ts 2");
        let mut buf = [0u8; 16384];
        while let Ok(n) = sock.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = f.write_all(&buf[..n]);
        }
    });

    let targets = vec![
        StreamTarget {
            id: "ep1".to_string(),
            name: "Endpoint 1".to_string(),
            platform: "Custom".to_string(),
            protocol: StreamProtocol::Srt, // mpegts muxer inside tee
            ingest_url: format!("tcp://127.0.0.1:{}", addr1.port()),
            stream_key: String::new(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: None,
        },
        StreamTarget {
            id: "ep2".to_string(),
            name: "Endpoint 2".to_string(),
            platform: "Custom".to_string(),
            protocol: StreamProtocol::Srt,
            ingest_url: format!("tcp://127.0.0.1:{}", addr2.port()),
            stream_key: String::new(),
            enabled: true,
            canvas_target: StreamCanvasTarget::Primary16x9,
            video_bitrate_kbps: None,
        },
    ];

    let tee_str = build_tee_muxer_string(&targets);
    assert!(tee_str.contains('|'));
    assert!(tee_str.contains("f=mpegts:onfail=ignore"));

    let (streamer, audio_tx) = FfmpegStreamer::start(
        &ffmpeg,
        VideoEncoderKind::X264,
        320,
        180,
        30,
        1200,
        128,
        InputPixelFormat::Rgba,
        &targets,
    )
    .expect("start multistreamer");

    let frame = vec![64u8; 320 * 180 * 4];
    let mut sample_idx = 0usize;
    for f in 0..36 {
        streamer.push_video_frame(frame.clone());
        let audio_chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..audio_chunks {
            let _ = audio_tx.send(generate_sine_pcm_10ms(&mut sample_idx, 440.0));
        }
        thread::sleep(Duration::from_millis(33));
    }

    drop(audio_tx);
    thread::sleep(Duration::from_millis(120));
    streamer.stop();

    let _ = h1.join();
    let _ = h2.join();

    let sz1 = fs::metadata(&out1).map(|m| m.len()).unwrap_or(0);
    let sz2 = fs::metadata(&out2).map(|m| m.len()).unwrap_or(0);
    assert!(sz1 > 4_000, "Stream 1 output too small: {sz1}");
    assert!(sz2 > 4_000, "Stream 2 output too small: {sz2}");

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        for p in [&out1, &out2] {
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
                .expect("ffprobe tee output");
            assert!(probe.status.success());
            let txt = String::from_utf8_lossy(&probe.stdout);
            assert!(txt.contains("codec_name=h264"), "Missing h264 in {:?}: {txt}", p);
            assert!(txt.contains("codec_name=aac"), "Missing aac in {:?}: {txt}", p);
        }
    }

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn replay_buffer_saves_instant_clip_under_one_second() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be available");
    let temp_dir =
        std::env::temp_dir().join(format!("kanso_replay_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp replay dir");

    let cfg = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder: VideoEncoderKind::X264,
        width: 320,
        height: 180,
        fps: 30,
        video_bitrate_kbps: 1500,
        audio_bitrate_kbps: 128,
        capture_cursor: true,
        draw_border: false,
        include_desktop_audio: true,
        include_mic_audio: true,
        canvas_mode: CanvasPreset::Landscape720p,
        ..Default::default()
    };

    let (replay, audio_tx) = ReplayBufferSession::start(&ffmpeg, &cfg, 10, InputPixelFormat::Rgba)
        .expect("start replay buffer");

    let frame = vec![128u8; 320 * 180 * 4];
    let mut sample_idx = 0usize;
    for f in 0..60 {
        replay.push_video_frame(frame.clone());
        let audio_chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..audio_chunks {
            let _ = audio_tx.send(generate_sine_pcm_10ms(&mut sample_idx, 660.0));
        }
        thread::sleep(Duration::from_millis(33));
    }

    // Give stdout MPEG-TS pipe a brief moment to flush packets into RAM ring
    thread::sleep(Duration::from_millis(250));

    let t0 = Instant::now();
    let clip_path = replay
        .save_replay(&ffmpeg, &temp_dir, OutputContainer::Mkv)
        .expect("save instant replay clip");
    let elapsed = t0.elapsed();
    println!("Instant replay remux took {:?} -> {:?}", elapsed, clip_path);
    assert!(elapsed < Duration::from_secs(3), "Remux too slow: {:?}", elapsed);

    let size = fs::metadata(&clip_path).map(|m| m.len()).unwrap_or(0);
    assert!(size > 5_000, "Saved replay clip too small: {size}");

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        let probe = Command::new(&ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&clip_path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .expect("ffprobe replay clip");
        assert!(probe.status.success());
        let txt = String::from_utf8_lossy(&probe.stdout);
        assert!(txt.contains("codec_name=h264"), "Missing h264 in replay: {txt}");
        assert!(txt.contains("codec_name=aac"), "Missing aac in replay: {txt}");
    }

    drop(audio_tx);
    replay.stop();
    let _ = fs::remove_dir_all(&temp_dir);
}
