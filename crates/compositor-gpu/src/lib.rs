pub mod gpu;

pub use gpu::{blend_transition_frames, GpuCompositor, GpuLayerInput};

use anyhow::Result;
use core_types::{GpuInfo, LayerTransform, LayerVisibility, OverlayCommand, PluginOverlayBatch};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use std::cell::RefCell;
use tracing::{info, warn};

/// Scaling behavior when source dimensions differ from target canvas dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitMode {
    /// Fits the entire source inside the canvas with dark letterbox/pillarbox bars (16:9).
    Contain,
    /// Fills the entire canvas by center-cropping excess edges (ideal for 9:16 portrait).
    Cover,
}

/// Probes the highest-performance GPU adapter via `wgpu` (DX12/Vulkan).
pub fn detect_gpu() -> Option<GpuInfo> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))?;

    let info = adapter.get_info();
    let gpu = GpuInfo {
        name: info.name,
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver,
        driver_info: info.driver_info,
    };
    info!(
        "Detected GPU via wgpu: {} ({} / {})",
        gpu.name, gpu.backend, gpu.device_type
    );
    Some(gpu)
}

/// Returns human-readable summary of active WGC + wgpu + BT.709 NV12 compute pipeline.
pub fn probe_hardware_pipeline_summary() -> String {
    match detect_gpu() {
        Some(gpu) => format!(
            "WGC + wgpu ({}) GPU Composite + WGSL BT.709 NV12 Compute -> {}",
            gpu.backend, gpu.name
        ),
        None => "Software CPU Composite Fallback".to_string(),
    }
}

/// Smooth cubic ease-in-out spatial interpolation for native `MoveMorph` scene transitions.
pub fn interpolate_layer_transform(
    from: &LayerTransform,
    to: &LayerTransform,
    t: f32,
) -> LayerTransform {
    let u = t.clamp(0.0, 1.0);
    let ease = if u < 0.5 {
        4.0 * u * u * u
    } else {
        1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
    };
    let lerp = |a: f32, b: f32| a + (b - a) * ease;
    LayerTransform {
        x: lerp(from.x, to.x),
        y: lerp(from.y, to.y),
        w: lerp(from.w, to.w),
        h: lerp(from.h, to.h),
        opacity: lerp(from.opacity, to.opacity),
        corner_radius: lerp(from.corner_radius, to.corner_radius),
        crop_left: lerp(from.crop_left, to.crop_left),
        crop_top: lerp(from.crop_top, to.crop_top),
        crop_right: lerp(from.crop_right, to.crop_right),
        crop_bottom: lerp(from.crop_bottom, to.crop_bottom),
        locked: to.locked,
        flip_h: to.flip_h,
        flip_v: to.flip_v,
        rotation_deg: lerp(from.rotation_deg, to.rotation_deg),
    }
}

thread_local! {
    static DOWNSCALE_RESIZER: RefCell<Resizer> = RefCell::new(Resizer::new());
}

/// Reusable RGBA8 canvas compositor powered by SIMD scaling (`fast_image_resize`).
pub struct SoftwareCompositor {
    buffer: Vec<u8>,
    scaled_scratch: Vec<u8>,
    resizer: Resizer,
}

impl Default for SoftwareCompositor {
    fn default() -> Self {
        Self {
            buffer: Vec::new(),
            scaled_scratch: Vec::new(),
            resizer: Resizer::new(),
        }
    }
}

