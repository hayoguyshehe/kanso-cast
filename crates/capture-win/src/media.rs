use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use anyhow::{anyhow, Context, Result};
use core_types::hide_console_window;

use crate::{CapturedFrame, LatestFrameSlot};

static SYSTEM_FONT: OnceLock<Option<FontArc>> = OnceLock::new();

fn load_system_font() -> Option<&'static FontArc> {
    SYSTEM_FONT
        .get_or_init(|| {
            let candidates = [
                r"C:\Windows\Fonts\segoeuib.ttf",
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\arialbd.ttf",
                r"C:\Windows\Fonts\arial.ttf",
                "/System/Library/Fonts/SFNS.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/Library/Fonts/Arial.ttf",
                "/System/Library/Fonts/Helvetica.ttc",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ];
            for path in candidates {
                if let Ok(bytes) = fs::read(path) {
                    if let Ok(font) = FontArc::try_from_vec(bytes) {
                        return Some(font);
                    }
                }
            }
            None
        })
        .as_ref()
}

/// Decodes a PNG, JPEG, GIF, or WebP image file into tightly packed RGBA8 pixels.
pub fn load_image_rgba(path: &str) -> Result<CapturedFrame> {
    let img = image::open(path).with_context(|| format!("Failed to open image file '{path}'"))?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(CapturedFrame {
        width,
        height,
        rgba: rgba.into_raw(),
        seq: 1,
    })
}

/// Generates a smooth diagonal RGBA8 gradient frame between `color_a` and `color_b`.
pub fn render_gradient_rgba(
    w: u32,
    h: u32,
    color_a: [u8; 4],
    color_b: [u8; 4],
) -> CapturedFrame {
    let width = w.max(2);
    let height = h.max(2);
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let inv_w = 1.0 / ((width - 1) as f32);
    let inv_h = 1.0 / ((height - 1) as f32);

    for y in 0..height {
        let ty = (y as f32) * inv_h;
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let tx = (x as f32) * inv_w;
            let t = (tx * 0.55 + ty * 0.45).clamp(0.0, 1.0);
            let idx = row_off + (x as usize) * 4;
            for c in 0..4 {
                let a = color_a[c] as f32;
                let b = color_b[c] as f32;
                rgba[idx + c] = (a + (b - a) * t).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    CapturedFrame {
        width,
        height,
        rgba,
        seq: 1,
    }
}

/// Rasterizes crisp antialiased text (with optional background pill and subtle shadow) to RGBA8.
pub fn render_text_rgba(
    text: &str,
    font_size: f32,
    color: [u8; 4],
    bg_color: Option<[u8; 4]>,
) -> CapturedFrame {
    let display_text = if text.trim().is_empty() { " " } else { text };
    let px_size = font_size.clamp(12.0, 144.0);
    let pad_x = (px_size * 0.55).round() as i32;
    let pad_y = (px_size * 0.35).round() as i32;

    let Some(font) = load_system_font() else {
        // Safe fallback if system fonts are unavailable
        let w = ((display_text.len() as f32 * px_size * 0.6) as u32).clamp(64, 1024);
        let h = (px_size * 1.6).round() as u32;
        let bg = bg_color.unwrap_or([15, 23, 42, 220]);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        return CapturedFrame {
            width: w,
            height: h,
            rgba,
            seq: 1,
        };
    };

    let scale = PxScale::from(px_size * 1.35);
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let line_h = (ascent - descent).ceil().max(px_size);

    let mut glyphs = Vec::new();
    let mut pen_x = 0.0f32;
    let mut prev_id = None;

    for ch in display_text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_id {
            pen_x += scaled.kern(prev, gid);
        }
        let g = gid.with_scale_and_position(scale, ab_glyph::point(pen_x, ascent));
        pen_x += scaled.h_advance(gid);
        prev_id = Some(gid);
        glyphs.push(g);
    }

    let width = ((pen_x.ceil() as i32) + pad_x * 2).clamp(32, 2048) as u32;
    let height = ((line_h as i32) + pad_y * 2).clamp(24, 512) as u32;

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    if let Some(bg) = bg_color {
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
    }

    // Subtle dark drop shadow pass
    for g in &glyphs {
        if let Some(outlined) = font.outline_glyph(g.clone()) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let x = bounds.min.x as i32 + gx as i32 + pad_x + 2;
                let y = bounds.min.y as i32 + gy as i32 + pad_y + 2;
                blend_pixel(&mut rgba, width, height, x, y, [0, 0, 0, 175], cov);
            });
        }
    }

    // Crisp foreground text pass
    for g in glyphs {
        if let Some(outlined) = font.outline_glyph(g) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let x = bounds.min.x as i32 + gx as i32 + pad_x;
                let y = bounds.min.y as i32 + gy as i32 + pad_y;
                blend_pixel(&mut rgba, width, height, x, y, color, cov);
            });
        }
    }

    CapturedFrame {
        width,
        height,
        rgba,
        seq: 1,
    }
}

