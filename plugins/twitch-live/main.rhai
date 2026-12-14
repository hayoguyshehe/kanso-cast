fn init() {
    #{
        channel: "shroud",
        connected: false,
        status: "Disconnected"
    }
}

fn on_tick(state, _ctx, _dt) {
    if state.connected {
        let msgs = net_ws_poll("twitch_irc");
        for line in msgs {
            if line == "EVENT:CONNECTED" {
                net_ws_send("twitch_irc", "NICK justinfan12345");
                net_ws_send("twitch_irc", "JOIN #" + state.channel.to_lower());
                state.status = "Joined #" + state.channel;
            } else if line.starts_with("PING") {
                net_ws_send("twitch_irc", "PONG :tmi.twitch.tv");
            } else if line.contains("PRIVMSG") {
                bus_publish("chat", "[Twitch] " + line);
            } else if line.starts_with("ERR:") {
                state.status = line;
                state.connected = false;
            }
        }
    }
    state
}

fn on_action(state, action_id, payload, _ctx) {
    if action_id == "set_channel" && payload.trim() != "" {
        state.channel = payload.trim();
        state.status = "Channel set: #" + state.channel;
    } else if action_id == "toggle_connect" {
        if state.connected {
            net_ws_close("twitch_irc");
            state.connected = false;
            state.status = "Disconnected";
        } else {
            let res = net_ws_connect("twitch_irc", "wss://irc-ws.chat.twitch.tv:443");
            if res == "PERMISSION_PENDING" || res.starts_with("PERMISSION_") {
                state.status = res;
            } else {
                state.connected = true;
                state.status = "Connecting to Twitch IRC...";
            }
        }
    } else if action_id == "test_twitch" {
        bus_publish("chat", "[Twitch] VortexID: POG! Zero frame drops!");
        state.status = "Pushed sample Twitch chat";
    }
    state
}

fn on_ui(state, _ctx) {
    [
        ui_heading("Twitch WebSocket IRC"),
        ui_kv("Channel", "#" + state.channel),
        ui_kv("Status", state.status),
        ui_input("set_channel", "Twitch channel name...", "Set Channel"),
        ui_button("toggle_connect", if state.connected { "Disconnect IRC" } else { "Connect Twitch Chat" }),
        ui_sep(),
        ui_button("test_twitch", "Send Sample Twitch Chat")
    ]
}
