use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::mpsc;

use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use core_types::{LayerFilter, LayerTransform, TransitionKind};

const MAX_LAYERS: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerUniforms {
    rect: [f32; 4],      // x, y, w, h
    crop: [f32; 4],      // left, top, right, bottom
    params: [f32; 4],    // opacity, corner_radius_px, quad_w_px, quad_h_px
    chroma: [f32; 4],    // key_r, key_g, key_b, chroma_enabled
    color_adj: [f32; 4], // similarity, smoothness, brightness, contrast
    extra: [f32; 4],     // saturation, 0, 0, 0
    enhance_a: [f32; 4], // enabled, exposure, temperature, tint
    enhance_b: [f32; 4], // skin_smooth, sharpen, lut_preset, bg_blur_strength
    enhance_c: [f32; 4], // bg_blur_mode, texel_w, texel_h, 0.0
    privacy_rect: [f32; 4],   // x, y, w, h
    privacy_params: [f32; 4], // enabled, strength, pixelate, 0.0
}

/// Input descriptor for a single composited RGBA8 layer inside a render pass.
pub struct GpuLayerInput<'a> {
    pub id: &'a str,
    pub rgba: &'a [u8],
    pub src_w: u32,
    pub src_h: u32,
    pub seq: u64,
    pub transform: &'a LayerTransform,
    pub filter: &'a LayerFilter,
}

struct CachedSourceTexture {
    width: u32,
    height: u32,
    last_seq: u64,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct CachedRenderTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
    aligned_bpr: u32,
    nv12_storage: wgpu::Buffer,
    nv12_staging: wgpu::Buffer,
    #[allow(dead_code)]
    nv12_dims: wgpu::Buffer,
    nv12_bind_group: wgpu::BindGroup,
    nv12_bytes: usize,
}

/// Headless `wgpu 24` multi-layer GPU compositor supporting Chroma Key, crop, rounded corners,
/// color grading, GPU BT.709 NV12 conversion, and dual-canvas (`16:9` + `9:16`) simultaneous rendering.
pub struct GpuCompositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    nv12_luma_pipeline: wgpu::ComputePipeline,
    nv12_chroma_pipeline: wgpu::ComputePipeline,
    nv12_bgl: wgpu::BindGroupLayout,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buffer: wgpu::Buffer,
    uniform_stride: usize,
    uniform_staging: Vec<u8>,
    sources: HashMap<String, CachedSourceTexture>,
    targets: HashMap<(u32, u32), CachedRenderTarget>,
}

