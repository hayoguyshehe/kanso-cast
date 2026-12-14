fn init() {
    #{
        show_badge: true,
        show_audio_bar: true
    }
}

fn on_toggle(state, key, value, _ctx) {
    state[key] = value;
    state
}

fn on_ui(state, ctx) {
    let status = if ctx.is_recording {
        "RECORDING (" + fmt_time(ctx.elapsed_secs) + ")"
    } else {
        "STANDBY"
    };

    [
        ui_heading("Broadcast Telemetry"),
        ui_kv("Status", status),
        ui_kv("Encoder", ctx.encoder_label),
        ui_kv("Canvas", ctx.canvas_mode),
        ui_kv("Scene", ctx.active_scene),
        ui_kv("Desktop Audio", "" + ctx.desktop_peak_db + " dB"),
        ui_sep(),
        ui_heading("Overlay Options"),
        ui_toggle("show_badge", "Show Status Pill on Canvas", state.show_badge),
        ui_toggle("show_audio_bar", "Show Desktop Audio Bar", state.show_audio_bar)
    ]
}

fn on_overlay(state, ctx) {
    let cmds = [];

    if state.show_badge {
        let label = if ctx.is_recording {
            "REC " + fmt_time(ctx.elapsed_secs) + " • " + ctx.encoder_label
        } else {
            "KANSOCAST READY • " + ctx.encoder_label
        };
        let bg = if ctx.is_recording {
            rgba(225, 29, 72, 215)
        } else {
            rgba(15, 23, 42, 195)
        };
        cmds.push(ov_text_bg(0.025, 0.03, label, 13.0, rgba(248, 250, 252, 255), bg));
    }

    if state.show_audio_bar {
        let norm = clamp01((ctx.desktop_peak_db + 60.0) / 60.0);
        cmds.push(ov_bar(
            0.73,
            0.03,
            0.24,
            0.04,
            "Desktop Audio",
            norm,
            rgba(52, 211, 153, 225),
            rgba(15, 23, 42, 195)
        ));
    }

    cmds
}
