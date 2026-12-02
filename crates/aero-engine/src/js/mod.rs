//! # AeroJS — Pure-Rust ECMAScript Engine
//!
//! Independent, `no_std + alloc` compatible JavaScript engine with live DOM bindings,
//! timers, storage, JSON, Math, Array/String methods, classes, and closures.

pub mod ast;
pub mod lexer;
pub mod parser;
pub mod vm;
#[cfg(feature = "std")]
pub mod wasm_runtime;
#[cfg(feature = "std")]
pub mod web_crypto;
#[cfg(feature = "std")]
pub mod web_dom;
#[cfg(feature = "std")]
pub mod web_runtime;
#[cfg(feature = "std")]
pub mod webgl;

pub use vm::{JsRuntime, JsValue};
#[cfg(feature = "std")]
pub use web_runtime::{
    active_mse_pipeline_count, hydrate_html_with_js, latest_mse_video_frame, JsTabSession,
    SharedCookieJar, SharedHttpFn,
};

#[cfg(not(feature = "std"))]
use alloc::string::String;

/// Swappable JavaScript engine backend trait (`Phase 5.2`).
/// Implemented by `JsTabSession` (`boa_engine` + WebIDL) under `std` and `JsRuntime` for `no_std`.
pub trait JsEngineBackend {
    fn eval_script(&mut self, code: &str) -> Result<String, String>;
    fn tick(&mut self, delta_ms: u64);
    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool;
}

impl JsEngineBackend for JsRuntime {
    fn eval_script(&mut self, code: &str) -> Result<String, String> {
        self.eval(code).map(|v| v.to_js_string())
    }

    fn tick(&mut self, delta_ms: u64) {
        let _ = delta_ms;
        self.flush_timers();
    }

    fn dispatch_dom_event(&mut self, _element_id: &str, _event_type: &str) -> bool {
        false
    }
}

#[cfg(feature = "std")]
impl JsEngineBackend for JsTabSession {
    fn eval_script(&mut self, code: &str) -> Result<String, String> {
        self.eval(code)
    }

    fn tick(&mut self, delta_ms: u64) {
        JsTabSession::tick(self, delta_ms);
    }

    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool {
        self.dispatch_event(element_id, event_type)
    }
}
