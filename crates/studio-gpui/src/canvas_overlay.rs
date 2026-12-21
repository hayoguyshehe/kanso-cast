use core_types::LayerTransform;
use gpui::{
    Context, CursorStyle, Div, FontWeight, MouseButton, MouseDownEvent, SharedString, div,
    prelude::*, px,
};

use crate::app::KansoCastApp;
use crate::icons::{self, ph_icon};
use crate::live_dock::ActiveDrag;
use crate::theme::{ThemeTokens, hsla_rgb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResizeCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug)]
pub struct SnapResult {
    pub transform: LayerTransform,
    pub snap_x: Option<f32>,
    pub snap_y: Option<f32>,
}

pub fn snap_transform(mut tr: LayerTransform, is_portrait: bool, snap_enabled: bool) -> SnapResult {
    tr.w = tr.w.clamp(0.08, 1.0);
    tr.h = tr.h.clamp(0.08, 1.0);
    tr.x = tr.x.clamp(-0.20, 0.95);
    tr.y = tr.y.clamp(-0.20, 0.95);

    let mut snap_x = None;
    let mut snap_y = None;

    if !snap_enabled {
        return SnapResult {
            transform: tr,
            snap_x,
            snap_y,
        };
    }

    const THRESH: f32 = 0.018;
    let x_anchors: &[f32] = if is_portrait {
        &[0.0, 0.5, 1.0]
    } else {
        &[0.0, 1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0]
    };
    let y_anchors: &[f32] = &[0.0, 0.5, 1.0];

    let mut best_dx = THRESH + 1.0;
    let mut chosen_x = None;
    for &anchor in x_anchors {
        let dl = anchor - tr.x;
        if dl.abs() < best_dx {
            best_dx = dl.abs();
            chosen_x = Some((tr.x + dl, anchor));
        }
        let dc = anchor - (tr.x + tr.w * 0.5);
        if dc.abs() < best_dx {
            best_dx = dc.abs();
            chosen_x = Some((tr.x + dc, anchor));
        }
        let dr = anchor - (tr.x + tr.w);
        if dr.abs() < best_dx {
            best_dx = dr.abs();
            chosen_x = Some((tr.x + dr, anchor));
        }
    }
    if best_dx <= THRESH {
        if let Some((nx, guide)) = chosen_x {
            tr.x = nx.clamp(-0.20, 0.95);
            snap_x = Some(guide);
        }
    }

    let mut best_dy = THRESH + 1.0;
    let mut chosen_y = None;
    for &anchor in y_anchors {
        let dt = anchor - tr.y;
        if dt.abs() < best_dy {
            best_dy = dt.abs();
            chosen_y = Some((tr.y + dt, anchor));
        }
        let dc = anchor - (tr.y + tr.h * 0.5);
        if dc.abs() < best_dy {
            best_dy = dc.abs();
            chosen_y = Some((tr.y + dc, anchor));
        }
        let db = anchor - (tr.y + tr.h);
        if db.abs() < best_dy {
            best_dy = db.abs();
            chosen_y = Some((tr.y + db, anchor));
        }
    }
    if best_dy <= THRESH {
        if let Some((ny, guide)) = chosen_y {
            tr.y = ny.clamp(-0.20, 0.95);
            snap_y = Some(guide);
        }
    }

    SnapResult {
        transform: tr,
        snap_x,
        snap_y,
    }
}

