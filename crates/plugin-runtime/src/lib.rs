pub mod net_bridge;
pub mod packaging;
pub mod permissions;
pub mod wasm_host;

pub use packaging::{
    compute_file_sha256, install_kansoplugin, load_kansotheme, pack_kansoplugin, save_kansotheme,
};

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use core_types::{
    LayerVisibility, OverlayCommand, PendingPermissionPrompt, PluginCatalogEntry, PluginInfo,
    PluginManifest, PluginOverlayBatch, PluginRuntimeKind, PluginStatus, PluginUiItem,
    StudioRuntimeContext,
};
use net_bridge::PluginNetBridge;
use parking_lot::Mutex;
use permissions::PermissionStore;
use rhai::serde::{from_dynamic, to_dynamic};
use rhai::{Dynamic, Engine, EvalAltResult, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use wasm_host::WasmPluginInstance;

const MAX_OPERATIONS: u64 = 50_000;
const STATE_FILE_NAME: &str = "plugins_state.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedPluginOverrides {
    enabled: HashMap<String, bool>,
    visibility: HashMap<String, LayerVisibility>,
}

struct LoadedPlugin {
    manifest: PluginManifest,
    dir_path: PathBuf,
    status: PluginStatus,
    enabled: bool,
    visibility: LayerVisibility,
    ast: Option<AST>,
    wasm: Option<WasmPluginInstance>,
    state: Dynamic,
    has_tick: bool,
    has_action: bool,
    has_toggle: bool,
    has_ui: bool,
    has_overlay: bool,
}

impl LoadedPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            manifest: self.manifest.clone(),
            dir_path: self.dir_path.to_string_lossy().into_owned(),
            status: self.status.clone(),
            enabled: self.enabled,
            visibility: self.visibility,
        }
    }

    fn is_loaded(&self) -> bool {
        self.ast.is_some() || self.wasm.is_some()
    }
}

/// Manages sandboxed, hot-reloadable Rhai and WASM plugins inside `plugins/`
/// with shared Event Bus, synthesized Alert SFX triggers, and permissioned HTTP/WS networking.
pub struct PluginManager {
    plugins_dir: PathBuf,
    engine: Arc<Engine>,
    plugins: Vec<LoadedPlugin>,
    overrides: PersistedPluginOverrides,
    perms: Arc<Mutex<PermissionStore>>,
    net_bridge: Arc<PluginNetBridge>,
    event_bus: Arc<Mutex<HashMap<String, VecDeque<String>>>>,
    sfx_queue: Arc<Mutex<VecDeque<(f32, u32)>>>,
    current_plugin_id: Arc<Mutex<String>>,
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".DS_Store" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn seed_bundled_plugins(bundled_dir: &Path, user_dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(user_dir)?;
    for entry in fs::read_dir(bundled_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let target_subdir = user_dir.join(entry.file_name());
        if !target_subdir.exists() {
            copy_dir_recursive(&entry.path(), &target_subdir)?;
        }
    }
    Ok(())
}

fn resolve_plugins_dir_with(
    env_dir: Option<PathBuf>,
    cwd: Option<PathBuf>,
    exe_path: Option<PathBuf>,
    user_config_dir: Option<PathBuf>,
) -> PathBuf {
    if let Some(candidate) = env_dir {
        if candidate.exists() {
            return candidate;
        }
    }

    if let Some(cwd) = cwd {
        let direct = cwd.join("plugins");
        if direct.exists() {
            return direct;
        }
    }

    if let Some(exe) = exe_path {
        if let Some(exe_dir) = exe.parent() {
            let beside_exe = exe_dir.join("plugins");
            if beside_exe.exists() {
                return beside_exe;
            }
            if let Some(contents_dir) = exe_dir.parent() {
                let bundled_macos = contents_dir.join("Resources").join("plugins");
                if bundled_macos.exists() {
                    if let Some(cfg) = user_config_dir.as_ref() {
                        let user_plugins = cfg.join("KansoCast").join("plugins");
                        if seed_bundled_plugins(&bundled_macos, &user_plugins).is_ok() {
                            return user_plugins;
                        }
                    }
                    return bundled_macos;
                }
            }
            if let Some(target_dir) = exe_dir.parent() {
                if let Some(ws_root) = target_dir.parent() {
                    let ws_plugins = ws_root.join("plugins");
                    if ws_plugins.exists() {
                        return ws_plugins;
                    }
                }
            }
        }
    }

    if let Some(cfg) = user_config_dir {
        return cfg.join("KansoCast").join("plugins");
    }

    PathBuf::from("plugins")
}

impl PluginManager {
    /// Resolves the active `plugins` directory across dev workspace, Windows portable/NSIS, and macOS `.app` bundles.
    pub fn resolve_plugins_dir() -> PathBuf {
        resolve_plugins_dir_with(
            std::env::var("KANSO_PLUGINS_DIR").ok().map(PathBuf::from),
            std::env::current_dir().ok(),
            std::env::current_exe().ok(),
            dirs::config_dir(),
        )
    }

    /// Creates a `PluginManager` and loads every plugin directory inside `dir`.
    pub fn load_from_dir(dir: PathBuf) -> Self {
        let perms = Arc::new(Mutex::new(PermissionStore::load(&dir)));
        let net_bridge = Arc::new(PluginNetBridge::new(perms.clone()));
        let event_bus = Arc::new(Mutex::new(HashMap::new()));
        let sfx_queue = Arc::new(Mutex::new(VecDeque::new()));
        let current_plugin_id = Arc::new(Mutex::new(String::new()));

        let engine = Arc::new(build_sandboxed_engine(
            net_bridge.clone(),
            event_bus.clone(),
            sfx_queue.clone(),
            current_plugin_id.clone(),
        ));

        let mut manager = Self {
            plugins_dir: dir,
            engine,
            plugins: Vec::new(),
            overrides: PersistedPluginOverrides::default(),
            perms,
            net_bridge,
            event_bus,
            sfx_queue,
            current_plugin_id,
        };
        manager.reload_all();
        manager
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    /// Hot-reloads all plugins from disk while preserving `plugins_state.json` & `permissions.json`.
    pub fn reload_all(&mut self) {
        if let Err(err) = fs::create_dir_all(&self.plugins_dir) {
            warn!(
                "Could not ensure plugins directory {:?}: {err}",
                self.plugins_dir
            );
        }

        self.net_bridge.close_all();
        self.perms.lock().reload_dir(&self.plugins_dir);
        self.overrides = load_overrides(&self.plugins_dir.join(STATE_FILE_NAME));
        self.plugins.clear();

        let Ok(entries) = fs::read_dir(&self.plugins_dir) else {
            warn!("Unable to read plugins directory {:?}", self.plugins_dir);
            return;
        };

        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();

        for dir in dirs {
            let manifest_path = dir.join("plugin.toml");
            if !manifest_path.exists() {
                continue;
            }
            let loaded = self.load_single_plugin(&dir, &manifest_path);
            info!(
                "Plugin loaded: {} ({}) -> {:?}",
                loaded.manifest.id, loaded.manifest.name, loaded.status
            );
            self.plugins.push(loaded);
        }

        let meta: Vec<(String, String, Vec<String>)> = self
            .plugins
            .iter()
            .map(|p| {
                (
                    p.manifest.id.clone(),
                    p.manifest.name.clone(),
                    p.manifest.permissions.clone(),
                )
            })
            .collect();
        self.net_bridge.set_plugin_metadata(meta);
    }

    fn load_single_plugin(&self, dir: &Path, manifest_path: &Path) -> LoadedPlugin {
        let raw_toml = match fs::read_to_string(manifest_path) {
            Ok(s) => s,
            Err(err) => {
                return error_plugin_stub(dir, format!("Failed to read plugin.toml: {err}"));
            }
        };

        let manifest: PluginManifest = match toml::from_str(&raw_toml) {
            Ok(m) => m,
            Err(err) => {
                return error_plugin_stub(dir, format!("Invalid plugin.toml: {err}"));
            }
        };

        let enabled = self
            .overrides
            .enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.enabled);
        let visibility = self
            .overrides
            .visibility
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.visibility);

