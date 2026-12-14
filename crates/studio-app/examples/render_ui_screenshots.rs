use std::path::{Path, PathBuf};
use std::sync::mpsc;

use core_types::builtin_themes;
use eframe::{egui, egui_wgpu, wgpu};
use egui_wgpu::{Renderer, ScreenDescriptor};
use kansocast_classic::controller::StudioController;
use kansocast_classic::ui::{self, KansoApp};

struct CaptureTarget {
    width: u32,
    height: u32,
    padded_bpr: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
}

impl CaptureTarget {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let unpadded_bpr = width * 4;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kanso-ui-screenshot-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kanso-ui-screenshot-staging"),
            size: u64::from(padded_bpr) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            width,
            height,
            padded_bpr,
            texture,
            view,
            staging,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn capture_shot(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    target: &CaptureTarget,
    ctx: &egui::Context,
    app: &mut KansoApp,
    shot_idx: usize,
    theme_name: &str,
    simple_mode: bool,
    onboarding_open: bool,
    active_dock_tab: &str,
    out_path: &Path,
) {
    let theme = builtin_themes()
        .into_iter()
        .find(|t| t.name == theme_name)
        .unwrap_or_else(|| panic!("Unknown builtin theme: {theme_name}"));

    app.controller.set_theme(theme.clone());
    ui::apply_kanso_theme_from(ctx, &theme);
    app.last_applied_theme = theme.name.clone();
    app.simple_mode = simple_mode;
    app.onboarding_open = onboarding_open;
    app.onboarding_step = 0;
    app.active_dock_tab = active_dock_tab.to_string();
    app.hub_open = true;
    app.optimizer_open = false;

    let mut raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(target.width as f32, target.height as f32),
        )),
        ..Default::default()
    };
    raw_input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(1.0);

    let mut pending_frees: Vec<egui::TextureId> = Vec::new();
    for pass in 0..3 {
        raw_input.time = Some((shot_idx as f64 + 1.0) * 10.0 + pass as f64 * 0.5);
        let full_output = ctx.run(raw_input.clone(), |ctx| app.render_ui(ctx));
        for (id, delta) in &full_output.textures_delta.set {
            renderer.update_texture(device, queue, *id, delta);
        }
        pending_frees.extend(full_output.textures_delta.free);

        if pass == 2 {
            let paint_jobs = ctx.tessellate(full_output.shapes, 1.0);
            let screen_desc = ScreenDescriptor {
                size_in_pixels: [target.width, target.height],
                pixels_per_point: 1.0,
            };

            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kanso-ui-screenshot-encoder"),
            });
            let extra_cmds =
                renderer.update_buffers(device, queue, &mut encoder, &paint_jobs, &screen_desc);

            let bg = ui::BG_ROOT();
            {
                let mut rpass = encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("kanso-ui-screenshot-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &target.view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: f64::from(bg.r()) / 255.0,
                                    g: f64::from(bg.g()) / 255.0,
                                    b: f64::from(bg.b()) / 255.0,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    })
                    .forget_lifetime();

                renderer.render(&mut rpass, &paint_jobs, &screen_desc);
            }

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
                        bytes_per_row: Some(target.padded_bpr),
                        rows_per_image: Some(target.height),
                    },
                },
                wgpu::Extent3d {
                    width: target.width,
                    height: target.height,
                    depth_or_array_layers: 1,
                },
            );

            queue.submit(extra_cmds.into_iter().chain(std::iter::once(encoder.finish())));

            let slice = target.staging.slice(..);
            let (tx, rx) = mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
            device.poll(wgpu::Maintain::Wait);
            rx.recv()
                .expect("staging map recv failed")
                .expect("staging buffer map failed");

            let mapped = slice.get_mapped_range();
            let row_bytes = (target.width as usize) * 4;
            let stride = target.padded_bpr as usize;
            let mut rgba = vec![0u8; row_bytes * (target.height as usize)];
            for y in 0..(target.height as usize) {
                let src_off = y * stride;
                let dst_off = y * row_bytes;
                rgba[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&mapped[src_off..src_off + row_bytes]);
            }
            drop(mapped);
            target.staging.unmap();

            for px in rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }

            image::save_buffer_with_format(
                out_path,
                &rgba,
                target.width,
                target.height,
                image::ColorType::Rgba8,
                image::ImageFormat::Png,
            )
            .expect("failed to write screenshot PNG");
            println!("Saved UI screenshot -> {}", out_path.display());
        }
    }

    for id in pending_frees {
        renderer.free_texture(&id);
    }
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("screenshots"));
    std::fs::create_dir_all(&out_dir).expect("failed to create screenshot directory");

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
    .expect("No compatible wgpu adapter found for headless UI rendering");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("kanso-ui-screenshot"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .expect("Failed to create wgpu device for screenshot rendering");

    let width = 1380u32;
    let height = 860u32;
    let target = CaptureTarget::new(&device, width, height);
    let mut renderer = Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, None, 1, false);

    let controller = StudioController::initialize();
    let original_theme = controller.active_theme();
    let ctx = egui::Context::default();
    let mut app = KansoApp::new_with_ctx(&ctx, controller.clone(), false);

    let shots = [
        (
            "01_sakura_anime_pemula.png",
            "Sakura Pastel (Anime)",
            true,
            false,
            "plugins",
        ),
        (
            "02_showa_retro_pro.png",
            "Showa Kissaten (Retro)",
            false,
            false,
            "discover",
        ),
        (
            "03_yozakura_malam_anime.png",
            "Yozakura Malam (Anime)",
            true,
            false,
            "stream",
        ),
        (
            "04_onboarding_wizard.png",
            "Sakura Pastel (Anime)",
            true,
            true,
            "plugins",
        ),
        (
            "05_tokyo_zine_neobrutal_pemula.png",
            "Tokyo Zine (Neo-Brutalism)",
            true,
            false,
            "plugins",
        ),
        (
            "06_matcha_pop_neobrutal_pro.png",
            "Matcha Pop (Neo-Brutalism)",
            false,
            false,
            "discover",
        ),
        (
            "07_midnight_ink_neobrutal_dark.png",
            "Midnight Ink (Neo-Brutalism)",
            true,
            false,
            "stream",
        ),
        (
            "08_neobrutal_onboarding.png",
            "Tokyo Zine (Neo-Brutalism)",
            true,
            true,
            "plugins",
        ),
    ];

    for (shot_idx, (file_name, theme_name, simple_mode, onboarding_open, dock_tab)) in
        shots.into_iter().enumerate()
    {
        let out_path = out_dir.join(file_name);
        capture_shot(
            &device,
            &queue,
            &mut renderer,
            &target,
            &ctx,
            &mut app,
            shot_idx,
            theme_name,
            simple_mode,
            onboarding_open,
            dock_tab,
            &out_path,
        );
    }

    controller.set_theme(original_theme);
    controller.shutdown();
}