impl SoftwareCompositor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Composes an optional captured RGBA8 source into an output buffer of `(out_w, out_h)`.
    pub fn compose_frame(
        &mut self,
        src: Option<(&[u8], u32, u32)>,
        out_w: u32,
        out_h: u32,
        fit: FitMode,
    ) -> &[u8] {
        let needed = (out_w as usize) * (out_h as usize) * 4;
        if self.buffer.len() != needed {
            self.buffer.resize(needed, 0);
        }

        match src {
            None => {
                // Dark KansoCast standby backdrop (#0d111a)
                for px in self.buffer.chunks_exact_mut(4) {
                    px[0] = 13;
                    px[1] = 17;
                    px[2] = 26;
                    px[3] = 255;
                }
                // Subtle horizontal kanso accent line in center
                let cy = out_h / 2;
                let x_start = out_w / 3;
                let x_end = (out_w * 2) / 3;
                if cy > 1 && cy + 1 < out_h {
                    for y in (cy - 1)..=(cy + 1) {
                        for x in x_start..x_end {
                            let idx = ((y as usize) * (out_w as usize) + (x as usize)) * 4;
                            self.buffer[idx] = 34;
                            self.buffer[idx + 1] = 211;
                            self.buffer[idx + 2] = 238;
                            self.buffer[idx + 3] = 255;
                        }
                    }
                }
                &self.buffer
            }
            Some((pixels, src_w, src_h)) => {
                let src_needed = (src_w as usize) * (src_h as usize) * 4;
                if src_w == 0 || src_h == 0 || pixels.len() < src_needed {
                    return self.compose_frame(None, out_w, out_h, fit);
                }

                // Zero-math exact copy fast path when resolutions match 1:1
                if src_w == out_w && src_h == out_h {
                    self.buffer.copy_from_slice(&pixels[..needed]);
                    return &self.buffer;
                }

                // Clear output canvas with opaque dark slate (#080a0f)
                for px in self.buffer.chunks_exact_mut(4) {
                    px[0] = 8;
                    px[1] = 10;
                    px[2] = 15;
                    px[3] = 255;
                }

                let sw = src_w as f64;
                let sh = src_h as f64;
                let dw = out_w as f64;
                let dh = out_h as f64;

                match fit {
                    FitMode::Contain => {
                        let scale = (dw / sw).min(dh / sh);
                        let render_w = ((sw * scale).round() as u32).clamp(1, out_w);
                        let render_h = ((sh * scale).round() as u32).clamp(1, out_h);
                        let off_x = (out_w - render_w) / 2;
                        let off_y = (out_h - render_h) / 2;

                        let scaled_needed = (render_w as usize) * (render_h as usize) * 4;
                        if self.scaled_scratch.len() < scaled_needed {
                            self.scaled_scratch.resize(scaled_needed, 0);
                        }

                        let opts = ResizeOptions::new()
                            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
                            .use_alpha(false);
                        let simd_ok = ImageRef::new(
                            src_w,
                            src_h,
                            &pixels[..src_needed],
                            PixelType::U8x4,
                        )
                        .ok()
                        .zip(
                            Image::from_slice_u8(
                                render_w,
                                render_h,
                                &mut self.scaled_scratch[..scaled_needed],
                                PixelType::U8x4,
                            )
                            .ok(),
                        )
                        .is_some_and(|(src_img, mut dst_img)| {
                            self.resizer.resize(&src_img, &mut dst_img, &opts).is_ok()
                        });

                        if simd_ok {
                            let row_bytes = (render_w as usize) * 4;
                            for dy in 0..render_h {
                                let src_off = (dy as usize) * row_bytes;
                                let dst_off = (((off_y + dy) as usize) * (out_w as usize)
                                    + (off_x as usize))
                                    * 4;
                                self.buffer[dst_off..dst_off + row_bytes]
                                    .copy_from_slice(&self.scaled_scratch[src_off..src_off + row_bytes]);
                            }
                        } else {
                            let x_lut: Vec<usize> = (0..render_w)
                                .map(|dx| {
                                    (((dx as u64) * (src_w as u64)) / (render_w as u64))
                                        .min((src_w - 1) as u64) as usize
                                })
                                .collect();

                            for dy in 0..render_h {
                                let sy = (((dy as u64) * (src_h as u64)) / (render_h as u64))
                                    .min((src_h - 1) as u64) as usize;
                                let src_row_off = sy * (src_w as usize) * 4;
                                let dst_row_off = (((off_y + dy) as usize) * (out_w as usize)
                                    + (off_x as usize))
                                    * 4;

                                for (dx, &sx) in x_lut.iter().enumerate() {
                                    let si = src_row_off + sx * 4;
                                    let di = dst_row_off + dx * 4;
                                    self.buffer[di..di + 4].copy_from_slice(&pixels[si..si + 4]);
                                }
                            }
                        }
                    }
                    FitMode::Cover => {
                        let scale = (dw / sw).max(dh / sh);
                        let crop_w = (dw / scale).min(sw);
                        let crop_h = (dh / scale).min(sh);
                        let crop_x0 = ((sw - crop_w) * 0.5).max(0.0);
                        let crop_y0 = ((sh - crop_h) * 0.5).max(0.0);

                        let opts = ResizeOptions::new()
                            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
                            .crop(crop_x0, crop_y0, crop_w, crop_h)
                            .use_alpha(false);
                        let simd_ok = ImageRef::new(
                            src_w,
                            src_h,
                            &pixels[..src_needed],
                            PixelType::U8x4,
                        )
                        .ok()
                        .zip(
                            Image::from_slice_u8(out_w, out_h, &mut self.buffer, PixelType::U8x4)
                                .ok(),
                        )
                        .is_some_and(|(src_img, mut dst_img)| {
                            self.resizer.resize(&src_img, &mut dst_img, &opts).is_ok()
                        });

                        if !simd_ok {
                            let x_lut: Vec<usize> = (0..out_w)
                                .map(|dx| {
                                    let sx = crop_x0 + ((dx as f64 + 0.5) / dw) * crop_w;
                                    (sx as usize).min((src_w - 1) as usize)
                                })
                                .collect();

                            for dy in 0..out_h {
                                let sy =
                                    ((crop_y0 + ((dy as f64 + 0.5) / dh) * crop_h) as usize)
                                        .min((src_h - 1) as usize);
                                let src_row_off = sy * (src_w as usize) * 4;
                                let dst_row_off = (dy as usize) * (out_w as usize) * 4;

                                for (dx, &sx) in x_lut.iter().enumerate() {
                                    let si = src_row_off + sx * 4;
                                    let di = dst_row_off + dx * 4;
                                    self.buffer[di..di + 4].copy_from_slice(&pixels[si..si + 4]);
                                }
                            }
                        }
                    }
                }

                &self.buffer
            }
        }
    }
}