        let entry_path = dir.join(&manifest.entry);

        if manifest.runtime == PluginRuntimeKind::Wasm {
            let bytes = match fs::read(&entry_path) {
                Ok(b) => b,
                Err(err) => {
                    return LoadedPlugin {
                        manifest,
                        dir_path: dir.to_path_buf(),
                        status: PluginStatus::Error(format!(
                            "Failed to read WASM entry {:?}: {err}",
                            entry_path
                        )),
                        enabled,
                        visibility,
                        ast: None,
                        wasm: None,
                        state: Dynamic::from(Map::new()),
                        has_tick: false,
                        has_action: false,
                        has_toggle: false,
                        has_ui: false,
                        has_overlay: false,
                    };
                }
            };

            return match WasmPluginInstance::load(&manifest.id, &bytes) {
                Ok(wasm) => {
                    let status = if enabled {
                        PluginStatus::Active
                    } else {
                        PluginStatus::Disabled
                    };
                    LoadedPlugin {
                        manifest,
                        dir_path: dir.to_path_buf(),
                        status,
                        enabled,
                        visibility,
                        ast: None,
                        wasm: Some(wasm),
                        state: Dynamic::from(Map::new()),
                        has_tick: true,
                        has_action: true,
                        has_toggle: false,
                        has_ui: true,
                        has_overlay: true,
                    }
                }
                Err(err) => LoadedPlugin {
                    manifest,
                    dir_path: dir.to_path_buf(),
                    status: PluginStatus::Error(format!("WASM load error: {err}")),
                    enabled,
                    visibility,
                    ast: None,
                    wasm: None,
                    state: Dynamic::from(Map::new()),
                    has_tick: false,
                    has_action: false,
                    has_toggle: false,
                    has_ui: false,
                    has_overlay: false,
                },
            };
        }

        let script = match fs::read_to_string(&entry_path) {
            Ok(s) => s,
            Err(err) => {
                return LoadedPlugin {
                    manifest,
                    dir_path: dir.to_path_buf(),
                    status: PluginStatus::Error(format!(
                        "Failed to read entry {:?}: {err}",
                        entry_path
                    )),
                    enabled,
                    visibility,
                    ast: None,
                    wasm: None,
                    state: Dynamic::from(Map::new()),
                    has_tick: false,
                    has_action: false,
                    has_toggle: false,
                    has_ui: false,
                    has_overlay: false,
                };
            }
        };

        let ast = match self.engine.compile(&script) {
            Ok(ast) => ast,
            Err(err) => {
                return LoadedPlugin {
                    manifest,
                    dir_path: dir.to_path_buf(),
                    status: PluginStatus::Error(format!("Rhai syntax error: {err}")),
                    enabled,
                    visibility,
                    ast: None,
                    wasm: None,
                    state: Dynamic::from(Map::new()),
                    has_tick: false,
                    has_action: false,
                    has_toggle: false,
                    has_ui: false,
                    has_overlay: false,
                };
            }
        };

        let has_init = has_fn(&ast, "init");
        let has_tick = has_fn(&ast, "on_tick");
        let has_action = has_fn(&ast, "on_action");
        let has_toggle = has_fn(&ast, "on_toggle");
        let has_ui = has_fn(&ast, "on_ui");
        let has_overlay = has_fn(&ast, "on_overlay");

        *self.current_plugin_id.lock() = manifest.id.clone();
        let mut scope = Scope::new();
        let state = if has_init {
            match self.engine.call_fn::<Dynamic>(&mut scope, &ast, "init", ()) {
                Ok(s) => s,
                Err(err) => {
                    return LoadedPlugin {
                        manifest,
                        dir_path: dir.to_path_buf(),
                        status: PluginStatus::Error(format!("init() failed: {err}")),
                        enabled,
                        visibility,
                        ast: Some(ast),
                        wasm: None,
                        state: Dynamic::from(Map::new()),
                        has_tick,
                        has_action,
                        has_toggle,
                        has_ui,
                        has_overlay,
                    };
                }
            }
        } else {
            Dynamic::from(Map::new())
        };

        let status = if enabled {
            PluginStatus::Active
        } else {
            PluginStatus::Disabled
        };

