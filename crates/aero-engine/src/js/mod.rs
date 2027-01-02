//! # AeroJS — JavaScript Engine Abstraction (`JsEngineBackend`)
//!
//! Provides the `no_std`-safe `JsEngineBackend` trait and shared runtime types.
//! The concrete ECMAScript engine lives in `engines/aero-js` and is wired in
//! via `crates/aero-js-bridge` (`AeroJsBridge`).

#[deprecated(note = "Prototype VM; replaced by engines/aero-js")]
pub mod legacy_aero_vm;
#[cfg(feature = "std")]
pub mod types;
#[cfg(feature = "std")]
pub mod web_crypto;

#[cfg(feature = "std")]
pub use types::{
    active_mse_pipeline_count, append_mse_pipeline, buffered_mse_range, change_mse_type,
    clear_all_ephemeral_storage,
    clear_ephemeral_storage_for_site, latest_mse_video_frame, register_mse_pipeline,
    unregister_mse_pipeline,
    remove_mse_range, HttpFetchResponse, SharedCookieJar, SharedHttpFn,
};

#[cfg(not(feature = "std"))]
use alloc::string::String;

/// Swappable JavaScript engine backend trait (`Phase 5.2`).
pub trait JsEngineBackend {
    fn eval_script(&mut self, code: &str) -> Result<String, String>;
    fn tick(&mut self, delta_ms: u64);
    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool;
    fn step_scripts(&mut self, _budget_ms: u64) -> bool {
        false
    }
    fn set_viewport(&mut self, _viewport_w: usize, _viewport_h: usize, _dpr: f64) {}
    #[cfg(feature = "std")]
    fn export_dom_tree(&self) -> crate::dom::ArenaDom {
        crate::dom::ArenaDom::new()
    }
    fn has_pending_work(&self) -> bool {
        false
    }
    fn dom_mutations(&self) -> usize {
        0
    }
    fn document_title(&self) -> Option<String> {
        None
    }
    fn document_favicon(&self) -> Option<String> {
        None
    }
    fn take_spa_nav_events(&mut self) -> Vec<(String, String, String)> {
        Vec::new()
    }
    fn traverse_spa_history(&mut self, _delta: i32, _target_url: &str) -> bool {
        false
    }
}

/// Optional process-wide factory allowing `aero-engine` (`WebPage` / `ExtensionManager`)
/// to instantiate the concrete `AeroJsBridge` backend without a circular crate dependency.
#[cfg(feature = "std")]
pub type JsBackendFactory = fn(
    page_url: &str,
    html: &str,
    viewport_w: usize,
    viewport_h: usize,
    http_fn: SharedHttpFn,
) -> Box<dyn JsEngineBackend>;

#[cfg(feature = "std")]
static JS_BACKEND_FACTORY: std::sync::OnceLock<JsBackendFactory> = std::sync::OnceLock::new();

/// Registers the default `JsEngineBackend` factory (called by `aero-js-bridge` / `aero-ui`).
#[cfg(feature = "std")]
pub fn register_js_backend_factory(factory: JsBackendFactory) {
    let _ = JS_BACKEND_FACTORY.set(factory);
}

/// Returns `true` if a `JsEngineBackend` factory has been registered.
#[cfg(feature = "std")]
pub fn has_js_backend_factory() -> bool {
    JS_BACKEND_FACTORY.get().is_some()
}

/// Instantiates a registered `JsEngineBackend` if a factory has been registered.
#[cfg(feature = "std")]
pub fn create_js_backend(
    page_url: &str,
    html: &str,
    viewport_w: usize,
    viewport_h: usize,
    http_fn: SharedHttpFn,
) -> Option<Box<dyn JsEngineBackend>> {
    JS_BACKEND_FACTORY
        .get()
        .map(|f| f(page_url, html, viewport_w, viewport_h, http_fn))
}
