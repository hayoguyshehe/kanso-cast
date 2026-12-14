use std::collections::HashMap;
use std::net::UdpSocket;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use capture_win::{CapturedFrame, LatestFrameSlot};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

const VRM_RENDER_SIZE: u32 = 480;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VmcBonePose {
    pub pos: [f32; 3],
    pub quat: [f32; 4], // x, y, z, w
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VmcTrackingState {
    pub bones: HashMap<String, VmcBonePose>,
    pub blends: HashMap<String, f32>,
    pub packets_received: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VrmConfig {
    pub model_path: String,
    pub vmc_port: u16,
    pub camera_distance: f32,
    pub camera_y_offset: f32,
    pub model_yaw_deg: f32,
    pub mic_lipsync_enabled: bool,
}

impl Default for VrmConfig {
    fn default() -> Self {
        Self {
            model_path: String::new(),
            vmc_port: 39539,
            camera_distance: 2.4,
            camera_y_offset: 0.0,
            model_yaw_deg: 0.0,
            mic_lipsync_enabled: true,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform3D {
    mvp: [[f32; 4]; 4],
    light_dir: [f32; 4],
    params: [f32; 4], // rim_strength, joy_tint, 0, 0
}

pub struct LoadedVrmMesh {
    pub label: String,
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
}

/// Decodes Pure Rust OSC 1.0 UDP packets from VSeeFace / Waidayo / OpenSeeFace (`/VMC/Ext/*`).
pub fn parse_osc_vmc_packet(packet: &[u8], state: &mut VmcTrackingState) -> bool {
    let Ok((addr, mut cursor)) = read_osc_str(packet, 0) else {
        return false;
    };
    let Ok((tags, next_cursor)) = read_osc_str(packet, cursor) else {
        return false;
    };
    cursor = next_cursor;
    let Some(tags) = tags.strip_prefix(',') else {
        return false;
    };

    #[derive(Debug)]
    enum OscArg {
        Str(String),
        Float(f32),
        Int,
    }

    let mut args = Vec::new();
    for ch in tags.chars() {
        match ch {
            's' => {
                if let Ok((s, nc)) = read_osc_str(packet, cursor) {
                    cursor = nc;
                    args.push(OscArg::Str(s));
                } else {
                    break;
                }
            }
            'f' => {
                if cursor + 4 <= packet.len() {
                    let f = f32::from_be_bytes(packet[cursor..cursor + 4].try_into().unwrap());
                    cursor += 4;
                    args.push(OscArg::Float(f));
                } else {
                    break;
                }
            }
            'i' => {
                if cursor + 4 <= packet.len() {
                    cursor += 4;
                    args.push(OscArg::Int);
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    match addr.as_str() {
        "/VMC/Ext/Bone/Pos" if args.len() >= 8 => {
            if let OscArg::Str(name) = &args[0] {
                let f_at = |i: usize| match args.get(i) {
                    Some(OscArg::Float(v)) => *v,
                    _ => 0.0,
                };
                state.bones.insert(
                    name.clone(),
                    VmcBonePose {
                        pos: [f_at(1), f_at(2), f_at(3)],
                        quat: [f_at(4), f_at(5), f_at(6), f_at(7)],
                    },
                );
                state.packets_received += 1;
                return true;
            }
        }
        "/VMC/Ext/Blend/Val" if args.len() >= 2 => {
            if let (OscArg::Str(name), OscArg::Float(val)) = (&args[0], &args[1]) {
                state.blends.insert(name.clone(), val.clamp(0.0, 1.0));
                state.packets_received += 1;
                return true;
            }
        }
        "/VMC/Ext/Root/Pos" if args.len() >= 8 => {
            state.packets_received += 1;
            return true;
        }
        _ => {}
    }
    false
}

fn read_osc_str(data: &[u8], start: usize) -> Result<(String, usize)> {
    if start >= data.len() {
        return Err(anyhow!("OSC string OOB"));
    }
    let nul_off = data[start..]
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| anyhow!("OSC string missing nul"))?;
    let s = String::from_utf8_lossy(&data[start..start + nul_off]).to_string();
    let total = (nul_off + 1 + 3) & !3;
    Ok((s, start + total))
}

/// Loads `.vrm` or `.glb` model meshes via `gltf`, normalizing scale and grounding centered at origin.
pub fn load_vrm_or_glb_mesh(path: &Path) -> Result<LoadedVrmMesh> {
    let (doc, buffers, _images) = gltf::import(path)?;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut min_p = [f32::MAX; 3];
    let mut max_p = [f32::MIN; 3];

    for mesh in doc.meshes() {
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| Some(&buffers[b.index()]));
            let Some(pos_iter) = reader.read_positions() else {
                continue;
            };
            let base_color = prim.material().pbr_metallic_roughness().base_color_factor();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|n| n.collect())
                .unwrap_or_default();
            let colors: Vec<[f32; 4]> = reader
                .read_colors(0)
                .map(|c| c.into_rgba_f32().collect())
                .unwrap_or_default();

            let base_v = vertices.len() as u32;
            for (i, p) in pos_iter.enumerate() {
                for axis in 0..3 {
                    min_p[axis] = min_p[axis].min(p[axis]);
                    max_p[axis] = max_p[axis].max(p[axis]);
                }
                let n = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
                let c = colors.get(i).copied().unwrap_or(base_color);
                vertices.push(Vertex3D {
                    pos: p,
                    normal: n,
                    color: c,
                });
            }

            if let Some(idx_reader) = reader.read_indices() {
                for idx in idx_reader.into_u32() {
                    indices.push(base_v + idx);
                }
            } else {
                for off in 0..(vertices.len() as u32 - base_v) {
                    indices.push(base_v + off);
                }
            }
        }
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(anyhow!("No drawable mesh primitives found in {:?}", path));
    }

    let center = [
        (min_p[0] + max_p[0]) * 0.5,
        (min_p[1] + max_p[1]) * 0.5,
        (min_p[2] + max_p[2]) * 0.5,
    ];
    let span = (max_p[0] - min_p[0])
        .max(max_p[1] - min_p[1])
        .max(max_p[2] - min_p[2])
        .max(0.01);
    let scale = 1.6 / span;
    for v in &mut vertices {
        v.pos = [
            (v.pos[0] - center[0]) * scale,
            (v.pos[1] - center[1]) * scale,
            (v.pos[2] - center[2]) * scale,
        ];
    }

    Ok(LoadedVrmMesh {
        label: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("avatar.vrm")
            .to_string(),
        vertices,
        indices,
    })
}

/// Built-in procedural 3D MToon cel-shaded stylized mascot mesh so VRM 3D works immediately before choosing a `.vrm` file.
pub fn build_procedural_3d_avatar(mouth_open: f32, blink: f32) -> LoadedVrmMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Main spherical head + hair accent.
    add_uv_sphere(
        &mut vertices,
        &mut indices,
        [0.0, 0.05, 0.0],
        0.58,
        16,
        24,
        [0.92, 0.85, 0.82, 1.0],
    );
    // Stylized cyber visor / bangs top hemisphere.
    add_uv_sphere(
        &mut vertices,
        &mut indices,
        [0.0, 0.16, -0.04],
        0.61,
        12,
        20,
        [0.25, 0.42, 0.92, 1.0],
    );
    // Left & Right Eyes (flattened cleanly when blink increases).
    let eye_sy = (1.0 - blink.clamp(0.0, 0.9)).max(0.15) * 0.09;
    add_box(
        &mut vertices,
        &mut indices,
        [-0.20, 0.06, 0.53],
        [0.09, eye_sy, 0.06],
        [0.13, 0.83, 0.93, 1.0],
    );
    add_box(
        &mut vertices,
        &mut indices,
        [0.20, 0.06, 0.53],
        [0.09, eye_sy, 0.06],
        [0.13, 0.83, 0.93, 1.0],
    );
    // Reactive Mouth driven by Mic / VMC BlendShape `A`.
    let mh = 0.025 + mouth_open.clamp(0.0, 1.0) * 0.085;
    add_box(
        &mut vertices,
        &mut indices,
        [0.0, -0.20, 0.52],
        [0.12, mh, 0.06],
        [0.95, 0.44, 0.65, 1.0],
    );

    LoadedVrmMesh {
        label: "KansoCast Built-in 3D Mascot".to_string(),
        vertices,
        indices,
    }
}

fn add_box(
    verts: &mut Vec<Vertex3D>,
    idxs: &mut Vec<u32>,
    c: [f32; 3],
    half: [f32; 3],
    col: [f32; 4],
) {
    let faces = [
        ([0.0, 0.0, 1.0], [[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]]),
        ([0.0, 0.0, -1.0], [[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]]),
        ([-1.0, 0.0, 0.0], [[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]]),
        ([1.0, 0.0, 0.0], [[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]]),
        ([0.0, 1.0, 0.0], [[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]]),
        ([0.0, -1.0, 0.0], [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]]),
    ];
    for (n, corners) in faces {
        let b = verts.len() as u32;
        for q in corners {
            verts.push(Vertex3D {
                pos: [c[0] + q[0] * half[0], c[1] + q[1] * half[1], c[2] + q[2] * half[2]],
                normal: n,
                color: col,
            });
        }
        idxs.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
}

fn add_uv_sphere(
    verts: &mut Vec<Vertex3D>,
    idxs: &mut Vec<u32>,
    c: [f32; 3],
    radius: f32,
    stacks: u32,
    slices: u32,
    col: [f32; 4],
) {
    let base = verts.len() as u32;
    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        let phi = v * std::f32::consts::PI;
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            let nx = phi.sin() * theta.cos();
            let ny = phi.cos();
            let nz = phi.sin() * theta.sin();
            verts.push(Vertex3D {
                pos: [c[0] + nx * radius, c[1] + ny * radius, c[2] + nz * radius],
                normal: [nx, ny, nz],
                color: col,
            });
        }
    }
    let stride = slices + 1;
    for i in 0..stacks {
        for j in 0..slices {
            let a = base + i * stride + j;
            let b = a + stride;
            idxs.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
}

/// Dedicated offscreen `wgpu 24` MToon cel-shaded 3D renderer allocated lazily ONLY when `mod.vrm-vtuber` is active.
pub struct VrmRenderer3D {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    staging: wgpu::Buffer,
    aligned_bpr: u32,
    size: u32,
}

impl VrmRenderer3D {
    pub fn new(size: u32) -> Result<Self> {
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
        .ok_or_else(|| anyhow!("No wgpu adapter for VRM 3D"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("kanso-vrm-3d"),
                ..Default::default()
            },
            None,
        ))
        .map_err(|e| anyhow!("wgpu device error: {e}"))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kanso-mtoon-wgsl"),
            source: wgpu::ShaderSource::Wgsl(MTOON_WGSL.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vrm-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vrm-uniforms"),
            size: std::mem::size_of::<Uniform3D>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vrm-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vrm-pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vrm-pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex3D>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 24,
                            shader_location: 2,
                        },
                    ],
                }],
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
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vrm-color"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vrm-depth"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth24Plus,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let unaligned_bpr = size * 4;
        let aligned_bpr = (unaligned_bpr + 255) & !255;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vrm-staging"),
            size: u64::from(aligned_bpr * size),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            device,
            queue,
            pipeline,
            uniform_buf,
            bind_group,
            color_tex,
            color_view,
            depth_view,
            staging,
            aligned_bpr,
            size,
        })
    }

    pub fn render_mesh(
        &self,
        mesh: &LoadedVrmMesh,
        mvp: [[f32; 4]; 4],
        joy: f32,
    ) -> Result<Vec<u8>> {
        let u = Uniform3D {
            mvp,
            light_dir: [0.45, 0.72, 0.85, 0.0],
            params: [0.35, joy.clamp(0.0, 1.0), 0.0, 0.0],
        };
        self.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));

        let vbuf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vrm-vb"),
            size: (mesh.vertices.len() * std::mem::size_of::<Vertex3D>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&vbuf, 0, bytemuck::cast_slice(&mesh.vertices));

        let ibuf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vrm-ib"),
            size: (mesh.indices.len() * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&ibuf, 0, bytemuck::cast_slice(&mesh.indices));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vrm-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.indices.len() as u32, 0, 0..1);
        }

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.aligned_bpr),
                    rows_per_image: Some(self.size),
                },
            },
            wgpu::Extent3d {
                width: self.size,
                height: self.size,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = self.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()??;

        let mapped = slice.get_mapped_range();
        let row_bytes = (self.size * 4) as usize;
        let mut rgba = vec![0u8; row_bytes * self.size as usize];
        for y in 0..self.size as usize {
            let s_off = y * self.aligned_bpr as usize;
            let d_off = y * row_bytes;
            rgba[d_off..d_off + row_bytes].copy_from_slice(&mapped[s_off..s_off + row_bytes]);
        }
        drop(mapped);
        self.staging.unmap();
        Ok(rgba)
    }
}