impl GpuCompositor {
    pub fn new() -> Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or_else(|| anyhow!("No compatible wgpu adapter found"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("kanso-gpu-compositor"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| anyhow!("Failed to create wgpu device: {e}"))?;

        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(256) as usize;
        let uniform_size = std::mem::size_of::<LayerUniforms>();
        let uniform_stride = align_up(uniform_size, min_align);

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-layer-uniforms"),
            size: (uniform_stride * MAX_LAYERS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kanso-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kanso-layer-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(uniform_size as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kanso-layer-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("layer.wgsl").into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kanso-layer-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kanso-layer-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let nv12_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kanso-rgba-to-nv12-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("rgba_to_nv12.wgsl").into()),
        });
        let nv12_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kanso-nv12-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(16),
                    },
                    count: None,
                },
            ],
        });
        let nv12_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kanso-nv12-pl-layout"),
            bind_group_layouts: &[&nv12_bgl],
            push_constant_ranges: &[],
        });
        let nv12_luma_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("kanso-nv12-luma"),
                layout: Some(&nv12_pl_layout),
                module: &nv12_shader,
                entry_point: Some("cs_luma"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
        let nv12_chroma_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("kanso-nv12-chroma"),
                layout: Some(&nv12_pl_layout),
                module: &nv12_shader,
                entry_point: Some("cs_chroma"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

        Ok(Self {
            device,
            queue,
            pipeline,
            nv12_luma_pipeline,
            nv12_chroma_pipeline,
            nv12_bgl,
            bind_group_layout,
            sampler,
            uniform_buffer,
            uniform_stride,
            uniform_staging: vec![0u8; uniform_stride * MAX_LAYERS],
            sources: HashMap::new(),
            targets: HashMap::new(),
        })
    }

    /// Renders `layers` in Z-order into an `(out_w, out_h)` RGBA8 frame buffer on the GPU.
    pub fn render_layers(
        &mut self,
        out_w: u32,
        out_h: u32,
        layers: &[GpuLayerInput<'_>],
    ) -> Result<Vec<u8>> {
        if out_w == 0 || out_h == 0 {
            anyhow::bail!("Invalid output dimensions {out_w}x{out_h}");
        }

        let draw_list = self.prepare_and_draw_layers(out_w, out_h, layers);

        let target = self
            .targets
            .get(&(out_w, out_h))
            .expect("render target initialized");

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kanso-compositor-encoder"),
            });
        self.encode_render_pass_draw_list(&mut encoder, target, &draw_list);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &target.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.aligned_bpr),
                    rows_per_image: Some(out_h),
                },
            },
            wgpu::Extent3d {
                width: out_w,
                height: out_h,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(Some(encoder.finish()));

        let slice = target.staging.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| anyhow!("GPU readback channel error: {e}"))?
            .map_err(|e| anyhow!("GPU staging buffer map failed: {e}"))?;

        let mapped = slice.get_mapped_range();
        let row_bytes = (out_w as usize) * 4;
        let aligned_bpr = target.aligned_bpr as usize;
        let mut out = vec![0u8; row_bytes * (out_h as usize)];

        for y in 0..(out_h as usize) {
            let src_off = y * aligned_bpr;
            let dst_off = y * row_bytes;
            out[dst_off..dst_off + row_bytes]
                .copy_from_slice(&mapped[src_off..src_off + row_bytes]);
        }

        drop(mapped);
        target.staging.unmap();
        Ok(out)
    }

    /// Renders `layers` on the GPU and converts the output render target directly to BT.709 NV12
    /// in a GPU compute pass (`62.5%` smaller readback than RGBA8, avoiding FFmpeg CPU `swscale`).
    pub fn render_layers_nv12(
        &mut self,
        out_w: u32,
        out_h: u32,
        layers: &[GpuLayerInput<'_>],
        also_rgba: bool,
    ) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
        if out_w == 0 || out_h == 0 || out_w % 4 != 0 || out_h % 2 != 0 {
            anyhow::bail!("NV12 shader requires dimensions divisible by 4x2, got {out_w}x{out_h}");
        }

        let draw_list = self.prepare_and_draw_layers(out_w, out_h, layers);
        let target = self
            .targets
            .get(&(out_w, out_h))
            .expect("render target initialized");

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kanso-compositor-nv12-encoder"),
            });

        self.encode_render_pass_draw_list(&mut encoder, target, &draw_list);

        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("kanso-nv12-compute-pass"),
                timestamp_writes: None,
            });
            let words_x = out_w / 4;
            cpass.set_bind_group(0, &target.nv12_bind_group, &[]);
            cpass.set_pipeline(&self.nv12_luma_pipeline);
            cpass.dispatch_workgroups(words_x.div_ceil(8), out_h.div_ceil(8), 1);

            cpass.set_pipeline(&self.nv12_chroma_pipeline);
            cpass.dispatch_workgroups(words_x.div_ceil(8), (out_h / 2).div_ceil(8), 1);
        }

        encoder.copy_buffer_to_buffer(
            &target.nv12_storage,
            0,
            &target.nv12_staging,
            0,
            target.nv12_bytes as u64,
        );

        if also_rgba {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &target.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &target.staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(target.aligned_bpr),
                        rows_per_image: Some(out_h),
                    },
                },
                wgpu::Extent3d {
                    width: out_w,
                    height: out_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        self.queue.submit(Some(encoder.finish()));

        let nv12_slice = target.nv12_staging.slice(..);
        let (tx1, rx1) = mpsc::channel();
        nv12_slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx1.send(res);
        });

        let rgba_rx = if also_rgba {
            let rslice = target.staging.slice(..);
            let (tx2, rx2) = mpsc::channel();
            rslice.map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx2.send(res);
            });
            Some(rx2)
        } else {
            None
        };

        self.device.poll(wgpu::Maintain::Wait);
        rx1.recv()
            .map_err(|e| anyhow!("NV12 readback error: {e}"))?
            .map_err(|e| anyhow!("NV12 map failed: {e}"))?;

        let nv12 = {
            let mapped = nv12_slice.get_mapped_range();
            mapped[..target.nv12_bytes].to_vec()
        };
        target.nv12_staging.unmap();

        let rgba_out = if let Some(rx2) = rgba_rx {
            rx2.recv()
                .map_err(|e| anyhow!("RGBA readback error: {e}"))?
                .map_err(|e| anyhow!("RGBA map failed: {e}"))?;
            let mapped = target.staging.slice(..).get_mapped_range();
            let row_bytes = (out_w as usize) * 4;
            let aligned_bpr = target.aligned_bpr as usize;
            let mut out = vec![0u8; row_bytes * (out_h as usize)];
            for y in 0..(out_h as usize) {
                let src_off = y * aligned_bpr;
                let dst_off = y * row_bytes;
                out[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&mapped[src_off..src_off + row_bytes]);
            }
            drop(mapped);
            target.staging.unmap();
            Some(out)
        } else {
            None
        };

        Ok((nv12, rgba_out))
    }

    fn prepare_and_draw_layers(
        &mut self,
        out_w: u32,
        out_h: u32,
        layers: &[GpuLayerInput<'_>],
    ) -> Vec<(String, usize)> {
        self.ensure_render_target(out_w, out_h);

        let mut draw_list: Vec<(String, usize)> = Vec::new();
        for layer in layers.iter().take(MAX_LAYERS) {
            let expected = (layer.src_w as usize) * (layer.src_h as usize) * 4;
            if layer.src_w == 0
                || layer.src_h == 0
                || layer.rgba.len() < expected
                || layer.transform.w <= 0.001
                || layer.transform.h <= 0.001
                || layer.transform.opacity <= 0.001
            {
                continue;
            }

            self.upload_source_texture(
                layer.id,
                layer.src_w,
                layer.src_h,
                layer.seq,
                &layer.rgba[..expected],
            );

            let uniforms = LayerUniforms {
                rect: [
                    layer.transform.x,
                    layer.transform.y,
                    layer.transform.w,
                    layer.transform.h,
                ],
                crop: [
                    layer.transform.crop_left,
                    layer.transform.crop_top,
                    layer.transform.crop_right,
                    layer.transform.crop_bottom,
                ],
                params: [
                    layer.transform.opacity.clamp(0.0, 1.0),
                    layer.transform.corner_radius.max(0.0),
                    (layer.transform.w * out_w as f32).max(2.0),
                    (layer.transform.h * out_h as f32).max(2.0),
                ],
                chroma: [
                    layer.filter.chroma_key_color[0] as f32 / 255.0,
                    layer.filter.chroma_key_color[1] as f32 / 255.0,
                    layer.filter.chroma_key_color[2] as f32 / 255.0,
                    if layer.filter.chroma_key_enabled {
                        1.0
                    } else {
                        0.0
                    },
                ],
                color_adj: [
                    layer.filter.chroma_similarity,
                    layer.filter.chroma_smoothness,
                    layer.filter.brightness,
                    layer.filter.contrast,
                ],
                extra: [
                    layer.filter.saturation,
                    if layer.transform.flip_h { 1.0 } else { 0.0 },
                    if layer.transform.flip_v { 1.0 } else { 0.0 },
                    layer.transform.rotation_deg.to_radians(),
                ],
                enhance_a: [
                    if layer.filter.enhance.enabled {
                        1.0
                    } else {
                        0.0
                    },
                    layer.filter.enhance.exposure,
                    layer.filter.enhance.temperature,
                    layer.filter.enhance.tint,
                ],
                enhance_b: [
                    layer.filter.enhance.skin_smooth,
                    layer.filter.enhance.sharpen,
                    layer.filter.enhance.lut_preset as f32,
                    layer.filter.enhance.bg_blur_strength,
                ],
                enhance_c: [
                    layer.filter.enhance.bg_blur_mode as f32,
                    1.0 / (layer.src_w.max(1) as f32),
                    1.0 / (layer.src_h.max(1) as f32),
                    0.0,
                ],
                privacy_rect: [
                    layer.filter.privacy_blur.x,
                    layer.filter.privacy_blur.y,
                    layer.filter.privacy_blur.w,
                    layer.filter.privacy_blur.h,
                ],
                privacy_params: [
                    if layer.filter.privacy_blur.enabled {
                        1.0
                    } else {
                        0.0
                    },
                    layer.filter.privacy_blur.strength,
                    if layer.filter.privacy_blur.pixelate {
                        1.0
                    } else {
                        0.0
                    },
                    0.0,
                ],
            };

            let off = draw_list.len() * self.uniform_stride;
            let bytes = bytemuck::bytes_of(&uniforms);
            self.uniform_staging[off..off + bytes.len()].copy_from_slice(bytes);
            draw_list.push((layer.id.to_string(), off));
        }

        if !draw_list.is_empty() {
            let write_len = draw_list.len() * self.uniform_stride;
            self.queue
                .write_buffer(&self.uniform_buffer, 0, &self.uniform_staging[..write_len]);
        }

        draw_list
    }

    fn encode_render_pass_draw_list(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &CachedRenderTarget,
        draw_list: &[(String, usize)],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kanso-compositor-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 8.0 / 255.0,
                        g: 10.0 / 255.0,
                        b: 15.0 / 255.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        pass.set_pipeline(&self.pipeline);
        for (id, offset) in draw_list {
            if let Some(src) = self.sources.get(id) {
                pass.set_bind_group(0, &src.bind_group, &[*offset as u32]);
                pass.draw(0..6, 0..1);
            }
        }
    }

    fn upload_source_texture(&mut self, id: &str, w: u32, h: u32, seq: u64, rgba: &[u8]) {
        let needs_recreate = match self.sources.get(id) {
            Some(existing) => existing.width != w || existing.height != h,
            None => true,
        };

        if needs_recreate {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(id),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(id),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.uniform_buffer,
                            offset: 0,
                            size: NonZeroU64::new(std::mem::size_of::<LayerUniforms>() as u64),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.sources.insert(
                id.to_string(),
                CachedSourceTexture {
                    width: w,
                    height: h,
                    last_seq: u64::MAX,
                    texture,
                    bind_group,
                },
            );
        }

        let entry = self.sources.get_mut(id).expect("source texture inserted");
        if seq == 0 || entry.last_seq != seq {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &entry.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            entry.last_seq = seq;
        }
    }

    fn ensure_render_target(&mut self, w: u32, h: u32) {
        if self.targets.contains_key(&(w, h)) {
            return;
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kanso-render-target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let unaligned_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let aligned_bpr = ((unaligned_bpr + align - 1) / align) * align;

        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-readback-staging"),
            size: u64::from(aligned_bpr) * u64::from(h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let nv12_bytes = ((w as usize) * (h as usize) * 3) / 2;
        let nv12_padded = align_up(nv12_bytes.max(16), 16);
        let nv12_storage = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-nv12-storage"),
            size: nv12_padded as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let nv12_staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-nv12-staging"),
            size: nv12_padded as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dims_data: [u32; 4] = [w, h, (w * h) / 4, 0];
        let nv12_dims = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-nv12-dims"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&nv12_dims, 0, bytemuck::cast_slice(&dims_data));

        let nv12_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kanso-nv12-bg"),
            layout: &self.nv12_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: nv12_storage.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: nv12_dims.as_entire_binding(),
                },
            ],
        });

        self.targets.insert(
            (w, h),
            CachedRenderTarget {
                texture,
                view,
                staging,
                aligned_bpr,
                nv12_storage,
                nv12_staging,
                nv12_dims,
                nv12_bind_group,
                nv12_bytes,
            },
        );
    }
}