/// Downscales an RGBA8 frame so its largest dimension is at most `max_edge`, then encodes JPEG.
pub fn encode_preview_jpeg(
    rgba: &[u8],
    w: u32,
    h: u32,
    max_edge: u32,
    quality: u8,
) -> Result<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        anyhow::bail!("Invalid RGBA buffer dimensions {w}x{h}");
    }

    let (scaled, out_w, out_h) = downscale_rgba(rgba, w, h, max_edge);
    let mut rgb = Vec::with_capacity((out_w as usize) * (out_h as usize) * 3);
    for px in scaled.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }

    let mut jpeg = Vec::with_capacity(32 * 1024);
    let encoder = JpegEncoder::new_with_quality(&mut jpeg, quality);
    encoder.write_image(&rgb, out_w, out_h, ExtendedColorType::Rgb8)?;
    Ok(jpeg)
}

/// Scalar LUT fallback for RGBA8 downscale (used only if input slice is unaligned or in parity benchmarks).
fn downscale_rgba_scalar(rgba: &[u8], w: u32, h: u32, out_w: u32, out_h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let x_lut: Vec<usize> = (0..out_w)
        .map(|x| (((x as u64) * (w as u64)) / (out_w as u64)).min((w - 1) as u64) as usize)
        .collect();

    for y in 0..out_h {
        let sy = (((y as u64) * (h as u64)) / (out_h as u64)).min((h - 1) as u64) as usize;
        let src_row_off = sy * (w as usize) * 4;
        let dst_row_off = (y as usize) * (out_w as usize) * 4;
        for (dx, &sx) in x_lut.iter().enumerate() {
            let si = src_row_off + sx * 4;
            let di = dst_row_off + dx * 4;
            out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    out
}

/// SIMD-accelerated RGBA8 downscale (`fast_image_resize` AVX2/SSE4.1) for GPU preview texture upload.
pub fn downscale_rgba(rgba: &[u8], w: u32, h: u32, max_edge: u32) -> (Vec<u8>, u32, u32) {
    let src_len = (w as usize) * (h as usize) * 4;
    if w == 0 || h == 0 || rgba.len() < src_len {
        return (Vec::new(), 0, 0);
    }

    let max_dim = w.max(h).max(1);
    if max_dim <= max_edge {
        return (rgba[..src_len].to_vec(), w, h);
    }

    let scale = (max_edge as f64) / (max_dim as f64);
    let out_w = ((w as f64) * scale).round().max(2.0) as u32;
    let out_h = ((h as f64) * scale).round().max(2.0) as u32;

    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
        .use_alpha(false);
    let simd_ok = ImageRef::new(w, h, &rgba[..src_len], PixelType::U8x4)
        .ok()
        .zip(Image::from_slice_u8(out_w, out_h, &mut out, PixelType::U8x4).ok())
        .is_some_and(|(src_img, mut dst_img)| {
            DOWNSCALE_RESIZER.with(|r| r.borrow_mut().resize(&src_img, &mut dst_img, &opts).is_ok())
        });

    if !simd_ok {
        return (downscale_rgba_scalar(rgba, w, h, out_w, out_h), out_w, out_h);
    }

    (out, out_w, out_h)
}

/// Selective Recording compositing pass kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassKind {
    Preview,
    StreamPass,
    RecordPass,
}

/// Returns whether a layer or plugin batch with `vis` should appear in `pass`.
pub fn should_include_visibility(vis: LayerVisibility, pass: PassKind) -> bool {
    match pass {
        PassKind::Preview => true,
        PassKind::StreamPass => matches!(vis, LayerVisibility::Both | LayerVisibility::StreamOnly),
        PassKind::RecordPass => matches!(vis, LayerVisibility::Both | LayerVisibility::RecordOnly),
    }
}

/// Composites plugin overlays onto RGBA frames while respecting Selective Recording pass visibility.
pub fn composite_overlays_for_pass(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    batches: &[PluginOverlayBatch],
    pass: PassKind,
) {
    if w == 0 || h == 0 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return;
    }

    for batch in batches {
        if !should_include_visibility(batch.visibility, pass) {
            continue;
        }

        for cmd in &batch.commands {
            match cmd {
                OverlayCommand::Rect {
                    x,
                    y,
                    w: rw,
                    h: rh,
                    color,
                    ..
                } => {
                    blend_norm_rect(rgba, w, h, *x, *y, *rw, *rh, *color);
                }
                OverlayCommand::Bar {
                    x,
                    y,
                    w: bw,
                    h: bh,
                    progress,
                    fill,
                    bg,
                    ..
                } => {
                    blend_norm_rect(rgba, w, h, *x, *y, *bw, *bh, *bg);
                    let filled_w = bw * progress.clamp(0.0, 1.0);
                    if filled_w > 0.001 {
                        blend_norm_rect(rgba, w, h, *x, *y, filled_w, *bh, *fill);
                    }
                }
                OverlayCommand::Badge {
                    x, y, accent, ..
                } => {
                    let pill_w = 0.28;
                    let pill_h = 0.075;
                    let left = (x - pill_w * 0.5).clamp(0.0, 1.0 - pill_w);
                    let top = y.clamp(0.0, 1.0 - pill_h);
                    blend_norm_rect(rgba, w, h, left, top, pill_w, pill_h, [15, 23, 42, 215]);
                    blend_norm_rect(rgba, w, h, left, top, 0.008, pill_h, *accent);
                }
                OverlayCommand::Text {
                    x,
                    y,
                    text,
                    size,
                    bg: Some(bg_col),
                    ..
                } => {
                    let est_w = ((text.len() as f32) * (*size * 0.55) / (w as f32)).clamp(0.04, 0.5);
                    let est_h = ((*size * 1.4) / (h as f32)).clamp(0.025, 0.12);
                    blend_norm_rect(rgba, w, h, *x, *y, est_w, est_h, *bg_col);
                }
                OverlayCommand::Text { bg: None, .. } => {}
            }
        }
    }
}

