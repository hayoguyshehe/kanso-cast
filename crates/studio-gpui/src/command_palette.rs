use core_types::{CanvasPreset, builtin_themes};
use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};

use crate::app::KansoCastApp;
use crate::components::badge_chip;
use crate::icons::{self, ph_icon};
use crate::input::render_text_input;
use crate::live_dock::{LayoutPreset, WorkspaceMode};
use crate::popouts::{open_live_feed_popout, open_projector_popout};
use crate::sakuga_vfx::SakugaFxKind;
use crate::theme::{ThemeTokens, hsla_rgb};

#[derive(Debug, Clone)]
pub enum PaletteAction {
    SetWorkspaceMode(WorkspaceMode),
    ApplyLayoutPreset(LayoutPreset),
    ToggleOutputPopover,
    ToggleSceneRename,
    ToggleLive,
    ToggleRecord,
    TogglePauseRecord,
    ToggleReplay,
    SaveReplay,
    DropMarker,
    RemuxMkv,
    TakeSnapshot,
    ToggleStudioMode,
    StudioTransition,
    ToggleFocusMode,
    TogglePrivacyShield,
    ToggleSimpleMode,
    ToggleDock,
    SetCanvas(CanvasPreset),
    SwitchScene(String),
    AddScene,
    ToggleMute(String),
    ToggleMicRnnoise,
    OpenDockTab(&'static str),
    OpenOverlayTemplates,
    OpenOptimizer,
    OpenWizard,
    ExportBackup,
    ExportDiagnostics,
    ApplyTheme(String),
    OpenLiveFeedPopout,
    OpenProjectorPopout,
    ToggleCanvasHandles,
    ToggleSnapGuides,
    OpenShortcutsModal,
    ToggleKansoIsland,
    OpenPreFlight,
    ApplyAutoAudioBalance,
    ToggleAutoStreamSize,
    AddMobileWebcam,
    ToggleSakugaVfx,
    OpenLanguageManager,
}

#[derive(Debug, Clone)]
pub struct PaletteCommand {
    pub id: String,
    pub category: &'static str,
    pub title: String,
    pub shortcut: &'static str,
    pub action: PaletteAction,
}

pub fn action_keywords(action: &PaletteAction) -> &'static str {
    match action {
        PaletteAction::SetWorkspaceMode(_) => "setup on-air chat studio mode",
        PaletteAction::ApplyLayoutPreset(_) => "layout preset creator laptop vertical",
        PaletteAction::ToggleOutputPopover => "output encoder bitrate format",
        PaletteAction::ToggleSceneRename => "rename scene adegan",
        PaletteAction::ToggleLive => "live stream broadcast directo siaran",
        PaletteAction::ToggleRecord => "record mkv mp4 rekam",
        PaletteAction::TogglePauseRecord => "pause resume record jeda",
        PaletteAction::ToggleReplay | PaletteAction::SaveReplay => "replay buffer clip klip",
        PaletteAction::DropMarker => "marker highlight tandai",
        PaletteAction::RemuxMkv => "remux mkv mp4 convert",
        PaletteAction::TakeSnapshot => "snapshot screenshot gambar",
        PaletteAction::ToggleStudioMode => "studio mode preview program",
        PaletteAction::StudioTransition => "transition cut fade",
        PaletteAction::ToggleFocusMode => "focus mode zen",
        PaletteAction::TogglePrivacyShield => "privacy shield panic hide cam mic",
        PaletteAction::ToggleSimpleMode => "simple beginner pro mode",
        PaletteAction::ToggleDock => "panel dock sidebar",
        PaletteAction::SetCanvas(_) => "canvas 16:9 9:16 dual",
        PaletteAction::SwitchScene(_) | PaletteAction::AddScene => "scene adegan switch add",
        PaletteAction::ToggleMute(_) | PaletteAction::ToggleMicRnnoise => {
            "audio sound mic mute denoise rnnoise"
        }
        PaletteAction::OpenDockTab(_) => "tab inspector stream audio plugin module",
        PaletteAction::OpenOverlayTemplates => "overlay template 20 gallery sakuga",
        PaletteAction::OpenOptimizer => "optimizer hardware auto",
        PaletteAction::OpenWizard => "wizard onboarding",
        PaletteAction::ExportBackup => "backup export profile",
        PaletteAction::ExportDiagnostics => "diagnostics log zip",
        PaletteAction::ApplyTheme(_) => "theme tema skin sakuga craft obsidian",
        PaletteAction::OpenLiveFeedPopout => "popout monitor 2 live feed chat",
        PaletteAction::OpenProjectorPopout => "popout program projector clean output",
        PaletteAction::ToggleCanvasHandles => "canvas handles resize edit",
        PaletteAction::ToggleSnapGuides => "snap magnetic guides safe zone",
        PaletteAction::OpenShortcutsModal => "shortcuts keybindings help ?",
        PaletteAction::ToggleKansoIsland => "kanso island notch assistant",
        PaletteAction::OpenPreFlight => "preflight 15s check mic loopback",
        PaletteAction::ApplyAutoAudioBalance => "auto balance audio volume",
        PaletteAction::ToggleAutoStreamSize => "auto stream size resolution",
        PaletteAction::AddMobileWebcam => "webcam mobile hp wired usb wifi qr",
        PaletteAction::ToggleSakugaVfx => "sakuga vfx anime stamp effect",
        PaletteAction::OpenLanguageManager => {
            "language bahasa locale i18n translate download terjemah idioma langue"
        }
    }
}

