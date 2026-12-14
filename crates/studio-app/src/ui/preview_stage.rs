use core_types::{
    CanvasPreset, CaptureTargetKind, LayerTransform, OverlayCommand, PluginOverlayBatch, SceneLayer,
};
use egui::{Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::palette::*;
use super::{
    CanvasDragState, DragHandle, KansoApp, AMBER, BG_CARD, BG_CONTROL, BG_PANEL, BORDER_SUBTLE,
    CYAN, INDIGO, ON_ACCENT, ROSE, TEXT_MUTED, TEXT_PRIMARY,
};

fn target_label(target: &CaptureTargetKind) -> String {
    match target {
        CaptureTargetKind::Monitor {
            name,
            width,
            height,
            is_primary,
            ..
        } => {
            let star = if *is_primary { " ★" } else { "" };
            format!("[Display] {name} ({width}×{height}){star}")
        }
        CaptureTargetKind::Window { title, .. } => format!("[Window] {title}"),
    }
}

pub fn show(app: &mut KansoApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let cfg = app.controller.config();
    let stats = app.controller.recording_stats();
    let targets = app.controller.capture_targets();
    let selected = app.controller.selected_target();

    if let Some(frame) = app.controller.latest_preview() {
        if frame.seq != app.last_preview_seq {
            app.last_preview_seq = frame.seq;
            let img = ColorImage::from_rgba_unmultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            match app.preview_texture.as_mut() {
                Some(handle) => handle.set(img, egui::TextureOptions::LINEAR),
                None => {
                    app.preview_texture = Some(ctx.load_texture(
                        "kanso_live_preview",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
    }

    if let Some(port_frame) = app.controller.latest_preview_portrait() {
        if port_frame.seq != app.last_portrait_seq {
            app.last_portrait_seq = port_frame.seq;
            let img = ColorImage::from_rgba_unmultiplied(
                [port_frame.width as usize, port_frame.height as usize],
                &port_frame.rgba,
            );
            match app.preview_texture_portrait.as_mut() {
                Some(handle) => handle.set(img, egui::TextureOptions::LINEAR),
                None => {
                    app.preview_texture_portrait = Some(ctx.load_texture(
                        "kanso_portrait_preview",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
    }

    egui::Frame::new()
        .fill(BG_CARD())
        .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
        .corner_radius(CornerRadius::same(rad(10)))
        .shadow(card_shadow())
        .show(ui, |ui| {
            // Top Toolbar inside Preview Frame
            egui::Frame::new()
                .fill(BG_PANEL())
                .inner_margin(egui::Margin::symmetric(10, 6))
                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} Sumber Layar:", ph::MONITOR))
                                .color(TEXT_MUTED())
                                .size(fs(11.0)),
                        );

                        let selected_text = selected
                            .as_ref()
                            .map(target_label)
                            .unwrap_or_else(|| "Pilih layar atau jendela...".to_string());

                        let combo_w = (ui.available_width() * 0.34).clamp(140.0, 250.0);
                        egui::ComboBox::from_id_salt("capture_target_combo")
                            .selected_text(selected_text)
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                for target in &targets {
                                    let is_sel = selected.as_ref() == Some(target);
                                    if ui.selectable_label(is_sel, target_label(target)).clicked() {
                                        if let Err(err) =
                                            app.controller.select_target(target.clone())
                                        {
                                            app.controller.set_last_error(err.to_string());
                                        }
                                    }
                                }
                            });

                        if ui
                            .button(RichText::new(ph::ARROWS_CLOCKWISE).size(fs(12.0)))
                            .on_hover_text("Muat ulang daftar layar & jendela")
                            .clicked()
                        {
                            app.controller.refresh_targets();
                        }

                        if selected.is_some()
                            && ui
                                .button(RichText::new(ph::STOP_CIRCLE).size(fs(12.0)).color(ROSE()))
                                .on_hover_text("Hentikan tangkapan layar")
                                .clicked()
                        {
                            app.controller.stop_capture();
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let fps_display = if stats.is_recording {
                                stats.current_fps
                            } else {
                                cfg.fps as f32
                            };
                            let res_txt = if cfg.canvas_mode == CanvasPreset::DualPreview {
                                format!("Ganda • {:.0} FPS", fps_display)
                            } else {
                                format!("{}×{} • {:.0} FPS", cfg.width, cfg.height, fps_display)
                            };
                            egui::Frame::new()
                                .fill(BG_CARD())
                                .stroke(Stroke::new(sw(1.0), BORDER_SUBTLE()))
                                .corner_radius(CornerRadius::same(rad(6)))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(res_txt)
                                            .size(fs(10.5))
                                            .color(CYAN())
                                            .monospace(),
                                    );
                                });

                            let sz_btn = egui::Button::new(
                                RichText::new("Garis Aman 9:16")
                                    .size(fs(10.5))
                                    .color(if app.show_safe_zone { CYAN() } else { TEXT_MUTED() }),
                            )
                            .fill(if app.show_safe_zone {
                                tint(CYAN(), 28)
                            } else {
                                BG_CONTROL()
                            });
                            if ui
                                .add(sz_btn)
                                .on_hover_text("Tampilkan batas aman potongan HP vertikal 9:16")
                                .clicked()
                            {
                                app.show_safe_zone = !app.show_safe_zone;
                            }
                        });
                    });
                });

            // Viewport Area
            let avail = ui.available_rect_before_wrap().shrink(10.0);
            if avail.width() < 20.0 || avail.height() < 20.0 {
                return;
            }

            let is_portrait = cfg.canvas_mode.is_portrait();
            let is_dual = cfg.canvas_mode == CanvasPreset::DualPreview;

            let (main_rect, dual_rect) = if is_dual {
                let left_area = Rect::from_min_max(
                    avail.min,
                    Pos2::new(avail.min.x + avail.width() * 0.67, avail.max.y),
                );
                let right_area = Rect::from_min_max(
                    Pos2::new(avail.min.x + avail.width() * 0.69, avail.min.y),
                    avail.max,
                );
                (
                    fit_aspect(left_area, 16.0 / 9.0),
                    Some(fit_aspect(right_area, 9.0 / 16.0)),
                )
            } else if is_portrait {
                (fit_aspect(avail, 9.0 / 16.0), None)
            } else {
                (fit_aspect(avail, 16.0 / 9.0), None)
            };

            let active_scene_id = app.controller.active_scene_id();
            let scenes = app.controller.scenes();
            let active_layers: Vec<SceneLayer> = scenes
                .iter()
                .find(|s| s.id == active_scene_id)
                .map(|s| s.layers.clone())
                .unwrap_or_default();
            let overlays = app.controller.latest_overlays();

            draw_interactive_canvas(
                app,
                ui,
                main_rect,
                is_portrait,
                &active_scene_id,
                &active_layers,
                &overlays,
                app.show_safe_zone && !is_portrait,
                stats.is_recording,
                &stats.encoder_label,
                false,
            );

            if let Some(d_rect) = dual_rect {
                draw_interactive_canvas(
                    app,
                    ui,
                    d_rect,
                    true,
                    &active_scene_id,
                    &active_layers,
                    &overlays,
                    false,
                    stats.is_recording,
                    "9:16 Independent",
                    true,
                );
            }
        });
}

