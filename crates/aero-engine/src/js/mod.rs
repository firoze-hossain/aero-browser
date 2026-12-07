//! # AeroJS — ECMAScript Engine (`boa_engine` + WebIDL)
//!
//! Consolidated single JavaScript engine for Aero Browser under `std`, with a
//! `JsEngineBackend` abstraction safe under `no_std`.

#[deprecated(note = "Prototype VM; replaced by engines/aero-js")]
pub mod legacy_aero_vm;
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

#[cfg(feature = "std")]
pub use web_runtime::{
    active_mse_pipeline_count, clear_all_ephemeral_storage, clear_ephemeral_storage_for_site,
    eval_test262_case, hydrate_html_with_js, latest_mse_video_frame, HttpFetchResponse,
    JsTabSession, SharedCookieJar, SharedHttpFn,
};

#[cfg(not(feature = "std"))]
use alloc::string::String;

/// Swappable JavaScript engine backend trait (`Phase 5.2`).
pub trait JsEngineBackend {
    fn eval_script(&mut self, code: &str) -> Result<String, String>;
    fn tick(&mut self, delta_ms: u64);
    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool;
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