#[inline]
fn blend_pixel(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    x: i32,
    y: i32,
    color: [u8; 4],
    coverage: f32,
) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let src_a = ((color[3] as f32 / 255.0) * coverage).clamp(0.0, 1.0);
    if src_a <= 0.004 {
        return;
    }

    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
    let dst_a = rgba[idx + 3] as f32 / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.001 {
        return;
    }

    for c in 0..3 {
        let sc = color[c] as f32 / 255.0;
        let dc = rgba[idx + c] as f32 / 255.0;
        let blended = (sc * src_a + dc * dst_a * (1.0 - src_a)) / out_a;
        rgba[idx + c] = (blended * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Asynchronous FFmpeg-backed video/media file decoder outputting scaled RGBA8 frames
/// into a [`LatestFrameSlot`] (supports play/pause and seamless looping).
pub struct VideoMediaSession {
    path: String,
    looping: bool,
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl VideoMediaSession {
    pub fn start(
        ffmpeg: &Path,
        path: &str,
        looping: bool,
        initially_playing: bool,
        slot: LatestFrameSlot,
    ) -> Result<Self> {
        let p = Path::new(path);
        if path.trim().is_empty() || !p.exists() {
            return Err(anyhow!("Media video file not found: '{path}'"));
        }

        let stop = Arc::new(AtomicBool::new(false));
        let playing = Arc::new(AtomicBool::new(initially_playing));

        let c_ffmpeg = ffmpeg.to_path_buf();
        let c_path = path.to_string();
        let c_stop = stop.clone();
        let c_playing = playing.clone();

        let thread = thread::Builder::new()
            .name("kanso-media-video".to_string())
            .spawn(move || {
                const W: u32 = 960;
                const H: u32 = 540;
                const FRAME_BYTES: usize = (W as usize) * (H as usize) * 4;

                loop {
                    if c_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    while !c_playing.load(Ordering::Relaxed) && !c_stop.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(40));
                    }
                    if c_stop.load(Ordering::Relaxed) {
                        break;
                    }

                    let mut args = vec![
                        "-hide_banner".to_string(),
                        "-loglevel".to_string(),
                        "error".to_string(),
                        "-re".to_string(),
                    ];
                    if looping {
                        args.push("-stream_loop".to_string());
                        args.push("-1".to_string());
                    }
                    args.extend([
                        "-i".to_string(),
                        c_path.clone(),
                        "-vf".to_string(),
                        "format=rgba,scale=960:540:force_original_aspect_ratio=decrease,pad=960:540:(ow-iw)/2:(oh-ih)/2:color=black@0.0".to_string(),
                        "-f".to_string(),
                        "rawvideo".to_string(),
                        "-pix_fmt".to_string(),
                        "rgba".to_string(),
                        "pipe:1".to_string(),
                    ]);

                    let mut cmd = Command::new(&c_ffmpeg);
                    cmd.args(&args)
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null());
                    hide_console_window(&mut cmd);
                    let Ok(mut child) = cmd.spawn()
                    else {
                        break;
                    };

                    let Some(mut stdout) = child.stdout.take() else {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    };

                    let mut buf = vec![0u8; FRAME_BYTES];
                    while !c_stop.load(Ordering::Relaxed) {
                        while !c_playing.load(Ordering::Relaxed) && !c_stop.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(40));
                        }
                        if c_stop.load(Ordering::Relaxed) {
                            break;
                        }
                        if stdout.read_exact(&mut buf).is_err() {
                            break;
                        }
                        slot.store(CapturedFrame {
                            width: W,
                            height: H,
                            rgba: buf.clone(),
                            seq: 0,
                        });
                    }

                    let _ = child.kill();
                    let _ = child.wait();
                    if !looping || c_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(60));
                }
            })
            .context("Failed to spawn VideoMediaSession thread")?;

        Ok(Self {
            path: path.to_string(),
            looping,
            playing,
            stop,
            thread: Some(thread),
        })
    }

    pub fn matches(&self, path: &str, looping: bool) -> bool {
        self.path == path && self.looping == looping
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Ordering::Relaxed);
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for VideoMediaSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}
