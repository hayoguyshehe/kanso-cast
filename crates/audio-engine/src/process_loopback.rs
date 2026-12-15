#[cfg(any(windows, target_os = "macos"))]
use std::collections::HashSet;
#[cfg(windows)]
use std::mem::size_of;
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::sync::mpsc;
#[cfg(target_os = "macos")]
use std::sync::Once;
#[cfg(windows)]
use std::thread::{self, JoinHandle};
#[cfg(windows)]
use std::time::Duration;

use anyhow::{anyhow, Result};
use core_types::AudioProcessInfo;
#[cfg(target_os = "macos")]
use parking_lot::Mutex;
#[cfg(any(windows, target_os = "macos"))]
use tracing::{info, warn};
#[cfg(target_os = "macos")]
use screencapturekit::cm::{CMSampleBufferExt, CMTime};
#[cfg(target_os = "macos")]
use screencapturekit::prelude::*;
#[cfg(windows)]
use windows::Win32::Foundation::CloseHandle;
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IAgileObject, IAgileObject_Impl, COINIT_MULTITHREADED,
};
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows::Win32::System::Variant::VT_BLOB;
#[cfg(windows)]
use windows_core::{implement, Interface, IUnknown, HRESULT, PROPVARIANT};

use crate::AudioShared;
#[cfg(target_os = "macos")]
use crate::mark_channel_status;
#[cfg(windows)]
use crate::normalize_to_stereo_48k;
#[cfg(any(windows, target_os = "macos"))]
use crate::{take_channel_producer, TARGET_CHANNELS, TARGET_SAMPLE_RATE};
#[cfg(target_os = "macos")]
use ringbuf::HeapProd;
#[cfg(any(windows, target_os = "macos"))]
use ringbuf::traits::Producer;

#[cfg(windows)]
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

#[cfg(windows)]
#[repr(C)]
struct PropVariantBlob {
    vt: u16,
    w_reserved1: u16,
    w_reserved2: u16,
    w_reserved3: u16,
    cb_size: u32,
    _pad: u32,
    p_blob_data: *mut u8,
}

#[cfg(windows)]
const _: () = assert!(size_of::<PropVariantBlob>() == size_of::<PROPVARIANT>());

#[cfg(windows)]
#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationHandler {
    tx: mpsc::SyncSender<()>,
}

#[cfg(windows)]
impl IAgileObject_Impl for ActivationHandler_Impl {}

#[cfg(windows)]
impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        _activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows_core::Result<()> {
        let _ = self.tx.send(());
        Ok(())
    }
}

/// Enumerates running Windows processes suitable for Per-Application WASAPI Loopback capture.
#[cfg(windows)]
pub fn list_audio_processes() -> Vec<AudioProcessInfo> {
    let mut list = Vec::new();
    let mut seen_names = HashSet::new();

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return list;
        };

        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if pid > 4
                    && !name.is_empty()
                    && !name.eq_ignore_ascii_case("svchost.exe")
                    && !name.eq_ignore_ascii_case("conhost.exe")
                    && seen_names.insert((pid, name.clone()))
                {
                    list.push(AudioProcessInfo { pid, name });
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// Owns a background WASAPI Per-Application Process Loopback thread (Windows 10 2004+ / Win11).
#[cfg(windows)]
pub struct ProcessLoopbackHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(windows)]
impl ProcessLoopbackHandle {
    pub(crate) fn start(
        pid: u32,
        process_name: String,
        channel_id: String,
        shared: Arc<AudioShared>,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();

        let thread = thread::Builder::new()
            .name(format!("kanso-proc-audio-{pid}"))
            .spawn(move || {
                if let Err(err) =
                    run_process_loopback(pid, &process_name, &channel_id, shared.clone(), stop_clone)
                {
                    warn!(
                        "Per-app audio loopback for {} (PID {pid}) stopped: {err}",
                        process_name
                    );
                    crate::mark_channel_status(
                        &shared,
                        &channel_id,
                        &format!("{process_name} (Unavailable)"),
                        false,
                    );
                }
            })?;

        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessLoopbackHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(windows)]
fn run_process_loopback(
    pid: u32,
    process_name: &str,
    channel_id: &str,
    shared: Arc<AudioShared>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let com_init = hr.is_ok();

        let res = run_process_loopback_inner(pid, process_name, channel_id, shared, stop);

        if com_init {
            CoUninitialize();
        }
        res
    }
}

