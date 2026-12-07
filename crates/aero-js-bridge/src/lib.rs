#![forbid(unsafe_code)]

//! Bridge connecting the independent `AeroJS` engine (`aero-js-api`) and its
//! pure-Rust WebIDL DOM / Timer / Storage / Crypto bindings to `aero-engine`'s
//! `JsEngineBackend` trait.

pub mod dom;

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::js::JsEngineBackend;
use aero_js_api::{Runtime, Value};

use crate::dom::{install_webidl_runtime, DomArena};

pub struct AeroJsBridge {
    runtime: Runtime,
    arena: Rc<RefCell<DomArena>>,
}

impl AeroJsBridge {
    pub fn new() -> Self {
        let mut runtime = Runtime::new();
        let arena = Rc::new(RefCell::new(DomArena::new()));
        install_webidl_runtime(&mut runtime, arena.clone());
        Self { runtime, arena }
    }

    pub fn runtime(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    pub fn arena(&self) -> &Rc<RefCell<DomArena>> {
        &self.arena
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
        let due_cbs: Vec<Value> = {
            let mut ar = self.arena.borrow_mut();
            ar.now_ms = ar.now_ms.saturating_add(delta_ms);
            let now = ar.now_ms;
            let mut ready = Vec::new();
            ar.timers.retain(|(_, cb, due, _)| {
                if *due <= now {
                    ready.push(*cb);
                    false
                } else {
                    true
                }
            });
            ready
        };
        for cb in due_cbs {
            let _ = self.runtime.call(cb, Value::UNDEFINED, &[]);
        }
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
    fn bridge_evals_and_ticks_timers() {
        let mut bridge = AeroJsBridge::new();
        bridge
            .eval_script("let fired = 0; setTimeout(() => { fired = 42; }, 10);")
            .unwrap();
        assert_eq!(bridge.eval_script("fired").unwrap(), "0");
        bridge.tick(16);
        assert_eq!(bridge.eval_script("fired").unwrap(), "42");
    }

    #[test]
    fn bridge_async_promise_microtask() {
        let mut bridge = AeroJsBridge::new();
        bridge
            .eval_script("let v = 0; Promise.resolve(42).then(x => { v = x; });")
            .unwrap();
        assert_eq!(bridge.eval_script("v").unwrap(), "42");
    }

    #[test]
    fn bridge_webidl_dom_and_typed_arrays() {
        let mut bridge = AeroJsBridge::new();
        let res = bridge
            .eval_script(
                "let div = document.createElement('div');
                 div.id = 'app';
                 document.body.appendChild(div);
                 let found = document.getElementById('app');
                 let u8 = new Uint8Array([10, 20, 12]);
                 found.__nid + ':' + (u8[0] + u8[1] + u8[2]);",
            )
            .unwrap();
        assert_eq!(res, "4:42");
    }
}