/// Composites plugin overlays onto recorded RGBA frames while respecting Selective Recording visibility.
/// Batches tagged `LayerVisibility::StreamOnly` are skipped from local recordings.
pub fn composite_recording_overlays(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    batches: &[PluginOverlayBatch],
) {
    composite_overlays_for_pass(rgba, w, h, batches, PassKind::RecordPass);
}

/// Scalar BT.709 NV12 reference encoder (used as fallback and accuracy/speed benchmark baseline).
fn rgba_to_nv12_bt709_scalar(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let w_us = w as usize;
    let h_us = h as usize;
    let y_len = w_us * h_us;
    let uv_len = y_len / 2;
    let mut out = vec![0u8; y_len + uv_len];
    if rgba.len() < y_len * 4 || w % 2 != 0 || h % 2 != 0 {
        return out;
    }

    for y in 0..h_us {
        for x in 0..w_us {
            let i = (y * w_us + x) * 4;
            let r = rgba[i] as f32 / 255.0;
            let g = rgba[i + 1] as f32 / 255.0;
            let b = rgba[i + 2] as f32 / 255.0;
            let luma = (16.0 + 219.0 * (0.2126 * r + 0.7152 * g + 0.0722 * b)).round();
            out[y * w_us + x] = luma.clamp(16.0, 235.0) as u8;
        }
    }

    for y2 in 0..(h_us / 2) {
        let y = y2 * 2;
        for x2 in 0..(w_us / 2) {
            let x = x2 * 2;
            let mut r_sum = 0.0f32;
            let mut g_sum = 0.0f32;
            let mut b_sum = 0.0f32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = ((y + dy) * w_us + (x + dx)) * 4;
                    r_sum += rgba[i] as f32 / 255.0;
                    g_sum += rgba[i + 1] as f32 / 255.0;
                    b_sum += rgba[i + 2] as f32 / 255.0;
                }
            }
            let r = r_sum * 0.25;
            let g = g_sum * 0.25;
            let b = b_sum * 0.25;
            let u = (128.0 + 224.0 * (-0.1146 * r - 0.3854 * g + 0.5000 * b)).round();
            let v = (128.0 + 224.0 * (0.5000 * r - 0.4542 * g - 0.0458 * b)).round();
            let uv_idx = y_len + y2 * w_us + x2 * 2;
            out[uv_idx] = u.clamp(16.0, 240.0) as u8;
            out[uv_idx + 1] = v.clamp(16.0, 240.0) as u8;
        }
    }

    out
}

/// SIMD-accelerated RGBA8 to BT.709 NV12 conversion (`yuv` AVX2/SSE4.1 runtime dispatch).
pub fn rgba_to_nv12_bt709(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let w_us = w as usize;
    let h_us = h as usize;
    let y_len = w_us * h_us;
    let uv_len = y_len / 2;
    let mut out = vec![0u8; y_len + uv_len];
    if w == 0 || h == 0 || rgba.len() < y_len * 4 || w % 2 != 0 || h % 2 != 0 {
        return out;
    }

    let (y_slice, uv_slice) = out.split_at_mut(y_len);
    let mut bi_planar = yuv::YuvBiPlanarImageMut {
        y_plane: yuv::BufferStoreMut::Borrowed(y_slice),
        y_stride: w,
        uv_plane: yuv::BufferStoreMut::Borrowed(uv_slice),
        uv_stride: w,
        width: w,
        height: h,
    };

    if let Err(err) = yuv::rgba_to_yuv_nv12(
        &mut bi_planar,
        &rgba[..y_len * 4],
        w * 4,
        yuv::YuvRange::Limited,
        yuv::YuvStandardMatrix::Bt709,
        yuv::YuvConversionMode::Balanced,
    ) {
        warn!("SIMD rgba_to_yuv_nv12 failed ({err:?}); falling back to scalar");
        return rgba_to_nv12_bt709_scalar(rgba, w, h);
    }

    out
}