        LoadedPlugin {
            manifest,
            dir_path: dir.to_path_buf(),
            status,
            enabled,
            visibility,
            ast: Some(ast),
            wasm: None,
            state,
            has_tick,
            has_action,
            has_toggle,
            has_ui,
            has_overlay,
        }
    }

    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        self.plugins.iter().map(LoadedPlugin::info).collect()
    }

    pub fn set_enabled(&mut self, plugin_id: &str, enabled: bool) {
        if let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) {
            plugin.enabled = enabled;
            if plugin.is_loaded() {
                plugin.status = if enabled {
                    PluginStatus::Active
                } else {
                    PluginStatus::Disabled
                };
            }
            self.overrides.enabled.insert(plugin_id.to_string(), enabled);
            save_overrides(&self.plugins_dir.join(STATE_FILE_NAME), &self.overrides);
        }
    }

    pub fn set_visibility(&mut self, plugin_id: &str, visibility: LayerVisibility) {
        if let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) {
            plugin.visibility = visibility;
            self.overrides
                .visibility
                .insert(plugin_id.to_string(), visibility);
            save_overrides(&self.plugins_dir.join(STATE_FILE_NAME), &self.overrides);
        }
    }

    /// Advances all active plugins (Rhai + WASM) and collects normalized overlay commands.
    pub fn tick_and_collect_overlays(
        &mut self,
        ctx: &StudioRuntimeContext,
        dt_secs: f32,
    ) -> Vec<PluginOverlayBatch> {
        let ctx_dyn = Dynamic::from(ctx_to_map(ctx));
        let dt_ms = (dt_secs * 1000.0).round() as i32;
        let mut batches = Vec::new();

        for plugin in &mut self.plugins {
            if !plugin.enabled || plugin.status != PluginStatus::Active {
                continue;
            }

            if let Some(ref mut wasm) = plugin.wasm {
                if let Err(err) = wasm.on_tick(dt_ms) {
                    warn!("{err}");
                    plugin.status = PluginStatus::Error(err);
                    continue;
                }
                match wasm.on_overlay() {
                    Ok(commands) if !commands.is_empty() => {
                        batches.push(PluginOverlayBatch {
                            plugin_id: plugin.manifest.id.clone(),
                            visibility: plugin.visibility,
                            commands,
                        });
                    }
                    Ok(_) => {}
                    Err(err) => {
                        warn!("{err}");
                        plugin.status = PluginStatus::Error(err);
                    }
                }
                continue;
            }

            let Some(ref ast) = plugin.ast else {
                continue;
            };
            *self.current_plugin_id.lock() = plugin.manifest.id.clone();

            if plugin.has_tick {
                let mut scope = Scope::new();
                match self.engine.call_fn::<Dynamic>(
                    &mut scope,
                    ast,
                    "on_tick",
                    (plugin.state.clone(), ctx_dyn.clone(), dt_secs as f64),
                ) {
                    Ok(next_state) => plugin.state = next_state,
                    Err(err) => {
                        warn!("Plugin '{}' on_tick error: {err}", plugin.manifest.id);
                        plugin.status = PluginStatus::Error(format_rhai_error(&err));
                        continue;
                    }
                }
            }

            if plugin.has_overlay {
                let mut scope = Scope::new();
                match self.engine.call_fn::<Dynamic>(
                    &mut scope,
                    ast,
                    "on_overlay",
                    (plugin.state.clone(), ctx_dyn.clone()),
                ) {
                    Ok(result) => {
                        let commands = parse_overlay_commands(result);
                        if !commands.is_empty() {
                            batches.push(PluginOverlayBatch {
                                plugin_id: plugin.manifest.id.clone(),
                                visibility: plugin.visibility,
                                commands,
                            });
                        }
                    }
                    Err(err) => {
                        warn!("Plugin '{}' on_overlay error: {err}", plugin.manifest.id);
                        plugin.status = PluginStatus::Error(format_rhai_error(&err));
                    }
                }
            }
        }

        batches
    }

    pub fn render_plugin_ui(
        &mut self,
        plugin_id: &str,
        ctx: &StudioRuntimeContext,
    ) -> Vec<PluginUiItem> {
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) else {
            return Vec::new();
        };
        if !plugin.enabled || plugin.status != PluginStatus::Active || !plugin.has_ui {
            return Vec::new();
        }

        if let Some(ref mut wasm) = plugin.wasm {
            return match wasm.on_ui() {
                Ok(items) => items,
                Err(err) => {
                    warn!("{err}");
                    plugin.status = PluginStatus::Error(err);
                    Vec::new()
                }
            };
        }

        let Some(ref ast) = plugin.ast else {
            return Vec::new();
        };

        *self.current_plugin_id.lock() = plugin.manifest.id.clone();
        let ctx_dyn = Dynamic::from(ctx_to_map(ctx));
        let mut scope = Scope::new();
        match self.engine.call_fn::<Dynamic>(
            &mut scope,
            ast,
            "on_ui",
            (plugin.state.clone(), ctx_dyn),
        ) {
            Ok(val) => parse_ui_items(val),
            Err(err) => {
                warn!("Plugin '{}' on_ui error: {err}", plugin.manifest.id);
                plugin.status = PluginStatus::Error(format_rhai_error(&err));
                Vec::new()
            }
        }
    }

    pub fn dispatch_action(
        &mut self,
        plugin_id: &str,
        action_id: &str,
        payload: &str,
        ctx: &StudioRuntimeContext,
    ) {
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) else {
            return;
        };
        if !plugin.enabled || plugin.status != PluginStatus::Active || !plugin.has_action {
            return;
        }

        if let Some(ref mut wasm) = plugin.wasm {
            let code = action_id.parse::<i32>().unwrap_or(1);
            if let Err(err) = wasm.on_action(code) {
                warn!("{err}");
                plugin.status = PluginStatus::Error(err);
            }
            return;
        }

        let Some(ref ast) = plugin.ast else {
            return;
        };

        *self.current_plugin_id.lock() = plugin.manifest.id.clone();
        let ctx_dyn = Dynamic::from(ctx_to_map(ctx));
        let mut scope = Scope::new();
        match self.engine.call_fn::<Dynamic>(
            &mut scope,
            ast,
            "on_action",
            (
                plugin.state.clone(),
                action_id.to_string(),
                payload.to_string(),
                ctx_dyn,
            ),
        ) {
            Ok(next_state) => plugin.state = next_state,
            Err(err) => {
                warn!("Plugin '{}' on_action error: {err}", plugin.manifest.id);
                plugin.status = PluginStatus::Error(format_rhai_error(&err));
            }
        }
    }

    pub fn dispatch_toggle(
        &mut self,
        plugin_id: &str,
        key: &str,
        value: bool,
        ctx: &StudioRuntimeContext,
    ) {
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.manifest.id == plugin_id) else {
            return;
        };
        if !plugin.enabled || plugin.status != PluginStatus::Active || !plugin.has_toggle {
            return;
        }
        let Some(ref ast) = plugin.ast else {
            return;
        };

        *self.current_plugin_id.lock() = plugin.manifest.id.clone();
        let ctx_dyn = Dynamic::from(ctx_to_map(ctx));
        let mut scope = Scope::new();
        match self.engine.call_fn::<Dynamic>(
            &mut scope,
            ast,
            "on_toggle",
            (plugin.state.clone(), key.to_string(), value, ctx_dyn),
        ) {
            Ok(next_state) => plugin.state = next_state,
            Err(err) => {
                warn!("Plugin '{}' on_toggle error: {err}", plugin.manifest.id);
                plugin.status = PluginStatus::Error(format_rhai_error(&err));
            }
        }
    }

    pub fn take_sfx_triggers(&mut self) -> Vec<(f32, u32)> {
        let mut q = self.sfx_queue.lock();
        q.drain(..).collect()
    }

    pub fn pending_permissions(&self) -> Vec<PendingPermissionPrompt> {
        self.perms.lock().pending_prompts()
    }

    pub fn respond_permission(&mut self, plugin_id: &str, permission: &str, allow: bool) {
        self.perms.lock().respond(plugin_id, permission, allow);
    }

    pub fn install_package(
        &mut self,
        archive_path: &Path,
        expected_sha256: Option<&str>,
    ) -> Result<PathBuf> {
        let dest = install_kansoplugin(archive_path, expected_sha256, &self.plugins_dir)?;
        self.reload_all();
        Ok(dest)
    }

    pub fn pack_plugin(&self, plugin_id: &str, out_path: &Path) -> Result<String> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.manifest.id == plugin_id)
            .with_context(|| format!("Plugin '{plugin_id}' not found"))?;
        pack_kansoplugin(&plugin.dir_path, out_path)
    }

    pub fn catalog(&self) -> Vec<PluginCatalogEntry> {
        let is_installed = |id: &str| self.plugins.iter().any(|p| p.manifest.id == id);
        vec![
            PluginCatalogEntry {
                id: "kanso.youtube-live".to_string(),
                name: "YouTube Live Chat".to_string(),
                version: "1.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Real YouTube Data API v3 live chat polling into Unified Multi-Chat."
                    .to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Chat & Streaming".to_string(),
                installed: is_installed("kanso.youtube-live"),
            },
            PluginCatalogEntry {
                id: "kanso.twitch-live".to_string(),
                name: "Twitch IRC Chat".to_string(),
                version: "1.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Live Twitch WebSocket IRC client routed into Unified Multi-Chat."
                    .to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Chat & Streaming".to_string(),
                installed: is_installed("kanso.twitch-live"),
            },
            PluginCatalogEntry {
                id: "kanso.id-donations".to_string(),
                name: "ID Donations (Saweria / Trakteer / Sociabuzz)".to_string(),
                version: "1.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Tip alerts & audio chimes for Indonesian creator platforms."
                    .to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Monetization".to_string(),
                installed: is_installed("kanso.id-donations"),
            },
            PluginCatalogEntry {
                id: "kanso.wasm-ticker".to_string(),
                name: "WASM Sandbox Ticker".to_string(),
                version: "1.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Native speed WebAssembly plugin running on fuel-metered wasmi 2.0."
                    .to_string(),
                runtime: PluginRuntimeKind::Wasm,
                category: "SDK Showcase".to_string(),
                installed: is_installed("kanso.wasm-ticker"),
            },
            PluginCatalogEntry {
                id: "kanso.stream-alerts".to_string(),
                name: "Stream Alerts v2".to_string(),
                version: "2.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Alert queue listening on shared bus with Selective Recording."
                    .to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Alerts".to_string(),
                installed: is_installed("kanso.stream-alerts"),
            },
            PluginCatalogEntry {
                id: "kanso.multi-chat".to_string(),
                name: "Multi-Chat & Goal v2".to_string(),
                version: "2.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "Aggregates YouTube, Twitch & donation events onto the stage."
                    .to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Chat & Widgets".to_string(),
                installed: is_installed("kanso.multi-chat"),
            },
            PluginCatalogEntry {
                id: "kanso.live-hud".to_string(),
                name: "Live Telemetry HUD".to_string(),
                version: "1.0.0".to_string(),
                author: "KansoCast Official".to_string(),
                description: "FPS, bitrates & audio peak overlay badge.".to_string(),
                runtime: PluginRuntimeKind::Rhai,
                category: "Telemetry".to_string(),
                installed: is_installed("kanso.live-hud"),
            },
        ]
    }

    pub fn shutdown(&mut self) {
        self.net_bridge.close_all();
        self.event_bus.lock().clear();
    }

    /// Generates a new user starter plugin folder inside `plugins/<slug>` and hot-reloads it.
    pub fn create_user_plugin(&mut self, slug: &str, display_name: &str) -> Result<PathBuf> {
        let clean_slug: String = slug
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let clean_slug = clean_slug.trim_matches('-').to_string();
        if clean_slug.is_empty() {
            anyhow::bail!("Plugin slug cannot be empty");
        }

        let name = if display_name.trim().is_empty() {
            clean_slug.clone()
        } else {
            display_name.trim().to_string()
        };

        let dir = self.plugins_dir.join(&clean_slug);
        if dir.exists() {
            anyhow::bail!("Plugin folder '{}' already exists", clean_slug);
        }

        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create plugin folder {:?}", dir))?;

        let plugin_id = format!("user.{clean_slug}");
        let escaped_name = name.replace('"', "\\\"");
        let toml_content = format!(
            "id = \"{plugin_id}\"\n\
             name = \"{escaped_name}\"\n\
             version = \"0.1.0\"\n\
             author = \"Creator\"\n\
             description = \"Custom lower-third banner created from KansoCast.\"\n\
             runtime = \"rhai\"\n\
             entry = \"main.rhai\"\n\
             enabled = true\n\
             visibility = \"both\"\n\
             capabilities = [\"overlay\", \"dock_panel\"]\n"
        );

        let rhai_content = format!(
            "fn init() {{\n    \
                #{{\n        \
                    banner_text: \"{escaped_name} • Live on KansoCast\",\n        \
                    show_banner: true\n    \
                }}\n\
            }}\n\n\
            fn on_toggle(state, key, value, _ctx) {{\n    \
                state[key] = value;\n    \
                state\n\
            }}\n\n\
            fn on_action(state, action_id, payload, _ctx) {{\n    \
                if action_id == \"set_text\" && payload.trim() != \"\" {{\n        \
                    state.banner_text = payload.trim();\n    \
                }}\n    \
                state\n\
            }}\n\n\
            fn on_ui(state, _ctx) {{\n    \
                [\n        \
                    ui_heading(\"{escaped_name}\"),\n        \
                    ui_kv(\"Current Banner\", state.banner_text),\n        \
                    ui_toggle(\"show_banner\", \"Show Lower-Third Banner\", state.show_banner),\n        \
                    ui_input(\"set_text\", \"Edit lower-third text...\", \"Update\")\n    \
                ]\n\
            }}\n\n\
            fn on_overlay(state, _ctx) {{\n    \
                if !state.show_banner {{\n        \
                    return [];\n    \
                }}\n    \
                [\n        \
                    ov_text_bg(0.03, 0.82, state.banner_text, 15.0, rgba(248, 250, 252, 255), rgba(14, 116, 144, 215))\n    \
                ]\n\
            }}\n"
        );

        fs::write(dir.join("plugin.toml"), toml_content)?;
        fs::write(dir.join("main.rhai"), rhai_content)?;

        self.reload_all();
        Ok(dir)
    }
}