pub fn build_commands(app: &KansoCastApp) -> Vec<PaletteCommand> {
    let s_stats = app.controller.stream_stats();
    let r_stats = app.controller.recording_stats();
    let rp_stats = app.controller.replay_stats();
    let shield_on = app.controller.is_privacy_shield_active();
    let studio_on = app.controller.is_studio_mode();
    let focus_on = app.is_focus_active();

    let mut cmds = vec![
        PaletteCommand {
            id: "ws-setup".into(),
            category: "Ruang",
            title: "Mode Setup (Editor Layer, Audio & Koneksi)".into(),
            shortcut: "",
            action: PaletteAction::SetWorkspaceMode(WorkspaceMode::Setup),
        },
        PaletteCommand {
            id: "ws-onair".into(),
            category: "Ruang",
            title: "Mode On-Air (Live Chat, Aktivitas & Quick Deck)".into(),
            shortcut: "",
            action: PaletteAction::SetWorkspaceMode(WorkspaceMode::OnAir),
        },
        PaletteCommand {
            id: "preset-creator".into(),
            category: "Layout",
            title: "Preset Tata Letak: Creator Studio".into(),
            shortcut: "",
            action: PaletteAction::ApplyLayoutPreset(LayoutPreset::CreatorStudio),
        },
        PaletteCommand {
            id: "preset-laptop".into(),
            category: "Layout",
            title: "Preset Tata Letak: Laptop 1-Layar".into(),
            shortcut: "",
            action: PaletteAction::ApplyLayoutPreset(LayoutPreset::LaptopSingle),
        },
        PaletteCommand {
            id: "preset-vertical".into(),
            category: "Layout",
            title: "Preset Tata Letak: Vertikal TikTok / Shorts".into(),
            shortcut: "",
            action: PaletteAction::ApplyLayoutPreset(LayoutPreset::VerticalTikTok),
        },
        PaletteCommand {
            id: "out-pop".into(),
            category: "Siaran",
            title: "Buka Pengaturan Output & Encoder".into(),
            shortcut: "",
            action: PaletteAction::ToggleOutputPopover,
        },
        PaletteCommand {
            id: "sc-ren".into(),
            category: "Adegan",
            title: "Ganti Nama Adegan Aktif".into(),
            shortcut: "F2",
            action: PaletteAction::ToggleSceneRename,
        },
        PaletteCommand {
            id: "live".into(),
            category: "Siaran",
            title: if s_stats.is_streaming {
                "Stop Live Stream".into()
            } else {
                "Mulai Live Stream (Multistream)".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleLive,
        },
        PaletteCommand {
            id: "rec".into(),
            category: "Rekam",
            title: if r_stats.is_recording {
                "Stop Rekaman Video".into()
            } else {
                "Mulai Rekam Video".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleRecord,
        },
        PaletteCommand {
            id: "pause".into(),
            category: "Rekam",
            title: if r_stats.is_paused {
                "Lanjutkan Rekaman (Resume)".into()
            } else {
                "Jeda Rekaman (Pause)".into()
            },
            shortcut: "",
            action: PaletteAction::TogglePauseRecord,
        },
        PaletteCommand {
            id: "studio".into(),
            category: "Studio",
            title: if studio_on {
                "Matikan OBS Studio Mode (Dual Preview)".into()
            } else {
                "Aktifkan OBS Studio Mode (Dual Preview + Program)".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleStudioMode,
        },
        PaletteCommand {
            id: "trans".into(),
            category: "Studio",
            title: "Transisi Preview -> Program Live".into(),
            shortcut: "",
            action: PaletteAction::StudioTransition,
        },
        PaletteCommand {
            id: "focus".into(),
            category: "Tampilan",
            title: if focus_on {
                "Keluar dari Live Focus Mode".into()
            } else {
                "Masuk Live Focus Mode (Perluas Stage)".into()
            },
            shortcut: "Ctrl+Shift+F",
            action: PaletteAction::ToggleFocusMode,
        },
        PaletteCommand {
            id: "priv".into(),
            category: "Keamanan",
            title: if shield_on {
                "Matikan Panic Privacy Shield".into()
            } else {
                "Aktifkan Panic Privacy Shield".into()
            },
            shortcut: "",
            action: PaletteAction::TogglePrivacyShield,
        },
        PaletteCommand {
            id: "replay".into(),
            category: "Klip",
            title: if rp_stats.is_running {
                "Simpan Klip Replay Instan".into()
            } else {
                "Nyalakan RAM Replay Buffer (Klip Cepat)".into()
            },
            shortcut: "F9",
            action: if rp_stats.is_running {
                PaletteAction::SaveReplay
            } else {
                PaletteAction::ToggleReplay
            },
        },
        PaletteCommand {
            id: "marker".into(),
            category: "Rekam",
            title: "Tandai Momen Highlight (Timestamp Marker)".into(),
            shortcut: "",
            action: PaletteAction::DropMarker,
        },
        PaletteCommand {
            id: "remux".into(),
            category: "Rekam",
            title: "Remux Lossless MKV -> MP4".into(),
            shortcut: "",
            action: PaletteAction::RemuxMkv,
        },
        PaletteCommand {
            id: "snap".into(),
            category: "Kanvas",
            title: "Ambil Snapshot Gambar Program".into(),
            shortcut: "",
            action: PaletteAction::TakeSnapshot,
        },
        PaletteCommand {
            id: "c169".into(),
            category: "Kanvas",
            title: "Ubah Kanvas ke 16:9 Landscape".into(),
            shortcut: "",
            action: PaletteAction::SetCanvas(CanvasPreset::Landscape1080p),
        },
        PaletteCommand {
            id: "c916".into(),
            category: "Kanvas",
            title: "Ubah Kanvas ke 9:16 Vertikal (TikTok/Shorts)".into(),
            shortcut: "",
            action: PaletteAction::SetCanvas(CanvasPreset::Portrait1080p),
        },
        PaletteCommand {
            id: "cdual".into(),
            category: "Kanvas",
            title: "Ubah Kanvas ke Ganda (16:9 + 9:16 Sekaligus)".into(),
            shortcut: "",
            action: PaletteAction::SetCanvas(CanvasPreset::DualPreview),
        },
        PaletteCommand {
            id: "canvas-handles".into(),
            category: "Kanvas",
            title: if app.show_canvas_handles {
                "Sembunyikan Handle Drag/Resize Kanvas".into()
            } else {
                "Tampilkan Handle Drag/Resize Kanvas".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleCanvasHandles,
        },
        PaletteCommand {
            id: "canvas-snap".into(),
            category: "Kanvas",
            title: if app.snap_enabled {
                "Matikan Snap Magnetik Kanvas (1/3 Safe Zone)".into()
            } else {
                "Aktifkan Snap Magnetik Kanvas (1/3 Safe Zone)".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleSnapGuides,
        },
        PaletteCommand {
            id: "pop-feed".into(),
            category: "Jendela",
            title: "Lepas Live Feed ke Jendela Monitor 2".into(),
            shortcut: "",
            action: PaletteAction::OpenLiveFeedPopout,
        },
        PaletteCommand {
            id: "pop-proj".into(),
            category: "Jendela",
            title: "Buka Program Projector Clean Output".into(),
            shortcut: "",
            action: PaletteAction::OpenProjectorPopout,
        },
        PaletteCommand {
            id: "shortcuts-help".into(),
            category: "Bantuan",
            title: "Buka Panduan Shortcut & Kontrol Studio".into(),
            shortcut: "? / F1",
            action: PaletteAction::OpenShortcutsModal,
        },
        PaletteCommand {
            id: "mode".into(),
            category: "Tampilan",
            title: if app.simple_mode {
                "Ganti ke Mode Pro (Kontrol Penuh)".into()
            } else {
                "Ganti ke Mode Pemula (Ringkas)".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleSimpleMode,
        },
        PaletteCommand {
            id: "dock".into(),
            category: "Tampilan",
            title: if app.hub_open {
                "Sembunyikan Panel Studio Kanan".into()
            } else {
                "Tampilkan Panel Studio Kanan".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleDock,
        },
        PaletteCommand {
            id: "rnnoise".into(),
            category: "Suara",
            title: "Toggle Peredam Bising AI Mic (RNNoise)".into(),
            shortcut: "",
            action: PaletteAction::ToggleMicRnnoise,
        },
        PaletteCommand {
            id: "addsc".into(),
            category: "Adegan",
            title: "Tambah Adegan (Scene) Baru".into(),
            shortcut: "",
            action: PaletteAction::AddScene,
        },
        PaletteCommand {
            id: "tab-ins".into(),
            category: "Panel",
            title: "Buka Panel Edit / Transformasi Layer".into(),
            shortcut: "",
            action: PaletteAction::OpenDockTab("inspector"),
        },
        PaletteCommand {
            id: "tab-str".into(),
            category: "Panel",
            title: "Buka Panel Siaran & Multistream".into(),
            shortcut: "",
            action: PaletteAction::OpenDockTab("stream"),
        },
        PaletteCommand {
            id: "tab-aud".into(),
            category: "Panel",
            title: "Buka Panel Suara Pro, 6-Track VOD & Hotkey".into(),
            shortcut: "",
            action: PaletteAction::OpenDockTab("audio"),
        },
        PaletteCommand {
            id: "tab-plg".into(),
            category: "Panel",
            title: "Buka Panel Plugin Rhai / WASM".into(),
            shortcut: "",
            action: PaletteAction::OpenDockTab("plugins"),
        },
        PaletteCommand {
            id: "tab-mod".into(),
            category: "Panel",
            title: "Buka Katalog 18 Modul Zero-Bloat".into(),
            shortcut: "",
            action: PaletteAction::OpenDockTab("discover"),
        },
        PaletteCommand {
            id: "toggle-island".into(),
            category: "Alat",
            title: if app.controller.is_island_active() {
                "Matikan Kanso Island Assistant (OFF)".into()
            } else {
                "Aktifkan Kanso Island Assistant (Dynamic Notch ON)".into()
            },
            shortcut: "",
            action: PaletteAction::ToggleKansoIsland,
        },
        PaletteCommand {
            id: "beginner-preflight".into(),
            category: "Pemula",
            title: "Cek Pra-Live (15 Detik), Tes Mic & Paket 5 Adegan".into(),
            shortcut: "",
            action: PaletteAction::OpenPreFlight,
        },
        PaletteCommand {
            id: "audio-auto-balance".into(),
            category: "Audio",
            title: "Auto-Balance Suara (Mic Jernih + Anti-Gema + Auto-Ducking)".into(),
            shortcut: "",
            action: PaletteAction::ApplyAutoAudioBalance,
        },
        PaletteCommand {
            id: "stream-auto-size".into(),
            category: "Live",
            title: "Toggle Auto Size & Auto Bitrate Stream (ON / OFF)".into(),
            shortcut: "",
            action: PaletteAction::ToggleAutoStreamSize,
        },
        PaletteCommand {
            id: "source-mobile-cam".into(),
            category: "Sumber",
            title: "Tambah Webcam HP ke Kanvas (Wired USB / Wireless Wi-Fi)".into(),
            shortcut: "",
            action: PaletteAction::AddMobileWebcam,
        },
        PaletteCommand {
            id: "tab-tpl-20".into(),
            category: "Panel",
            title: "Buka 20 Template Overlay Broadcast Gratis (Bisa Diedit)".into(),
            shortcut: "",
            action: PaletteAction::OpenOverlayTemplates,
        },
        PaletteCommand {
            id: "sakuga-vfx-toggle".into(),
            category: "Tema",
            title: app.i18n.tr("cmd.toggle_sakuga_stamp"),
            shortcut: "",
            action: PaletteAction::ToggleSakugaVfx,
        },
        PaletteCommand {
            id: "open-lang-packs".into(),
            category: "Bahasa",
            title: app.i18n.tr("cmd.open_lang_manager"),
            shortcut: "",
            action: PaletteAction::OpenLanguageManager,
        },
        PaletteCommand {
            id: "opt".into(),
            category: "Alat",
            title: "Buka Auto-Optimizer Hardware PC".into(),
            shortcut: "",
            action: PaletteAction::OpenOptimizer,
        },
        PaletteCommand {
            id: "wiz".into(),
            category: "Alat",
            title: "Buka Wizard Pengaturan Awal".into(),
            shortcut: "",
            action: PaletteAction::OpenWizard,
        },
        PaletteCommand {
            id: "bak".into(),
            category: "Alat",
            title: "Export Backup Studio (.kansobackup)".into(),
            shortcut: "",
            action: PaletteAction::ExportBackup,
        },
        PaletteCommand {
            id: "diag".into(),
            category: "Alat",
            title: "Export Paket Diagnostik (.zip)".into(),
            shortcut: "",
            action: PaletteAction::ExportDiagnostics,
        },
    ];

    for sc in app.controller.scenes() {
        cmds.push(PaletteCommand {
            id: format!("sc-{}", sc.id),
            category: "Adegan",
            title: format!("Pindah ke Adegan: {}", sc.name),
            shortcut: "",
            action: PaletteAction::SwitchScene(sc.id),
        });
    }

    for ch in app.controller.audio_channels() {
        cmds.push(PaletteCommand {
            id: format!("aud-{}", ch.id),
            category: "Suara",
            title: if ch.muted {
                format!("Aktifkan Suara: {}", ch.label)
            } else {
                format!("Bisukan Suara (Mute): {}", ch.label)
            },
            shortcut: "",
            action: PaletteAction::ToggleMute(ch.id),
        });
    }

    for th in builtin_themes() {
        cmds.push(PaletteCommand {
            id: format!("th-{}", th.name),
            category: "Tema",
            title: format!("Gunakan Tema: {}", th.name),
            shortcut: "",
            action: PaletteAction::ApplyTheme(th.name),
        });
    }

    cmds
}

pub fn filter_commands(cmds: Vec<PaletteCommand>, query: &str) -> Vec<PaletteCommand> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return cmds;
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut matched: Vec<(u8, PaletteCommand)> = cmds
        .into_iter()
        .filter_map(|cmd| {
            let hay_title = cmd.title.to_ascii_lowercase();
            let hay_cat = cmd.category.to_ascii_lowercase();
            let hay_kw = action_keywords(&cmd.action);
            if terms
                .iter()
                .all(|t| hay_title.contains(t) || hay_cat.contains(t) || hay_kw.contains(t))
            {
                let rank = if hay_title.starts_with(&q) {
                    0
                } else if hay_title.contains(&q) {
                    1
                } else {
                    2
                };
                Some((rank, cmd))
            } else {
                None
            }
        })
        .collect();
    matched.sort_by_key(|(rank, _)| *rank);
    matched.into_iter().map(|(_, c)| c).collect()
}

pub fn execute_action(
    app: &mut KansoCastApp,
    action: PaletteAction,
    cx: &mut Context<KansoCastApp>,
) {
    match action {
        PaletteAction::SetWorkspaceMode(mode) => {
            app.workspace_mode = mode;
            app.hub_open = true;
            app.focus_mode = false;
        }
        PaletteAction::ApplyLayoutPreset(preset) => {
            app.apply_layout_preset(preset);
            app.status_toast = Some((true, format!("Preset layout: {}", preset.label())));
        }
        PaletteAction::ToggleOutputPopover => {
            app.output_popover_open = !app.output_popover_open;
            app.menu_open = false;
            app.theme_menu_open = false;
        }
        PaletteAction::ToggleSceneRename => {
            app.scene_rename_open = !app.scene_rename_open;
        }
        PaletteAction::ToggleLive => {
            let was_streaming = app.controller.stream_stats().is_streaming;
            let res = if was_streaming {
                app.controller.stop_streaming()
            } else {
                app.controller.start_streaming()
            };
            match res {
                Ok(()) => {
                    if !was_streaming {
                        app.on_live_started();
                    }
                }
                Err(err) => {
                    app.status_toast = Some((false, err.to_string()));
                    app.workspace_mode = WorkspaceMode::Setup;
                    app.active_dock_tab = SharedString::from("stream");
                    app.hub_open = true;
                }
            }
        }
        PaletteAction::ToggleRecord => {
            let starting = !app.controller.recording_stats().is_recording;
            let res = if starting {
                app.controller.start_recording()
            } else {
                app.controller.stop_recording()
            };
            match res {
                Ok(()) => {
                    if starting {
                        app.trigger_sakuga_fx(SakugaFxKind::Don);
                    }
                }
                Err(err) => {
                    app.status_toast = Some((false, err.to_string()));
                }
            }
        }
        PaletteAction::TogglePauseRecord => {
            let paused = app.controller.is_recording_paused();
            let res = if paused {
                app.controller.resume_recording()
            } else {
                app.controller.pause_recording()
            };
            if let Err(err) = res {
                app.status_toast = Some((false, err.to_string()));
            }
        }
        PaletteAction::ToggleReplay => {
            if app.controller.replay_stats().is_running {
                app.controller.stop_replay_buffer();
            } else if let Err(err) = app.controller.start_replay_buffer() {
                app.status_toast = Some((false, err.to_string()));
            }
        }
        PaletteAction::SaveReplay => match app.controller.save_replay_clip() {
            Ok(p) => {
                app.trigger_sakuga_fx(SakugaFxKind::Don);
                app.status_toast = Some((true, format!("Klip tersimpan: {}", p.display())));
            }
            Err(err) => app.status_toast = Some((false, err.to_string())),
        },
        PaletteAction::DropMarker => {
            let m = app.controller.drop_highlight_marker("Highlight");
            app.status_toast = Some((true, format!("Marker ditandai @ {}s", m.timestamp_secs)));
        }
        PaletteAction::RemuxMkv => app.trigger_remux_async(cx),
        PaletteAction::TakeSnapshot => match app.controller.take_program_snapshot() {
            Ok(p) => app.status_toast = Some((true, format!("Snapshot: {}", p.display()))),
            Err(err) => app.status_toast = Some((false, err.to_string())),
        },
        PaletteAction::ToggleStudioMode => {
            let next = !app.controller.is_studio_mode();
            app.controller.set_studio_mode(next);
        }
        PaletteAction::StudioTransition => {
            if !app.controller.is_studio_mode() {
                app.controller.set_studio_mode(true);
            }
            app.controller.transition_preview_to_program();
            app.trigger_sakuga_fx(SakugaFxKind::Shun);
        }
        PaletteAction::ToggleFocusMode => {
            app.focus_mode = !app.focus_mode;
            app.status_toast = Some((
                true,
                if app.focus_mode {
                    "Live Focus Mode aktif (panel studio disembunyikan)".into()
                } else {
                    "Live Focus Mode dimatikan".into()
                },
            ));
        }
        PaletteAction::TogglePrivacyShield => {
            let active = app.controller.toggle_privacy_shield();
            app.status_toast = Some((
                true,
                if active {
                    "Privacy Shield AKTIF".into()
                } else {
                    "Privacy Shield dimatikan".into()
                },
            ));
        }
        PaletteAction::ToggleSimpleMode => {
            app.simple_mode = !app.simple_mode;
            app.save_layout_if_enabled();
        }
        PaletteAction::ToggleDock => {
            app.hub_open = !app.hub_open;
        }
        PaletteAction::SetCanvas(preset) => {
            if let Err(err) = app.controller.set_canvas_mode(preset) {
                app.status_toast = Some((false, err.to_string()));
            }
        }
        PaletteAction::SwitchScene(id) => {
            if app.controller.is_studio_mode() {
                app.controller.set_preview_scene(&id);
            } else {
                app.controller.set_active_scene(&id);
            }
            app.trigger_sakuga_fx(SakugaFxKind::Shun);
        }
        PaletteAction::AddScene => {
            let n = app.controller.scenes().len() + 1;
            let sc = app.controller.add_scene(&format!("Adegan {n}"));
            if app.controller.is_studio_mode() {
                app.controller.set_preview_scene(&sc.id);
            } else {
                app.controller.set_active_scene(&sc.id);
            }
        }
        PaletteAction::ToggleMute(cid) => {
            if let Some(ch) = app
                .controller
                .audio_channels()
                .into_iter()
                .find(|c| c.id == cid)
            {
                app.controller.set_audio_channel(&cid, ch.volume, !ch.muted);
            }
        }
        PaletteAction::ToggleMicRnnoise => {
            if let Some(ch) = app
                .controller
                .audio_channels()
                .into_iter()
                .find(|c| c.id == "mic")
            {
                let mut dsp = ch.dsp;
                dsp.noise_suppression = !dsp.noise_suppression;
                app.controller.set_channel_dsp("mic", dsp);
                app.status_toast = Some((
                    true,
                    if app
                        .controller
                        .audio_channels()
                        .iter()
                        .find(|c| c.id == "mic")
                        .is_some_and(|c| c.dsp.noise_suppression)
                    {
                        "RNNoise Mic AKTIF".into()
                    } else {
                        "RNNoise Mic dimatikan".into()
                    },
                ));
            }
        }
        PaletteAction::OpenDockTab(tab) => {
            app.workspace_mode = WorkspaceMode::Setup;
            app.active_module_tab = None;
            app.active_plugin_tab = None;
            app.active_dock_tab = SharedString::from(tab);
            app.hub_open = true;
            app.focus_mode = false;
        }
        PaletteAction::OpenOverlayTemplates => {
            app.open_template_studio(true, 0);
        }
        PaletteAction::OpenOptimizer => {
            app.optimizer_open = true;
        }
        PaletteAction::OpenWizard => {
            app.onboarding_open = true;
            app.onboarding_step = 0;
        }
        PaletteAction::ExportBackup => match app.controller.export_backup(None) {
            Ok(p) => app.status_toast = Some((true, format!("Backup: {}", p.display()))),
            Err(err) => app.status_toast = Some((false, err.to_string())),
        },
        PaletteAction::ExportDiagnostics => match app.controller.export_diagnostics() {
            Ok(p) => app.status_toast = Some((true, format!("Diagnostik: {}", p.display()))),
            Err(err) => app.status_toast = Some((false, err.to_string())),
        },
        PaletteAction::ApplyTheme(name) => {
            if let Some(th) = builtin_themes().into_iter().find(|t| t.name == name) {
                app.controller.set_theme(th);
                app.trigger_sakuga_fx(SakugaFxKind::Kira);
            }
        }
        PaletteAction::OpenLiveFeedPopout => {
            open_live_feed_popout(app.controller.clone(), cx);
            app.status_toast = Some((true, "Jendela Live Feed Monitor 2 dibuka".into()));
        }
        PaletteAction::OpenProjectorPopout => {
            open_projector_popout(app.controller.clone(), cx);
            app.status_toast = Some((true, "Jendela Program Projector dibuka".into()));
        }
        PaletteAction::ToggleCanvasHandles => {
            app.show_canvas_handles = !app.show_canvas_handles;
            app.save_layout_if_enabled();
            app.status_toast = Some((
                true,
                if app.show_canvas_handles {
                    "Handle Edit Kanvas AKTIF".into()
                } else {
                    "Handle Edit Kanvas disembunyikan".into()
                },
            ));
        }
        PaletteAction::ToggleSnapGuides => {
            app.snap_enabled = !app.snap_enabled;
            app.save_layout_if_enabled();
            app.status_toast = Some((
                true,
                if app.snap_enabled {
                    "Snap Magnetik Kanvas AKTIF".into()
                } else {
                    "Snap Magnetik Kanvas dimatikan".into()
                },
            ));
        }
        PaletteAction::OpenShortcutsModal => {
            app.shortcuts_open = true;
        }
        PaletteAction::ToggleKansoIsland => {
            app.toggle_kanso_island(cx);
        }
        PaletteAction::OpenPreFlight => {
            app.preflight_open = true;
            app.preflight_tab = 0;
            app.preflight_report = Some(app.controller.run_preflight_check(false));
        }
        PaletteAction::ApplyAutoAudioBalance => {
            let msg = app.controller.apply_beginner_audio_balance();
            app.trigger_sakuga_fx(SakugaFxKind::Zubaan);
            app.status_toast = Some((true, msg));
        }
        PaletteAction::ToggleAutoStreamSize => {
            let mut next = app.controller.stream_config();
            next.auto_stream_size = !next.auto_stream_size;
            let state = if next.auto_stream_size { "ON" } else { "OFF (Manual)" };
            app.apply_stream_config(next);
            app.status_toast = Some((true, format!("Auto Size Stream: {state}")));
        }
        PaletteAction::AddMobileWebcam => {
            match app.controller.add_mobile_webcam_layer(false) {
                Ok(id) => {
                    app.selected_layer_id = Some(id);
                    app.active_dock_tab = gpui::SharedString::from("discover");
                    app.active_module_tab = Some("mod.cast-device".to_string());
                    app.hub_open = true;
                    app.workspace_mode = crate::live_dock::WorkspaceMode::Setup;
                    app.focus_mode = false;
                    app.status_toast =
                        Some((true, "Webcam HP ditambahkan ke kanvas (PiP)".to_string()));
                }
                Err(err) => app.status_toast = Some((false, err.to_string())),
            }
        }
        PaletteAction::ToggleSakugaVfx => {
            app.toggle_sakuga_vfx();
        }
        PaletteAction::OpenLanguageManager => {
            app.cmd_palette_open = false;
            app.menu_open = false;
            app.theme_menu_open = false;
            app.output_popover_open = false;
            app.language_modal_open = true;
        }
    }
}

pub fn render_command_palette(
    app: &KansoCastApp,
    t: &ThemeTokens,
    vp_h: f32,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    let query = app.inputs.value("cmd.query", "");
    let filtered = filter_commands(build_commands(app), &query);
    let sel_idx = if filtered.is_empty() {
        0
    } else {
        app.cmd_selected_idx.min(filtered.len() - 1)
    };
    let scrim = ThemeTokens::tint(hsla_rgb([0, 0, 0]), if t.dark { 0.62 } else { 0.34 });

    let mut rows = div()
        .id("cmd-palette-scroll")
        .max_h(px((vp_h - 210.0).clamp(150.0, 330.0)))
        .w_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1();

    if filtered.is_empty() {
        rows = rows.child(
            div()
                .p_4()
                .text_center()
                .text_size(px(12.0))
                .text_color(t.muted)
                .child(app.i18n.tr("cmd.empty")),
        );
    } else {
        for (i, cmd) in filtered.into_iter().take(12).enumerate() {
            let selected = i == sel_idx;
            let act = cmd.action.clone();
            let row_bg = if selected {
                if t.is_brutalist() || t.is_sakuga() {
                    t.accent
                } else {
                    ThemeTokens::tint(t.accent, 0.15)
                }
            } else {
                t.bg_card
            };
            let title_col = if selected && (t.is_brutalist() || t.is_sakuga()) {
                t.on_accent
            } else {
                t.text
            };
            let border_col = if selected {
                if t.is_brutalist() || t.is_sakuga() {
                    t.border
                } else {
                    ThemeTokens::tint(t.accent, 0.45)
                }
            } else {
                t.bg_card
            };

            rows = rows.child(
                div()
                    .id(SharedString::from(format!("cmd-row-{i}")))
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .cursor_pointer()
                    .bg(row_bg)
                    .border(px(1.0))
                    .border_color(border_col)
                    .rounded(px(t.radius_btn))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        execute_action(this, act.clone(), cx);
                        this.cmd_palette_open = false;
                        this.inputs.blur();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(if selected && (t.is_brutalist() || t.is_sakuga()) {
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .px_2()
                                    .py_0p5()
                                    .bg(t.bg_panel)
                                    .border(t.border_w)
                                    .border_color(t.border)
                                    .rounded(px(t.radius_btn))
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(10.5))
                                    .text_color(t.text)
                                    .child(cmd.category)
                            } else {
                                badge_chip(t, cmd.category, t.muted, false)
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .font_weight(if selected {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(title_col)
                                    .child(cmd.title),
                            ),
                    )
                    .when(!cmd.shortcut.is_empty(), |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .bg(t.recessed_bg)
                                .border(px(1.0))
                                .border_color(t.card_border)
                                .rounded(px(t.radius_btn.min(4.0)))
                                .font_family(t.mono_family.clone())
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.muted)
                                .child(cmd.shortcut),
                        )
                    }),
            );
        }
    }

    div()
        .id("cmd-palette-scrim")
        .absolute()
        .inset_0()
        .bg(scrim)
        .flex()
        .justify_center()
        .items_start()
        .pt(px(86.0))
        .on_click(cx.listener(|this, _, _, cx| {
            this.cmd_palette_open = false;
            this.inputs.blur();
            cx.notify();
        }))
        .child(
            div()
                .id("cmd-palette-card")
                .w(px(560.0))
                .p_3()
                .bg(t.bg_panel)
                .border(t.border_w)
                .border_color(if t.is_brutalist() || t.is_sakuga() {
                    t.border
                } else {
                    t.hairline
                })
                .rounded(px(t.radius_card))
                .shadow(t.modal_shadow())
                .flex()
                .flex_col()
                .gap_2p5()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(ph_icon(icons::MAGNIFYING_GLASS, 16.0, t.accent))
                        .child(div().flex_1().min_w_0().child(render_text_input(
                            "cmd-palette-search",
                            "cmd.query",
                            &app.i18n.tr("cmd.placeholder"),
                            "",
                            false,
                            app,
                            t,
                            cx,
                        )))
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .bg(t.recessed_bg)
                                .border(px(1.0))
                                .border_color(t.card_border)
                                .rounded(px(t.radius_btn.min(4.0)))
                                .font_family(t.mono_family.clone())
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.muted)
                                .child("ESC"),
                        ),
                )
                .child(div().h(px(1.0)).w_full().bg(t.card_border))
                .child(rows)
                .child(div().h(px(1.0)).w_full().bg(t.card_border))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .text_size(px(10.5))
                        .text_color(t.muted)
                        .child(app.i18n.tr("cmd.footer_nav"))
                        .child("Command Palette • KansoCast v2.3"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_filter_matches_case_insensitively() {
        let sample = vec![
            PaletteCommand {
                id: "1".into(),
                category: "Studio",
                title: "Aktifkan OBS Studio Mode".into(),
                shortcut: "",
                action: PaletteAction::ToggleStudioMode,
            },
            PaletteCommand {
                id: "2".into(),
                category: "Suara",
                title: "Bisukan Microphone".into(),
                shortcut: "",
                action: PaletteAction::ToggleMute("mic".into()),
            },
        ];

        assert_eq!(filter_commands(sample.clone(), "").len(), 2);
        let studio = filter_commands(sample.clone(), "obs studio");
        assert_eq!(studio.len(), 1);
        assert_eq!(studio[0].id, "1");

        let suara = filter_commands(sample.clone(), "suara mic");
        assert_eq!(suara.len(), 1);
        assert_eq!(suara[0].id, "2");

        let v21_cmds = vec![
            PaletteCommand {
                id: "ws-onair".into(),
                category: "Ruang",
                title: "Mode On-Air (Live Chat, Aktivitas & Quick Deck)".into(),
                shortcut: "",
                action: PaletteAction::SetWorkspaceMode(WorkspaceMode::OnAir),
            },
            PaletteCommand {
                id: "preset-vertical".into(),
                category: "Layout",
                title: "Preset Tata Letak: Vertikal TikTok / Shorts".into(),
                shortcut: "",
                action: PaletteAction::ApplyLayoutPreset(LayoutPreset::VerticalTikTok),
            },
            PaletteCommand {
                id: "out-pop".into(),
                category: "Siaran",
                title: "Buka Pengaturan Output & Encoder".into(),
                shortcut: "",
                action: PaletteAction::ToggleOutputPopover,
            },
        ];
        assert_eq!(filter_commands(v21_cmds.clone(), "on-air").len(), 1);
        assert_eq!(filter_commands(v21_cmds.clone(), "tiktok").len(), 1);
        assert_eq!(filter_commands(v21_cmds, "encoder").len(), 1);

        let v23_cmds = vec![
            PaletteCommand {
                id: "pop-feed".into(),
                category: "Jendela",
                title: "Lepas Live Feed ke Jendela Monitor 2".into(),
                shortcut: "",
                action: PaletteAction::OpenLiveFeedPopout,
            },
            PaletteCommand {
                id: "pop-proj".into(),
                category: "Jendela",
                title: "Buka Program Projector Clean Output".into(),
                shortcut: "",
                action: PaletteAction::OpenProjectorPopout,
            },
            PaletteCommand {
                id: "canvas-snap".into(),
                category: "Kanvas",
                title: "Aktifkan Snap Magnetik Kanvas (1/3 Safe Zone)".into(),
                shortcut: "",
                action: PaletteAction::ToggleSnapGuides,
            },
            PaletteCommand {
                id: "shortcuts-help".into(),
                category: "Bantuan",
                title: "Buka Panduan Shortcut & Kontrol Studio".into(),
                shortcut: "? / F1",
                action: PaletteAction::OpenShortcutsModal,
            },
        ];
        assert_eq!(filter_commands(v23_cmds.clone(), "monitor 2").len(), 1);
        assert_eq!(filter_commands(v23_cmds.clone(), "projector").len(), 1);
        assert_eq!(filter_commands(v23_cmds.clone(), "snap").len(), 1);
        assert_eq!(filter_commands(v23_cmds, "shortcut").len(), 1);

        let lang_cmds = vec![PaletteCommand {
            id: "open-lang".into(),
            category: "言語",
            title: "言語パック管理を開く".into(),
            shortcut: "",
            action: PaletteAction::OpenLanguageManager,
        }];
        assert_eq!(filter_commands(lang_cmds.clone(), "language").len(), 1);
        assert_eq!(filter_commands(lang_cmds, "bahasa").len(), 1);
    }
}
