#![forbid(unsafe_code)]

//! Bridge connecting the independent `AeroJS` engine (`aero-js-api`) and its
//! pure-Rust WebIDL DOM / Timer / Storage / Crypto bindings to `aero-engine`'s
//! `JsEngineBackend` trait.

pub mod crypto;
pub mod dom;
pub mod extra_web_apis;
pub mod wasm;
pub mod web_apis;
pub mod webgl;

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::js::JsEngineBackend;
use aero_js_api::{Runtime, Value};

use crate::dom::{install_webidl_runtime, DomArena};

pub struct AeroJsBridge {
    runtime: Runtime,
    arena: Rc<RefCell<DomArena>>,
    gl_state: Rc<RefCell<webgl::GlState>>,
}

impl AeroJsBridge {
    pub fn new() -> Self {
        let mut runtime = Runtime::new();
        let arena = Rc::new(RefCell::new(DomArena::new()));
        install_webidl_runtime(&mut runtime, arena.clone());
        crypto::install_web_crypto(&mut runtime);
        wasm::install_wasm(&mut runtime);
        web_apis::install_web_apis(&mut runtime, None);
        extra_web_apis::install_extra_web_apis(&mut runtime);
        let gl_state = webgl::install_webgl_and_canvas(&mut runtime);
        Self {
            runtime,
            arena,
            gl_state,
        }
    }

    pub fn gl_state(&self) -> &Rc<RefCell<webgl::GlState>> {
        &self.gl_state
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

    #[test]
    fn bridge_wasm_and_web_crypto() {
        let mut bridge = AeroJsBridge::new();
        // Minimal valid Wasm module exporting `add(i32, i32) -> i32`
        bridge
            .eval_script(
                "let wasmBytes = new Uint8Array([
                     0x00,0x61,0x73,0x6d, 0x01,0x00,0x00,0x00,
                     0x01,0x07,0x01,0x60,0x02,0x7f,0x7f,0x01,0x7f,
                     0x03,0x02,0x01,0x00,
                     0x07,0x07,0x01,0x03,0x61,0x64,0x64,0x00,0x00,
                     0x0a,0x09,0x01,0x07,0x00,0x20,0x00,0x20,0x01,0x6a,0x0b
                 ]);
                 let wasmRes = 0;
                 WebAssembly.instantiate(wasmBytes).then(r => {
                     wasmRes = r.instance.exports.add(19, 23);
                 });
                 let hashLen = 0;
                 crypto.subtle.digest('SHA-256', new Uint8Array([1, 2, 3])).then(d => {
                     hashLen = d.length;
                 });",
            )
            .unwrap();
        let res = bridge
            .eval_script("wasmRes + ':' + hashLen + ':' + crypto.randomUUID().length")
            .unwrap();
        assert_eq!(res, "42:32:36");
    }

    #[test]
    fn bridge_webgl_and_canvas_2d() {
        let mut bridge = AeroJsBridge::new();
        bridge
            .eval_script(
                "let c = document.createElement('canvas');
                 let gl = c.getContext('webgl');
                 let prog = gl.createProgram();
                 gl.useProgram(prog);
                 gl.clearColor(0.1, 0.2, 0.3, 1.0);
                 gl.clear(gl.COLOR_BUFFER_BIT);
                 gl.drawArrays(gl.TRIANGLES, 0, 3);
                 let ctx2d = c.getContext('2d');
                 ctx2d.fillRect(0, 0, 100, 100);",
            )
            .unwrap();
        let st = bridge.gl_state().borrow();
        assert_eq!(st.draw_calls, 1);
        assert_eq!(st.rect_calls, 1);
        assert!(st.active_program > 0);
    }

    #[test]
    fn bridge_fetch_observers_url_text_and_custom_elements() {
        let mut bridge = AeroJsBridge::new();
        bridge
            .eval_script(
                "class MyCard {}
                 customElements.define('my-card', MyCard);
                 let u = new URL('https://example.com/watch?v=abc&t=42');
                 let enc = new TextEncoder().encode('hi');
                 let dec = new TextDecoder().decode(enc);
                 let mo = new MutationObserver(() => {});
                 mo.observe(document.body, { childList: true });
                 let ev = new CustomEvent('ping', { detail: 99, bubbles: true });
                 let fetched = '';
                 fetch('https://example.com/api').then(r => r.text()).then(t => { fetched = t; });",
            )
            .unwrap();
        let res = bridge
            .eval_script(
                "u.searchParams.get('v') + ':' + dec + ':' + ev.detail + ':' + (customElements.get('my-card') === MyCard) + ':' + fetched",
            )
            .unwrap();
        assert_eq!(res, "abc:hi:99:true:{}");
    }

    #[test]
    fn bridge_xhr_idb_broadcast_base64_and_media() {
        let mut bridge = AeroJsBridge::new();
        let res = bridge
            .eval_script(
                "let b64 = btoa('AeroJS');
                 let raw = atob(b64);
                 let xhr = new XMLHttpRequest();
                 xhr.open('GET', 'https://example.com/data');
                 xhr.send();
                 let got = '';
                 let c1 = new BroadcastChannel('bus');
                 let c2 = new BroadcastChannel('bus');
                 c2.onmessage = (e) => { got = e.data; };
                 c1.postMessage('ping');
                 let ac = new AudioContext();
                 let ms = new MediaSource();
                 raw + ':' + xhr.status + ':' + got + ':' + ac.sampleRate + ':' + MediaSource.isTypeSupported('video/mp4');",
            )
            .unwrap();
        assert_eq!(res, "AeroJS:200:ping:48000:true");
    }
}
