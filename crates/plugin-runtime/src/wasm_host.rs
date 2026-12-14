use anyhow::Result;
use core_types::{OverlayCommand, PluginUiItem};
use tracing::info;
use wasmi::{Caller, Config, Engine, Instance, Linker, Module, Store};

const MAX_WASM_FUEL: u64 = 250_000;

#[derive(Default)]
struct WasmHostState {
    emitted_overlays: Vec<OverlayCommand>,
    emitted_ui: Vec<PluginUiItem>,
}

/// Fuel-metered sandboxed WebAssembly / WAT plugin host powered by pure-Rust `wasmi 2.0`.
pub struct WasmPluginInstance {
    plugin_id: String,
    store: Store<WasmHostState>,
    instance: Instance,
}

impl WasmPluginInstance {
    pub fn load(plugin_id: &str, bytes: &[u8]) -> Result<Self> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes)?;

        let mut store = Store::new(&engine, WasmHostState::default());
        store.set_fuel(MAX_WASM_FUEL)?;

        let mut linker = <Linker<WasmHostState>>::new(&engine);
        linker
            .func_wrap(
                "kanso",
                "emit_overlay_json",
                |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                    if let Some(s) = read_guest_string(&mut caller, ptr, len) {
                        if let Ok(cmd) = serde_json::from_str::<OverlayCommand>(&s) {
                            caller.data_mut().emitted_overlays.push(cmd);
                        }
                    }
                },
            )
            .map_err(|e| anyhow::anyhow!("func_wrap emit_overlay_json: {e}"))?;
        linker
            .func_wrap(
                "kanso",
                "emit_ui_json",
                |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                    if let Some(s) = read_guest_string(&mut caller, ptr, len) {
                        if let Ok(item) = serde_json::from_str::<PluginUiItem>(&s) {
                            caller.data_mut().emitted_ui.push(item);
                        }
                    }
                },
            )
            .map_err(|e| anyhow::anyhow!("func_wrap emit_ui_json: {e}"))?;
        linker
            .func_wrap(
                "kanso",
                "log",
                |mut caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                    if let Some(s) = read_guest_string(&mut caller, ptr, len) {
                        info!("[wasm] {s}");
                    }
                },
            )
            .map_err(|e| anyhow::anyhow!("func_wrap log: {e}"))?;

        let instance = linker.instantiate_and_start(&mut store, &module)?;
        if let Ok(init_fn) = instance.get_typed_func::<(), ()>(&store, "init") {
            store.set_fuel(MAX_WASM_FUEL)?;
            init_fn.call(&mut store, ())?;
        }

        Ok(Self {
            plugin_id: plugin_id.to_string(),
            store,
            instance,
        })
    }

    pub fn on_tick(&mut self, dt_ms: i32) -> Result<(), String> {
        let Ok(func) = self
            .instance
            .get_typed_func::<i32, ()>(&self.store, "on_tick")
        else {
            return Ok(());
        };
        self.store
            .set_fuel(MAX_WASM_FUEL)
            .map_err(|e| e.to_string())?;
        func.call(&mut self.store, dt_ms)
            .map_err(|e| format!("[{}] WASM on_tick trapped: {e}", self.plugin_id))
    }

    pub fn on_overlay(&mut self) -> Result<Vec<OverlayCommand>, String> {
        self.store.data_mut().emitted_overlays.clear();
        let Ok(func) = self
            .instance
            .get_typed_func::<(), ()>(&self.store, "on_overlay")
        else {
            return Ok(Vec::new());
        };
        self.store
            .set_fuel(MAX_WASM_FUEL)
            .map_err(|e| e.to_string())?;
        func.call(&mut self.store, ())
            .map_err(|e| format!("[{}] WASM on_overlay trapped: {e}", self.plugin_id))?;
        Ok(std::mem::take(&mut self.store.data_mut().emitted_overlays))
    }

    pub fn on_ui(&mut self) -> Result<Vec<PluginUiItem>, String> {
        self.store.data_mut().emitted_ui.clear();
        let Ok(func) = self.instance.get_typed_func::<(), ()>(&self.store, "on_ui") else {
            return Ok(Vec::new());
        };
        self.store
            .set_fuel(MAX_WASM_FUEL)
            .map_err(|e| e.to_string())?;
        func.call(&mut self.store, ())
            .map_err(|e| format!("[{}] WASM on_ui trapped: {e}", self.plugin_id))?;
        Ok(std::mem::take(&mut self.store.data_mut().emitted_ui))
    }

    pub fn on_action(&mut self, action_code: i32) -> Result<(), String> {
        let Ok(func) = self
            .instance
            .get_typed_func::<i32, ()>(&self.store, "on_action")
        else {
            return Ok(());
        };
        self.store
            .set_fuel(MAX_WASM_FUEL)
            .map_err(|e| e.to_string())?;
        func.call(&mut self.store, action_code)
            .map_err(|e| format!("[{}] WASM on_action trapped: {e}", self.plugin_id))
    }
}

fn read_guest_string(caller: &mut Caller<'_, WasmHostState>, ptr: i32, len: i32) -> Option<String> {
    if ptr < 0 || len <= 0 || len > 65_536 {
        return None;
    }
    let mem = caller.get_export("memory")?.into_memory()?;
    let mut buf = vec![0u8; len as usize];
    mem.read(&*caller, ptr as usize, &mut buf).ok()?;
    String::from_utf8(buf).ok()
}