pub fn apply_corner_resize(
    orig: &LayerTransform,
    corner: ResizeCorner,
    dx_norm: f32,
    dy_norm: f32,
    is_portrait: bool,
    snap_enabled: bool,
) -> SnapResult {
    let mut tr = orig.clone();
    let min_size = 0.08;
    let right_edge = orig.x + orig.w;
    let bottom_edge = orig.y + orig.h;

    match corner {
        ResizeCorner::TopLeft => {
            let new_x = (orig.x + dx_norm).min(right_edge - min_size).max(-0.2);
            let new_y = (orig.y + dy_norm).min(bottom_edge - min_size).max(-0.2);
            tr.w = (right_edge - new_x).clamp(min_size, 1.0);
            tr.h = (bottom_edge - new_y).clamp(min_size, 1.0);
            tr.x = new_x;
            tr.y = new_y;
        }
        ResizeCorner::TopRight => {
            let new_y = (orig.y + dy_norm).min(bottom_edge - min_size).max(-0.2);
            tr.w = (orig.w + dx_norm).clamp(min_size, 1.0);
            tr.h = (bottom_edge - new_y).clamp(min_size, 1.0);
            tr.y = new_y;
        }
        ResizeCorner::BottomLeft => {
            let new_x = (orig.x + dx_norm).min(right_edge - min_size).max(-0.2);
            tr.w = (right_edge - new_x).clamp(min_size, 1.0);
            tr.h = (orig.h + dy_norm).clamp(min_size, 1.0);
            tr.x = new_x;
        }
        ResizeCorner::BottomRight => {
            tr.w = (orig.w + dx_norm).clamp(min_size, 1.0);
            tr.h = (orig.h + dy_norm).clamp(min_size, 1.0);
        }
    }

    snap_transform(tr, is_portrait, snap_enabled)
}

