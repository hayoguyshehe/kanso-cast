pub mod media;
pub mod webcam;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use anyhow::Result;
#[cfg(any(windows, target_os = "macos"))]
use anyhow::anyhow;
use arc_swap::ArcSwapOption;
use core_types::CaptureTargetKind;
#[cfg(target_os = "macos")]
use screencapturekit::cm::{CMSampleBufferExt, CMTime};
#[cfg(target_os = "macos")]
use screencapturekit::cv::CVPixelBufferLockFlags;
#[cfg(target_os = "macos")]
use screencapturekit::prelude::*;
#[cfg(windows)]
use tracing::debug;
#[cfg(any(windows, target_os = "macos"))]
use tracing::{info, warn};
#[cfg(windows)]
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

#[cfg(windows)]
const IGNORED_WINDOW_TITLES: &[&str] = &[
    "Program Manager",
    "Default IME",
    "MSCTFIME UI",
    "Windows Input Experience",
];

/// Tightly packed RGBA8 frame produced by Windows Graphics Capture.
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
}

/// Thread-safe wait-free slot holding the most recent captured frame.
/// Decouples event-driven WGC callbacks from constant-frame-rate encoding.
#[derive(Clone, Default)]
pub struct LatestFrameSlot {
    latest: Arc<ArcSwapOption<CapturedFrame>>,
    frames_captured: Arc<AtomicU64>,
}

impl LatestFrameSlot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn store(&self, mut frame: CapturedFrame) {
        let seq = self.frames_captured.fetch_add(1, Ordering::Relaxed) + 1;
        frame.seq = seq;
        self.latest.store(Some(Arc::new(frame)));
    }

    pub fn latest(&self) -> Option<Arc<CapturedFrame>> {
        self.latest.load_full()
    }

    pub fn frames_captured(&self) -> u64 {
        self.frames_captured.load(Ordering::Relaxed)
    }

    pub fn clear(&self) {
        self.latest.store(None);
    }
}

/// Enumerates physical monitors and visible application windows suitable for WGC.
#[cfg(windows)]
pub fn list_capture_targets() -> Vec<CaptureTargetKind> {
    let mut targets = Vec::new();
    let primary_handle = Monitor::primary().ok().map(|m| m.as_raw_hmonitor());

    match Monitor::enumerate() {
        Ok(monitors) => {
            for (index, monitor) in monitors.into_iter().enumerate() {
                let is_primary = primary_handle
                    .map(|p| p == monitor.as_raw_hmonitor())
                    .unwrap_or(index == 0);
                let name = monitor
                    .name()
                    .or_else(|_| monitor.device_name())
                    .unwrap_or_else(|_| format!("Display {}", index + 1));
                let width = monitor.width().unwrap_or(1920);
                let height = monitor.height().unwrap_or(1080);

                targets.push(CaptureTargetKind::Monitor {
                    index,
                    name,
                    width,
                    height,
                    is_primary,
                });
            }
        }
        Err(err) => {
            warn!("Failed to enumerate monitors: {err}");
            if let Ok(primary) = Monitor::primary() {
                targets.push(CaptureTargetKind::Monitor {
                    index: 0,
                    name: primary
                        .name()
                        .unwrap_or_else(|_| "Primary Display".to_string()),
                    width: primary.width().unwrap_or(1920),
                    height: primary.height().unwrap_or(1080),
                    is_primary: true,
                });
            }
        }
    }

    match Window::enumerate() {
        Ok(windows) => {
            for window in windows {
                let Ok(title) = window.title() else {
                    continue;
                };
                let trimmed = title.trim();
                if trimmed.is_empty()
                    || IGNORED_WINDOW_TITLES
                        .iter()
                        .any(|ignored| trimmed.eq_ignore_ascii_case(ignored))
                {
                    continue;
                }
                if window.width().unwrap_or(0) <= 1 || window.height().unwrap_or(0) <= 1 {
                    continue;
                }
                targets.push(CaptureTargetKind::Window {
                    hwnd: window.as_raw_hwnd() as isize,
                    title: trimmed.to_string(),
                });
            }
        }
        Err(err) => {
            warn!("Failed to enumerate windows: {err}");
        }
    }

    targets
}

