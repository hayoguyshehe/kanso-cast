fn init() {
    #{
        api_key: "",
        live_chat_id: "",
        polling: false,
        timer: 0.0,
        status: "Idle (Enter Live Chat ID & API Key, or click Test Message)"
    }
}

fn on_tick(state, _ctx, dt) {
    if state.polling && state.api_key != "" && state.live_chat_id != "" {
        state.timer += dt;
        let resp = net_http_poll("yt_chat");
        if resp.starts_with("OK:") {
            state.status = "Connected (Received chat payload)";
            bus_publish("chat", "[YouTube] Live poll synced");
        } else if resp.starts_with("ERR:") || resp.starts_with("PERMISSION_") {
            state.status = resp;
            state.polling = false;
        }
        if state.timer >= 5.0 {
            state.timer = 0.0;
            let url = "https://www.googleapis.com/youtube/v3/liveChat/messages?part=snippet,authorDetails&liveChatId="
                + state.live_chat_id + "&key=" + state.api_key;
            let req_stat = net_http_get("yt_chat", url);
            if req_stat == "PERMISSION_PENDING" || req_stat.starts_with("PERMISSION_") {
                state.status = req_stat;
                state.polling = false;
            }
        }
    }
    state
}

fn on_action(state, action_id, payload, _ctx) {
    if action_id == "set_api_key" {
        state.api_key = payload.trim();
        state.status = "API Key updated";
    } else if action_id == "set_chat_id" {
        state.live_chat_id = payload.trim();
        state.status = "Live Chat ID set: " + state.live_chat_id;
    } else if action_id == "start_poll" {
        if state.api_key == "" || state.live_chat_id == "" {
            state.status = "Missing API Key or Live Chat ID";
        } else {
            state.polling = !state.polling;
            state.timer = 5.0;
            state.status = if state.polling { "Polling YouTube Live Chat..." } else { "Stopped" };
        }
    } else if action_id == "test_msg" {
        bus_publish("chat", "[YouTube] NadiaPlays: Halo semua, stream 60 FPS mantap!");
        state.status = "Sent sample chat to Multi-Chat";
    }
    state
}

fn on_ui(state, _ctx) {
    [
        ui_heading("YouTube Live Integration"),
        ui_kv("Status", state.status),
        ui_input("set_chat_id", "Live Chat ID...", "Set ID"),
        ui_input("set_api_key", "YouTube Data API v3 Key...", "Set Key"),
        ui_button("start_poll", if state.polling { "Stop Live Polling" } else { "Start Live Polling" }),
        ui_sep(),
        ui_button("test_msg", "Send Sample YouTube Chat")
    ]
}