pub fn render_canvas_manipulation_overlay(
    app: &KansoCastApp,
    t: &ThemeTokens,
    mon_w: f32,
    mon_h: f32,
    scene_id: &str,
    is_portrait: bool,
    cx: &mut Context<KansoCastApp>,
) -> Div {
    let scenes = app.controller.scenes();
    let layer = scenes.iter().find(|s| s.id == scene_id).and_then(|s| {
        app.selected_layer_id
            .as_deref()
            .and_then(|id| s.layers.iter().find(|l| l.id == id))
            .or_else(|| s.layers.last())
    });

    let mut overlay = div().absolute().inset_0();

    if let Some(sx) = app.active_snap_guides.0 {
        overlay = overlay.child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px((sx * mon_w).clamp(0.0, mon_w - 2.0)))
                .w(px(1.5))
                .bg(t.warn),
        );
    }
    if let Some(sy) = app.active_snap_guides.1 {
        overlay = overlay.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((sy * mon_h).clamp(0.0, mon_h - 2.0)))
                .h(px(1.5))
                .bg(t.warn),
        );
    }

    let Some(layer) = layer else {
        return overlay;
    };
    let tr = layer.transform_for(is_portrait).clone();

    let box_x = (tr.x * mon_w).clamp(0.0, (mon_w - 24.0).max(0.0));
    let box_y = (tr.y * mon_h).clamp(0.0, (mon_h - 24.0).max(0.0));
    let box_w = ((tr.w * mon_w).min(mon_w - box_x)).max(28.0);
    let box_h = ((tr.h * mon_h).min(mon_h - box_y)).max(24.0);

    let border_col = if tr.locked { t.warn } else { t.accent };
    let sid_move = scene_id.to_string();
    let lid_move = layer.id.clone();
    let tr_move = tr.clone();

    let pill_bg = ThemeTokens::tint(hsla_rgb([12, 14, 20]), 0.84);
    let pill_txt = hsla_rgb([248, 250, 252]);
    let info_lbl = if tr.locked {
        format!("{} • Terkunci", layer.name)
    } else {
        format!(
            "{} • {:.0}%×{:.0}%",
            layer.name,
            tr.w * 100.0,
            tr.h * 100.0
        )
    };

    let mut sel_box = div()
        .id("canvas-layer-sel-box")
        .absolute()
        .left(px(box_x))
        .top(px(box_y))
        .w(px(box_w))
        .h(px(box_h))
        .border(px(2.0))
        .border_color(border_col)
        .rounded(px(if t.is_brutalist() { 0.0 } else { 4.0 }))
        .bg(ThemeTokens::tint(border_col, 0.06))
        .cursor(if tr.locked {
            CursorStyle::OperationNotAllowed
        } else {
            CursorStyle::OpenHand
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if !tr_move.locked {
                    this.controller.begin_layer_transform_edit();
                    this.active_drag = Some(ActiveDrag::CanvasLayerMove {
                        scene_id: sid_move.clone(),
                        layer_id: lid_move.clone(),
                        is_portrait,
                        start_x: ev.position.x.as_f32(),
                        start_y: ev.position.y.as_f32(),
                        orig: tr_move.clone(),
                        mon_w: mon_w.max(120.0),
                        mon_h: mon_h.max(90.0),
                    });
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .child(
            div()
                .absolute()
                .top(px(4.0))
                .left(px(4.0))
                .max_w(px((box_w - 16.0).max(60.0)))
                .px_1p5()
                .py_0p5()
                .bg(pill_bg)
                .border(px(1.0))
                .border_color(border_col)
                .rounded(px(4.0))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(ph_icon(
                    if tr.locked {
                        icons::LOCK
                    } else {
                        icons::ARROWS_OUT_CARDINAL
                    },
                    10.5,
                    border_col,
                ))
                .child(
                    div()
                        .truncate()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(pill_txt)
                        .child(info_lbl),
                ),
        );

    if !tr.locked {
        let corners = [
            (ResizeCorner::TopLeft, "tl", true, true, CursorStyle::ResizeUpLeftDownRight),
            (ResizeCorner::TopRight, "tr", true, false, CursorStyle::ResizeUpRightDownLeft),
            (ResizeCorner::BottomLeft, "bl", false, true, CursorStyle::ResizeUpRightDownLeft),
            (ResizeCorner::BottomRight, "br", false, false, CursorStyle::ResizeUpLeftDownRight),
        ];

        for (corner, key, is_top, is_left, cursor) in corners {
            let sid_r = scene_id.to_string();
            let lid_r = layer.id.clone();
            let tr_r = tr.clone();
            let mut h = div()
                .id(SharedString::from(format!("canvas-h-{key}")))
                .absolute()
                .size(px(10.0))
                .bg(t.on_accent)
                .border(px(2.0))
                .border_color(t.accent)
                .rounded(px(if t.is_brutalist() { 0.0 } else { 2.0 }))
                .cursor(cursor)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        this.controller.begin_layer_transform_edit();
                        this.active_drag = Some(ActiveDrag::CanvasLayerResize {
                            scene_id: sid_r.clone(),
                            layer_id: lid_r.clone(),
                            is_portrait,
                            corner,
                            start_x: ev.position.x.as_f32(),
                            start_y: ev.position.y.as_f32(),
                            orig: tr_r.clone(),
                            mon_w: mon_w.max(120.0),
                            mon_h: mon_h.max(90.0),
                        });
                        cx.stop_propagation();
                        cx.notify();
                    }),
                );
            if is_top {
                h = h.top(px(-5.0));
            } else {
                h = h.bottom(px(-5.0));
            }
            if is_left {
                h = h.left(px(-5.0));
            } else {
                h = h.right(px(-5.0));
            }
            sel_box = sel_box.child(h);
        }
    }

    overlay.child(sel_box)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_and_resize_preserve_bounds_and_center_guides() {
        let mut tr = LayerTransform::pip_bottom_right();
        tr.w = 0.30;
        tr.h = 0.30;
        tr.x = 0.345; // close to center (0.5 - 0.15 = 0.35)
        tr.y = 0.348;

        let snapped = snap_transform(tr, false, true);
        assert!((snapped.transform.x - 0.35).abs() < 0.002);
        assert_eq!(snapped.snap_x, Some(0.5));
        assert_eq!(snapped.snap_y, Some(0.5));

        let res = apply_corner_resize(
            &LayerTransform::pip_bottom_right(),
            ResizeCorner::BottomRight,
            0.12,
            0.10,
            false,
            false,
        );
        assert!(res.transform.w > LayerTransform::pip_bottom_right().w);
        assert!(res.transform.h > LayerTransform::pip_bottom_right().h);
    }
}
