#![no_main]
use aero_engine::js::JsEngineBackend;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let mut bridge = aero_js_bridge::AeroJsBridge::new();
        bridge.runtime().set_max_steps(50_000);
        let _ = bridge.eval(s);
    }
});
