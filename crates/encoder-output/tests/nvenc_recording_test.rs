use std::f32::consts::TAU;
use std::fs;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;

use core_types::{
    CanvasPreset, InputPixelFormat, OutputContainer, RecordingConfig, VideoEncoderKind,
};
use encoder_output::{find_ffmpeg, find_ffprobe, probe_encoders, FfmpegRecorder};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn pick_test_h264_encoder(ffmpeg: &std::path::Path) -> VideoEncoderKind {
    let encoders = probe_encoders(ffmpeg);
    if encoders.contains(&VideoEncoderKind::NvencH264) {
        VideoEncoderKind::NvencH264
    } else {
        VideoEncoderKind::X264
    }
}

#[test]
fn nvenc_dual_pipe_recording_creates_valid_mkv_with_video_and_audio() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be installed on this machine");
    let encoder = pick_test_h264_encoder(&ffmpeg);

    let temp_dir =
        std::env::temp_dir().join(format!("kanso_test_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp test dir");

    let config = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder,
        width: 1280,
        height: 720,
        fps: 30,
        video_bitrate_kbps: 4000,
        audio_bitrate_kbps: 192,
        capture_cursor: true,
        draw_border: false,
        include_desktop_audio: true,
        include_mic_audio: true,
        canvas_mode: CanvasPreset::Landscape720p,
        ..Default::default()
    };

    let (recorder, audio_tx) = FfmpegRecorder::start(&ffmpeg, &config).expect("start recorder");
    let out_path = recorder.output_path().to_path_buf();

    // Interleave 1.0 s of 1280x720@30fps RGBA frames and 48kHz stereo 440Hz sine PCM at real-time pace
    let total_video_frames = 30usize;
    let frame_bytes = 1280 * 720 * 4;
    let mut sample_idx = 0usize;

    for f in 0..total_video_frames {
        let mut rgba = vec![0u8; frame_bytes];
        let val = ((f * 8) % 255) as u8;
        for px in rgba.chunks_exact_mut(4) {
            px[0] = val;
            px[1] = 120;
            px[2] = 240u8.saturating_sub(val);
            px[3] = 255;
        }
        recorder.push_video_frame(rgba);

        // ~33.3 ms of audio per 30fps video frame (10 chunks of 10ms every 3 frames: 3, 3, 4)
        let audio_chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..audio_chunks {
            let mut bytes = Vec::with_capacity(960 * 4);
            for _ in 0..480 {
                let t = sample_idx as f32 / 48_000.0;
                let sample = 0.25 * (TAU * 440.0 * t).sin();
                bytes.extend_from_slice(&sample.to_le_bytes());
                bytes.extend_from_slice(&sample.to_le_bytes());
                sample_idx += 1;
            }
            audio_tx.send(bytes).expect("send audio chunk");
        }

        std::thread::sleep(Duration::from_millis(33));
    }

    // Drop audio sender before stopping recorder so audio pipe hits clean EOF
    drop(audio_tx);
    std::thread::sleep(Duration::from_millis(100));

    let stats = recorder
        .stop(total_video_frames as u64)
        .expect("stop recorder cleanly");
    assert!(
        stats.output_bytes > 10_000,
        "Expected MKV file > 10KB, got {} bytes",
        stats.output_bytes
    );
    assert!(
        stats.frames_encoded >= 25,
        "Expected >=25 encoded frames, got {}",
        stats.frames_encoded
    );

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        let out = Command::new(ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&out_path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .expect("run ffprobe");
        assert!(out.status.success(), "ffprobe failed");
        let text = String::from_utf8_lossy(&out.stdout);
        println!("ffprobe streams:\n{text}");
        assert!(text.contains("codec_name=h264"), "Missing h264 stream: {text}");
        assert!(text.contains("codec_type=video"), "Missing video stream: {text}");
        assert!(text.contains("codec_name=aac"), "Missing aac stream: {text}");
        assert!(text.contains("codec_type=audio"), "Missing audio stream: {text}");
    }

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn dual_canvas_nvenc_records_landscape_and_portrait_simultaneously() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be installed on this machine");
    let encoder = pick_test_h264_encoder(&ffmpeg);

    let temp_dir =
        std::env::temp_dir().join(format!("kanso_dual_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp dual dir");

    let cfg_land = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder,
        width: 1280,
        height: 720,
        fps: 30,
        video_bitrate_kbps: 3500,
        audio_bitrate_kbps: 192,
        capture_cursor: true,
        draw_border: false,
        include_desktop_audio: true,
        include_mic_audio: true,
        canvas_mode: CanvasPreset::Landscape720p,
        ..Default::default()
    };

    let cfg_port = RecordingConfig {
        width: 720,
        height: 1280,
        canvas_mode: CanvasPreset::Portrait1080p,
        ..cfg_land.clone()
    };

    let (rec_land, aud_land) =
        FfmpegRecorder::start_with_suffix(&ffmpeg, &cfg_land, Some("16x9"))
            .expect("start landscape recorder");
    let (rec_port, aud_port) =
        FfmpegRecorder::start_with_suffix(&ffmpeg, &cfg_port, Some("9x16"))
            .expect("start portrait recorder");

    let path_land = rec_land.output_path().to_path_buf();
    let path_port = rec_port.output_path().to_path_buf();
    assert!(path_land.to_string_lossy().contains("_16x9.mkv"));
    assert!(path_port.to_string_lossy().contains("_9x16.mkv"));

    let frames = 24usize;
    let bytes_land = vec![40u8; 1280 * 720 * 4];
    let bytes_port = vec![90u8; 720 * 1280 * 4];
    let mut sample_idx = 0usize;

    for f in 0..frames {
        rec_land.push_video_frame(bytes_land.clone());
        rec_port.push_video_frame(bytes_port.clone());

        let audio_chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..audio_chunks {
            let mut bytes = Vec::with_capacity(960 * 4);
            for _ in 0..480 {
                let t = sample_idx as f32 / 48_000.0;
                let s = 0.2 * (TAU * 523.25 * t).sin();
                bytes.extend_from_slice(&s.to_le_bytes());
                bytes.extend_from_slice(&s.to_le_bytes());
                sample_idx += 1;
            }
            let _ = aud_land.send(bytes.clone());
            let _ = aud_port.send(bytes);
        }
        std::thread::sleep(Duration::from_millis(33));
    }

    drop(aud_land);
    drop(aud_port);
    std::thread::sleep(Duration::from_millis(100));

    let stats_land = rec_land.stop(frames as u64).expect("stop landscape");
    let stats_port = rec_port.stop(frames as u64).expect("stop portrait");
    assert!(stats_land.output_bytes > 5_000);
    assert!(stats_port.output_bytes > 5_000);

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        for p in [&path_land, &path_port] {
            let out = Command::new(&ffprobe)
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
                .expect("ffprobe dual output");
            assert!(out.status.success());
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains("codec_name=h264"), "Missing video in {:?}: {text}", p);
            assert!(text.contains("codec_name=aac"), "Missing audio in {:?}: {text}", p);
        }
    }

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn gpu_nv12_h264_nvenc_encodes_valid_mkv() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be available");
    let encoder = pick_test_h264_encoder(&ffmpeg);
    let temp_dir =
        std::env::temp_dir().join(format!("kanso_nv12_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp nv12 dir");

    let cfg = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder,
        width: 320,
        height: 180,
        fps: 30,
        video_bitrate_kbps: 2000,
        audio_bitrate_kbps: 128,
        ..Default::default()
    };

    let (recorder, aud_tx) = FfmpegRecorder::start_with_format(
        &ffmpeg,
        &cfg,
        Some("nv12"),
        InputPixelFormat::Nv12,
    )
    .expect("start nv12 recorder");
    let out_path = recorder.output_path().to_path_buf();
    std::thread::sleep(Duration::from_millis(80));

    // NV12 plane: moving diagonal gradient + 440Hz sine wave
    let y_len = 320 * 180;
    let uv_len = y_len / 2;
    let mut nv12 = vec![128u8; y_len + uv_len];
    let mut sample_idx = 0usize;
    for f in 0..24 {
        for py in 0..180 {
            for px in 0..320 {
                nv12[py * 320 + px] = (16 + ((px + py + f * 9) % 210)) as u8;
            }
        }
        recorder.push_video_frame(nv12.clone());
        let chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..chunks {
            let mut bytes = Vec::with_capacity(960 * 4);
            for _ in 0..480 {
                let t = sample_idx as f32 / 48_000.0;
                let s = 0.25 * (TAU * 440.0 * t).sin();
                bytes.extend_from_slice(&s.to_le_bytes());
                bytes.extend_from_slice(&s.to_le_bytes());
                sample_idx += 1;
            }
            let _ = aud_tx.send(bytes);
        }
        std::thread::sleep(Duration::from_millis(33));
    }

    drop(aud_tx);
    std::thread::sleep(Duration::from_millis(120));
    let stats = recorder.stop(24).expect("stop nv12 recorder");
    assert!(stats.frames_encoded >= 20);
    assert!(stats.output_bytes > 2_000, "NV12 MKV too small: {}", stats.output_bytes);

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        let out = Command::new(&ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name,pix_fmt",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&out_path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .expect("ffprobe nv12 mkv");
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("codec_name=h264"), "Missing h264: {text}");
        assert!(text.contains("codec_name=aac"), "Missing aac: {text}");
    }

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn multi_track_mkv_records_three_independent_audio_tracks() {
    let ffmpeg = find_ffmpeg().expect("FFmpeg must be installed on this machine");
    let temp_dir =
        std::env::temp_dir().join(format!("kanso_multitrack_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir).expect("create temp multitrack dir");

    let cfg = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder: VideoEncoderKind::X264,
        width: 320,
        height: 180,
        fps: 30,
        video_bitrate_kbps: 1500,
        audio_bitrate_kbps: 128,
        audio_tracks: vec![0, 1, 2],
        ..Default::default()
    };

    let (recorder, audio_sinks) = FfmpegRecorder::start_multi_track(
        &ffmpeg,
        &cfg,
        Some("3tracks"),
        3,
        InputPixelFormat::Rgba,
    )
    .expect("start 3-track recorder");
    assert_eq!(audio_sinks.len(), 3);
    let out_path = recorder.output_path().to_path_buf();

    let frame = vec![75u8; 320 * 180 * 4];
    let mut sample_idx = 0usize;
    let freqs = [330.0f32, 440.0, 660.0];

    for f in 0..30 {
        recorder.push_video_frame(frame.clone());
        let audio_chunks = if f % 3 == 2 { 4 } else { 3 };
        for _ in 0..audio_chunks {
            for (t_idx, tx) in audio_sinks.iter().enumerate() {
                let mut bytes = Vec::with_capacity(960 * 4);
                for s_i in 0..480 {
                    let t = (sample_idx + s_i) as f32 / 48_000.0;
                    let s = 0.2 * (TAU * freqs[t_idx] * t).sin();
                    bytes.extend_from_slice(&s.to_le_bytes());
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                let _ = tx.send(bytes);
            }
            sample_idx += 480;
        }
        std::thread::sleep(Duration::from_millis(33));
    }

    drop(audio_sinks);
    std::thread::sleep(Duration::from_millis(120));
    let stats = recorder.stop(30).expect("stop 3-track recorder");
    assert!(stats.output_bytes > 5_000);

    if let Some(ffprobe) = find_ffprobe(Some(&ffmpeg)) {
        let out = Command::new(&ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&out_path)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .expect("run ffprobe on 3-track MKV");
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        let aac_count = text.matches("codec_name=aac").count();
        assert_eq!(aac_count, 3, "Expected 3 AAC audio tracks, got {aac_count}:\n{text}");
        assert!(text.contains("codec_name=h264"), "Missing video track: {text}");
    }

    let _ = fs::remove_dir_all(&temp_dir);
}