/// Complete VRM 3D VTuber runtime (`mod.vrm-vtuber`) combining VMC UDP receiver, mic lip-sync,
/// glTF/VRM loader, and offscreen transparent `wgpu` renderer.
pub struct VrmVtuberService {
    cfg: Arc<RwLock<VrmConfig>>,
    custom_mesh: Arc<RwLock<Option<LoadedVrmMesh>>>,
    tracking: Arc<RwLock<VmcTrackingState>>,
    mic_db_x100: Arc<AtomicI32>,
    active_expression: Arc<RwLock<Option<(String, Instant)>>>,
    stop_flag: Arc<AtomicBool>,
    udp_handle: Option<JoinHandle<()>>,
    render_handle: Option<JoinHandle<()>>,
    bound_vmc_port: u16,
}

impl VrmVtuberService {
    pub fn start(initial_cfg: VrmConfig, slot: LatestFrameSlot) -> Result<Self> {
        let sock = UdpSocket::bind(("0.0.0.0", initial_cfg.vmc_port))
            .or_else(|_| UdpSocket::bind("0.0.0.0:0"))?;
        let bound_vmc_port = sock.local_addr()?.port();
        sock.set_read_timeout(Some(Duration::from_millis(200)))?;

        let custom_mesh = Arc::new(RwLock::new(
            if !initial_cfg.model_path.trim().is_empty() {
                load_vrm_or_glb_mesh(Path::new(&initial_cfg.model_path)).ok()
            } else {
                None
            },
        ));
        let cfg = Arc::new(RwLock::new(initial_cfg));
        let tracking = Arc::new(RwLock::new(VmcTrackingState::default()));
        let mic_db_x100 = Arc::new(AtomicI32::new(-6000));
        let active_expression = Arc::new(RwLock::new(None));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let u_track = tracking.clone();
        let u_stop = stop_flag.clone();
        let udp_handle = thread::Builder::new()
            .name("kanso-vmc-udp".to_string())
            .spawn(move || {
                let mut buf = [0u8; 2048];
                while !u_stop.load(Ordering::Relaxed) {
                    if let Ok((n, _)) = sock.recv_from(&mut buf) {
                        let mut st = u_track.write();
                        parse_osc_vmc_packet(&buf[..n], &mut st);
                    }
                }
            })?;

        let r_cfg = cfg.clone();
        let r_mesh = custom_mesh.clone();
        let r_track = tracking.clone();
        let r_db = mic_db_x100.clone();
        let r_expr = active_expression.clone();
        let r_stop = stop_flag.clone();
        let render_handle = thread::Builder::new()
            .name("kanso-vrm-3d".to_string())
            .spawn(move || {
                run_vrm_render_loop(slot, r_cfg, r_mesh, r_track, r_db, r_expr, r_stop);
            })?;

        info!("VRM 3D VTuber started (VMC OSC UDP listening on port {bound_vmc_port})");
        Ok(Self {
            cfg,
            custom_mesh,
            tracking,
            mic_db_x100,
            active_expression,
            stop_flag,
            udp_handle: Some(udp_handle),
            render_handle: Some(render_handle),
            bound_vmc_port,
        })
    }