#[cfg(windows)]
unsafe fn run_process_loopback_inner(
    pid: u32,
    process_name: &str,
    channel_id: &str,
    shared: Arc<AudioShared>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };

    let blob = PropVariantBlob {
        vt: VT_BLOB.0,
        w_reserved1: 0,
        w_reserved2: 0,
        w_reserved3: 0,
        cb_size: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        _pad: 0,
        p_blob_data: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast::<u8>(),
    };

    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler { tx }.into();

    let op = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some((&blob as *const PropVariantBlob).cast::<PROPVARIANT>()),
        &handler,
    )?;

    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| anyhow!("Timed out waiting for WASAPI process loopback activation"))?;

    let mut activate_hr = HRESULT(0);
    let mut unknown: Option<IUnknown> = None;
    op.GetActivateResult(&mut activate_hr, &mut unknown)?;
    activate_hr.ok()?;

    let client: IAudioClient = unknown
        .ok_or_else(|| anyhow!("ActivateAudioInterfaceAsync returned null interface"))?
        .cast()?;

    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: TARGET_CHANNELS as u16,
        nSamplesPerSec: TARGET_SAMPLE_RATE,
        wBitsPerSample: 32,
        nBlockAlign: (TARGET_CHANNELS as u16) * 4,
        nAvgBytesPerSec: TARGET_SAMPLE_RATE * (TARGET_CHANNELS as u32) * 4,
        cbSize: 0,
    };

    client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        2_000_000, // 200 ms buffer
        0,
        &format,
        None,
    )?;

    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    crate::mark_channel_status(&shared, channel_id, &format!("{process_name} (PID {pid})"), true);
    info!("WASAPI Per-App Loopback active: {process_name} (PID {pid})");

    let mut scratch = Vec::<f32>::with_capacity(4096);
    let mut normalized = Vec::<f32>::with_capacity(4096);
    let mut ring_prod = take_channel_producer(&shared, channel_id)
        .ok_or_else(|| anyhow!("Missing ring producer for process channel '{channel_id}'"))?;

    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(8));
        loop {
            let packet_len = capture.GetNextPacketSize().unwrap_or(0);
            if packet_len == 0 {
                break;
            }
            let mut data_ptr = std::ptr::null_mut::<u8>();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            if capture
                .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                .is_err()
            {
                break;
            }

            if num_frames > 0 && !data_ptr.is_null() {
                let sample_count = (num_frames as usize) * TARGET_CHANNELS;
                scratch.clear();
                if (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 {
                    scratch.resize(sample_count, 0.0);
                } else {
                    let f32_slice =
                        std::slice::from_raw_parts(data_ptr.cast::<f32>(), sample_count);
                    scratch.extend_from_slice(f32_slice);
                }
                normalize_to_stereo_48k(&scratch, TARGET_CHANNELS, TARGET_SAMPLE_RATE, &mut normalized);
                if !normalized.is_empty() {
                    let _ = ring_prod.push_slice(&normalized);
                }
            }

            let _ = capture.ReleaseBuffer(num_frames);
        }
    }

    let _ = client.Stop();
    Ok(())
}

