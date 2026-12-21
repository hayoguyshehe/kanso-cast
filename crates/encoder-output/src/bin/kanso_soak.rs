use std::f32::consts::TAU;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use compositor_gpu::{GpuCompositor, GpuLayerInput};
use core_types::{
    hide_console_window, CanvasPreset, InputPixelFormat, LayerFilter, LayerTransform,
    OutputContainer, RecordingConfig, StreamCanvasTarget, StreamConfig, StreamProtocol,
    StreamTarget,
};
use encoder_output::{
    auto_optimize, find_ffmpeg, find_ffprobe, probe_encoders, FfmpegRecorder, ReplayBufferSession,
    StreamSupervisor,
};
use serde::Serialize;

#[cfg(windows)]
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SoakSample {
    elapsed_secs: f64,
    rss_mb: f64,
    gpu_nv12_avg_ms: f64,
    frames_recorded: u64,
    stream_sent: u64,
    stream_dropped: u64,
    reconnect_attempts: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SoakReport {
    duration_secs: f64,
    frames_generated: u64,
    frames_encoded: u64,
    initial_rss_mb: f64,
    peak_rss_mb: f64,
    final_rss_mb: f64,
    rss_growth_mb: f64,
    gpu_nv12_avg_ms: f64,
    gpu_nv12_p95_ms: f64,
    gpu_nv12_max_ms: f64,
    drops_injected: u64,
    stream_reconnect_attempts: u64,
    replay_clip_bytes: u64,
    recorded_bytes: u64,
    ffprobe_valid: bool,
    samples: Vec<SoakSample>,
}

fn current_rss_mb() -> f64 {
    #[cfg(windows)]
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).as_bool() {
            pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if let Some(rest) = line.strip_prefix("VmRSS:") {
                    if let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                    {
                        return kb / 1024.0;
                    }
                }
            }
        }
        0.0
    }
    #[cfg(target_os = "macos")]
    {
        let pid = std::process::id().to_string();
        if let Ok(out) = Command::new("ps")
            .args(["-o", "rss=", "-p", &pid])
            .output()
        {
            if let Ok(kb) = String::from_utf8_lossy(&out.stdout).trim().parse::<f64>() {
                return kb / 1024.0;
            }
        }
        0.0
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        0.0
    }
}

fn verify_recorded_media(ffmpeg: &std::path::Path, rec_path: &std::path::Path) -> Result<bool> {
    if let Some(ffprobe) = find_ffprobe(Some(ffmpeg)) {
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
            .arg(rec_path);
        hide_console_window(&mut probe_cmd);
        let out = probe_cmd.output()?;
        let txt = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        return Ok(out.status.success()
            && (txt.contains("h264") || txt.contains("hevc"))
            && txt.contains("aac"));
    }

    // Fallback when ffprobe is stripped from slim Opsi A release bundles: verify decode with ffmpeg itself.
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-v", "info", "-i"])
        .arg(rec_path)
        .args(["-t", "2", "-f", "null", "-"]);
    hide_console_window(&mut cmd);
    let out = cmd.output()?;
    let txt = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
    Ok(out.status.success()
        && (txt.contains("h264") || txt.contains("hevc"))
        && txt.contains("aac"))
}