    pub fn vmc_port(&self) -> u16 {
        self.bound_vmc_port
    }

    pub fn config(&self) -> VrmConfig {
        self.cfg.read().clone()
    }

    pub fn set_config(&self, next: VrmConfig) {
        *self.cfg.write() = next;
    }

    pub fn load_model_file(&self, path: &Path) -> Result<String> {
        let mesh = load_vrm_or_glb_mesh(path)?;
        let label = mesh.label.clone();
        *self.custom_mesh.write() = Some(mesh);
        self.cfg.write().model_path = path.to_string_lossy().into_owned();
        Ok(label)
    }

    pub fn clear_custom_model(&self) {
        *self.custom_mesh.write() = None;
        self.cfg.write().model_path.clear();
    }

    pub fn active_model_label(&self) -> String {
        self.custom_mesh
            .read()
            .as_ref()
            .map(|m| m.label.clone())
            .unwrap_or_else(|| "KansoCast Built-in 3D Mascot".to_string())
    }

    pub fn tracking_snapshot(&self) -> VmcTrackingState {
        self.tracking.read().clone()
    }

    pub fn update_mic_db(&self, peak_db: f32) {
        self.mic_db_x100
            .store((peak_db * 100.0).round() as i32, Ordering::Relaxed);
    }

    pub fn trigger_expression(&self, name: &str) {
        *self.active_expression.write() =
            Some((name.to_string(), Instant::now() + Duration::from_secs(3)));
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.udp_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.render_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for VrmVtuberService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_vrm_render_loop(
    slot: LatestFrameSlot,
    cfg: Arc<RwLock<VrmConfig>>,
    custom_mesh: Arc<RwLock<Option<LoadedVrmMesh>>>,
    tracking: Arc<RwLock<VmcTrackingState>>,
    mic_db_x100: Arc<AtomicI32>,
    active_expression: Arc<RwLock<Option<(String, Instant)>>>,
    stop: Arc<AtomicBool>,
) {
    let renderer = match VrmRenderer3D::new(VRM_RENDER_SIZE) {
        Ok(r) => r,
        Err(err) => {
            warn!("VRM offscreen wgpu renderer unavailable: {err}");
            return;
        }
    };
    let started = Instant::now();
    let mut seq = 0u64;

    while !stop.load(Ordering::Relaxed) {
        let cfg_snap = cfg.read().clone();
        let track_snap = tracking.read().clone();
        let mic_db = mic_db_x100.load(Ordering::Relaxed) as f32 / 100.0;

        let vmc_a = track_snap.blends.get("A").copied().unwrap_or(0.0);
        let mic_mouth = if cfg_snap.mic_lipsync_enabled && mic_db > -40.0 {
            ((mic_db + 40.0) / 30.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mouth_open = vmc_a.max(mic_mouth);

        let blink_timer = if (started.elapsed().as_millis() % 3400) < 140 {
            1.0
        } else {
            0.0
        };
        let blink = track_snap
            .blends
            .get("Blink")
            .copied()
            .unwrap_or(blink_timer);

        let mut joy = track_snap.blends.get("Joy").copied().unwrap_or(0.0);
        if let Some((_, until)) = *active_expression.read() {
            if Instant::now() < until {
                joy = 1.0;
            }
        }

        let head_yaw_pitch = track_snap
            .bones
            .get("Head")
            .map(|b| (b.quat[1] * 1.4, b.quat[0] * 1.4))
            .unwrap_or_else(|| {
                let t = started.elapsed().as_secs_f32();
                ((t * 1.1).sin() * 0.14, (t * 0.8).cos() * 0.06)
            });

        let yaw = cfg_snap.model_yaw_deg.to_radians() + head_yaw_pitch.0;
        let pitch = head_yaw_pitch.1;
        let mvp = build_mvp_matrix(yaw, pitch, cfg_snap.camera_distance.max(1.2), cfg_snap.camera_y_offset);

        let guard = custom_mesh.read();
        let proc_mesh;
        let mesh_ref = if let Some(ref m) = *guard {
            m
        } else {
            proc_mesh = build_procedural_3d_avatar(mouth_open, blink);
            &proc_mesh
        };

        if let Ok(rgba) = renderer.render_mesh(mesh_ref, mvp, joy) {
            seq += 1;
            slot.store(CapturedFrame {
                width: VRM_RENDER_SIZE,
                height: VRM_RENDER_SIZE,
                rgba,
                seq,
            });
        }
        drop(guard);
        thread::sleep(Duration::from_millis(33));
    }
}

pub fn build_mvp_matrix(yaw: f32, pitch: f32, dist: f32, cam_y: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (42.0f32.to_radians() * 0.5).tan();
    let near = 0.1f32;
    let far = 50.0f32;
    let proj = [
        [f, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, far / (near - far), -1.0],
        [0.0, 0.0, (near * far) / (near - far), 0.0],
    ];
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    // Model rotates yaw/pitch and shifts away by -dist on Z.
    let mv = [
        [cy, sy * sp, -sy * cp, 0.0],
        [0.0, cp, sp, 0.0],
        [sy, -cy * sp, cy * cp, 0.0],
        [0.0, -cam_y, -dist, 1.0],
    ];
    mat4_mul(proj, mv)
}

fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    out
}

const MTOON_WGSL: &str = r#"
struct Uniform3D {
    mvp: mat4x4<f32>,
    light_dir: vec4<f32>,
    params: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> u: Uniform3D;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = u.mvp * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let l = normalize(u.light_dir.xyz);
    let ndl = dot(n, l);
    let cel = smoothstep(-0.08, 0.08, ndl);
    let shade = mix(in.color.rgb * 0.62, in.color.rgb, cel);
    let rim = pow(clamp(1.0 - abs(n.z), 0.0, 1.0), 2.5) * u.params.x;
    let joy_glow = vec3<f32>(1.0, 0.55, 0.85) * (u.params.y * 0.25);
    return vec4<f32>(clamp(shade + vec3<f32>(0.25, 0.85, 0.98) * rim + joy_glow, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn osc_str(s: &str) -> Vec<u8> {
        let mut out = s.as_bytes().to_vec();
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out
    }

    #[test]
    fn osc_vmc_packet_parses_bones_and_blends() {
        let mut pkt = osc_str("/VMC/Ext/Blend/Val");
        pkt.extend_from_slice(&osc_str(",sf"));
        pkt.extend_from_slice(&osc_str("A"));
        pkt.extend_from_slice(&0.85f32.to_be_bytes());

        let mut st = VmcTrackingState::default();
        assert!(parse_osc_vmc_packet(&pkt, &mut st));
        assert!((st.blends["A"] - 0.85).abs() < 1e-4);

        let mut bone_pkt = osc_str("/VMC/Ext/Bone/Pos");
        bone_pkt.extend_from_slice(&osc_str(",sfffffff"));
        bone_pkt.extend_from_slice(&osc_str("Head"));
        for v in [0.0f32, 1.5, 0.0, 0.1, 0.2, 0.0, 0.97] {
            bone_pkt.extend_from_slice(&v.to_be_bytes());
        }
        assert!(parse_osc_vmc_packet(&bone_pkt, &mut st));
        assert_eq!(st.packets_received, 2);
        assert!((st.bones["Head"].quat[1] - 0.2).abs() < 1e-4);
    }

    #[test]
    fn vrm_wgpu_offscreen_renderer_outputs_transparent_3d_avatar() {
        let renderer = VrmRenderer3D::new(256).expect("wgpu VRM renderer");
        let mesh = build_procedural_3d_avatar(0.6, 0.0);
        let mvp = build_mvp_matrix(0.2, 0.0, 2.4, 0.0);
        let rgba = renderer.render_mesh(&mesh, mvp, 0.5).expect("render 3d");
        assert_eq!(rgba.len(), 256 * 256 * 4);
        assert_eq!(rgba[3], 0, "Background corner must be transparent alpha=0");
        let center = ((128 * 256 + 128) * 4) as usize;
        assert_eq!(rgba[center + 3], 255, "Rendered 3D avatar center must be opaque");
    }
}
