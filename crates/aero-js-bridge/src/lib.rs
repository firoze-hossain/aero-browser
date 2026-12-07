#![forbid(unsafe_code)]

//! Bridge connecting the independent `AeroJS` engine (`aero-js-api`) to
//! `aero-engine`'s `JsEngineBackend` trait.

use aero_engine::js::JsEngineBackend;
use aero_js_api::Runtime;

pub struct AeroJsBridge {
    runtime: Runtime,
    elapsed_ms: u64,
}

impl AeroJsBridge {
    pub fn new() -> Self {
        let mut runtime = Runtime::new();
        let _ = runtime.eval("var window = this; var globalThis = this; var self = this;");
        Self {
            runtime,
            elapsed_ms: 0,
        }
    }

    pub fn runtime(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    pub fn console_output(&self) -> &[String] {
        self.runtime.console_output()
    }
}

impl Default for AeroJsBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl JsEngineBackend for AeroJsBridge {
    fn eval_script(&mut self, code: &str) -> Result<String, String> {
        let out = self.runtime.eval_formatted(code)?;
        self.runtime.run_microtasks();
        Ok(out)
    }

    fn tick(&mut self, delta_ms: u64) {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
        self.runtime.run_microtasks();
    }

    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool {
        let code = format!(
            "if (typeof __aeroDispatchDomEvent === 'function') {{ __aeroDispatchDomEvent({element_id:?}, {event_type:?}); true; }} else {{ false; }}"
        );
        self.runtime
            .eval_formatted(&code)
            .map(|r| r == "true")
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_evals_and_ticks() {
        let mut bridge = AeroJsBridge::new();
        let res = bridge.eval_script("19 + 23").unwrap();
        assert_eq!(res, "42");
        bridge.tick(16);
    }

    #[test]
    fn bridge_async_promise_microtask() {
        let mut bridge = AeroJsBridge::new();
        bridge
            .eval_script("let v = 0; Promise.resolve(42).then(x => { v = x; });")
            .unwrap();
        assert_eq!(bridge.eval_script("v").unwrap(), "42");
    }
}