fn error_plugin_stub(dir: &Path, err_msg: String) -> LoadedPlugin {
    let folder_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("broken-plugin")
        .to_string();
    LoadedPlugin {
        manifest: PluginManifest {
            id: format!("invalid.{folder_name}"),
            name: folder_name,
            version: "0.0.0".to_string(),
            author: String::new(),
            description: String::new(),
            runtime: PluginRuntimeKind::Rhai,
            entry: "main.rhai".to_string(),
            enabled: false,
            visibility: LayerVisibility::Both,
            capabilities: Vec::new(),
            permissions: Vec::new(),
        },
        dir_path: dir.to_path_buf(),
        status: PluginStatus::Error(err_msg),
        enabled: false,
        visibility: LayerVisibility::Both,
        ast: None,
        wasm: None,
        state: Dynamic::from(Map::new()),
        has_tick: false,
        has_action: false,
        has_toggle: false,
        has_ui: false,
        has_overlay: false,
    }
}

fn has_fn(ast: &AST, name: &str) -> bool {
    ast.iter_functions().any(|f| f.name == name)
}

fn format_rhai_error(err: &EvalAltResult) -> String {
    err.to_string()
}

fn load_overrides(path: &Path) -> PersistedPluginOverrides {
    let Ok(raw) = fs::read_to_string(path) else {
        return PersistedPluginOverrides::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_overrides(path: &Path, overrides: &PersistedPluginOverrides) {
    if let Ok(json) = serde_json::to_string_pretty(overrides) {
        let _ = fs::write(path, json);
    }
}

fn ctx_to_map(ctx: &StudioRuntimeContext) -> Map {
    let mut m = Map::new();
    m.insert("is_recording".into(), Dynamic::from(ctx.is_recording));
    m.insert("elapsed_secs".into(), Dynamic::from(ctx.elapsed_secs));
    m.insert("fps".into(), Dynamic::from(ctx.fps as f64));
    m.insert(
        "encoder_label".into(),
        Dynamic::from(ctx.encoder_label.clone()),
    );
    m.insert("canvas_mode".into(), Dynamic::from(ctx.canvas_mode.clone()));
    m.insert(
        "active_scene".into(),
        Dynamic::from(ctx.active_scene.clone()),
    );
    m.insert(
        "desktop_peak_db".into(),
        Dynamic::from((ctx.desktop_peak_db as f64).round()),
    );
    m.insert(
        "mic_peak_db".into(),
        Dynamic::from((ctx.mic_peak_db as f64).round()),
    );
    m.insert(
        "frames_encoded".into(),
        Dynamic::from(ctx.frames_encoded as i64),
    );
    m.insert(
        "frames_dropped".into(),
        Dynamic::from(ctx.frames_dropped as i64),
    );
    m.insert("is_streaming".into(), Dynamic::from(ctx.is_streaming));
    m.insert("replay_active".into(), Dynamic::from(ctx.replay_active));
    m.insert(
        "stream_dropped_frames".into(),
        Dynamic::from(ctx.stream_dropped_frames as i64),
    );
    m
}

fn dyn_to_f32(val: &Dynamic) -> f32 {
    if let Ok(f) = val.as_float() {
        return f as f32;
    }
    if let Ok(i) = val.as_int() {
        return i as f32;
    }
    0.0
}

fn dyn_to_f64(val: &Dynamic) -> f64 {
    if let Ok(f) = val.as_float() {
        return f;
    }
    if let Ok(i) = val.as_int() {
        return i as f64;
    }
    0.0
}

fn dyn_to_rgba(val: Dynamic) -> [u8; 4] {
    if let Ok(arr) = val.into_array() {
        let byte = |idx: usize, fallback: u8| -> u8 {
            arr.get(idx)
                .map(|v| dyn_to_f32(v).clamp(0.0, 255.0) as u8)
                .unwrap_or(fallback)
        };
        return [byte(0, 255), byte(1, 255), byte(2, 255), byte(3, 255)];
    }
    [255, 255, 255, 255]
}

fn build_sandboxed_engine(
    net_bridge: Arc<PluginNetBridge>,
    event_bus: Arc<Mutex<HashMap<String, VecDeque<String>>>>,
    sfx_queue: Arc<Mutex<VecDeque<(f32, u32)>>>,
    current_plugin_id: Arc<Mutex<String>>,
) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_operations(MAX_OPERATIONS);
    engine.set_max_call_levels(32);
    engine.set_max_expr_depths(32, 32);
    engine.set_max_string_size(64 * 1024);
    engine.set_max_array_size(1_024);
    engine.set_max_map_size(256);

    // Utilities
    engine.register_fn("rgba", |r: i64, g: i64, b: i64, a: i64| -> rhai::Array {
        vec![
            Dynamic::from(r.clamp(0, 255)),
            Dynamic::from(g.clamp(0, 255)),
            Dynamic::from(b.clamp(0, 255)),
            Dynamic::from(a.clamp(0, 255)),
        ]
    });

    engine.register_fn("clamp01", |v: Dynamic| -> f64 {
        dyn_to_f64(&v).clamp(0.0, 1.0)
    });

    engine.register_fn("fmt_time", |secs: Dynamic| -> String {
        let total = dyn_to_f64(&secs).max(0.0) as u64;
        let h = total / 3600;
        let m = (total % 3600) / 60;
        let s = total % 60;
        format!("{h:02}:{m:02}:{s:02}")
    });

    // Event Bus (inter-plugin communication)
    let bus_pub = event_bus.clone();
    engine.register_fn("bus_publish", move |topic: &str, msg: &str| {
        let mut guard = bus_pub.lock();
        let q = guard
            .entry(topic.to_string())
            .or_insert_with(|| VecDeque::with_capacity(64));
        if q.len() >= 64 {
            q.pop_front();
        }
        q.push_back(msg.to_string());
    });

    let bus_sub = event_bus;
    engine.register_fn("bus_poll", move |topic: &str| -> rhai::Array {
        let mut guard = bus_sub.lock();
        let Some(q) = guard.get_mut(topic) else {
            return Vec::new();
        };
        q.drain(..).map(Dynamic::from).collect()
    });

    // Synthesized SFX Alert chime trigger
    engine.register_fn("play_sfx", move |freq_hz: Dynamic, duration_ms: Dynamic| {
        let f = dyn_to_f32(&freq_hz);
        let ms = dyn_to_f64(&duration_ms).max(40.0) as u32;
        sfx_queue.lock().push_back((f, ms));
    });

    // Permissioned Network Bridge (HTTP & WebSocket)
    let nb1 = net_bridge.clone();
    let pid1 = current_plugin_id.clone();
    engine.register_fn("net_http_get", move |req_id: &str, url: &str| -> String {
        let pid = pid1.lock().clone();
        nb1.http_get(&pid, req_id, url)
    });

    let nb2 = net_bridge.clone();
    let pid2 = current_plugin_id.clone();
    engine.register_fn("net_http_poll", move |req_id: &str| -> String {
        let pid = pid2.lock().clone();
        nb2.http_poll(&pid, req_id)
    });

    let nb3 = net_bridge.clone();
    let pid3 = current_plugin_id.clone();
    engine.register_fn("net_ws_connect", move |conn_id: &str, url: &str| -> String {
        let pid = pid3.lock().clone();
        nb3.ws_connect(&pid, conn_id, url)
    });

    let nb4 = net_bridge.clone();
    let pid4 = current_plugin_id.clone();
    engine.register_fn("net_ws_send", move |conn_id: &str, msg: &str| -> bool {
        let pid = pid4.lock().clone();
        nb4.ws_send(&pid, conn_id, msg)
    });

    let nb5 = net_bridge.clone();
    let pid5 = current_plugin_id.clone();
    engine.register_fn("net_ws_poll", move |conn_id: &str| -> rhai::Array {
        let pid = pid5.lock().clone();
        nb5.ws_poll(&pid, conn_id)
            .into_iter()
            .map(Dynamic::from)
            .collect()
    });

    let nb6 = net_bridge;
    let pid6 = current_plugin_id;
    engine.register_fn("net_ws_close", move |conn_id: &str| {
        let pid = pid6.lock().clone();
        nb6.ws_close(&pid, conn_id);
    });

    // UI builder helpers
    engine.register_fn("ui_heading", |text: &str| -> Dynamic {
        to_dynamic(PluginUiItem::Heading(text.to_string())).unwrap_or(Dynamic::UNIT)
    });
    engine.register_fn("ui_label", |text: &str| -> Dynamic {
        to_dynamic(PluginUiItem::Label(text.to_string())).unwrap_or(Dynamic::UNIT)
    });
    engine.register_fn("ui_kv", |key: &str, value: &str| -> Dynamic {
        to_dynamic(PluginUiItem::KeyValue {
            key: key.to_string(),
            value: value.to_string(),
        })
        .unwrap_or(Dynamic::UNIT)
    });
    engine.register_fn("ui_button", |action_id: &str, label: &str| -> Dynamic {
        to_dynamic(PluginUiItem::Button {
            action_id: action_id.to_string(),
            label: label.to_string(),
        })
        .unwrap_or(Dynamic::UNIT)
    });
    engine.register_fn(
        "ui_toggle",
        |key: &str, label: &str, value: bool| -> Dynamic {
            to_dynamic(PluginUiItem::Toggle {
                key: key.to_string(),
                label: label.to_string(),
                value,
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn(
        "ui_input",
        |action_id: &str, placeholder: &str, button_label: &str| -> Dynamic {
            to_dynamic(PluginUiItem::TextInputAction {
                action_id: action_id.to_string(),
                placeholder: placeholder.to_string(),
                button_label: button_label.to_string(),
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn("ui_sep", || -> Dynamic {
        to_dynamic(PluginUiItem::Separator).unwrap_or(Dynamic::UNIT)
    });

    // Overlay builder helpers
    engine.register_fn(
        "ov_rect",
        |x: Dynamic, y: Dynamic, w: Dynamic, h: Dynamic, color: Dynamic, radius: Dynamic| -> Dynamic {
            to_dynamic(OverlayCommand::Rect {
                x: dyn_to_f32(&x),
                y: dyn_to_f32(&y),
                w: dyn_to_f32(&w),
                h: dyn_to_f32(&h),
                color: dyn_to_rgba(color),
                radius: dyn_to_f32(&radius),
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn(
        "ov_text",
        |x: Dynamic, y: Dynamic, text: &str, size: Dynamic, color: Dynamic| -> Dynamic {
            to_dynamic(OverlayCommand::Text {
                x: dyn_to_f32(&x),
                y: dyn_to_f32(&y),
                text: text.to_string(),
                size: dyn_to_f32(&size),
                color: dyn_to_rgba(color),
                bg: None,
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn(
        "ov_text_bg",
        |x: Dynamic,
         y: Dynamic,
         text: &str,
         size: Dynamic,
         color: Dynamic,
         bg: Dynamic|
         -> Dynamic {
            to_dynamic(OverlayCommand::Text {
                x: dyn_to_f32(&x),
                y: dyn_to_f32(&y),
                text: text.to_string(),
                size: dyn_to_f32(&size),
                color: dyn_to_rgba(color),
                bg: Some(dyn_to_rgba(bg)),
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn(
        "ov_badge",
        |x: Dynamic, y: Dynamic, title: &str, subtitle: &str, accent: Dynamic| -> Dynamic {
            to_dynamic(OverlayCommand::Badge {
                x: dyn_to_f32(&x),
                y: dyn_to_f32(&y),
                title: title.to_string(),
                subtitle: subtitle.to_string(),
                accent: dyn_to_rgba(accent),
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );
    engine.register_fn(
        "ov_bar",
        |x: Dynamic,
         y: Dynamic,
         w: Dynamic,
         h: Dynamic,
         label: &str,
         progress: Dynamic,
         fill: Dynamic,
         bg: Dynamic|
         -> Dynamic {
            to_dynamic(OverlayCommand::Bar {
                x: dyn_to_f32(&x),
                y: dyn_to_f32(&y),
                w: dyn_to_f32(&w),
                h: dyn_to_f32(&h),
                label: label.to_string(),
                progress: dyn_to_f32(&progress).clamp(0.0, 1.0),
                fill: dyn_to_rgba(fill),
                bg: dyn_to_rgba(bg),
            })
            .unwrap_or(Dynamic::UNIT)
        },
    );

    engine
}

fn parse_overlay_commands(val: Dynamic) -> Vec<OverlayCommand> {
    let Ok(arr) = val.into_array() else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|item| from_dynamic::<OverlayCommand>(&item).ok())
        .collect()
}

fn parse_ui_items(val: Dynamic) -> Vec<PluginUiItem> {
    let Ok(arr) = val.into_array() else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|item| from_dynamic::<PluginUiItem>(&item).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::thread;
    use std::time::Duration;

    fn workspace_plugins_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("plugins")
    }

    #[test]
    fn loads_starter_plugins_and_toggles_alerts() {
        let dir = workspace_plugins_dir();
        let mut mgr = PluginManager::load_from_dir(dir);
        let list = mgr.list_plugins();
        assert!(
            list.len() >= 7,
            "Expected >= 7 official plugins, got {}: {:?}",
            list.len(),
            list
        );
        assert!(
            list.iter().all(|p| p.status == PluginStatus::Active),
            "All official plugins should load Active, got {:?}",
            list
        );

        let ctx = StudioRuntimeContext {
            is_recording: true,
            elapsed_secs: 75.0,
            fps: 60.0,
            encoder_label: "NVIDIA NVENC H.264".to_string(),
            canvas_mode: "16:9".to_string(),
            active_scene: "Gaming Main".to_string(),
            desktop_peak_db: -14.0,
            mic_peak_db: -22.0,
            frames_encoded: 100,
            frames_dropped: 0,
            ..Default::default()
        };

        // Fire alert action on stream-alerts
        mgr.dispatch_action("kanso.stream-alerts", "test_follow", "", &ctx);
        let sfx = mgr.take_sfx_triggers();
        assert!(!sfx.is_empty(), "Expected SFX chime triggered by stream-alerts");
        let batches = mgr.tick_and_collect_overlays(&ctx, 0.016);
        let alert_batch = batches
            .iter()
            .find(|b| b.plugin_id == "kanso.stream-alerts")
            .expect("alert batch present");
        assert_eq!(alert_batch.visibility, LayerVisibility::StreamOnly);
        assert!(matches!(
            alert_batch.commands.first(),
            Some(OverlayCommand::Badge { .. })
        ));

        // Verify WASM ticker plugin is Active and emits overlay + UI
        let wasm_batch = batches
            .iter()
            .find(|b| b.plugin_id == "kanso.wasm-ticker")
            .expect("wasm-ticker batch present");
        assert!(!wasm_batch.commands.is_empty());
        assert!(!mgr.render_plugin_ui("kanso.wasm-ticker", &ctx).is_empty());

        // Disable stream-alerts and verify zero overlays from it
        let temp_state = workspace_plugins_dir().join(STATE_FILE_NAME);
        mgr.set_enabled("kanso.stream-alerts", false);
        let batches_after = mgr.tick_and_collect_overlays(&ctx, 0.016);
        assert!(
            batches_after
                .iter()
                .all(|b| b.plugin_id != "kanso.stream-alerts"),
            "Disabled plugin must not emit overlays"
        );

        let ui_items = mgr.render_plugin_ui("kanso.live-hud", &ctx);
        assert!(!ui_items.is_empty());

        let _ = fs::remove_file(temp_state);
    }

    #[test]
    fn infinite_loop_plugin_is_sandbox_isolated() {
        let temp =
            std::env::temp_dir().join(format!("kanso_plugin_sandbox_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let bad_dir = temp.join("bad-loop");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(
            bad_dir.join("plugin.toml"),
            "id = \"test.loop\"\nname = \"Loop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            bad_dir.join("main.rhai"),
            "fn on_overlay(state, ctx) { loop {} }",
        )
        .unwrap();

        let mut mgr = PluginManager::load_from_dir(temp.clone());
        let ctx = StudioRuntimeContext::default();
        let start = std::time::Instant::now();
        let batches = mgr.tick_and_collect_overlays(&ctx, 0.016);
        assert!(start.elapsed().as_secs_f32() < 1.0);
        assert!(batches.is_empty());

        let info = mgr.list_plugins();
        assert!(matches!(info[0].status, PluginStatus::Error(_)));

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn creates_and_hot_reloads_user_plugin() {
        let temp =
            std::env::temp_dir().join(format!("kanso_plugin_create_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).unwrap();

        let mut mgr = PluginManager::load_from_dir(temp.clone());
        assert!(mgr.list_plugins().is_empty());

        mgr.create_user_plugin("lower-third", "My Lower Third")
            .expect("create user plugin");

        let list = mgr.list_plugins();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].manifest.id, "user.lower-third");
        assert_eq!(list[0].status, PluginStatus::Active);

        let ctx = StudioRuntimeContext::default();
        let ui = mgr.render_plugin_ui("user.lower-third", &ctx);
        assert!(!ui.is_empty());
        let batches = mgr.tick_and_collect_overlays(&ctx, 0.016);
        assert_eq!(batches.len(), 1);

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn wasm_plugin_renders_overlay_and_isolates_infinite_loop() {
        let valid_wat = br#"(module
          (import "kanso" "emit_overlay_json" (func $emit_ov (param i32 i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "{\"kind\":\"rect\",\"x\":0.1,\"y\":0.2,\"w\":0.3,\"h\":0.1,\"color\":[255,0,0,255],\"radius\":4.0}")
          (func (export "on_overlay")
            (call $emit_ov (i32.const 0) (i32.const 82))
          )
        )"#;
        let mut ok_inst = WasmPluginInstance::load("test.wasm.ok", valid_wat).expect("load wat");
        let ov = ok_inst.on_overlay().expect("on_overlay");
        assert_eq!(ov.len(), 1);
        assert!(matches!(ov[0], OverlayCommand::Rect { .. }));

        let inf_wat = br#"(module
          (func (export "on_overlay")
            (loop $l (br $l))
          )
        )"#;
        let mut bad_inst = WasmPluginInstance::load("test.wasm.loop", inf_wat).expect("load bad");
        let res = bad_inst.on_overlay();
        assert!(res.is_err(), "Infinite loop in WASM must trap on fuel exhaustion");
    }

    #[test]
    fn permissioned_http_and_websocket_bridge_enforces_consent() {
        // Local HTTP server + Local WS server
        let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let http_port = http_listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = http_listener.accept() {
                let mut req = [0u8; 512];
                let _ = stream.read(&mut req);
                let body = "{\"ok\":true}";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let ws_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ws_port = ws_listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((stream, _)) = ws_listener.accept() {
                if let Ok(mut ws) = tungstenite::accept(stream) {
                    let _ = ws.send(tungstenite::Message::Text("HELLO_WS".into()));
                    thread::sleep(Duration::from_millis(500));
                }
            }
        });

        let temp = std::env::temp_dir().join(format!("kanso_perms_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let p_dir = temp.join("net-plugin");
        fs::create_dir_all(&p_dir).unwrap();
        fs::write(
            p_dir.join("plugin.toml"),
            format!(
                "id = \"test.net\"\nname = \"Net Plugin\"\nversion = \"0.1.0\"\n\
                 permissions = [\"net:http://127.0.0.1:*\", \"net:ws://127.0.0.1:*\"]\n"
            ),
        )
        .unwrap();
        fs::write(
            p_dir.join("main.rhai"),
            format!(
                "fn init() {{ #{{ http: \"\", ws_msgs: [] }} }}\n\
                 fn on_action(state, action, _payload, _ctx) {{\n\
                   if action == \"fetch\" {{ state.http = net_http_get(\"r1\", \"http://127.0.0.1:{http_port}/test\"); }}\n\
                   if action == \"poll_http\" {{ let r = net_http_poll(\"r1\"); if r != \"\" {{ state.http = r; }} }}\n\
                   if action == \"ws\" {{ state.http = net_ws_connect(\"w1\", \"ws://127.0.0.1:{ws_port}\"); }}\n\
                   if action == \"poll_ws\" {{ state.ws_msgs = net_ws_poll(\"w1\"); }}\n\
                   state\n\
                 }}\n\
                 fn on_ui(state, _ctx) {{ [ui_kv(\"http\", state.http), ui_kv(\"ws_len\", \"\" + state.ws_msgs.len())] }}\n"
            ),
        )
        .unwrap();

        let mut mgr = PluginManager::load_from_dir(temp.clone());
        let ctx = StudioRuntimeContext::default();

        // Blocked before consent -> queues pending permission prompt
        mgr.dispatch_action("test.net", "fetch", "", &ctx);
        let ui = mgr.render_plugin_ui("test.net", &ctx);
        assert!(format!("{ui:?}").contains("PERMISSION_PENDING"));
        let prompts = mgr.pending_permissions();
        assert_eq!(prompts.len(), 1);

        // User grants HTTP permission -> request succeeds
        mgr.respond_permission("test.net", &prompts[0].permission, true);
        assert!(mgr.pending_permissions().is_empty());
        mgr.dispatch_action("test.net", "fetch", "", &ctx);
        let mut http_val = String::new();
        let mut ui_after = Vec::new();
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(25));
            mgr.dispatch_action("test.net", "poll_http", "", &ctx);
            ui_after = mgr.render_plugin_ui("test.net", &ctx);
            http_val = ui_after
                .iter()
                .find_map(|item| match item {
                    PluginUiItem::KeyValue { key, value } if key == "http" => Some(value.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            if http_val == "OK:{\"ok\":true}" {
                break;
            }
        }
        assert_eq!(
            http_val, "OK:{\"ok\":true}",
            "Expected HTTP body after permission grant, got {:?}",
            ui_after
        );

        // Grant WS permission and verify WebSocket frame received
        mgr.dispatch_action("test.net", "ws", "", &ctx);
        let ws_prompts = mgr.pending_permissions();
        assert_eq!(ws_prompts.len(), 1);
        mgr.respond_permission("test.net", &ws_prompts[0].permission, true);
        mgr.dispatch_action("test.net", "ws", "", &ctx);
        let mut ui_ws = Vec::new();
        let mut ws_str = String::new();
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(25));
            mgr.dispatch_action("test.net", "poll_ws", "", &ctx);
            ui_ws = mgr.render_plugin_ui("test.net", &ctx);
            ws_str = format!("{ui_ws:?}");
            if !ws_str.contains("KeyValue { key: \"ws_len\", value: \"0\" }") {
                break;
            }
        }
        assert!(
            !ws_str.contains("KeyValue { key: \"ws_len\", value: \"0\" }"),
            "Expected WebSocket message queued, got {:?}",
            ui_ws
        );

        mgr.shutdown();
        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn kansoplugin_pack_verify_sha256_and_install_roundtrip() {
        let temp = std::env::temp_dir().join(format!("kanso_pkg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let src_plugins = temp.join("src_plugins");
        let dst_plugins = temp.join("dst_plugins");
        fs::create_dir_all(src_plugins.join("sample")).unwrap();
        fs::create_dir_all(&dst_plugins).unwrap();

        fs::write(
            src_plugins.join("sample/plugin.toml"),
            "id = \"community.sample-pack\"\nname = \"Sample Pack\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(
            src_plugins.join("sample/main.rhai"),
            "fn init() { #{} }\nfn on_ui(_s, _c) { [ui_label(\"Packed OK\")] }\n",
        )
        .unwrap();

        let pkg_path = temp.join("sample-pack.kansoplugin");
        let sha = pack_kansoplugin(&src_plugins.join("sample"), &pkg_path).expect("pack");
        assert_eq!(sha.len(), 64);

        // Tampered SHA-256 must fail
        assert!(
            install_kansoplugin(&pkg_path, Some(&"0".repeat(64)), &dst_plugins).is_err(),
            "Mismatched SHA-256 must reject installation"
        );

        // Valid SHA-256 installs cleanly and hot-loads
        let mut mgr = PluginManager::load_from_dir(dst_plugins.clone());
        mgr.install_package(&pkg_path, Some(&sha))
            .expect("install verified package");
        let loaded = mgr.list_plugins();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].manifest.id, "community.sample-pack");
        assert_eq!(loaded[0].status, PluginStatus::Active);

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn resolves_macos_app_bundle_plugins_into_writable_user_dir() {
        let temp = std::env::temp_dir().join(format!("kanso_macos_plugins_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);

        let fake_exe = temp.join("KansoCast.app/Contents/MacOS/kansocast");
        let bundled_live_hud = temp.join("KansoCast.app/Contents/Resources/plugins/live-hud");
        let empty_cwd = temp.join("empty_cwd");
        let user_cfg = temp.join("user_cfg");

        fs::create_dir_all(fake_exe.parent().unwrap()).unwrap();
        fs::write(&fake_exe, b"").unwrap();
        fs::create_dir_all(&bundled_live_hud).unwrap();
        fs::create_dir_all(&empty_cwd).unwrap();
        fs::write(
            bundled_live_hud.join("plugin.toml"),
            "id = \"kanso.live-hud\"\nname = \"Live HUD\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(bundled_live_hud.join("main.rhai"), "// bundled\n").unwrap();

        let resolved = super::resolve_plugins_dir_with(
            None,
            Some(empty_cwd.clone()),
            Some(fake_exe.clone()),
            Some(user_cfg.clone()),
        );
        let expected_user_plugins = user_cfg.join("KansoCast").join("plugins");
        assert_eq!(resolved, expected_user_plugins);
        assert!(expected_user_plugins.join("live-hud/plugin.toml").exists());
        assert_eq!(
            fs::read_to_string(expected_user_plugins.join("live-hud/main.rhai")).unwrap(),
            "// bundled\n"
        );

        // User edits in user_plugins must not be overwritten on subsequent launches
        fs::write(
            expected_user_plugins.join("live-hud/main.rhai"),
            "// customized by creator\n",
        )
        .unwrap();
        let resolved_again = super::resolve_plugins_dir_with(
            None,
            Some(empty_cwd),
            Some(fake_exe),
            Some(user_cfg),
        );
        assert_eq!(resolved_again, expected_user_plugins);
        assert_eq!(
            fs::read_to_string(expected_user_plugins.join("live-hud/main.rhai")).unwrap(),
            "// customized by creator\n"
        );

        let _ = fs::remove_dir_all(&temp);
    }
}