/// Normalizes ScreenCaptureKit planar or interleaved `f32le` audio buffers into interleaved stereo `f32`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn mix_sck_buffers_to_stereo_f32(buffers: &[(&[u8], u32)], out: &mut Vec<f32>) {
    out.clear();
    if buffers.len() >= 2 {
        let left = buffers[0].0;
        let right = buffers[1].0;
        let frames = left.len().min(right.len()) / 4;
        out.reserve(frames * 2);
        for (lc, rc) in left.chunks_exact(4).zip(right.chunks_exact(4)).take(frames) {
            out.push(f32::from_le_bytes([lc[0], lc[1], lc[2], lc[3]]));
            out.push(f32::from_le_bytes([rc[0], rc[1], rc[2], rc[3]]));
        }
        return;
    }

    if let Some(&(bytes, channels)) = buffers.first() {
        let ch = (channels as usize).max(1);
        if ch == 1 {
            let samples = bytes.len() / 4;
            out.reserve(samples * 2);
            for c in bytes.chunks_exact(4) {
                let s = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                out.push(s);
                out.push(s);
            }
        } else if ch == 2 {
            let samples = bytes.len() / 4;
            out.reserve(samples);
            for c in bytes.chunks_exact(4) {
                out.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
        } else {
            let frame_bytes = ch * 4;
            let frames = bytes.len() / frame_bytes;
            out.reserve(frames * 2);
            for frame in bytes.chunks_exact(frame_bytes) {
                let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
                out.push(l);
                out.push(r);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn init_core_graphics_once() {
    static CG_INIT: Once = Once::new();
    CG_INIT.call_once(|| {
        extern "C" {
            fn sc_initialize_core_graphics();
        }
        unsafe { sc_initialize_core_graphics() };
    });
}

#[cfg(target_os = "macos")]
struct SckAudioHandler {
    producer: Mutex<HeapProd<f32>>,
    scratch: Mutex<Vec<f32>>,
}

#[cfg(target_os = "macos")]
impl SCStreamOutputTrait for SckAudioHandler {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, output_type: SCStreamOutputType) {
        if !matches!(output_type, SCStreamOutputType::Audio) {
            return;
        }
        let Ok(audio_list) = sample.audio_buffer_list() else {
            return;
        };
        let mut slices: Vec<(&[u8], u32)> = Vec::with_capacity(audio_list.num_buffers().min(2));
        for buf in audio_list.iter().take(2) {
            let data = buf.data();
            if !data.is_empty() {
                slices.push((data, buf.number_channels));
            }
        }
        if slices.is_empty() {
            return;
        }
        let mut scratch = self.scratch.lock();
        mix_sck_buffers_to_stereo_f32(&slices, &mut scratch);
        if !scratch.is_empty() {
            let _ = self.producer.lock().push_slice(&scratch);
        }
    }
}

/// Captures macOS system-wide desktop audio without third-party virtual audio drivers via ScreenCaptureKit.
#[cfg(target_os = "macos")]
pub(crate) fn start_macos_desktop_audio_stream(shared: Arc<AudioShared>) -> Result<(SCStream, String)> {
    init_core_graphics_once();
    let content = SCShareableContent::get().map_err(|e| {
        anyhow!(
            "ScreenCaptureKit audio unavailable (grant Screen Recording permission in System Settings): {e}"
        )
    })?;
    let displays = content.displays();
    let display = displays
        .first()
        .ok_or_else(|| anyhow!("No display found for ScreenCaptureKit desktop audio"))?;
    let filter = SCContentFilter::create()
        .with_display(display)
        .with_excluding_windows(&[])
        .build()
        .map_err(|e| anyhow!("SCContentFilter desktop audio error: {e}"))?;

    let config = SCStreamConfiguration::new()
        .with_width(2)
        .with_height(2)
        .with_captures_audio(true)
        .with_sample_rate(TARGET_SAMPLE_RATE as i32)
        .with_channel_count(TARGET_CHANNELS as i32)
        .with_excludes_current_process_audio(true)
        .with_minimum_frame_interval(&CMTime::new(1, 1));

    let ring_prod = take_channel_producer(&shared, "desktop")
        .ok_or_else(|| anyhow!("Missing desktop audio ring producer"))?;

    let mut stream = SCStream::new(&filter, &config)
        .map_err(|e| anyhow!("SCStream::new desktop audio failed: {e}"))?;
    stream
        .add_output_handler(
            SckAudioHandler {
                producer: Mutex::new(ring_prod),
                scratch: Mutex::new(Vec::with_capacity(2048)),
            },
            SCStreamOutputType::Audio,
        )
        .map_err(|e| anyhow!("SCStream add_output_handler desktop audio failed: {e}"))?;
    stream
        .start_capture()
        .map_err(|e| anyhow!("SCStream start_capture desktop audio failed: {e}"))?;

    let label = format!(
        "ScreenCaptureKit Audio ({}x{})",
        display.width(),
        display.height()
    );
    Ok((stream, label))
}

#[cfg(target_os = "macos")]
pub fn list_audio_processes() -> Vec<AudioProcessInfo> {
    init_core_graphics_once();
    let mut list = Vec::new();
    let mut seen_names = HashSet::new();

    match SCShareableContent::get() {
        Ok(content) => {
            if let Some(snapshot) = content.snapshot() {
                for app in snapshot.applications {
                    if app.process_id <= 0 {
                        continue;
                    }
                    let name = app.application_name.trim().to_string();
                    if name.is_empty() {
                        continue;
                    }
                    let key = name.to_ascii_lowercase();
                    if seen_names.insert(key) {
                        list.push(AudioProcessInfo {
                            pid: app.process_id as u32,
                            name,
                        });
                    }
                }
            }
        }
        Err(err) => {
            warn!("ScreenCaptureKit application enumeration unavailable ({err}); falling back to ps");
            if let Ok(out) = Command::new("ps").args(["-axo", "pid=,comm="]).output() {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    for line in stdout.lines() {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let mut parts = trimmed.splitn(2, char::is_whitespace);
                        let Some(pid_str) = parts.next() else {
                            continue;
                        };
                        let Some(comm) = parts.next() else {
                            continue;
                        };
                        let Ok(pid) = pid_str.trim().parse::<u32>() else {
                            continue;
                        };
                        if pid == 0 {
                            continue;
                        }
                        let base = std::path::Path::new(comm.trim())
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if base.is_empty() {
                            continue;
                        }
                        let key = base.to_ascii_lowercase();
                        if seen_names.insert(key) {
                            list.push(AudioProcessInfo { pid, name: base });
                        }
                    }
                }
            }
        }
    }

    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// Owns a background macOS ScreenCaptureKit Per-Application audio capture stream.
#[cfg(target_os = "macos")]
pub struct ProcessLoopbackHandle {
    stream: Option<SCStream>,
}

#[cfg(target_os = "macos")]
impl ProcessLoopbackHandle {
    pub(crate) fn start(
        pid: u32,
        process_name: String,
        channel_id: String,
        shared: Arc<AudioShared>,
    ) -> Result<Self> {
        init_core_graphics_once();
        let content = SCShareableContent::get().map_err(|e| {
            anyhow!(
                "ScreenCaptureKit per-app audio unavailable (grant Screen Recording permission): {e}"
            )
        })?;
        let displays = content.displays();
        let display = displays
            .first()
            .ok_or_else(|| anyhow!("No display available for ScreenCaptureKit app audio"))?;
        let apps = content.applications();
        let app = apps
            .iter()
            .find(|a| a.process_id() == pid as i32)
            .ok_or_else(|| anyhow!("Application '{process_name}' (PID {pid}) not found in ScreenCaptureKit"))?;

        let filter = SCContentFilter::create()
            .with_display(display)
            .with_including_applications(&[app], &[])
            .build()
            .map_err(|e| anyhow!("SCContentFilter app audio error: {e}"))?;

        let config = SCStreamConfiguration::new()
            .with_width(2)
            .with_height(2)
            .with_captures_audio(true)
            .with_sample_rate(TARGET_SAMPLE_RATE as i32)
            .with_channel_count(TARGET_CHANNELS as i32)
            .with_minimum_frame_interval(&CMTime::new(1, 1));

        let ring_prod = take_channel_producer(&shared, &channel_id)
            .ok_or_else(|| anyhow!("Missing ring producer for process channel '{channel_id}'"))?;

        let mut stream = SCStream::new(&filter, &config)
            .map_err(|e| anyhow!("SCStream::new app audio failed: {e}"))?;
        stream
            .add_output_handler(
                SckAudioHandler {
                    producer: Mutex::new(ring_prod),
                    scratch: Mutex::new(Vec::with_capacity(2048)),
                },
                SCStreamOutputType::Audio,
            )
            .map_err(|e| anyhow!("SCStream add_output_handler app audio failed: {e}"))?;
        stream
            .start_capture()
            .map_err(|e| anyhow!("SCStream start_capture app audio failed: {e}"))?;

        mark_channel_status(&shared, &channel_id, &format!("{process_name} (PID {pid})"), true);
        info!("ScreenCaptureKit Per-App Audio active: {process_name} (PID {pid})");
        Ok(Self {
            stream: Some(stream),
        })
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if let Some(stream) = self.stream.take() {
            if let Err(err) = stream.stop_capture() {
                warn!("Error stopping ScreenCaptureKit app audio stream: {err}");
            }
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for ProcessLoopbackHandle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn list_audio_processes() -> Vec<AudioProcessInfo> {
    Vec::new()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub struct ProcessLoopbackHandle;

#[cfg(not(any(windows, target_os = "macos")))]
impl ProcessLoopbackHandle {
    pub(crate) fn start(
        _pid: u32,
        _process_name: String,
        _channel_id: String,
        _shared: Arc<AudioShared>,
    ) -> Result<Self> {
        Err(anyhow!(
            "Per-app audio loopback on Linux lands in Cross-Platform Phase 4 (PipeWire)"
        ))
    }

    pub fn stop(self) {}
}

#[cfg(test)]
mod portable_tests {
    use super::*;

    #[test]
    fn mixes_planar_interleaved_and_mono_sck_buffers_to_stereo_f32() {
        let l: Vec<u8> = [0.25f32, -0.5f32]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let r: Vec<u8> = [0.75f32, -0.25f32]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut out = Vec::new();
        mix_sck_buffers_to_stereo_f32(&[(&l, 1), (&r, 1)], &mut out);
        assert_eq!(out, vec![0.25, 0.75, -0.5, -0.25]);

        let interleaved: Vec<u8> = [0.1f32, 0.2, 0.3, 0.4]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        mix_sck_buffers_to_stereo_f32(&[(&interleaved, 2)], &mut out);
        assert_eq!(out, vec![0.1, 0.2, 0.3, 0.4]);

        let mono: Vec<u8> = [0.6f32, -0.3]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        mix_sck_buffers_to_stereo_f32(&[(&mono, 1)], &mut out);
        assert_eq!(out, vec![0.6, 0.6, -0.3, -0.3]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn lists_macos_processes_without_panicking() {
        let procs = list_audio_processes();
        assert!(!procs.is_empty());
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn enumerates_windows_audio_processes() {
        let procs = list_audio_processes();
        assert!(!procs.is_empty(), "Expected active Windows processes in snapshot");
    }
}
