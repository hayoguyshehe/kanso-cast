fn init() {
    #{
        webhook_url: "",
        total_idr: 0,
        last_donor: "None",
        status: "Ready (Saweria / Trakteer / Sociabuzz)"
    }
}

fn on_action(state, action_id, payload, _ctx) {
    if action_id == "set_webhook" {
        state.webhook_url = payload.trim();
        if state.webhook_url != "" {
            let res = net_http_get("id_don_ping", state.webhook_url);
            state.status = "Checked feed: " + res;
        }
    } else if action_id == "sim_saweria" {
        state.total_idr += 50000;
        state.last_donor = "RakaGaming (Rp 50.000)";
        state.status = "Last alert: Saweria Rp 50.000";
        bus_publish("alerts", "SAWERIA Rp 50.000!|RakaGaming: Semangat push rank!|232,121,249");
        bus_publish("chat", "[Saweria] RakaGaming donated Rp 50.000!");
        play_sfx(880.0, 220);
    } else if action_id == "sim_trakteer" {
        state.total_idr += 25000;
        state.last_donor = "SintaDev (2 Kopi)";
        state.status = "Last alert: Trakteer";
        bus_publish("alerts", "TRAKTEER 2 KOPI!|SintaDev: Terima kasih kontennya!|244,63,94");
        bus_publish("chat", "[Trakteer] SintaDev sent 2 Kopi!");
        play_sfx(1046.5, 220);
    } else if action_id == "sim_sociabuzz" {
        state.total_idr += 100000;
        state.last_donor = "BimaPro (Rp 100.000)";
        state.status = "Last alert: Sociabuzz";
        bus_publish("alerts", "SOCIABUZZ Rp 100.000!|BimaPro: Gacor streamingnya!|52,211,153");
        bus_publish("chat", "[Sociabuzz] BimaPro gave Rp 100.000!");
        play_sfx(1174.6, 260);
    }
    state
}

fn on_ui(state, _ctx) {
    [
        ui_heading("Indonesian Donation Bridges"),
        ui_kv("Session Total", "Rp " + state.total_idr),
        ui_kv("Last Donor", state.last_donor),
        ui_kv("Bridge Status", state.status),
        ui_input("set_webhook", "Webhook / Overlay URL...", "Verify Feed"),
        ui_sep(),
        ui_button("sim_saweria", "Test Saweria (Rp 50.000)"),
        ui_button("sim_trakteer", "Test Trakteer (2 Kopi)"),
        ui_button("sim_sociabuzz", "Test Sociabuzz (Rp 100.000)")
    ]
}
