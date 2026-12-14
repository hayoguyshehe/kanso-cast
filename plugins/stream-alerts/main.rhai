fn init() {
    #{
        timer: 0.0,
        title: "",
        subtitle: "",
        accent: rgba(34, 211, 238, 255),
        queue: [],
        feed: [
            "[Saweria] RakaGaming donated Rp 50.000",
            "[YouTube] NadiaPlays became a Member",
            "[Twitch] VortexID followed the channel"
        ]
    }
}

fn on_tick(state, _ctx, dt) {
    let incoming = bus_poll("alerts");
    for msg in incoming {
        state.queue.push(msg);
    }

    if state.timer > 0.0 {
        let next = state.timer - dt;
        state.timer = if next < 0.0 { 0.0 } else { next };
    } else if state.queue.len() > 0 {
        let item = state.queue.remove(0);
        let parts = item.split("|");
        state.title = if parts.len() > 0 { parts[0] } else { "STREAM ALERT" };
        state.subtitle = if parts.len() > 1 { parts[1] } else { item };
        state.accent = rgba(232, 121, 249, 255);
        state.timer = 4.0;
        state.feed.insert(0, state.title + " — " + state.subtitle);
        while state.feed.len() > 8 {
            state.feed.pop();
        }
    }
    state
}

fn on_action(state, action_id, _payload, _ctx) {
    if action_id == "test_follow" {
        state.timer = 4.0;
        state.title = "NEW FOLLOWER!";
        state.subtitle = "VortexID joined the squad";
        state.accent = rgba(34, 211, 238, 255);
        state.feed.insert(0, "[Twitch] VortexID followed (Test)");
        play_sfx(784.0, 180);
    } else if action_id == "test_tip" {
        state.timer = 4.0;
        state.title = "SAWERIA Rp 50.000!";
        state.subtitle = "RakaGaming: Semangat push rank!";
        state.accent = rgba(232, 121, 249, 255);
        state.feed.insert(0, "[Saweria] RakaGaming tipped Rp 50.000 (Test)");
        play_sfx(987.7, 220);
    } else if action_id == "test_sub" {
        state.timer = 4.0;
        state.title = "NEW MEMBER SUB!";
        state.subtitle = "NadiaPlays subscribed Tier 1";
        state.accent = rgba(52, 211, 153, 255);
        state.feed.insert(0, "[YouTube] NadiaPlays subscribed (Test)");
        play_sfx(1046.5, 220);
    }

    while state.feed.len() > 8 {
        state.feed.pop();
    }
    state
}

fn on_ui(state, _ctx) {
    let items = [
        ui_heading("Alert Box v2 (Bus + SFX Chime)"),
        ui_label("Receives ID Donations & alerts via shared bus; Stream Only."),
        ui_button("test_follow", "Test Follow Alert"),
        ui_button("test_tip", "Test Saweria Tip Alert"),
        ui_button("test_sub", "Test Member Sub Alert"),
        ui_sep(),
        ui_heading("Activity Feed")
    ];

    for entry in state.feed {
        items.push(ui_label(entry));
    }
    items
}

fn on_overlay(state, _ctx) {
    if state.timer > 0.0 {
        return [
            ov_badge(0.5, 0.08, state.title, state.subtitle, state.accent)
        ];
    }
    []
}
