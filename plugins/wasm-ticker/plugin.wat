(module
  (import "kanso" "emit_overlay_json" (func $emit_ov (param i32 i32)))
  (import "kanso" "emit_ui_json" (func $emit_ui (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{\"kind\":\"badge\",\"x\":0.83,\"y\":0.06,\"title\":\"WASM SDK\",\"subtitle\":\"wasmi 2.0 sandbox\",\"accent\":[99,102,241,255]}")
  (data (i32.const 256) "{\"heading\":\"WASM Ticker Host\"}")
  (data (i32.const 512) "{\"label\":\"Zero-overhead WebAssembly plugin executing inside fuel-metered wasmi 2.0.\"}")

  (func (export "on_overlay")
    (call $emit_ov (i32.const 0) (i32.const 110))
  )

  (func (export "on_ui")
    (call $emit_ui (i32.const 256) (i32.const 30))
    (call $emit_ui (i32.const 512) (i32.const 84))
  )
)
