fn init() {
    #{
        followers: 42,
        goal: 100,
        show_goal_bar: true,
        messages: [
            "[YT] NadiaPlays: 1080p60 NVENC super mulus!",
            "[TT] FajarClip: Crop 9:16 pas buat TikTok Live",
            "[TW] VortexID: Audio game & mic jernih banget!"
        ]
    }
}

fn on_tick(state, _ctx, _dt) {
    let incoming = bus_poll("chat");
    for msg in incoming {
        state.messages.push(msg);
        while state.messages.len() > 10 {
            state.messages.remove(0);
        }
    }
    state
}

fn on_toggle(state, key, value, _ctx) {
    state[key] = value;
    state
}

fn on_action(state, action_id, payload, _ctx) {
    if action_id == "send_chat" {
        let msg = payload.trim();
        if msg != "" {
            state.messages.push("[HOST] You: " + msg);
            while state.messages.len() > 10 {
                state.messages.remove(0);
            }
        }
    } else if action_id == "add_follower" {
        state.followers += 1;
    } else if action_id == "reset_goal" {
        state.followers = 0;
    }
    state
}

fn on_ui(state, _ctx) {
    let items = [
        ui_heading("Unified Multi-Chat v2 (YT + TW + ID)")
    ];

    for msg in state.messages {
        items.push(ui_label(msg));
    }

    items.push(ui_input("send_chat", "Kirim pesan host...", "Send"));
    items.push(ui_sep());
    items.push(ui_heading("Stream Goal Widget"));
    items.push(ui_kv("Followers", "" + state.followers + " / " + state.goal));
    items.push(ui_toggle("show_goal_bar", "Show Goal Bar Overlay", state.show_goal_bar));
    items.push(ui_button("add_follower", "+1 Follower"));
    items.push(ui_button("reset_goal", "Reset Goal"));
    items
}

fn on_overlay(state, _ctx) {
    if !state.show_goal_bar {
        return [];
    }

    let progress = clamp01((state.followers * 1.0) / (state.goal * 1.0));
    let label = "Follower Goal: " + state.followers + " / " + state.goal;
    [
        ov_bar(
            0.025,
            0.90,
            0.34,
            0.052,
            label,
            progress,
            rgba(34, 211, 238, 225),
            rgba(15, 23, 42, 205)
        )
    ]
}
