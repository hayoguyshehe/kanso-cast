#[cfg(windows)]
use std::collections::HashSet;
#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
#[cfg(windows)]
use std::sync::mpsc;
#[cfg(windows)]
use std::thread::{self, JoinHandle};
#[cfg(windows)]
use std::time::Duration;

use anyhow::{anyhow, Result};
use core_types::AudioProcessInfo;
#[cfg(windows)]
use tracing::{info, warn};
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
#[cfg(windows)]
use crate::{
    normalize_to_stereo_48k, take_channel_producer, TARGET_CHANNELS, TARGET_SAMPLE_RATE,
};
#[cfg(windows)]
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

#[cfg(not(windows))]
pub fn list_audio_processes() -> Vec<AudioProcessInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub struct ProcessLoopbackHandle;

#[cfg(not(windows))]
impl ProcessLoopbackHandle {
    pub(crate) fn start(
        _pid: u32,
        _process_name: String,
        _channel_id: String,
        _shared: Arc<AudioShared>,
    ) -> Result<Self> {
        Err(anyhow!(
            "Per-app audio loopback on macOS/Linux lands in Cross-Platform Phase 2 (ScreenCaptureKit / PipeWire)"
        ))
    }

    pub fn stop(self) {}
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
