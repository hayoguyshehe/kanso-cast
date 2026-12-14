#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::mpsc;
#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use std::thread::{self, JoinHandle};
#[cfg(windows)]
use std::time::Duration;

use anyhow::Result;
#[cfg(windows)]
use anyhow::anyhow;
use core_types::WebcamDeviceInfo;
#[cfg(windows)]
use nokhwa::pixel_format::RgbAFormat;
#[cfg(windows)]
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
};
#[cfg(windows)]
use nokhwa::Camera;
#[cfg(windows)]
use tracing::{info, warn};

#[cfg(windows)]
use crate::CapturedFrame;
use crate::LatestFrameSlot;

/// Enumerates connected webcams / video capture devices using Windows Media Foundation.
#[cfg(windows)]
pub fn list_webcams() -> Vec<WebcamDeviceInfo> {
    match nokhwa::query(ApiBackend::MediaFoundation) {
        Ok(infos) => infos
            .into_iter()
            .enumerate()
            .map(|(fallback_idx, cam)| {
                let idx = cam
                    .index()
                    .as_index()
                    .map(|v| v as usize)
                    .unwrap_or(fallback_idx);
                WebcamDeviceInfo {
                    index: idx,
                    name: cam.human_name(),
                    description: cam.description().to_string(),
                }
            })
            .collect(),
        Err(err) => {
            warn!("Webcam enumeration via MediaFoundation failed: {err}");
            Vec::new()
        }
    }
}

/// Active Media Foundation webcam capture session writing RGBA8 frames into `LatestFrameSlot`.
#[cfg(windows)]
pub struct WebcamSession {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    slot: LatestFrameSlot,
}

#[cfg(windows)]
impl WebcamSession {
    pub fn start(device_index: usize, slot: LatestFrameSlot) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let slot_clone = slot.clone();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<String>>(1);

        let thread = thread::Builder::new()
            .name(format!("kanso-webcam-{device_index}"))
            .spawn(move || {
                let mut camera = match open_camera_with_fallback(device_index) {
                    Ok(cam) => cam,
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };

                if let Err(err) = camera.open_stream() {
                    let _ = init_tx.send(Err(anyhow!("Failed to open webcam stream: {err}")));
                    return;
                }

                let name = camera.info().human_name();
                let res = camera.resolution();
                info!(
                    "Webcam capture active: {} ({}x{})",
                    name, res.width_x, res.height_y
                );
                let _ = init_tx.send(Ok(name));

                while !stop_flag.load(Ordering::Relaxed) {
                    match camera.frame() {
                        Ok(frame) => match frame.decode_image::<RgbAFormat>() {
                            Ok(img) => {
                                let w = img.width();
                                let h = img.height();
                                slot_clone.store(CapturedFrame {
                                    width: w,
                                    height: h,
                                    rgba: img.into_raw(),
                                    seq: 0,
                                });
                            }
                            Err(err) => {
                                warn!("Webcam RGBA decode warning: {err}");
                            }
                        },
                        Err(err) => {
                            warn!("Webcam frame read warning: {err}");
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                }

                let _ = camera.stop_stream();
                slot_clone.clear();
            })?;

        match init_rx.recv() {
            Ok(Ok(_name)) => Ok(Self { stop, thread: Some(thread), slot }),
            Ok(Err(err)) => {
                stop.store(true, Ordering::SeqCst);
                let _ = thread.join();
                Err(err)
            }
            Err(_) => {
                stop.store(true, Ordering::SeqCst);
                let _ = thread.join();
                Err(anyhow!("Webcam worker thread terminated before startup"))
            }
        }
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.slot.clear();
    }
}

#[cfg(windows)]
impl Drop for WebcamSession {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(windows)]
fn open_camera_with_fallback(device_index: usize) -> Result<Camera> {
    let idx = CameraIndex::Index(device_index as u32);
    let requests = [
        RequestedFormat::new::<RgbAFormat>(RequestedFormatType::Closest(
            CameraFormat::new_from(1280, 720, FrameFormat::MJPEG, 30),
        )),
        RequestedFormat::new::<RgbAFormat>(RequestedFormatType::AbsoluteHighestFrameRate),
        RequestedFormat::new::<RgbAFormat>(RequestedFormatType::None),
    ];

    let mut last_err = String::new();
    for req in requests {
        match Camera::with_backend(idx.clone(), req, ApiBackend::MediaFoundation) {
            Ok(cam) => return Ok(cam),
            Err(err) => last_err = err.to_string(),
        }
    }

    Err(anyhow!(
        "Could not initialize MediaFoundation webcam #{device_index}: {last_err}"
    ))
}

#[cfg(not(windows))]
pub fn list_webcams() -> Vec<WebcamDeviceInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub struct WebcamSession {
    slot: LatestFrameSlot,
}

#[cfg(not(windows))]
impl WebcamSession {
    pub fn start(_device_index: usize, _slot: LatestFrameSlot) -> Result<Self> {
        Err(anyhow::anyhow!(
            "Webcam capture on macOS/Linux lands in Cross-Platform Phase 2 (AVFoundation / V4L2)"
        ))
    }

    pub fn stop(self) {
        self.slot.clear();
    }
}