fn parse_cli() -> (u64, u64, Option<PathBuf>, Option<PathBuf>) {
    let args: Vec<String> = std::env::args().collect();
    let mut duration_secs = 30u64;
    let mut fault_interval_secs = 10u64;
    let mut report_json = None;
    let mut report_csv = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--seconds" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    duration_secs = v.max(3);
                    i += 1;
                }
            }
            "--minutes" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    duration_secs = (v * 60).max(3);
                    i += 1;
                }
            }
            "--hours" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    duration_secs = (v * 3600).max(3);
                    i += 1;
                }
            }
            "--fault-interval-secs" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                    fault_interval_secs = v;
                    i += 1;
                }
            }
            "--report-json" => {
                if let Some(v) = args.get(i + 1) {
                    report_json = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            "--report-csv" => {
                if let Some(v) = args.get(i + 1) {
                    report_csv = Some(PathBuf::from(v));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    (duration_secs, fault_interval_secs, report_json, report_csv)
}

fn main() -> Result<()> {
    let (duration_secs, fault_interval_secs, report_json, report_csv) = parse_cli();
    println!(
        "Starting KansoCast Automated Endurance Soak Harness ({duration_secs}s, fault drop every {fault_interval_secs}s)..."
    );

    let ffmpeg = find_ffmpeg().ok_or_else(|| anyhow!("FFmpeg binary not found"))?;
    let mut gpu = GpuCompositor::new()?;
    let temp_dir =
        std::env::temp_dir().join(format!("kanso_endurance_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&temp_dir)?;

    let stop_flag = Arc::new(AtomicBool::new(false));
    let l1 = TcpListener::bind("127.0.0.1:0")?;
    let l2 = TcpListener::bind("127.0.0.1:0")?;
    let p1 = l1.local_addr()?.port();
    let p2 = l2.local_addr()?.port();
    let drops_injected = Arc::new(AtomicU64::new(0));

    // Endpoint 1 optionally simulates periodic ISP/ingest socket drop every `fault_interval_secs`.
    let ts1 = temp_dir.join("soak_stream1.ts");
    let sf1 = stop_flag.clone();
    let di1 = drops_injected.clone();
    let h1 = thread::spawn(move || {
        l1.set_nonblocking(true).ok();
        let mut f = File::create(&ts1).unwrap();
        while !sf1.load(Ordering::Relaxed) {
            match l1.accept() {
                Ok((mut s, _)) => {
                    s.set_nonblocking(false).ok();
                    s.set_read_timeout(Some(Duration::from_millis(250))).ok();
                    let conn_start = Instant::now();
                    let mut buf = [0u8; 16384];
                    while !sf1.load(Ordering::Relaxed) {
                        if fault_interval_secs > 0
                            && conn_start.elapsed() >= Duration::from_secs(fault_interval_secs)
                        {
                            di1.fetch_add(1, Ordering::Relaxed);
                            break; // Force disconnect so StreamSupervisor proves auto-reconnect.
                        }
                        match s.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                let _ = f.write_all(&buf[..n]);
                            }
                            Err(_) => continue,
                        }
                    }
                }
                Err(_) => thread::sleep(Duration::from_millis(30)),
            }
        }
    });

    let ts2 = temp_dir.join("soak_stream2.ts");
    let sf2 = stop_flag.clone();
    let di2 = drops_injected.clone();
    let h2 = thread::spawn(move || {
        l2.set_nonblocking(true).ok();
        let mut f = File::create(&ts2).unwrap();
        while !sf2.load(Ordering::Relaxed) {
            match l2.accept() {
                Ok((mut s, _)) => {
                    s.set_nonblocking(false).ok();
                    s.set_read_timeout(Some(Duration::from_millis(250))).ok();
                    let conn_start = Instant::now();
                    let mut buf = [0u8; 16384];
                    while !sf2.load(Ordering::Relaxed) {
                        if fault_interval_secs > 0
                            && conn_start.elapsed() >= Duration::from_secs(fault_interval_secs)
                        {
                            di2.fetch_add(1, Ordering::Relaxed);
                            break;
                        }
                        match s.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                let _ = f.write_all(&buf[..n]);
                            }
                            Err(_) => continue,
                        }
                    }
                }
                Err(_) => thread::sleep(Duration::from_millis(30)),
            }
        }
    });

    let w = 1280u32;
    let h = 720u32;
    let encoders = probe_encoders(&ffmpeg);
    let auto_cfg = auto_optimize(None, &encoders, temp_dir.to_string_lossy().into_owned());
    println!("Selected verified soak encoder: {:?}", auto_cfg.encoder);
    let rec_cfg = RecordingConfig {
        output_dir: temp_dir.to_string_lossy().into_owned(),
        container: OutputContainer::Mkv,
        encoder: auto_cfg.encoder,
        width: w,
        height: h,
        fps: 30,
        video_bitrate_kbps: 3000,
        audio_bitrate_kbps: 128,
        audio_tracks: vec![0],
        canvas_mode: CanvasPreset::Landscape720p,
        ..Default::default()
    };

    let (recorder, rec_aud) =
        FfmpegRecorder::start_with_format(&ffmpeg, &rec_cfg, Some("endurance"), InputPixelFormat::Nv12)?;
    let rec_path = recorder.output_path().to_path_buf();

    let (replay, rep_aud) =
        ReplayBufferSession::start(&ffmpeg, &rec_cfg, 10, InputPixelFormat::Nv12)?;

    let stream_cfg = StreamConfig {
        targets: vec![
            StreamTarget {
                id: "t1".into(),
                name: "Primary Fault-Test".into(),
                platform: "Custom".into(),
                protocol: StreamProtocol::Srt,
                ingest_url: format!("tcp://127.0.0.1:{p1}"),
                stream_key: String::new(),
                enabled: true,
                canvas_target: StreamCanvasTarget::Primary16x9,
                video_bitrate_kbps: Some(2500),
            },
            StreamTarget {
                id: "t2".into(),
                name: "Backup Steady".into(),
                platform: "Custom".into(),
                protocol: StreamProtocol::Srt,
                ingest_url: format!("tcp://127.0.0.1:{p2}"),
                stream_key: String::new(),
                enabled: true,
                canvas_target: StreamCanvasTarget::Primary16x9,
                video_bitrate_kbps: Some(2500),
            },
        ],
        auto_reconnect: true,
        dynamic_bitrate: true,
        ..Default::default()
    };
    let supervisor = StreamSupervisor::start(&ffmpeg, &rec_cfg, &stream_cfg, InputPixelFormat::Nv12)?;
    let stream_sinks = supervisor.audio_sinks();

    let mut layer = vec![0u8; 320 * 180 * 4];
    for (idx, px) in layer.chunks_exact_mut(4).enumerate() {
        px[0] = ((idx * 3) % 255) as u8;
        px[1] = 180;
        px[2] = 240;
        px[3] = 255;
    }
    let t_full = LayerTransform::full_canvas();
    let f_plain = LayerFilter::default();

    let initial_rss_mb = current_rss_mb();
    let mut peak_rss_mb = initial_rss_mb;
    let mut gpu_times_ms = Vec::new();
    let mut samples = Vec::new();
    let sample_every = Duration::from_secs(if duration_secs >= 1800 { 60 } else { 2 });

    let started = Instant::now();
    let mut last_sample = Instant::now();
    let mut next_tick = Instant::now();
    let mut frame_idx = 0u64;
    let mut sample_idx = 0usize;
    let mut replay_saved_path: Option<PathBuf> = None;

    while started.elapsed() < Duration::from_secs(duration_secs) {
        frame_idx += 1;
        layer[0] = (frame_idx % 250) as u8;

        let gpu_start = Instant::now();
        let (nv12, _) = gpu.render_layers_nv12(
            w,
            h,
            &[GpuLayerInput {
                id: "soak_layer",
                rgba: &layer,
                src_w: 320,
                src_h: 180,
                seq: frame_idx,
                transform: &t_full,
                filter: &f_plain,
            }],
            false,
        )?;
        let g_ms = gpu_start.elapsed().as_secs_f64() * 1000.0;
        gpu_times_ms.push(g_ms);

        recorder.push_video_frame(nv12.clone());
        replay.push_video_frame(nv12.clone());
        supervisor.push_video_frame(false, nv12);

        let chunks = if frame_idx % 3 == 0 { 4 } else { 3 };
        for _ in 0..chunks {
            let mut pcm = Vec::with_capacity(960 * 4);
            for _ in 0..480 {
                let t = sample_idx as f32 / 48_000.0;
                let s = 0.15 * (TAU * 440.0 * t).sin();
                pcm.extend_from_slice(&s.to_le_bytes());
                pcm.extend_from_slice(&s.to_le_bytes());
                sample_idx += 1;
            }
            let _ = rec_aud.try_send(pcm.clone());
            let _ = rep_aud.try_send(pcm.clone());
            for sx in &stream_sinks {
                let _ = sx.try_send(pcm.clone());
            }
        }

        if replay_saved_path.is_none() && started.elapsed() >= Duration::from_secs(duration_secs / 2) {
            if let Ok(p) = replay.save_replay(&ffmpeg, &temp_dir, OutputContainer::Mkv) {
                replay_saved_path = Some(p);
            }
        }

        if last_sample.elapsed() >= sample_every {
            last_sample = Instant::now();
            let rss = current_rss_mb();
            peak_rss_mb = peak_rss_mb.max(rss);
            let s_stats = supervisor.stats();
            let recent_avg = gpu_times_ms.iter().rev().take(60).sum::<f64>()
                / gpu_times_ms.len().min(60).max(1) as f64;
            let rec_stats = recorder.stats(frame_idx, 30.0);
            let reconnects: u64 = s_stats
                .target_statuses
                .iter()
                .map(|t| u64::from(t.reconnect_attempts))
                .sum();
            let smp = SoakSample {
                elapsed_secs: started.elapsed().as_secs_f64(),
                rss_mb: rss,
                gpu_nv12_avg_ms: recent_avg,
                frames_recorded: rec_stats.frames_encoded,
                stream_sent: s_stats.frames_sent,
                stream_dropped: s_stats.frames_dropped,
                reconnect_attempts: reconnects,
            };
            println!(
                "[{:.1}s] RSS={:.1}MB | GPU={:.2}ms | Enc={}f | Reconnects={}",
                smp.elapsed_secs, smp.rss_mb, smp.gpu_nv12_avg_ms, smp.frames_recorded, smp.reconnect_attempts
            );
            samples.push(smp);
        }

        next_tick += Duration::from_nanos(1_000_000_000 / 30);
        let now = Instant::now();
        if next_tick > now {
            thread::sleep(next_tick - now);
        } else {
            next_tick = now;
        }
    }

    let final_s_stats = supervisor.stats();
    let reconnect_total: u64 = final_s_stats
        .target_statuses
        .iter()
        .map(|t| u64::from(t.reconnect_attempts))
        .sum();
    drop(rec_aud);
    drop(rep_aud);
    drop(stream_sinks);
    supervisor.stop();
    replay.stop();
    let final_rec = recorder.stop(frame_idx)?;
    stop_flag.store(true, Ordering::SeqCst);
    let _ = h1.join();
    let _ = h2.join();

    let ffprobe_valid = verify_recorded_media(&ffmpeg, &rec_path)?;

    gpu_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg_ms = gpu_times_ms.iter().sum::<f64>() / gpu_times_ms.len().max(1) as f64;
    let p95_ms = gpu_times_ms[((gpu_times_ms.len() as f64 * 0.95) as usize).min(gpu_times_ms.len().saturating_sub(1))];
    let max_ms = gpu_times_ms.last().copied().unwrap_or(0.0);
    let final_rss_mb = current_rss_mb();
    let replay_clip_bytes = replay_saved_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0);

    let report = SoakReport {
        duration_secs: started.elapsed().as_secs_f64(),
        frames_generated: frame_idx,
        frames_encoded: final_rec.frames_encoded,
        initial_rss_mb,
        peak_rss_mb,
        final_rss_mb,
        rss_growth_mb: (final_rss_mb - initial_rss_mb).max(0.0),
        gpu_nv12_avg_ms: avg_ms,
        gpu_nv12_p95_ms: p95_ms,
        gpu_nv12_max_ms: max_ms,
        drops_injected: drops_injected.load(Ordering::Relaxed),
        stream_reconnect_attempts: reconnect_total,
        replay_clip_bytes,
        recorded_bytes: final_rec.output_bytes,
        ffprobe_valid,
        samples: samples.clone(),
    };

    if let Some(ref jp) = report_json {
        if let Some(parent) = jp.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(jp, serde_json::to_string_pretty(&report)?)?;
    }
    if let Some(ref cp) = report_csv {
        if let Some(parent) = cp.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut csv = String::from("elapsed_secs,rss_mb,gpu_nv12_avg_ms,frames_recorded,stream_sent,stream_dropped,reconnect_attempts\n");
        for s in &samples {
            csv.push_str(&format!(
                "{:.2},{:.2},{:.3},{},{},{},{}\n",
                s.elapsed_secs,
                s.rss_mb,
                s.gpu_nv12_avg_ms,
                s.frames_recorded,
                s.stream_sent,
                s.stream_dropped,
                s.reconnect_attempts
            ));
        }
        fs::write(cp, csv)?;
    }

    let _ = fs::remove_dir_all(&temp_dir);

    println!(
        "SOAK COMPLETE: {}f encoded | RSS {:.1}->{:.1} MB (+{:.1} MB) | GPU avg {:.2} ms (p95 {:.2} ms) | ffprobe_valid={}",
        report.frames_encoded,
        report.initial_rss_mb,
        report.final_rss_mb,
        report.rss_growth_mb,
        report.gpu_nv12_avg_ms,
        report.gpu_nv12_p95_ms,
        report.ffprobe_valid
    );

    if report.frames_encoded == 0 || !report.ffprobe_valid || report.rss_growth_mb > 350.0 {
        anyhow::bail!("Endurance soak quality gate failed");
    }
    Ok(())
}