fn fit_aspect(bounds: Rect, aspect: f32) -> Rect {
    let bw = bounds.width().max(1.0);
    let bh = bounds.height().max(1.0);
    let (w, h) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    Rect::from_center_size(bounds.center(), Vec2::new(w, h))
}

#[allow(clippy::too_many_arguments)]
fn draw_interactive_canvas(
    app: &mut KansoApp,
    ui: &mut egui::Ui,
    rect: Rect,
    is_portrait_canvas: bool,
    scene_id: &str,
    layers: &[SceneLayer],
    overlays: &[PluginOverlayBatch],
    show_safe_zone: bool,
    is_recording: bool,
    badge_label: &str,
    is_dual_pane: bool,
) {
    let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    let radius = rad(8) as f32;
    if is_brutalist() {
        ui.painter()
            .rect_filled(rect.translate(Vec2::splat(6.0)), 0.0, hard_ink());
    }
    let backdrop = if app.preview_texture.is_some() {
        Color32::from_rgb(16, 15, 22)
    } else {
        BG_PANEL()
    };
    painter.rect_filled(rect, radius, backdrop);

    let tex_opt = if is_dual_pane {
        app.preview_texture_portrait
            .as_ref()
            .or(app.preview_texture.as_ref())
    } else {
        app.preview_texture.as_ref()
    };

    if let Some(tex) = tex_opt {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(tex.id(), rect, uv, Color32::WHITE);
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Menunggu gambar preview...\nPilih 'Sumber Layar' di atas untuk menangkap layar atau game",
            FontId::proportional(13.5),
            TEXT_MUTED(),
        );
    }

    if show_safe_zone {
        let safe_w = rect.height() * (9.0 / 16.0);
        let safe_rect = Rect::from_center_size(rect.center(), Vec2::new(safe_w, rect.height()));
        painter.rect_stroke(
            safe_rect,
            0.0,
            Stroke::new(sw(1.0), tint(CYAN(), 110)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(safe_rect.left() + 6.0, safe_rect.top() + 6.0),
            Align2::LEFT_TOP,
            "9:16 Safe Zone",
            FontId::proportional(10.0),
            tint(CYAN(), 195),
        );
    }

    for batch in overlays {
        for cmd in &batch.commands {
            draw_overlay_command(&painter, rect, cmd);
        }
    }

    // Handle pointer interaction for Visual Canvas Editing
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let primary_down = ui.input(|i| i.pointer.primary_down());

    if primary_pressed {
        if let Some(pos) = pointer_pos {
            if rect.contains(pos) {
                // First check if user grabbed a corner handle of the currently selected layer
                let mut started_drag = false;
                if let Some(ref sel_id) = app.selected_layer_id {
                    if app.editing_portrait_canvas == is_portrait_canvas {
                        if let Some(sel_layer) = layers.iter().find(|l| &l.id == sel_id && l.enabled)
                        {
                            let tr = sel_layer.transform_for(is_portrait_canvas);
                            let lr = transform_to_screen_rect(rect, tr);
                            if !tr.locked {
                                if let Some(handle) = hit_test_handles(lr, pos) {
                                    app.drag_state = Some(CanvasDragState {
                                        scene_id: scene_id.to_string(),
                                        layer_id: sel_layer.id.clone(),
                                        is_portrait: is_portrait_canvas,
                                        handle,
                                        start_pos: pos,
                                        start_transform: tr.clone(),
                                    });
                                    started_drag = true;
                                }
                            }
                        }
                    }
                }

                // Otherwise hit-test enabled layers top-to-bottom to select & drag
                if !started_drag {
                    if let Some(hit) = layers.iter().rev().find(|l| {
                        l.enabled && transform_to_screen_rect(rect, l.transform_for(is_portrait_canvas)).contains(pos)
                    }) {
                        app.selected_layer_id = Some(hit.id.clone());
                        app.editing_portrait_canvas = is_portrait_canvas;
                        let tr = hit.transform_for(is_portrait_canvas);
                        if !tr.locked {
                            app.drag_state = Some(CanvasDragState {
                                scene_id: scene_id.to_string(),
                                layer_id: hit.id.clone(),
                                is_portrait: is_portrait_canvas,
                                handle: DragHandle::Move,
                                start_pos: pos,
                                start_transform: tr.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    let mut snap_x_line: Option<f32> = None;
    let mut snap_y_line: Option<f32> = None;

    if primary_down {
        if let (Some(ref drag), Some(pos)) = (&app.drag_state, pointer_pos) {
            if drag.is_portrait == is_portrait_canvas && drag.scene_id == scene_id {
                let dx = (pos.x - drag.start_pos.x) / rect.width().max(1.0);
                let dy = (pos.y - drag.start_pos.y) / rect.height().max(1.0);
                let mut next = drag.start_transform.clone();

                match drag.handle {
                    DragHandle::Move => {
                        let (sx, gx) = snap_axis(drag.start_transform.x + dx, next.w);
                        let (sy, gy) = snap_axis(drag.start_transform.y + dy, next.h);
                        next.x = sx;
                        next.y = sy;
                        snap_x_line = gx;
                        snap_y_line = gy;
                    }
                    DragHandle::BottomRight => {
                        next.w = (drag.start_transform.w + dx).clamp(0.05, 1.5);
                        next.h = (drag.start_transform.h + dy).clamp(0.05, 1.5);
                    }
                    DragHandle::TopLeft => {
                        let new_x = (drag.start_transform.x + dx)
                            .min(drag.start_transform.x + drag.start_transform.w - 0.05);
                        let new_y = (drag.start_transform.y + dy)
                            .min(drag.start_transform.y + drag.start_transform.h - 0.05);
                        next.w = (drag.start_transform.w - (new_x - drag.start_transform.x))
                            .clamp(0.05, 1.5);
                        next.h = (drag.start_transform.h - (new_y - drag.start_transform.y))
                            .clamp(0.05, 1.5);
                        next.x = new_x;
                        next.y = new_y;
                    }
                    DragHandle::TopRight => {
                        let new_y = (drag.start_transform.y + dy)
                            .min(drag.start_transform.y + drag.start_transform.h - 0.05);
                        next.w = (drag.start_transform.w + dx).clamp(0.05, 1.5);
                        next.h = (drag.start_transform.h - (new_y - drag.start_transform.y))
                            .clamp(0.05, 1.5);
                        next.y = new_y;
                    }
                    DragHandle::BottomLeft => {
                        let new_x = (drag.start_transform.x + dx)
                            .min(drag.start_transform.x + drag.start_transform.w - 0.05);
                        next.w = (drag.start_transform.w - (new_x - drag.start_transform.x))
                            .clamp(0.05, 1.5);
                        next.h = (drag.start_transform.h + dy).clamp(0.05, 1.5);
                        next.x = new_x;
                    }
                }

                app.controller.update_layer_transform(
                    &drag.scene_id,
                    &drag.layer_id,
                    drag.is_portrait,
                    next,
                );
            }
        }
    } else if app.drag_state.is_some() {
        app.drag_state = None;
        app.controller.save_profile();
    }

    // Draw magnetic snap guides
    if let Some(sx) = snap_x_line {
        let px = rect.left() + sx * rect.width();
        painter.line_segment(
            [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
            Stroke::new(sw(1.0), CYAN()),
        );
    }
    if let Some(sy) = snap_y_line {
        let py = rect.top() + sy * rect.height();
        painter.line_segment(
            [Pos2::new(rect.left(), py), Pos2::new(rect.right(), py)],
            Stroke::new(sw(1.0), CYAN()),
        );
    }

    // Draw Selection Bounding Box + Corner Handles on the active canvas
    if app.editing_portrait_canvas == is_portrait_canvas {
        if let Some(ref sel_id) = app.selected_layer_id {
            if let Some(sel) = layers.iter().find(|l| &l.id == sel_id && l.enabled) {
                let tr = sel.transform_for(is_portrait_canvas);
                let sel_rect = transform_to_screen_rect(rect, tr);
                let box_col = if tr.locked { AMBER() } else { CYAN() };
                painter.rect_stroke(
                    sel_rect,
                    0.0,
                    Stroke::new(1.5_f32, box_col),
                    egui::StrokeKind::Inside,
                );
                if !tr.locked {
                    for pt in [
                        sel_rect.left_top(),
                        sel_rect.right_top(),
                        sel_rect.left_bottom(),
                        sel_rect.right_bottom(),
                    ] {
                        let hr = Rect::from_center_size(pt, Vec2::splat(9.0));
                        painter.rect_filled(hr, 2.0, CYAN());
                        painter.rect_stroke(
                            hr,
                            2.0,
                            Stroke::new(sw(1.0), Color32::BLACK),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            }
        }
    }

    // Outer border (highlights active edited canvas in Dual mode)
    let border_col = if is_dual_pane && app.editing_portrait_canvas {
        CYAN()
    } else if is_dual_pane {
        INDIGO()
    } else if !is_dual_pane && !app.editing_portrait_canvas {
        CYAN()
    } else {
        BORDER_SUBTLE()
    };
    let outer_stroke = if is_brutalist() {
        Stroke::new(2.5_f32, BORDER_SUBTLE())
    } else {
        Stroke::new(sw(1.0), border_col)
    };
    painter.rect_stroke(
        rect,
        radius,
        outer_stroke,
        egui::StrokeKind::Inside,
    );
    if is_brutalist() {
        let stamp_txt = format!("STAGE • {badge_label}");
        let galley = painter.layout_no_wrap(stamp_txt, FontId::proportional(10.5), ON_ACCENT());
        let stamp_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
            galley.size() + Vec2::new(14.0, 6.0),
        );
        painter.rect_filled(stamp_rect, 0.0, CYAN());
        painter.rect_stroke(
            stamp_rect,
            0.0,
            Stroke::new(2.0_f32, BORDER_SUBTLE()),
            egui::StrokeKind::Inside,
        );
        painter.galley(stamp_rect.min + Vec2::new(7.0, 3.0), galley, ON_ACCENT());
    }
    if is_retro() {
        let b = 12.0;
        let corners = [
            (rect.left_top(), Pos2::new(b, 0.0), Pos2::new(0.0, b)),
            (rect.right_top(), Pos2::new(-b, 0.0), Pos2::new(0.0, b)),
            (rect.left_bottom(), Pos2::new(b, 0.0), Pos2::new(0.0, -b)),
            (rect.right_bottom(), Pos2::new(-b, 0.0), Pos2::new(0.0, -b)),
        ];
        for (c, dx, dy) in corners {
            painter.line_segment([c, c + dx.to_vec2()], Stroke::new(2.0_f32, border_col));
            painter.line_segment([c, c + dy.to_vec2()], Stroke::new(2.0_f32, border_col));
        }
    }

    if resp.hovered() && app.drag_state.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }

    if is_recording || is_dual_pane {
        let text = if is_dual_pane {
            "9:16 Independent".to_string()
        } else {
            format!("REC • {badge_label}")
        };
        let bg = if is_dual_pane { INDIGO() } else { ROSE() };
        let pos = Pos2::new(rect.left() + 10.0, rect.bottom() - 26.0);
        let badge_rect = Rect::from_min_size(pos, Vec2::new(175.0, 18.0));
        painter.rect_filled(badge_rect, 4.0, bg);
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(10.5),
            ON_ACCENT(),
        );
    }
}

fn transform_to_screen_rect(canvas: Rect, tr: &LayerTransform) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            canvas.left() + tr.x * canvas.width(),
            canvas.top() + tr.y * canvas.height(),
        ),
        Vec2::new(tr.w * canvas.width(), tr.h * canvas.height()),
    )
}

fn hit_test_handles(sel_rect: Rect, pos: Pos2) -> Option<DragHandle> {
    let corners = [
        (sel_rect.left_top(), DragHandle::TopLeft),
        (sel_rect.right_top(), DragHandle::TopRight),
        (sel_rect.left_bottom(), DragHandle::BottomLeft),
        (sel_rect.right_bottom(), DragHandle::BottomRight),
    ];
    for (pt, handle) in corners {
        if pt.distance(pos) <= 10.0 {
            return Some(handle);
        }
    }
    None
}

fn snap_axis(pos: f32, size: f32) -> (f32, Option<f32>) {
    let thresh = 0.015;
    if pos.abs() < thresh {
        return (0.0, Some(0.0));
    }
    if ((pos + size) - 1.0).abs() < thresh {
        return (1.0 - size, Some(1.0));
    }
    let center = pos + size * 0.5;
    if (center - 0.5).abs() < thresh {
        return (0.5 - size * 0.5, Some(0.5));
    }
    (pos.clamp(-0.5, 1.0 - 0.05), None)
}

fn draw_overlay_command(painter: &egui::Painter, canvas: Rect, cmd: &OverlayCommand) {
    let to_c32 = |c: [u8; 4]| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);

    match cmd {
        OverlayCommand::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
        } => {
            let r = Rect::from_min_size(
                Pos2::new(canvas.left() + x * canvas.width(), canvas.top() + y * canvas.height()),
                Vec2::new(w * canvas.width(), h * canvas.height()),
            );
            painter.rect_filled(r, *radius, to_c32(*color));
        }
        OverlayCommand::Text {
            x,
            y,
            text,
            size,
            color,
            bg,
        } => {
            let pos = Pos2::new(
                canvas.left() + x * canvas.width(),
                canvas.top() + y * canvas.height(),
            );
            let font =
                FontId::proportional((*size * (canvas.height() / 540.0)).clamp(10.0, 32.0));
            let galley = painter.layout_no_wrap(text.clone(), font, to_c32(*color));
            if let Some(bg_col) = bg {
                let pad = Vec2::new(8.0, 4.0);
                let bg_rect = Rect::from_min_size(pos, galley.size() + pad * 2.0);
                painter.rect_filled(bg_rect, 6.0, to_c32(*bg_col));
                painter.galley(pos + pad, galley, to_c32(*color));
            } else {
                painter.galley(pos, galley, to_c32(*color));
            }
        }
        OverlayCommand::Badge {
            x,
            y,
            title,
            subtitle,
            accent,
        } => {
            let bw = (canvas.width() * 0.34).clamp(180.0, 360.0);
            let bh = 54.0;
            let cx = canvas.left() + x * canvas.width();
            let top = canvas.top() + y * canvas.height();
            let r = Rect::from_min_size(Pos2::new(cx - bw * 0.5, top), Vec2::new(bw, bh));
            painter.rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(15, 23, 42, 235));
            painter.rect_stroke(
                r,
                10.0,
                Stroke::new(1.5_f32, to_c32(*accent)),
                egui::StrokeKind::Inside,
            );

            let strip = Rect::from_min_size(r.min, Vec2::new(6.0, bh));
            painter.rect_filled(strip, 3.0, to_c32(*accent));
            painter.text(
                Pos2::new(r.left() + 16.0, r.top() + 11.0),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(13.0),
                TEXT_PRIMARY(),
            );
            painter.text(
                Pos2::new(r.left() + 16.0, r.top() + 30.0),
                Align2::LEFT_TOP,
                subtitle,
                FontId::proportional(11.0),
                to_c32(*accent),
            );
        }
        OverlayCommand::Bar {
            x,
            y,
            w,
            h,
            label,
            progress,
            fill,
            bg,
        } => {
            let r = Rect::from_min_size(
                Pos2::new(canvas.left() + x * canvas.width(), canvas.top() + y * canvas.height()),
                Vec2::new(
                    (w * canvas.width()).max(110.0),
                    (h * canvas.height()).max(22.0),
                ),
            );
            painter.rect_filled(r, 6.0, to_c32(*bg));
            let p = progress.clamp(0.0, 1.0);
            if p > 0.01 {
                let fill_r = Rect::from_min_size(r.min, Vec2::new(r.width() * p, r.height()));
                painter.rect_filled(fill_r, 6.0, to_c32(*fill));
            }
            painter.rect_stroke(
                r,
                6.0,
                Stroke::new(sw(1.0), Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
    }
}