#[cfg(windows)]
struct HandlerFlags {
    slot: LatestFrameSlot,
}

#[cfg(windows)]
struct WgcHandler {
    slot: LatestFrameSlot,
    scratch: Vec<u8>,
}

#[cfg(windows)]
impl GraphicsCaptureApiHandler for WgcHandler {
    type Flags = HandlerFlags;
    type Error = anyhow::Error;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        debug!("WGC handler initialized");
        Ok(Self {
            slot: ctx.flags.slot,
            scratch: Vec::new(),
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let width = frame.width();
        let height = frame.height();
        if width == 0 || height == 0 {
            return Ok(());
        }

        let buffer = frame.buffer()?;
        let tightly_packed = buffer.as_nopadding_buffer(&mut self.scratch);
        let expected_len = (width as usize) * (height as usize) * 4;
        if tightly_packed.len() < expected_len {
            return Ok(());
        }

        self.slot.store(CapturedFrame {
            width,
            height,
            rgba: tightly_packed[..expected_len].to_vec(),
            seq: 0,
        });
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        info!("WGC capture item closed");
        self.slot.clear();
        Ok(())
    }
}

/// Active Windows Graphics Capture session handle.
#[cfg(windows)]
pub struct WgcSession {
    control: Option<CaptureControl<WgcHandler, anyhow::Error>>,
    slot: LatestFrameSlot,
}

#[cfg(windows)]
impl WgcSession {
    /// Starts free-threaded Windows Graphics Capture for a monitor or window target.
    pub fn start(
        target: &CaptureTargetKind,
        slot: LatestFrameSlot,
        capture_cursor: bool,
        draw_border: bool,
    ) -> Result<Self> {
        let cursor_settings = if capture_cursor {
            CursorCaptureSettings::WithCursor
        } else {
            CursorCaptureSettings::WithoutCursor
        };
        let border_settings = if draw_border {
            DrawBorderSettings::Default
        } else {
            DrawBorderSettings::WithoutBorder
        };

        slot.clear();

        let control = match target {
            CaptureTargetKind::Monitor { index, .. } => {
                let monitors = Monitor::enumerate()?;
                let monitor = monitors
                    .into_iter()
                    .nth(*index)
                    .or_else(|| Monitor::primary().ok())
                    .ok_or_else(|| anyhow!("No display monitor available for index {index}"))?;

                let settings = Settings::new(
                    monitor,
                    cursor_settings,
                    border_settings,
                    SecondaryWindowSettings::Default,
                    MinimumUpdateIntervalSettings::Default,
                    DirtyRegionSettings::Default,
                    ColorFormat::Rgba8,
                    HandlerFlags { slot: slot.clone() },
                );

                WgcHandler::start_free_threaded(settings)
                    .map_err(|e| anyhow!("Failed to start monitor WGC capture: {e}"))?
            }
            CaptureTargetKind::Window { hwnd, title } => {
                let window = Window::from_raw_hwnd(*hwnd as *mut std::ffi::c_void);
                let settings = Settings::new(
                    window,
                    cursor_settings,
                    border_settings,
                    SecondaryWindowSettings::Default,
                    MinimumUpdateIntervalSettings::Default,
                    DirtyRegionSettings::Default,
                    ColorFormat::Rgba8,
                    HandlerFlags { slot: slot.clone() },
                );

                WgcHandler::start_free_threaded(settings).map_err(|e| {
                    anyhow!("Failed to start window WGC capture for '{title}': {e}")
                })?
            }
        };

        info!("Started WGC capture session for {:?}", target);
        Ok(Self {
            control: Some(control),
            slot,
        })
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if let Some(ctrl) = self.control.take() {
            if let Err(err) = ctrl.stop() {
                warn!("Error stopping WGC capture session: {err}");
            }
            self.slot.clear();
        }
    }
}

#[cfg(windows)]
impl Drop for WgcSession {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn list_capture_targets() -> Vec<CaptureTargetKind> {
    vec![CaptureTargetKind::Monitor {
        index: 0,
        name: "Primary Display (Phase 4 PipeWire/X11)".to_string(),
        width: 1920,
        height: 1080,
        is_primary: true,
    }]
}

#[cfg(not(any(windows, target_os = "macos")))]
pub struct WgcSession {
    slot: LatestFrameSlot,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl WgcSession {
    pub fn start(
        _target: &CaptureTargetKind,
        _slot: LatestFrameSlot,
        _capture_cursor: bool,
        _draw_border: bool,
    ) -> Result<Self> {
        Err(anyhow::anyhow!(
            "Live display/window capture on Linux lands in Cross-Platform Phase 4 (PipeWire / X11)"
        ))
    }

    pub fn stop(self) {
        self.slot.clear();
    }
}

/// Converts a strided BGRA8 buffer (such as macOS `CVPixelBuffer` bytes) into tightly packed RGBA8.
pub fn bgra_strided_to_rgba_packed(
    src: &[u8],
    width: usize,
    height: usize,
    bytes_per_row: usize,
) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let row_bytes = width.checked_mul(4)?;
    if bytes_per_row < row_bytes {
        return None;
    }
    let min_len = (height - 1)
        .checked_mul(bytes_per_row)?
        .checked_add(row_bytes)?;
    if src.len() < min_len {
        return None;
    }
    let mut out = Vec::with_capacity(row_bytes.checked_mul(height)?);
    for y in 0..height {
        let start = y * bytes_per_row;
        let row = &src[start..start + row_bytes];
        for px in row.chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    Some(out)
}

#[cfg(target_os = "macos")]
fn init_core_graphics_once() {
    static CG_INIT: std::sync::Once = std::sync::Once::new();
    CG_INIT.call_once(|| {
        extern "C" {
            fn sc_initialize_core_graphics();
        }
        unsafe { sc_initialize_core_graphics() };
    });
}

/// Enumerates physical displays and visible windows via Apple ScreenCaptureKit.
#[cfg(target_os = "macos")]
pub fn list_capture_targets() -> Vec<CaptureTargetKind> {
    init_core_graphics_once();
    let mut targets = Vec::new();
    match SCShareableContent::get() {
        Ok(content) => {
            if let Some(snapshot) = content.snapshot() {
                for (index, d) in snapshot.displays.iter().enumerate() {
                    let w = d.width.max(1) as u32;
                    let h = d.height.max(1) as u32;
                    targets.push(CaptureTargetKind::Monitor {
                        index,
                        name: format!("Display {} ({}x{})", index + 1, w, h),
                        width: w,
                        height: h,
                        is_primary: index == 0,
                    });
                }
                for win in &snapshot.windows {
                    if win.window_layer != 0
                        || !win.is_on_screen
                        || win.frame.size.width < 64.0
                        || win.frame.size.height < 64.0
                    {
                        continue;
                    }
                    let app_name = win
                        .owning_app_index
                        .and_then(|idx| snapshot.applications.get(idx))
                        .map(|a| a.application_name.as_str())
                        .unwrap_or("")
                        .trim();
                    let raw_title = win.title.as_deref().unwrap_or("").trim();
                    if raw_title.is_empty() && app_name.is_empty() {
                        continue;
                    }
                    let title = if app_name.is_empty() {
                        raw_title.to_string()
                    } else if raw_title.is_empty() {
                        app_name.to_string()
                    } else {
                        format!("[{app_name}] {raw_title}")
                    };
                    targets.push(CaptureTargetKind::Window {
                        hwnd: win.window_id as isize,
                        title,
                    });
                }
            }
        }
        Err(err) => {
            warn!("ScreenCaptureKit target enumeration unavailable: {err}");
        }
    }
    if targets.is_empty() {
        targets.push(CaptureTargetKind::Monitor {
            index: 0,
            name: "Primary Display (Grant Screen Recording Permission)".to_string(),
            width: 1920,
            height: 1080,
            is_primary: true,
        });
    }
    targets
}

#[cfg(target_os = "macos")]
struct SckVideoHandler {
    slot: LatestFrameSlot,
}

#[cfg(target_os = "macos")]
impl SCStreamOutputTrait for SckVideoHandler {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, output_type: SCStreamOutputType) {
        if !matches!(output_type, SCStreamOutputType::Screen) {
            return;
        }
        let Some(pixel_buffer) = sample.pixel_buffer() else {
            return;
        };
        let Ok(guard) = pixel_buffer.lock(CVPixelBufferLockFlags::READ_ONLY) else {
            return;
        };
        let w = guard.width();
        let h = guard.height();
        let bpr = guard.bytes_per_row();
        let Some(src) = (unsafe { guard.as_slice() }) else {
            return;
        };
        if let Some(rgba) = bgra_strided_to_rgba_packed(src, w, h, bpr) {
            self.slot.store(CapturedFrame {
                width: w as u32,
                height: h as u32,
                rgba,
                seq: 0,
            });
        }
    }
}

/// Active macOS ScreenCaptureKit display/window capture session handle.
#[cfg(target_os = "macos")]
pub struct WgcSession {
    stream: Option<SCStream>,
    slot: LatestFrameSlot,
}

#[cfg(target_os = "macos")]
impl WgcSession {
    pub fn start(
        target: &CaptureTargetKind,
        slot: LatestFrameSlot,
        capture_cursor: bool,
        _draw_border: bool,
    ) -> Result<Self> {
        init_core_graphics_once();
        let content = SCShareableContent::get().map_err(|e| {
            anyhow!(
                "ScreenCaptureKit unavailable (grant Screen Recording permission in System Settings): {e}"
            )
        })?;

        let (filter, raw_w, raw_h) = match target {
            CaptureTargetKind::Monitor { index, .. } => {
                let displays = content.displays();
                let display = displays
                    .get(*index)
                    .or_else(|| displays.first())
                    .ok_or_else(|| anyhow!("No ScreenCaptureKit displays available"))?;
                let filter = SCContentFilter::create()
                    .with_display(display)
                    .with_excluding_windows(&[])
                    .build()
                    .map_err(|e| anyhow!("SCContentFilter display error: {e}"))?;
                (filter, display.width(), display.height())
            }
            CaptureTargetKind::Window { hwnd, .. } => {
                let windows = content.windows();
                let win = windows
                    .iter()
                    .find(|w| w.window_id() == (*hwnd as u32))
                    .ok_or_else(|| anyhow!("Target window (ID {hwnd}) is no longer open"))?;
                let frame = win.frame();
                let filter = SCContentFilter::create()
                    .with_window(win)
                    .build()
                    .map_err(|e| anyhow!("SCContentFilter window error: {e}"))?;
                let w = (frame.size.width.round().max(64.0) as u32).min(3840);
                let h = (frame.size.height.round().max(64.0) as u32).min(2160);
                (filter, w, h)
            }
        };

        let width = raw_w.max(2) & !1;
        let height = raw_h.max(2) & !1;
        let config = SCStreamConfiguration::new()
            .with_width(width)
            .with_height(height)
            .with_pixel_format(PixelFormat::BGRA)
            .with_shows_cursor(capture_cursor)
            .with_minimum_frame_interval(&CMTime::new(1, 60))
            .with_queue_depth(4);

        let mut stream =
            SCStream::new(&filter, &config).map_err(|e| anyhow!("SCStream::new failed: {e}"))?;
        stream
            .add_output_handler(
                SckVideoHandler { slot: slot.clone() },
                SCStreamOutputType::Screen,
            )
            .map_err(|e| anyhow!("SCStream add_output_handler failed: {e}"))?;
        stream
            .start_capture()
            .map_err(|e| anyhow!("SCStream start_capture failed: {e}"))?;

        info!("ScreenCaptureKit video capture started ({width}x{height})");
        Ok(Self {
            stream: Some(stream),
            slot,
        })
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if let Some(stream) = self.stream.take() {
            if let Err(err) = stream.stop_capture() {
                warn!("Error stopping ScreenCaptureKit session: {err}");
            }
            self.slot.clear();
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for WgcSession {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_slot_stores_and_counts() {
        let slot = LatestFrameSlot::new();
        assert!(slot.latest().is_none());
        slot.store(CapturedFrame {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
            seq: 0,
        });
        let latest = slot.latest().expect("frame present");
        assert_eq!(latest.seq, 1);
        assert_eq!(slot.frames_captured(), 1);
        slot.clear();
        assert!(slot.latest().is_none());
    }

    #[test]
    fn frame_slot_wait_free_concurrent_reads_and_writes() {
        let slot = LatestFrameSlot::new();
        let writer_slot = slot.clone();
        let reader_slot = slot.clone();

        let writer = std::thread::spawn(move || {
            for i in 1..=200u64 {
                writer_slot.store(CapturedFrame {
                    width: 4,
                    height: 4,
                    rgba: vec![(i % 255) as u8; 64],
                    seq: 0,
                });
            }
        });

        let reader = std::thread::spawn(move || {
            let mut last_seq = 0u64;
            for _ in 0..400 {
                if let Some(frame) = reader_slot.latest() {
                    assert!(frame.seq >= last_seq);
                    last_seq = frame.seq;
                }
                std::thread::yield_now();
            }
        });

        writer.join().expect("writer join");
        reader.join().expect("reader join");
        assert_eq!(slot.frames_captured(), 200);
        assert_eq!(slot.latest().expect("final frame").seq, 200);
    }

    #[test]
    fn gradient_and_text_media_rasterize_cleanly() {
        let grad = media::render_gradient_rgba(64, 36, [10, 20, 30, 255], [100, 200, 250, 255]);
        assert_eq!(grad.width, 64);
        assert_eq!(grad.height, 36);
        assert_eq!(grad.rgba.len(), 64 * 36 * 4);
        assert_ne!(&grad.rgba[0..4], &grad.rgba[grad.rgba.len() - 4..]);

        let text_frame =
            media::render_text_rgba("KansoCast", 32.0, [255, 255, 255, 255], None);
        assert!(text_frame.width >= 32);
        assert!(text_frame.height >= 24);
        assert_eq!(
            text_frame.rgba.len(),
            (text_frame.width * text_frame.height * 4) as usize
        );
        // Verify at least some non-zero glyph alpha pixels were drawn
        assert!(text_frame.rgba.chunks_exact(4).any(|px| px[3] > 200));
    }

    #[test]
    fn webcam_list_runs_without_panicking() {
        let cams = webcam::list_webcams();
        println!("Detected webcams: {:?}", cams);
    }

    #[test]
    fn bgra_strided_to_rgba_strips_padding_and_swaps_channels() {
        // 2x2 pixels, width*4 = 8 bytes, stride = 12 bytes (4 bytes row padding each)
        let src = vec![
            10, 20, 30, 255, // (0,0) B,G,R,A
            40, 50, 60, 128, // (1,0) B,G,R,A
            99, 99, 99, 99, // row 0 padding
            1, 2, 3, 200, // (0,1) B,G,R,A
            4, 5, 6, 100, // (1,1) B,G,R,A
            88, 88, 88, 88, // row 1 padding
        ];
        let packed = bgra_strided_to_rgba_packed(&src, 2, 2, 12).expect("packed rgba");
        assert_eq!(
            packed,
            vec![
                30, 20, 10, 255, 60, 50, 40, 128, // row 0 R,G,B,A
                3, 2, 1, 200, 6, 5, 4, 100, // row 1 R,G,B,A
            ]
        );
        assert!(bgra_strided_to_rgba_packed(&src, 0, 2, 12).is_none());
        assert!(bgra_strided_to_rgba_packed(&src, 2, 2, 4).is_none());
    }

    #[test]
    fn list_capture_targets_returns_without_panicking() {
        let targets = list_capture_targets();
        assert!(!targets.is_empty());
    }
}