/// Blends two same-sized RGBA8 frames during an active Scene Transition (`Cut`, `Fade`, `SlideLeft`).
pub fn blend_transition_frames(
    prev: &[u8],
    next: &[u8],
    w: u32,
    h: u32,
    kind: TransitionKind,
    t: f32,
) -> Vec<u8> {
    let needed = (w as usize) * (h as usize) * 4;
    if prev.len() < needed || next.len() < needed || kind == TransitionKind::Cut || t >= 1.0 {
        return next[..needed.min(next.len())].to_vec();
    }
    if t <= 0.0 {
        return prev[..needed].to_vec();
    }

    let mut out = vec![0u8; needed];
    match kind {
        TransitionKind::Cut => out.copy_from_slice(&next[..needed]),
        TransitionKind::Fade | TransitionKind::MoveMorph => {
            let alpha = (t.clamp(0.0, 1.0) * 256.0).round() as u32;
            let inv = 256 - alpha;
            for i in 0..needed {
                out[i] = ((prev[i] as u32 * inv + next[i] as u32 * alpha) >> 8) as u8;
            }
        }
        TransitionKind::SlideLeft => {
            let row_bytes = (w as usize) * 4;
            let shift = ((w as f32 * t.clamp(0.0, 1.0)).round() as usize).min(w as usize);
            let split_bytes = (w as usize - shift) * 4;
            let shift_bytes = shift * 4;

            for y in 0..(h as usize) {
                let row_off = y * row_bytes;
                if split_bytes > 0 {
                    out[row_off..row_off + split_bytes]
                        .copy_from_slice(&prev[row_off + shift_bytes..row_off + row_bytes]);
                }
                if shift_bytes > 0 {
                    out[row_off + split_bytes..row_off + row_bytes]
                        .copy_from_slice(&next[row_off..row_off + shift_bytes]);
                }
            }
        }
    }
    out
}

#[inline]
fn align_up(value: usize, align: usize) -> usize {
    ((value + align - 1) / align) * align
}