fn blend_norm_rect(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    nx: f32,
    ny: f32,
    nw: f32,
    nh: f32,
    color: [u8; 4],
) {
    let alpha = color[3];
    if alpha == 0 || nw <= 0.0 || nh <= 0.0 {
        return;
    }

    let x0 = ((nx.clamp(0.0, 1.0) * canvas_w as f32).round() as u32).min(canvas_w);
    let y0 = ((ny.clamp(0.0, 1.0) * canvas_h as f32).round() as u32).min(canvas_h);
    let x1 = (((nx + nw).clamp(0.0, 1.0) * canvas_w as f32).round() as u32).min(canvas_w);
    let y1 = (((ny + nh).clamp(0.0, 1.0) * canvas_h as f32).round() as u32).min(canvas_h);

    if x1 <= x0 || y1 <= y0 {
        return;
    }

    let a = alpha as u32;
    let inv_a = 255 - a;
    let sr = color[0] as u32 * a;
    let sg = color[1] as u32 * a;
    let sb = color[2] as u32 * a;

    for py in y0..y1 {
        let row_off = (py as usize) * (canvas_w as usize) * 4;
        for px in x0..x1 {
            let idx = row_off + (px as usize) * 4;
            if a == 255 {
                rgba[idx] = color[0];
                rgba[idx + 1] = color[1];
                rgba[idx + 2] = color[2];
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = ((sr + rgba[idx] as u32 * inv_a) / 255) as u8;
                rgba[idx + 1] = ((sg + rgba[idx + 1] as u32 * inv_a) / 255) as u8;
                rgba[idx + 2] = ((sb + rgba[idx + 2] as u32 * inv_a) / 255) as u8;
                rgba[idx + 3] = 255;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_and_fast_path_compose() {
        let mut comp = SoftwareCompositor::new();
        let backdrop = comp.compose_frame(None, 32, 18, FitMode::Contain);
        assert_eq!(backdrop.len(), 32 * 18 * 4);
        assert_eq!(&backdrop[0..4], &[13, 17, 26, 255]);

        let src = vec![99u8; 32 * 18 * 4];
        let out = comp.compose_frame(Some((&src, 32, 18)), 32, 18, FitMode::Contain);
        assert_eq!(out[0], 99);
        assert_eq!(out.len(), src.len());
    }

    #[test]
    fn cover_center_crops_landscape_to_portrait() {
        let w = 160u32;
        let h = 90u32;
        let mut src = vec![0u8; (w * h * 4) as usize];
        // Paint center 40 columns green, left/right edges red
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if (60..100).contains(&x) {
                    src[i] = 10;
                    src[i + 1] = 240;
                    src[i + 2] = 20;
                } else {
                    src[i] = 240;
                    src[i + 1] = 10;
                    src[i + 2] = 20;
                }
                src[i + 3] = 255;
            }
        }

        let mut comp = SoftwareCompositor::new();
        let portrait = comp.compose_frame(Some((&src, w, h)), 54, 96, FitMode::Cover);
        assert_eq!(portrait.len(), 54 * 96 * 4);
        let center_idx = ((48 * 54 + 27) * 4) as usize;
        assert_eq!(portrait[center_idx + 1], 240);
    }

    #[test]
    fn preview_jpeg_has_valid_soi_marker() {
        let rgba = vec![120u8; 128 * 72 * 4];
        let jpeg = encode_preview_jpeg(&rgba, 128, 72, 64, 75).expect("encode jpeg");
        assert!(jpeg.len() > 100);
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn downscale_rgba_respects_max_edge() {
        let rgba = vec![42u8; 1920 * 1080 * 4];
        let (out, ow, oh) = downscale_rgba(&rgba, 1920, 1080, 960);
        assert_eq!(ow, 960);
        assert_eq!(oh, 540);
        assert_eq!(out.len(), 960 * 540 * 4);
        assert_eq!(out[0], 42);
    }

    #[test]
    fn selective_recording_skips_stream_only_overlays() {
        let mut frame = vec![0u8; 100 * 100 * 4];
        let batches = vec![
            PluginOverlayBatch {
                plugin_id: "stream".to_string(),
                visibility: LayerVisibility::StreamOnly,
                commands: vec![OverlayCommand::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 0.5,
                    h: 0.5,
                    color: [255, 0, 0, 255],
                    radius: 0.0,
                }],
            },
            PluginOverlayBatch {
                plugin_id: "rec".to_string(),
                visibility: LayerVisibility::RecordOnly,
                commands: vec![OverlayCommand::Rect {
                    x: 0.5,
                    y: 0.5,
                    w: 0.5,
                    h: 0.5,
                    color: [0, 255, 0, 255],
                    radius: 0.0,
                }],
            },
        ];

        composite_recording_overlays(&mut frame, 100, 100, &batches);
        // Top-left (StreamOnly) must stay black
        assert_eq!(&frame[0..4], &[0, 0, 0, 0]);
        // Bottom-right (RecordOnly) must be green
        let idx = (75 * 100 + 75) * 4;
        assert_eq!(&frame[idx..idx + 4], &[0, 255, 0, 255]);

        let mut stream_frame = vec![0u8; 100 * 100 * 4];
        composite_overlays_for_pass(&mut stream_frame, 100, 100, &batches, PassKind::StreamPass);
        // Top-left (StreamOnly) must be red in StreamPass
        assert_eq!(&stream_frame[0..4], &[255, 0, 0, 255]);
        // Bottom-right (RecordOnly) must stay black in StreamPass
        assert_eq!(&stream_frame[idx..idx + 4], &[0, 0, 0, 0]);

        assert!(should_include_visibility(LayerVisibility::StreamOnly, PassKind::Preview));
        assert!(should_include_visibility(LayerVisibility::RecordOnly, PassKind::Preview));
    }

    #[test]
    fn gpu_compositor_renders_multi_layer_and_chroma_key() {
        let mut gpu = GpuCompositor::new().expect("wgpu device available on GTX 1650");
        let bg = vec![240u8, 20, 20, 255].repeat(64 * 64);

        // Green screen foreground with a solid blue 16x16 square in the center
        let mut fg = vec![0u8, 250, 0, 255].repeat(64 * 64);
        for y in 24..40 {
            for x in 24..40 {
                let i = (y * 64 + x) * 4;
                fg[i] = 20;
                fg[i + 1] = 40;
                fg[i + 2] = 245;
                fg[i + 3] = 255;
            }
        }

        let t_full = core_types::LayerTransform::full_canvas();
        let f_plain = core_types::LayerFilter::default();
        let f_chroma = core_types::LayerFilter {
            chroma_key_enabled: true,
            chroma_key_color: [0, 250, 0],
            chroma_similarity: 0.30,
            chroma_smoothness: 0.10,
            ..Default::default()
        };

        let out = gpu
            .render_layers(
                128,
                72,
                &[
                    GpuLayerInput {
                        id: "bg",
                        rgba: &bg,
                        src_w: 64,
                        src_h: 64,
                        seq: 1,
                        transform: &t_full,
                        filter: &f_plain,
                    },
                    GpuLayerInput {
                        id: "fg",
                        rgba: &fg,
                        src_w: 64,
                        src_h: 64,
                        seq: 1,
                        transform: &t_full,
                        filter: &f_chroma,
                    },
                ],
            )
            .expect("render layers");

        assert_eq!(out.len(), 128 * 72 * 4);
        // Corner pixel was green -> keyed out -> reveals red background!
        assert!(out[0] > 200 && out[1] < 50, "Expected red bg at corner, got {:?}", &out[0..4]);
        // Center pixel was blue -> preserved!
        let center_idx = (36 * 128 + 64) * 4;
        assert!(
            out[center_idx + 2] > 200 && out[center_idx] < 50,
            "Expected blue center, got {:?}",
            &out[center_idx..center_idx + 4]
        );
    }

    #[test]
    fn gpu_compositor_handles_non_256_aligned_portrait_width() {
        let mut gpu = GpuCompositor::new().expect("wgpu device available");
        let cyan = vec![34u8, 211, 238, 255].repeat(32 * 32);
        let t_full = core_types::LayerTransform::full_canvas();
        let f_plain = core_types::LayerFilter::default();

        // 1080 * 4 = 4320 bytes (not divisible by 256 -> tests staging row pitch stripping)
        let out = gpu
            .render_layers(
                1080,
                1920,
                &[GpuLayerInput {
                    id: "portrait_bg",
                    rgba: &cyan,
                    src_w: 32,
                    src_h: 32,
                    seq: 1,
                    transform: &t_full,
                    filter: &f_plain,
                }],
            )
            .expect("render 1080x1920 portrait");

        assert_eq!(out.len(), 1080 * 1920 * 4);
        let sample_idx = (960 * 1080 + 540) * 4;
        assert!(out[sample_idx + 2] > 220 && out[sample_idx] < 60);
    }

    #[test]
    fn gpu_compositor_nv12_shader_matches_bt709_luma_chroma() {
        let mut gpu = GpuCompositor::new().expect("wgpu device available");
        let w = 128u32;
        let h = 72u32;
        let t_full = core_types::LayerTransform::full_canvas();
        let f_plain = core_types::LayerFilter::default();

        // White (255,255,255) -> Y=235, U=128, V=128
        let white = vec![255u8; 32 * 32 * 4];
        let (nv12_white, rgba_opt) = gpu
            .render_layers_nv12(
                w,
                h,
                &[GpuLayerInput {
                    id: "white",
                    rgba: &white,
                    src_w: 32,
                    src_h: 32,
                    seq: 1,
                    transform: &t_full,
                    filter: &f_plain,
                }],
                true,
            )
            .expect("render white nv12");

        assert_eq!(nv12_white.len(), (w * h * 3 / 2) as usize);
        assert!(rgba_opt.is_some());
        assert_eq!(nv12_white[0], 235);
        let uv_start = (w * h) as usize;
        assert!((nv12_white[uv_start] as i32 - 128).abs() <= 1);
        assert!((nv12_white[uv_start + 1] as i32 - 128).abs() <= 1);

        // Pure Green (0, 255, 0) -> Y=16 + round(219 * 0.7152) = 173
        let mut green = vec![0u8; 32 * 32 * 4];
        for px in green.chunks_exact_mut(4) {
            px[1] = 255;
            px[3] = 255;
        }
        let (nv12_green, _) = gpu
            .render_layers_nv12(
                w,
                h,
                &[GpuLayerInput {
                    id: "green",
                    rgba: &green,
                    src_w: 32,
                    src_h: 32,
                    seq: 1,
                    transform: &t_full,
                    filter: &f_plain,
                }],
                false,
            )
            .expect("render green nv12");
        assert!(
            (nv12_green[0] as i32 - 173).abs() <= 2,
            "Expected green Y ~ 173, got {}",
            nv12_green[0]
        );
        assert!(nv12_green[uv_start] < 60, "Expected green U low, got {}", nv12_green[uv_start]);
        assert!(nv12_green[uv_start + 1] < 60, "Expected green V low, got {}", nv12_green[uv_start + 1]);
    }

    #[test]
    fn gpu_compositor_webcam_enhance_shader_works_and_skips_when_disabled() {
        let mut gpu = GpuCompositor::new().expect("wgpu device available");
        let src = vec![90u8, 100, 110, 255].repeat(32 * 32);
        let t_full = core_types::LayerTransform::full_canvas();

        let off = core_types::LayerFilter::default();
        let on = core_types::LayerFilter {
            enhance: core_types::WebcamEnhanceConfig {
                enabled: true,
                exposure: 1.0,
                temperature: 0.5,
                tint: 0.0,
                skin_smooth: 0.4,
                sharpen: 0.2,
                lut_preset: 2,
                bg_blur_strength: 0.3,
                bg_blur_mode: 1,
            },
            ..Default::default()
        };

        let out_off = gpu
            .render_layers(
                64,
                64,
                &[GpuLayerInput {
                    id: "cam",
                    rgba: &src,
                    src_w: 32,
                    src_h: 32,
                    seq: 1,
                    transform: &t_full,
                    filter: &off,
                }],
            )
            .expect("render off");
        let out_on = gpu
            .render_layers(
                64,
                64,
                &[GpuLayerInput {
                    id: "cam",
                    rgba: &src,
                    src_w: 32,
                    src_h: 32,
                    seq: 1,
                    transform: &t_full,
                    filter: &on,
                }],
            )
            .expect("render on");

        // When enhance enabled with exposure +1.0 EV and warm temp, red channel brightens clearly.
        assert!(
            out_on[0] > out_off[0] + 60,
            "Expected brighter enhanced red channel: off={}, on={}",
            out_off[0],
            out_on[0]
        );
    }

    #[test]
    fn gpu_compositor_privacy_blur_pixelates_region_and_morph_interpolates() {
        let mut gpu = GpuCompositor::new().expect("wgpu device available");
        // Checkerboard high-contrast texture (64x64)
        let mut src = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                let v = if ((x + y) % 2) == 0 { 255u8 } else { 0u8 };
                src[i] = v;
                src[i + 1] = v;
                src[i + 2] = v;
                src[i + 3] = 255;
            }
        }
        let t_full = core_types::LayerTransform::full_canvas();
        let off = core_types::LayerFilter::default();
        let on = core_types::LayerFilter {
            privacy_blur: core_types::PrivacyBlurMask {
                enabled: true,
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 0.5,
                strength: 0.9,
                pixelate: false,
            },
            ..Default::default()
        };
        let out_off = gpu
            .render_layers(
                64,
                64,
                &[GpuLayerInput {
                    id: "priv",
                    rgba: &src,
                    src_w: 64,
                    src_h: 64,
                    seq: 1,
                    transform: &t_full,
                    filter: &off,
                }],
            )
            .expect("render off");
        let out_on = gpu
            .render_layers(
                64,
                64,
                &[GpuLayerInput {
                    id: "priv",
                    rgba: &src,
                    src_w: 64,
                    src_h: 64,
                    seq: 1,
                    transform: &t_full,
                    filter: &on,
                }],
            )
            .expect("render privacy blur");
        // Blurred top-left region averages out checkerboard toward ~127 while pixel (48, 48) bottom-right stays untouched
        let tl_diff = out_on[0].abs_diff(out_off[0]);
        assert!(tl_diff > 30, "Expected blurred pixel difference in top-left, got {tl_diff}");
        let br_idx = (48 * 64 + 48) * 4;
        assert!(
            out_on[br_idx].abs_diff(out_off[br_idx]) <= 4,
            "Expected untouched pixel outside privacy zone"
        );

        let a = core_types::LayerTransform {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            opacity: 1.0,
            corner_radius: 0.0,
            crop_left: 0.0,
            crop_top: 0.0,
            crop_right: 0.0,
            crop_bottom: 0.0,
            locked: false,
            flip_h: false,
            flip_v: false,
            rotation_deg: 0.0,
        };
        let b = core_types::LayerTransform {
            x: 0.7,
            y: 0.6,
            w: 0.25,
            h: 0.30,
            opacity: 0.5,
            corner_radius: 20.0,
            crop_left: 0.1,
            crop_top: 0.0,
            crop_right: 0.1,
            crop_bottom: 0.0,
            locked: true,
            flip_h: true,
            flip_v: false,
            rotation_deg: 90.0,
        };
        let mid = interpolate_layer_transform(&a, &b, 0.5);
        assert!((mid.x - 0.35).abs() < 1e-4);
        assert!((mid.w - 0.625).abs() < 1e-4);
        assert!((mid.corner_radius - 10.0).abs() < 1e-4);
    }

    #[test]
    fn simd_nv12_matches_bt709_color_targets() {
        let white = vec![255u8; 32 * 32 * 4];
        let nv12_white = rgba_to_nv12_bt709(&white, 32, 32);
        assert_eq!(nv12_white.len(), 32 * 32 * 3 / 2);
        assert!((234..=236).contains(&nv12_white[0]), "White Y={}", nv12_white[0]);
        let uv_start = 32 * 32;
        assert!((127..=129).contains(&nv12_white[uv_start]), "White U={}", nv12_white[uv_start]);
        assert!((127..=129).contains(&nv12_white[uv_start + 1]), "White V={}", nv12_white[uv_start + 1]);

        let green = vec![0u8, 255, 0, 255].repeat(32 * 32);
        let nv12_green = rgba_to_nv12_bt709(&green, 32, 32);
        assert!((171..=175).contains(&nv12_green[0]), "Green Y={}", nv12_green[0]);
        assert!(nv12_green[uv_start] < 60, "Green U={}", nv12_green[uv_start]);
        assert!(nv12_green[uv_start + 1] < 60, "Green V={}", nv12_green[uv_start + 1]);

        let mut grad = vec![0u8; 64 * 64 * 4];
        for y in 0..64u32 {
            for x in 0..64u32 {
                let i = ((y * 64 + x) * 4) as usize;
                grad[i] = (x * 4) as u8;
                grad[i + 1] = (y * 4) as u8;
                grad[i + 2] = ((x + y) * 2) as u8;
                grad[i + 3] = 255;
            }
        }
        let simd = rgba_to_nv12_bt709(&grad, 64, 64);
        let scalar = rgba_to_nv12_bt709_scalar(&grad, 64, 64);
        let max_diff = simd
            .iter()
            .zip(scalar.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(max_diff <= 2, "Expected SIMD vs scalar BT.709 max diff <= 2, got {max_diff}");
    }

    #[test]
    fn bench_simd_hotpaths_vs_scalar() {
        let w = 1920u32;
        let h = 1080u32;
        let mut frame = vec![0u8; (w as usize) * (h as usize) * 4];
        for (idx, chunk) in frame.chunks_exact_mut(4).enumerate() {
            chunk[0] = (idx % 251) as u8;
            chunk[1] = ((idx * 3) % 241) as u8;
            chunk[2] = ((idx * 7) % 239) as u8;
            chunk[3] = 255;
        }

        let iters = 10u32;

        let t0 = std::time::Instant::now();
        let mut simd_down_len = 0usize;
        for _ in 0..iters {
            let (out, ow, oh) = downscale_rgba(std::hint::black_box(&frame), w, h, 960);
            assert_eq!((ow, oh), (960, 540));
            simd_down_len = out.len();
        }
        let simd_down_ms = t0.elapsed().as_secs_f64() * 1000.0 / f64::from(iters);

        let t1 = std::time::Instant::now();
        let mut scalar_down_len = 0usize;
        for _ in 0..iters {
            let out = downscale_rgba_scalar(std::hint::black_box(&frame), w, h, 960, 540);
            scalar_down_len = out.len();
        }
        let scalar_down_ms = t1.elapsed().as_secs_f64() * 1000.0 / f64::from(iters);
        assert_eq!(simd_down_len, scalar_down_len);

        let t2 = std::time::Instant::now();
        let mut simd_nv12_len = 0usize;
        for _ in 0..iters {
            let nv12 = rgba_to_nv12_bt709(std::hint::black_box(&frame), w, h);
            simd_nv12_len = nv12.len();
        }
        let simd_nv12_ms = t2.elapsed().as_secs_f64() * 1000.0 / f64::from(iters);

        let t3 = std::time::Instant::now();
        let mut scalar_nv12_len = 0usize;
        for _ in 0..iters {
            let nv12 = rgba_to_nv12_bt709_scalar(std::hint::black_box(&frame), w, h);
            scalar_nv12_len = nv12.len();
        }
        let scalar_nv12_ms = t3.elapsed().as_secs_f64() * 1000.0 / f64::from(iters);
        assert_eq!(simd_nv12_len, scalar_nv12_len);

        println!(
            "BENCH downscale_rgba 1080p->540p: SIMD={simd_down_ms:.3} ms vs Scalar={scalar_down_ms:.3} ms (speedup={:.2}x)",
            scalar_down_ms / simd_down_ms.max(0.001)
        );
        println!(
            "BENCH rgba_to_nv12_bt709 1080p: SIMD={simd_nv12_ms:.3} ms vs Scalar={scalar_nv12_ms:.3} ms (speedup={:.2}x)",
            scalar_nv12_ms / simd_nv12_ms.max(0.001)
        );
    }
}
