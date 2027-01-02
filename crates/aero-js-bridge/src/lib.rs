#![forbid(unsafe_code)]

//! Bridge connecting the independent `AeroJS` engine (`aero-js-api`) and its
//! pure-Rust WebIDL DOM / Timer / Storage / Crypto bindings to `aero-engine`'s
//! `JsEngineBackend` trait.

pub mod audio_media;
pub mod crypto;
pub mod dom;
pub mod dom_full;
pub mod extensions;
pub mod extra_web_apis;
pub mod live_dom;
pub mod session;
pub mod storage;
pub mod wasm;
pub mod web_apis;
pub mod webauthn;
pub mod webgl;

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::js::{JsEngineBackend, SharedCookieJar, SharedHttpFn};
use aero_js_api::{Runtime, Value};

use crate::dom::{install_webidl_runtime, DomArena};

/// Registers `AeroJsBridge` as the process-wide `JsEngineBackend` factory for `aero-engine`
/// (`WebPage` and `ExtensionManager`).
pub fn install_default_backend() {
    aero_engine::js::register_js_backend_factory(|page_url, html, vw, vh, http_fn| {
        let mut bridge = AeroJsBridge::new_deferred(page_url, html, vw, vh, 1.0, http_fn, None);
        let _ = bridge.step_scripts(128);
        Box::new(bridge)
    });
}

pub struct AeroJsBridge {
    runtime: Runtime,
    arena: Rc<RefCell<DomArena>>,
    live_arena: Rc<RefCell<live_dom::LiveArenaState>>,
    scheduler: session::ScriptScheduler,
    storage: storage::SharedStorageState,
    mse_audio: Rc<RefCell<audio_media::MseAndAudioState>>,
    gl_state: Rc<RefCell<webgl::GlState>>,
    async_fetch: web_apis::SharedAsyncFetchState,
    module_base: Rc<RefCell<String>>,
    pending_due_cbs: std::collections::VecDeque<Value>,
    last_reflow_at: Option<std::time::Instant>,
}

impl AeroJsBridge {
    pub fn new() -> Self {
        Self::create(None)
    }

    /// Create an `AeroJsBridge` wired to `aero-engine`'s `HtmlParser`, `SharedHttpFn`,
    /// and `SharedCookieJar` (for `fetch`, `XMLHttpRequest`, and `document.cookie`).
    pub fn with_page(
        page_url: &str,
        html: &str,
        http_fn: SharedHttpFn,
        cookie_jar: Option<SharedCookieJar>,
    ) -> Self {
        let http_fn_clone = http_fn.clone();
        let http_cb: web_apis::SharedHttpCallback = std::sync::Arc::new(move |method, url, body, headers| {
            match http_fn(method, url, body, headers) {
                Some(resp) => {
                    let redirected = !resp.final_url.is_empty() && resp.final_url != url;
                    Ok(web_apis::HttpResponse {
                        status: resp.status,
                        status_text: String::new(),
                        final_url: if resp.final_url.is_empty() { url.to_string() } else { resp.final_url },
                        redirected,
                        headers: resp.headers,
                        body: resp.body,
                    })
                }
                None => Err(format!("NetworkError: failed to fetch {url}")),
            }
        });
        let mut bridge = Self::create_with_html(html, Some(http_cb), Some(http_fn_clone));
        bridge.arena.borrow_mut().cookies = format!("url={page_url}");
        bridge.scheduler.page_url = page_url.to_string();
        *bridge.module_base.borrow_mut() = page_url.to_string();
        let origin_key = storage::origin_key_from_url(page_url);
        let root = bridge.storage.borrow().root.clone();
        bridge.storage.borrow_mut().set_root_and_origin(root, origin_key);

        if let Some(jar) = cookie_jar {
            let jar_get = jar.clone();
            let url_get = aero_engine::net::Url::parse(page_url);
            bridge.runtime.register_host_str_fn("__aeroCookieGet", move |_args| {
                let g = jar_get.lock().map_err(|_| "CookieJar poisoned".to_string())?;
                Ok(url_get
                    .as_ref()
                    .map(|u| g.document_cookie_for_url(u))
                    .unwrap_or_default())
            });
            let jar_set = jar;
            let host_set = aero_engine::net::Url::parse(page_url)
                .map(|u| u.host)
                .unwrap_or_else(|| page_url.to_string());
            bridge.runtime.register_host_fn("__aeroCookieSet", move |args| {
                let raw = args
                    .first()
                    .and_then(|v| v.as_string())
                    .map(|s| s.to_rust_string())
                    .unwrap_or_default();
                let is_http_only = raw
                    .split(';')
                    .skip(1)
                    .any(|attr| attr.trim().eq_ignore_ascii_case("httponly"));
                if !is_http_only {
                    if let Ok(mut g) = jar_set.lock() {
                        g.set_from_header(&raw, &host_set, false, false);
                    }
                }
                Ok(Value::UNDEFINED)
            });
            let _ = bridge.runtime.eval(
                "Object.defineProperty(document, 'cookie', {
                    get() { return __aeroCookieGet(); },
                    set(v) { __aeroCookieSet('' + v); }
                });",
            );
        }
        let _ = bridge.runtime.eval(&format!("location = typeof __aeroMakeLocation === 'function' ? __aeroMakeLocation({page_url:?}) : new URL({page_url:?}); if (typeof history !== 'undefined' && Array.isArray(history.__entries) && history.__entries.length > 0) {{ history.__entries[0].href = location.href; history.__idx = 0; }}"));
        bridge
    }

    pub fn new_deferred(
        page_url: &str,
        html: &str,
        _viewport_w: usize,
        _viewport_h: usize,
        _dpr: f64,
        http_fn: SharedHttpFn,
        cookie_jar: Option<SharedCookieJar>,
    ) -> Self {
        Self::with_page(page_url, html, http_fn, cookie_jar)
    }

    fn create_with_html(
        html: &str,
        http_cb: Option<web_apis::SharedHttpCallback>,
        http_fn: Option<SharedHttpFn>,
    ) -> Self {
        let mut runtime = Runtime::new();
        runtime.set_max_steps(500_000_000);
        let max_wall_ms = std::env::var("AERO_MAX_WALL_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        runtime.set_max_wall_ms(max_wall_ms);
        runtime.set_limits(4096, 2_097_152, 512 * 1024 * 1024);
        let arena = Rc::new(RefCell::new(DomArena::new()));
        let live_arena = Rc::new(RefCell::new(live_dom::LiveArenaState::from_html(html)));
        let scheduler = session::ScriptScheduler::new("", &live_arena.borrow().dom, http_fn.clone());
        let module_base = Rc::new(RefCell::new(String::new()));
        if let Some(http) = http_fn {
            let mb = module_base.clone();
            runtime.set_module_fetcher(Box::new(move |spec: &str| {
                let resolved = if spec.starts_with("http://")
                    || spec.starts_with("https://")
                    || spec.starts_with("data:")
                {
                    spec.to_string()
                } else {
                    let base = mb.borrow().clone();
                    aero_engine::net::Url::parse(&base)
                        .and_then(|u| u.resolve(spec))
                        .map(|u| u.raw)
                        .unwrap_or_else(|| spec.to_string())
                };
                if let Some(src) = session::decode_data_url_pub(&resolved) {
                    return Some((resolved, src));
                }
                let resp = http("GET", &resolved, None, &[])?;
                if resp.status >= 400 {
                    return None;
                }
                if resolved.contains("://") {
                    *mb.borrow_mut() = resolved.clone();
                }
                Some((resolved, String::from_utf8_lossy(&resp.body).into_owned()))
            }));
        }
        let storage = Rc::new(RefCell::new(storage::StorageState::new(
            storage::default_storage_root(),
            "default".to_string(),
        )));
        install_webidl_runtime(&mut runtime, arena.clone());
        live_dom::install_live_arena(&mut runtime, live_arena.clone());
        crypto::install_web_crypto(&mut runtime);
        wasm::install_wasm(&mut runtime);
        let async_fetch = web_apis::install_web_apis(&mut runtime, http_cb);
        storage::install_storage_apis(&mut runtime, storage.clone());
        extra_web_apis::install_extra_web_apis(&mut runtime);
        webauthn::install_webauthn(&mut runtime, storage.clone());
        let mse_audio = audio_media::install_mse_and_webaudio(&mut runtime);
        let gl_state = webgl::install_webgl_and_canvas(&mut runtime);
        dom_full::install_full_dom_webidl(&mut runtime);
        Self {
            runtime,
            arena,
            live_arena,
            scheduler,
            storage,
            mse_audio,
            gl_state,
            async_fetch,
            module_base,
            pending_due_cbs: std::collections::VecDeque::new(),
            last_reflow_at: None,
        }
    }

    fn create(http_cb: Option<web_apis::SharedHttpCallback>) -> Self {
        Self::create_with_html("", http_cb, None)
    }

    pub fn live_arena(&self) -> &Rc<RefCell<live_dom::LiveArenaState>> {
        &self.live_arena
    }

    pub fn mse_audio(&self) -> &Rc<RefCell<audio_media::MseAndAudioState>> {
        &self.mse_audio
    }

    pub fn gl_state(&self) -> &Rc<RefCell<webgl::GlState>> {
        &self.gl_state
    }

    pub fn runtime(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    pub fn set_max_wall_ms(&mut self, max_wall_ms: u64) {
        self.runtime.set_max_wall_ms(max_wall_ms);
    }

    pub fn interrupt_handle(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.runtime.interrupt_handle()
    }

    pub fn has_in_flight_work(&self) -> bool {
        !self.pending_due_cbs.is_empty()
            || self.async_fetch.borrow().in_flight > 0
            || self.has_pending_scripts()
    }

    /// Configures the per-profile / per-container disk storage root and origin key
    /// for `localStorage`, `IndexedDB`, and `CacheStorage`, reloading `localStorage`.
    pub fn set_storage_root(&mut self, root: std::path::PathBuf, origin_key: &str) {
        self.storage
            .borrow_mut()
            .set_root_and_origin(root, origin_key.to_string());
    }

    /// Injects Brave-style deterministic fingerprint farbling (`FarbleSeed::to_js_injection`)
    /// for Canvas, WebGL, AudioContext, and `navigator.hardwareConcurrency` when enabled.
    pub fn apply_shields_fingerprint_farbling(
        &mut self,
        site: &str,
        session_secret: u64,
        prevent_fingerprinting: bool,
    ) {
        if !prevent_fingerprinting {
            return;
        }
        let seed = aero_engine::shields::FarbleSeed::for_site(site, session_secret);
        let js = seed.to_js_injection();
        let _ = self.runtime.eval(&js);
    }

    /// Evaluates HTTP response `Cross-Origin-Opener-Policy` and
    /// `Cross-Origin-Embedder-Policy` headers, updates `globalThis.crossOriginIsolated`,
    /// and gates `SharedArrayBuffer` on `crossOriginIsolated`.
    pub fn apply_response_security_headers(&mut self, headers: &[(String, String)]) -> bool {
        use aero_engine::security::{
            is_cross_origin_isolated, CrossOriginEmbedderPolicy, CrossOriginOpenerPolicy,
        };
        let mut coop = CrossOriginOpenerPolicy::UnsafeNone;
        let mut coep = CrossOriginEmbedderPolicy::UnsafeNone;
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("cross-origin-opener-policy") {
                coop = CrossOriginOpenerPolicy::parse(v);
            } else if k.eq_ignore_ascii_case("cross-origin-embedder-policy") {
                coep = CrossOriginEmbedderPolicy::parse(v);
            }
        }
        let isolated = is_cross_origin_isolated(coop, coep);
        let _ = self.runtime.eval(&format!(
            "if (!globalThis.__aeroNativeSab && typeof SharedArrayBuffer === 'function') {{
                globalThis.__aeroNativeSab = SharedArrayBuffer;
            }}
            globalThis.crossOriginIsolated = {isolated};
            if ({isolated}) {{
                if (globalThis.__aeroNativeSab) globalThis.SharedArrayBuffer = globalThis.__aeroNativeSab;
            }} else {{
                globalThis.SharedArrayBuffer = function SharedArrayBuffer() {{
                    throw new TypeError('SharedArrayBuffer requires crossOriginIsolated (COOP: same-origin + COEP: require-corp)');
                }};
            }}"
        ));
        isolated
    }

    pub fn arena(&self) -> &Rc<RefCell<DomArena>> {
        &self.arena
    }

    pub fn console_output(&self) -> &[String] {
        self.runtime.console_output()
    }

    pub fn notify_viewport_change(&mut self, width: f64, height: f64) {
        let _ = self.runtime.eval(&format!(
            "if (typeof window !== 'undefined') {{ window.innerWidth = {width}; window.innerHeight = {height}; }} if (typeof __aeroNotifyLayoutReflow === 'function') {{ __aeroNotifyLayoutReflow({width}, {height}); }}"
        ));
        self.runtime.run_microtasks();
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
        let dbg_tick = std::env::var_os("AERO_DEBUG_TRACE").is_some();
        let t0 = std::time::Instant::now();
        let wait_ms = if self.arena.borrow().timers.is_empty() {
            delta_ms.min(50)
        } else {
            0
        };
        if web_apis::poll_async_fetches(&mut self.runtime, &self.async_fetch, wait_ms) > 0 {
            self.runtime.run_microtasks();
            for rej in self.runtime.drain_unhandled_rejections() {
                let err_url = self.scheduler.page_url.clone();
                self.scheduler.issues.push(aero_engine::diagnostics::BrowserIssue {
                    severity: aero_engine::diagnostics::IssueSeverity::Error,
                    category: aero_engine::diagnostics::IssueCategory::JsException,
                    message: format!("{err_url}:1: UnhandledPromiseRejection: {rej}"),
                    url: err_url,
                    line: 1,
                });
            }
        }
        let fetch_ms = t0.elapsed().as_millis();
        let due_cbs: Vec<Value> = {
            let mut ar = self.arena.borrow_mut();
            ar.now_ms = ar.now_ms.saturating_add(delta_ms);
            let now = ar.now_ms;
            let mut ready = Vec::new();
            ar.timers.retain_mut(|(_, cb, due, interval)| {
                if *due <= now {
                    ready.push(*cb);
                    if *interval > 0 {
                        *due = now.saturating_add(*interval);
                        true
                    } else {
                        false
                    }
                } else {
                    true
                }
            });
            ready
        };
        for cb in due_cbs {
            self.pending_due_cbs.push_back(cb);
        }
        let slice_ms = std::env::var("AERO_TIMER_WALL_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or_else(|| delta_ms.max(8));
        let t_tick = std::time::Instant::now();
        let mut ran_any = false;
        let mut ran_count = 0usize;
        while let Some(cb) = self.pending_due_cbs.pop_front() {
            if ran_any && (t_tick.elapsed().as_millis() as u64) >= slice_ms {
                self.pending_due_cbs.push_front(cb);
                break;
            }
            ran_any = true;
            ran_count += 1;
            if !self.runtime.is_callable(cb) {
                continue;
            }
            if let Err(err) = self.runtime.call(cb, Value::UNDEFINED, &[]) {
                self.scheduler.issues.push(aero_engine::diagnostics::BrowserIssue {
                    severity: aero_engine::diagnostics::IssueSeverity::Error,
                    category: aero_engine::diagnostics::IssueCategory::JsException,
                    message: format!("async timer: {err}"),
                    url: self.scheduler.page_url.clone(),
                    line: 1,
                });
            }
        }
        let cb_ms = t_tick.elapsed().as_millis();
        let t_micro = std::time::Instant::now();
        self.runtime.run_microtasks();
        let micro_ms = t_micro.elapsed().as_millis();
        let t_reflow = std::time::Instant::now();
        let should_reflow = self.live_arena.borrow().dirty
            && (self.pending_due_cbs.is_empty()
                || self
                    .last_reflow_at
                    .is_none_or(|t| t_reflow.duration_since(t).as_millis() >= 150));
        if should_reflow {
            self.live_arena.borrow_mut().dirty = false;
            self.last_reflow_at = Some(t_reflow);
            let _ = self.runtime.eval(
                "if (typeof __aeroNotifyLayoutReflow === 'function') { __aeroNotifyLayoutReflow(typeof window !== 'undefined' && window.innerWidth ? window.innerWidth : 1280, typeof window !== 'undefined' && window.innerHeight ? window.innerHeight : 720); }",
            );
            self.runtime.run_microtasks();
        }
        let reflow_ms = t_reflow.elapsed().as_millis();
        if dbg_tick && (fetch_ms > 10 || cb_ms > 10 || micro_ms > 10 || reflow_ms > 10) {
            eprintln!(
                "[DEBUG_TICK] fetch={fetch_ms}ms cb={cb_ms}ms (ran={ran_count}, rem={}) micro={micro_ms}ms reflow={reflow_ms}ms",
                self.pending_due_cbs.len()
            );
        }
    }

    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool {
        let code = format!(
            "(() => {{
                if (typeof __aeroDispatchDomEvent === 'function') {{
                    __aeroDispatchDomEvent({element_id:?}, {event_type:?});
                    return true;
                }}
                const el = (typeof document !== 'undefined' && document && typeof document.getElementById === 'function')
                    ? document.getElementById({element_id:?})
                    : null;
                if (!el || typeof el.dispatchEvent !== 'function') return false;
                if ({event_type:?} === 'focus' && typeof el.focus === 'function') {{ el.focus(); return true; }}
                if ({event_type:?} === 'blur' && typeof el.blur === 'function') {{ el.blur(); return true; }}
                const ev = (typeof Event === 'function')
                    ? new Event({event_type:?}, {{ bubbles: true, cancelable: true }})
                    : {{ type: {event_type:?}, bubbles: true, cancelable: true, defaultPrevented: false }};
                return !!el.dispatchEvent(ev);
            }})()"
        );
        let ok = self
            .runtime
            .eval_formatted(&code)
            .map(|r| r == "true")
            .unwrap_or(false);
        self.runtime.run_microtasks();
        ok
    }

    fn step_scripts(&mut self, budget_ms: u64) -> bool {
        let ran = AeroJsBridge::step_scripts_sliced(self, budget_ms.max(1));
        self.runtime.run_microtasks();
        ran > 0 || AeroJsBridge::has_pending_scripts(self)
    }

    fn set_viewport(&mut self, viewport_w: usize, viewport_h: usize, dpr: f64) {
        let _ = self.runtime.eval(&format!(
            "globalThis.innerWidth = {viewport_w}; globalThis.innerHeight = {viewport_h}; globalThis.devicePixelRatio = {dpr}; if (typeof __aeroNotifyMediaChange === 'function') {{ __aeroNotifyMediaChange(); }} if (typeof __aeroNotifyLayoutReflow === 'function') {{ __aeroNotifyLayoutReflow({viewport_w}, {viewport_h}); }} if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function' && typeof Event === 'function') {{ window.dispatchEvent(new Event('resize')); }}"
        ));
        self.runtime.run_microtasks();
    }

    fn export_dom_tree(&self) -> aero_engine::dom::ArenaDom {
        self.live_arena.borrow().dom.clone()
    }

    fn has_pending_work(&self) -> bool {
        !self.arena.borrow().timers.is_empty()
            || !self.pending_due_cbs.is_empty()
            || self.async_fetch.borrow().in_flight > 0
            || AeroJsBridge::has_pending_scripts(self)
    }

    fn dom_mutations(&self) -> usize {
        self.live_arena.borrow().mutations
    }

    fn document_title(&self) -> Option<String> {
        crate::session::dom_title(&self.live_arena.borrow().dom)
    }

    fn document_favicon(&self) -> Option<String> {
        crate::session::dom_favicon(&self.live_arena.borrow().dom, &self.scheduler.page_url)
    }

    fn take_spa_nav_events(&mut self) -> Vec<(String, String, String)> {
        crate::session::runtime_take_spa_nav_events(&mut self.runtime)
    }

    fn traverse_spa_history(&mut self, delta: i32, target_url: &str) -> bool {
        crate::session::runtime_traverse_spa_history(&mut self.runtime, delta, target_url)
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
                 let wasmExtra = '';
                 WebAssembly.instantiate(wasmBytes).then(r => {
                     wasmRes = r.instance.exports.add(19, 23);
                 });
                 const wValid = WebAssembly.validate(wasmBytes);
                 const wInvalid = WebAssembly.validate(new Uint8Array([1, 2, 3, 4]));
                 const wMod = new WebAssembly.Module(wasmBytes);
                 const wExp = WebAssembly.Module.exports(wMod);
                 const wInst = new WebAssembly.Instance(wMod);
                 const wMem = new WebAssembly.Memory({ initial: 1, maximum: 2 });
                 const wPrevPages = wMem.grow(1);
                 const wGlob = new WebAssembly.Global({ value: 'i32', mutable: true }, 7);
                 wGlob.value = 99;
                 const wTbl = new WebAssembly.Table({ initial: 2, element: 'anyfunc' });
                 wasmExtra = wValid + ':' + wInvalid + ':' + wExp[0].name + ':' + wInst.exports.add(10, 5) + ':' + wPrevPages + ':' + (wMem.buffer.byteLength === 131072) + ':' + wGlob.value + ':' + wTbl.length;
                 let hashLen = 0;
                 crypto.subtle.digest('SHA-256', new Uint8Array([1, 2, 3])).then(d => {
                     hashLen = d.byteLength;
                 });",
            )
            .unwrap();
        let res = bridge
            .eval_script("wasmRes + ':' + hashLen + ':' + crypto.randomUUID().length + ':' + wasmExtra")
            .unwrap();
        assert_eq!(res, "42:32:36:true:false:add:15:1:true:99:2");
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
        let http: SharedHttpFn = std::sync::Arc::new(|_m, url, _b, _h| {
            Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                vec![("content-type".into(), "application/json".into())],
                "{}",
            ))
        });
        let mut bridge = AeroJsBridge::with_page("https://example.com/", "", http, None);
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
        for _ in 0..5 {
            bridge.tick(10);
            if !bridge.has_pending_work() {
                break;
            }
        }
        let res = bridge
            .eval_script(
                "u.searchParams.get('v') + ':' + dec + ':' + ev.detail + ':' + (customElements.get('my-card') === MyCard) + ':' + fetched",
            )
            .unwrap();
        assert_eq!(res, "abc:hi:99:true:{}");
    }

    #[test]
    fn bridge_xhr_idb_broadcast_base64_and_media() {
        let http: SharedHttpFn = std::sync::Arc::new(|_m, url, _b, _h| {
            Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                vec![("content-type".into(), "application/json".into())],
                "{}",
            ))
        });
        let mut bridge = AeroJsBridge::with_page("https://example.com/", "", http, None);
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
        bridge
            .eval_script(
                "globalThis.__xhrLoaded = 0;
                 let xhr2 = new XMLHttpRequest();
                 xhr2.responseType = 'json';
                 xhr2.addEventListener('load', (e) => {
                     globalThis.__xhrLoaded = (e && e.target === xhr2 ? xhr2.status : -1);
                 });
                 xhr2.open('GET', 'https://example.com/data');
                 xhr2.send();",
            )
            .unwrap();
        bridge.tick(10);
        let xhr_loaded = bridge.eval_script("'' + globalThis.__xhrLoaded").unwrap();
        assert_eq!(xhr_loaded, "200");
    }

    #[test]
    fn bridge_with_page_shared_http_and_cookie_jar() {
        use std::sync::{Arc, Mutex};
        let jar = Arc::new(Mutex::new(aero_engine::net::CookieJar::new()));
        let http: SharedHttpFn = Arc::new(|_method, url, _body, _hdrs| {
            Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                Vec::new(),
                "{\"ok\":true}",
            ))
        });
        let mut bridge = AeroJsBridge::with_page(
            "https://example.test/home",
            "<html><body><h1>Hi</h1></body></html>",
            http,
            Some(jar),
        );
        bridge
            .eval_script(
                "document.cookie = 'theme=dark';
                 let f = '';
                 fetch('https://example.test/api').then(r => r.json()).then(j => { f = '' + j.ok; });",
            )
            .unwrap();
        for _ in 0..5 {
            bridge.tick(10);
            if !bridge.has_pending_work() {
                break;
            }
        }
        let res = bridge
            .eval_script("document.cookie + ':' + f + ':' + location.hostname")
            .unwrap();
        assert_eq!(res, "theme=dark:true:example.test");
    }

    #[test]
    fn phases_1_to_4_live_arena_mse_webaudio_and_mv3_extensions() {
        use std::sync::Arc;
        let http: SharedHttpFn = Arc::new(|_, _, _, _| None);
        let mut bridge = AeroJsBridge::with_page(
            "https://example.test/",
            "<html><body><div id=\"root\">Hello</div></body></html>",
            http,
            None,
        );
        // Phase 1: Live ArenaDom + Layout
        let root_id = bridge.eval_script("__aeroLiveGetById('root')").unwrap();
        assert!(root_id != "null");
        assert!(bridge.live_arena().borrow().build_layout_box_count() >= 1);

        // Phase 2 & 3: MSE ISO-BMFF demuxer + WebAudio oscillator mixer
        bridge
            .eval_script(
                "let ms = new MediaSource();
                 let sb = ms.addSourceBuffer('video/mp4');
                 sb.appendBuffer(new Uint8Array([0,0,0,8, 0x66,0x74,0x79,0x70]));
                 let ac = new AudioContext();
                 let osc = ac.createOscillator();
                 osc.frequency.value = 440;
                 osc.start();",
            )
            .unwrap();
        {
            let st = bridge.mse_audio().borrow();
            assert_eq!(st.parsed_boxes, vec!["ftyp".to_string()]);
            let pcm = st.render_audio_mix(64);
            assert_eq!(pcm.len(), 64);
            assert!(pcm.iter().any(|&s| s.abs() > 0.01));
        }

        // Phase 4: Isolated MV3 Extension runner
        let mut runner = extensions::IsolatedExtensionRunner::new();
        let ext_res = runner
            .run_isolated_script("ext-1", "chrome.runtime.id + ':' + (typeof document)")
            .unwrap();
        assert_eq!(ext_res, "ext-1:undefined");
    }

    #[test]
    fn phase_2_deferred_script_scheduler_and_lifecycle() {
        use std::sync::Arc;
        let http: SharedHttpFn = Arc::new(|_, url, _, _| {
            if url.ends_with("/app.js") {
                Some(aero_engine::js::HttpFetchResponse::text(
                    url,
                    200,
                    Vec::new(),
                    "var extLoaded = 40;",
                ))
            } else {
                None
            }
        });
        let html = "<html><head><title>AeroTest</title></head><body>\
                    <script src=\"https://example.test/app.js\"></script>\
                    <script>var finalAns = extLoaded + 2;</script>\
                    </body></html>";
        let mut bridge = AeroJsBridge::new_deferred(
            "https://example.test/",
            html,
            1280,
            720,
            1.0,
            http,
            None,
        );
        assert!(bridge.has_pending_scripts());
        let ran = bridge.step_scripts(10);
        assert_eq!(ran, 2);
        assert!(!bridge.has_pending_scripts());
        assert_eq!(bridge.document_title().as_deref(), Some("AeroTest"));
        assert_eq!(bridge.eval_script("finalAns + ':' + document.readyState").unwrap(), "42:complete");
    }

    #[test]
    fn phase_3_full_dom_shadow_events_classlist_and_cssom() {
        let mut bridge = AeroJsBridge::new();
        let res = bridge
            .eval_script(
                "let parent = document.createElement('div');
                 let child = document.createElement('span');
                 child.classList.add('btn');
                 child.classList.add('active');
                 child.style.setProperty('color', 'red');
                 child.textContent = 'Click';
                 parent.appendChild(child);
                 document.body.appendChild(parent);
                 let sr = parent.attachShadow({ mode: 'open' });
                 let order = '';
                 parent.addEventListener('tap', () => { order += 'P'; });
                 child.addEventListener('tap', () => { order += 'C'; });
                 child.dispatchEvent(new CustomEvent('tap', { bubbles: true }));
                 order + ':' + child.classList.contains('btn') + ':' + child.style.cssText + ':' + sr.host.tagName + ':' + child.textContent;",
            )
            .unwrap();
        assert_eq!(res, "CP:true:color:red:DIV:Click");
    }

    #[test]
    fn phase_4_hydrate_html_and_eval_test262_facade() {
        let out = crate::session::eval_test262_case("1 + 2 * 3").unwrap();
        assert_eq!(out, "7");

        let html = "<!doctype html><html><head><title>Before</title></head><body><div id='app'></div><script>document.title = 'After'; const d = document.getElementById('app'); if (d) { d.textContent = 'Hydrated'; }</script></body></html>";
        let http: crate::SharedHttpFn =
            std::sync::Arc::new(|_url, _method, _headers, _body| None);
        let dom = crate::session::hydrate_html_with_js("https://example.com/", html, http);
        assert_eq!(dom.title().as_deref(), Some("After"));
        let text = dom
            .query_selector("#app")
            .map(|nid| dom.text_content(nid))
            .unwrap_or_default();
        assert_eq!(text, "Hydrated");
    }

    #[test]
    fn t10_real_observers_fetch_body_and_web_apis() {
        let http: crate::SharedHttpFn = std::sync::Arc::new(|method, url, body, headers| {
            let b = body.map(|x| String::from_utf8_lossy(x).into_owned()).unwrap_or_default();
            let h = headers
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(",");
            Some(aero_engine::js::HttpFetchResponse {
                status: 201,
                body: format!("{method}:{url}:{b}:{h}").into_bytes(),
                final_url: url.to_string(),
                headers: Vec::new(),
            })
        });
        let mut bridge = AeroJsBridge::with_page(
            "https://example.com/",
            "<!doctype html><html><body></body></html>",
            http,
            None,
        );
        let r0 = bridge
            .eval_script(
                "globalThis.__obs = [];
                 let el = document.createElement('div');
                 el.style.setProperty('width', '120px');
                 el.style.setProperty('height', '40px');
                 'OK0'",
            )
            .unwrap();
        assert_eq!(r0, "OK0");
        let r = bridge
            .eval_script(
                "let mo = new MutationObserver((recs) => { __obs.push('mo:' + recs.length + ':' + recs[0].type); });
                 mo.observe(el, { attributes: true, childList: true });
                 el.setAttribute('data-x', '1');
                 'OK1'",
            )
            .unwrap();
        assert_eq!(r, "OK1");
        bridge
            .eval_script(
                "let ro = new ResizeObserver((entries) => { __obs.push('ro:' + entries[0].contentRect.width); });
                 ro.observe(el);
                 let io = new IntersectionObserver((entries) => { __obs.push('io:' + entries[0].isIntersecting); });
                 io.observe(el);
                 let mc = new MessageChannel();
                 mc.port2.onmessage = (ev) => { __obs.push('mc:' + ev.data.ok); };
                 mc.port1.postMessage({ ok: 42 });
                 let blob = new Blob(['hi']);
                 let fd = new FormData();
                 fd.append('k', 'v');
                 fetch('https://example.com/api', { method: 'POST', headers: { 'X-Test': '9' }, body: fd })
                   .then(r => r.text())
                   .then(t => { __obs.push('fetch:' + t); });",
            )
            .unwrap();
        for _ in 0..15 {
            bridge.tick(16);
            if !bridge.has_pending_work() {
                break;
            }
        }
        let out = bridge.eval_script("__obs.join('|')").unwrap();
        assert!(out.contains("mo:1:attributes"), "got: {out}");
        assert!(out.contains("ro:120"), "got: {out}");
        assert!(out.contains("io:true"), "got: {out}");
        assert!(out.contains("mc:42"), "got: {out}");
        assert!(
            out.contains("fetch:POST:https://example.com/api:")
                && out.contains("Content-Disposition: form-data; name=\"k\"")
                && out.contains("multipart/form-data; boundary=")
                && out.contains("x-test=9"),
            "got: {out}"
        );
    }

    #[test]
    fn webpage_and_extension_backend_factory_e2e() {
        install_default_backend();
        let html = r#"
            <html><body>
                <div id="msg">Initial</div>
                <script>
                    let nums = [1, 2, 3];
                    let doubled = nums.map(x => x * 2);
                    document.getElementById("msg").textContent = "Sum=" + doubled.join(",");
                </script>
            </body></html>
        "#;
        let mut page = aero_engine::WebPage::new();
        page.load_html(Some("https://novaos.org"), html, None);
        let msg = {
            let d = page.dom.borrow();
            d.text_content(d.get_element_by_id("msg").unwrap())
        };
        assert_eq!(msg, "Sum=2,4,6");

        let manifest_json = r#"{
            "manifest_version": 3,
            "name": "Aero Test Ext",
            "version": "1.0.0",
            "permissions": ["storage", "tabs"],
            "background": { "service_worker": "bg.js" }
        }"#;
        let m = aero_engine::ExtensionManifest::parse("aero-ext", manifest_json).unwrap();
        let mut ext = aero_engine::InstalledExtension::new(m);
        ext.add_file("bg.js", "chrome.storage.local.set({ ready: 'yes' });");
        let mut mgr = aero_engine::ExtensionManager::new();
        mgr.install(ext);
        assert!(mgr.run_background_service_worker("aero-ext"));
        assert_eq!(
            mgr.extensions[0].storage.get("ready").map(String::as_str),
            Some("yes")
        );
    }

    #[test]
    fn real_site_spa_patterns_react_youtube_gmail_docs_figma_github() {
        let mut bridge = AeroJsBridge::new();
        let out = bridge
            .eval_script(
                r#"
                document.body.innerHTML = '<div id="app" data-route="home"><span id="btn" class="primary">Click</span><input id="ed" /></div>';
                let btn = document.getElementById('btn');
                let ed = document.getElementById('ed');

                // 1. React / GitHub event delegation: matches + closest + CustomEvent
                let closestId = btn.closest('[data-route="home"]').id;
                let matched = btn.matches('.primary');
                let customGot = null;
                btn.addEventListener('aero-nav', e => { customGot = e.detail.page; });
                btn.dispatchEvent(new CustomEvent('aero-nav', { bubbles: true, detail: { page: 'issues' } }));

                // 2. YouTube / CSSOM: getComputedStyle + getPropertyValue
                btn.style.opacity = '0.75';
                let csSpan = getComputedStyle(btn);
                let csOk = csSpan.display === 'inline' && csSpan.getPropertyValue('opacity') === '0.75';

                // 3. Gmail / Google Docs: focus/activeElement + Range + Selection + KeyboardEvent/InputEvent
                ed.focus();
                let activeOk = document.activeElement === ed;
                let r = document.createRange();
                r.selectNodeContents(btn);
                let sel = window.getSelection();
                sel.removeAllRanges();
                sel.addRange(r);
                let selStr = sel.toString();
                let kbOk = false;
                ed.addEventListener('keydown', e => { if (e.key === 'Enter' && e.ctrlKey) kbOk = true; });
                ed.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }));

                // 4. Figma / Canvas: PointerEvent + scrollTo
                let ptrOk = false;
                btn.addEventListener('pointerdown', e => { if (e.clientX === 120 && e.pointerType === 'pen') ptrOk = true; });
                btn.dispatchEvent(new PointerEvent('pointerdown', { clientX: 120, pointerType: 'pen', bubbles: true }));
                window.scrollTo(0, 240);

                // 5. GitHub / Next.js: history + clipboard
                history.pushState({ p: 2 }, '', '/repo/pull/1');
                let clipDone = false;
                navigator.clipboard.writeText('git push').then(() => navigator.clipboard.readText()).then(t => { clipDone = (t === 'git push'); });

                [closestId, matched, customGot, csOk, activeOk, selStr, kbOk, ptrOk, window.scrollY, location.pathname].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(out, "app|true|issues|true|true|Click|true|true|240|/repo/pull/1");
    }

    #[test]
    fn worker_serviceworker_idb_persistence_webrtc_webgpu_and_sab() {
        let mut bridge = AeroJsBridge::new();
        let out = bridge
            .eval_script(
                r#"
                // 1. Real isolated WebWorker execution via data: URL
                let w = new Worker("data:text/javascript,self.onmessage=function(e){self.postMessage({doubled:e.data.n*2});};");
                let wRes = 0;
                w.onmessage = function(e) { wRes = e.data.doubled; };
                w.postMessage({ n: 21 });

                // 2. ServiceWorker registration
                let swScope = '';
                navigator.serviceWorker.register('/sw.js', { scope: '/app/' }).then(r => { swScope = r.scope; });

                // 3. Persistent IndexedDB
                let dbName = 'aero_test_persist_db';
                let req = indexedDB.open(dbName);
                req.onsuccess = function() {
                    let db = req.result;
                    let s = db.transaction('kv').objectStore('kv');
                    s.put('v1', 'k1');
                };

                // 4. WebRTC PeerConnection + DataChannel
                let pc = new RTCPeerConnection();
                let dc = pc.createDataChannel('chat');
                let rtcMsg = '';
                dc.onmessage = e => { rtcMsg = e.data; };
                dc.send('hello-rtc');

                // 5. WebGPU adapter + device
                let gpuLabel = '';
                navigator.gpu.requestAdapter().then(a => a.requestDevice()).then(d => { gpuLabel = d.label; });

                // 6. SharedArrayBuffer + Atomics + crossOriginIsolated flag
                let sab = new SharedArrayBuffer(8);
                let i32 = new Int32Array(sab);
                Atomics.store(i32, 0, 99);
                let sabVal = Atomics.load(i32, 0);

                globalThis.__check = () => [wRes, swScope, rtcMsg, gpuLabel, sabVal, typeof crossOriginIsolated].join('|');
                "#,
            )
            .unwrap();
        let _ = out;
        bridge.tick(16);
        let summary = bridge.eval_script("__check()").unwrap();
        assert_eq!(summary, "42|/app/|hello-rtc|AeroGPUDevice|99|boolean");

        // Verify IndexedDB persisted on disk for a fresh AeroJsBridge instance
        let mut bridge2 = AeroJsBridge::new();
        bridge2
            .eval_script(
                r#"
                let req = indexedDB.open('aero_test_persist_db');
                globalThis.__idbVal = '';
                req.onsuccess = function() {
                    let s = req.result.transaction('kv').objectStore('kv');
                    globalThis.__idbVal = s.get('k1').result;
                };
                "#,
            )
            .unwrap();
        bridge2.tick(16);
        assert_eq!(bridge2.eval_script("__idbVal").unwrap(), "v1");
    }

    #[test]
    fn test_day5_storage_cache_sw_and_coop_coep() {
        let test_root = std::env::temp_dir().join(format!(
            "aero_day5_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&test_root);

        // 1. First session: write localStorage, sessionStorage, IndexedDB, CacheStorage
        {
            let mut b1 = AeroJsBridge::new();
            b1.set_storage_root(test_root.clone(), "https_example_com");
            b1.eval_script(
                r#"
                localStorage.setItem('theme', 'dark');
                localStorage.setItem('token', 'abc-123');
                sessionStorage.setItem('tabOnly', 'ephemeral');

                let req = indexedDB.open('app_db');
                req.onsuccess = function() {
                    req.result.transaction('items').objectStore('items').put('saved_item', 'k1');
                };

                caches.open('v1').then(c => c.put('/app.js', new Response('console.log(1)', { status: 200 })));
                "#,
            )
            .unwrap();
            b1.tick(16);
            assert_eq!(b1.eval_script("localStorage.length").unwrap(), "2");
            assert_eq!(b1.eval_script("sessionStorage.getItem('tabOnly')").unwrap(), "ephemeral");
        }

        // 2. Restart session: verify localStorage, IndexedDB, CacheStorage persisted, sessionStorage cleared
        {
            let mut b2 = AeroJsBridge::new();
            b2.set_storage_root(test_root.clone(), "https_example_com");
            b2.eval_script(
                r#"
                globalThis.__ls = localStorage.getItem('theme') + '|' + localStorage.getItem('token') + '|' + localStorage.length;
                globalThis.__ss = String(sessionStorage.getItem('tabOnly'));
                globalThis.__idb = '';
                indexedDB.open('app_db').onsuccess = function(e) {
                    globalThis.__idb = e.target.result.transaction('items').objectStore('items').get('k1').result;
                };
                globalThis.__cache = '';
                caches.match('/app.js').then(r => r ? r.text() : 'miss').then(t => { globalThis.__cache = t; });
                "#,
            )
            .unwrap();
            b2.tick(16);
            assert_eq!(b2.eval_script("__ls").unwrap(), "dark|abc-123|2");
            assert_eq!(b2.eval_script("__ss").unwrap(), "null");
            assert_eq!(b2.eval_script("__idb").unwrap(), "saved_item");
            assert_eq!(b2.eval_script("__cache").unwrap(), "console.log(1)");

            // 3. ServiceWorker fetch interception
            let sw_code = "self.addEventListener('fetch', function(e) { e.respondWith(new Response('sw-intercepted:' + e.request.url, { status: 200 })); });";
            let sw_url = format!("data:text/javascript,{}", sw_code.replace(' ', "%20"));
            b2.eval_script(&format!(
                r#"
                globalThis.__swFetch = '';
                navigator.serviceWorker.register({sw_url:?}, {{ scope: '/api/' }});
                fetch('/api/hello').then(r => r.text()).then(t => {{ globalThis.__swFetch = t; }});
                "#
            ))
            .unwrap();
            b2.tick(16);
            assert_eq!(
                b2.eval_script("__swFetch").unwrap(),
                "sw-intercepted:/api/hello"
            );

            // 4. COOP/COEP crossOriginIsolated + SharedArrayBuffer gating
            let isolated_off = b2.apply_response_security_headers(&[]);
            assert!(!isolated_off);
            let sab_blocked = b2
                .eval_script(
                    "(() => { try { new SharedArrayBuffer(8); return 'ok'; } catch (e) { return 'blocked:' + crossOriginIsolated; } })()",
                )
                .unwrap();
            assert_eq!(sab_blocked, "blocked:false");

            let isolated_on = b2.apply_response_security_headers(&[
                ("Cross-Origin-Opener-Policy".to_string(), "same-origin".to_string()),
                ("Cross-Origin-Embedder-Policy".to_string(), "require-corp".to_string()),
            ]);
            assert!(isolated_on);
            let sab_ok = b2
                .eval_script(
                    "(() => { let s = new SharedArrayBuffer(8); return crossOriginIsolated + ':' + s.byteLength; })()",
                )
                .unwrap();
            assert_eq!(sab_ok, "true:8");
        }

        let _ = std::fs::remove_dir_all(&test_root);
    }

    #[test]
    fn test_day6_fingerprint_farbling_injection() {
        let mut bridge = AeroJsBridge::new();
        bridge.apply_shields_fingerprint_farbling("youtube.com", 0xCAFE_BABE, true);
        let hw = bridge.eval_script("navigator.hardwareConcurrency").unwrap();
        assert!(hw == "2" || hw == "4" || hw == "8");
        let gl_vendor = bridge
            .eval_script(
                "(() => { let c = document.createElement('canvas'); let gl = c.getContext('webgl'); return gl.getParameter(37445); })()",
            )
            .unwrap();
        assert_eq!(gl_vendor, "Aero Privacy WebGL Vendor");
    }

    #[test]
    fn test_day7_mv3_extension_runtime_tabs_storage_scripting_dnr() {
        let mut runner = extensions::IsolatedExtensionRunner::new();
        runner
            .run_isolated_script(
                "ext-day7",
                r#"
                chrome.storage.local.set({ theme: 'midnight', count: 7 });
                chrome.tabs.create({ url: 'https://github.com/firoze-hossain' });
                chrome.scripting.executeScript({ func: () => 42 });
                chrome.scripting.insertCSS({ css: 'body { color: #111; }' });
                chrome.declarativeNetRequest.updateDynamicRules({
                    addRules: [{ id: 1, condition: { urlFilter: 'doubleclick.net' }, action: { type: 'block' } }]
                });
                chrome.runtime.sendMessage('hello-mv3');
                "#,
            )
            .unwrap();

        // Second invocation verifies persistent chrome.storage.local + chrome.tabs + DNR rules
        let check = runner
            .run_isolated_script(
                "ext-day7",
                r#"
                globalThis.__mv3 = '';
                chrome.storage.local.get(['theme', 'count']).then(v => {
                    chrome.tabs.query().then(tabs => {
                        chrome.declarativeNetRequest.getDynamicRules().then(rules => {
                            globalThis.__mv3 = [v.theme, v.count, tabs.length, rules.length].join('|');
                        });
                    });
                });
                "#,
            )
            .unwrap();
        let _ = check;
        assert!(runner.should_block_url("https://doubleclick.net/ads.js"));
        assert!(!runner.should_block_url("https://github.com/firoze-hossain"));
        assert_eq!(runner.injected_scripts.borrow().len(), 1);
        assert_eq!(runner.injected_css.borrow().len(), 1);
        assert_eq!(runner.tabs.borrow().len(), 2);
        assert!(!runner.dispatched_messages.borrow().is_empty());
    }

    #[test]
    fn step3_async_parallel_fetch_binary_headers_request_and_abort() {
        use std::sync::Arc;
        use std::time::Instant;

        // Echo server mock with 200ms latency for `/slow` and binary echo for `/echo-bin`
        let http_fn: aero_engine::js::SharedHttpFn = Arc::new(|method, url, body, headers| {
            if url.contains("/slow") {
                std::thread::sleep(std::time::Duration::from_millis(200));
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    final_url: url.to_string(),
                    headers: vec![("content-type".to_string(), "text/plain".to_string())],
                    body: format!("{method}:{url}").into_bytes(),
                });
            }
            if url.contains("/echo-bin") {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    final_url: url.to_string(),
                    headers: vec![("content-type".to_string(), "application/octet-stream".to_string())],
                    body: body.unwrap_or(&[]).to_vec(),
                });
            }
            let hdr_dump = headers
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(";");
            Some(aero_engine::js::HttpFetchResponse {
                status: 200,
                final_url: url.to_string(),
                headers: vec![("content-type".to_string(), "text/plain".to_string())],
                body: format!("{method}|{hdr_dump}").into_bytes(),
            })
        });

        let mut bridge = AeroJsBridge::with_page(
            "https://example.test/page",
            "<!doctype html><html><body></body></html>",
            http_fn,
            None,
        );

        // 1. 20 parallel 200ms requests finish concurrently in < 800ms (not 4000ms)
        let t0 = Instant::now();
        bridge
            .eval_script(
                r#"
                globalThis.__resCount = 0;
                globalThis.__timerDuringFetch = false;
                setTimeout(() => { globalThis.__timerDuringFetch = true; }, 10);
                for (let i = 0; i < 20; i++) {
                    fetch('https://example.test/slow/' + i).then(r => r.text()).then(() => {
                        globalThis.__resCount++;
                    });
                }
                "#,
            )
            .unwrap();
        for _ in 0..40 {
            bridge.tick(50);
            if !bridge.has_pending_work() {
                break;
            }
        }
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(bridge.eval_script("__resCount").unwrap(), "20");
        assert_eq!(bridge.eval_script("__timerDuringFetch").unwrap(), "true");
        assert!(
            elapsed_ms < 1200,
            "20 parallel 200ms fetches took {elapsed_ms}ms (expected parallel ~200-400ms, vs 4000ms serial)"
        );

        // 2. Binary Request + Response round-trip preserves arbitrary 0x00..0xff bytes
        bridge
            .eval_script(
                r#"
                globalThis.__binOk = false;
                globalThis.__binDiag = '';
                const payload = new Uint8Array([0x00, 0x01, 0x7f, 0x80, 0xfe, 0xff]);
                const req = new Request('https://example.test/echo-bin', {
                    method: 'POST',
                    headers: [['X-Test', 'a'], ['x-test', 'b']],
                    body: payload
                });
                const cloned = req.clone();
                fetch(cloned).then(r => r.arrayBuffer()).then(buf => {
                    const u = new Uint8Array(buf);
                    globalThis.__binDiag = 'len=' + u.length + ',0=' + u[0] + ',2=' + u[2] + ',3=' + u[3] + ',4=' + u[4] + ',5=' + u[5];
                    globalThis.__binOk = (u.length === 6 && u[0] === 0 && u[2] === 0x7f && u[3] === 0x80 && u[4] === 0xfe && u[5] === 0xff);
                }).catch(e => { globalThis.__binDiag = 'ERR:' + e; });
                "#,
            )
            .unwrap();
        for _ in 0..10 {
            bridge.tick(20);
            if !bridge.has_pending_work() {
                break;
            }
        }
        assert_eq!(bridge.eval_script("__binOk").unwrap(), "true", "diag={}", bridge.eval_script("__binDiag").unwrap());

        // 3. Headers combining + Sec-Fetch-* / Origin headers + AbortSignal
        bridge
            .eval_script(
                r#"
                globalThis.__hdrDump = '';
                globalThis.__abortedOk = false;
                fetch('https://other.test/api', {
                    method: 'POST',
                    headers: [['X-Custom', '1'], ['x-custom', '2']],
                    body: 'hi'
                }).then(r => r.text()).then(t => { globalThis.__hdrDump = t; });
                const ac = new AbortController();
                const pAbort = fetch('https://example.test/slow/abort', { signal: ac.signal });
                ac.abort();
                pAbort.catch(e => { globalThis.__abortedOk = true; });
                "#,
            )
            .unwrap();
        for _ in 0..10 {
            bridge.tick(20);
            if !bridge.has_pending_work() {
                break;
            }
        }
        let dump = bridge.eval_script("__hdrDump").unwrap();
        assert!(dump.contains("x-custom=1, 2"), "dump={dump}");
        assert!(dump.contains("origin=https://example.test"), "dump={dump}");
        assert!(dump.contains("sec-fetch-site=cross-site"), "dump={dump}");
        assert_eq!(bridge.eval_script("__abortedOk").unwrap(), "true");

        // 4. XHR binary body + cache='only-if-cached' guard + ReadableStream getReader()
        bridge
            .eval_script(
                r#"
                globalThis.__xhrBinOk = false;
                globalThis.__cacheGuardOk = false;
                globalThis.__streamOk = false;
                const xhr = new XMLHttpRequest();
                xhr.open('POST', 'https://example.test/echo-bin', false);
                xhr.send(new Uint8Array([0x1f, 0x8b, 0x08, 0x00, 0xff]));
                globalThis.__xhrBinOk = (xhr.status === 200 && xhr.responseText.charCodeAt(0) === 0x1f);

                fetch('https://other.test/c', { cache: 'only-if-cached', mode: 'cors' })
                    .catch(e => { globalThis.__cacheGuardOk = (e instanceof TypeError); });

                fetch('https://example.test/api').then(r => {
                    const reader = r.body.getReader();
                    return reader.read().then(res => {
                        globalThis.__streamOk = (!res.done && res.value instanceof Uint8Array && res.value.length > 0);
                    });
                });
                "#,
            )
            .unwrap();
        for _ in 0..10 {
            bridge.tick(20);
            if !bridge.has_pending_work() {
                break;
            }
        }
        assert_eq!(bridge.eval_script("__xhrBinOk").unwrap(), "true");
        assert_eq!(bridge.eval_script("__cacheGuardOk").unwrap(), "true");
        assert_eq!(bridge.eval_script("__streamOk").unwrap(), "true");
    }

    #[test]
    fn step7_platform_architecture_mse_sw_webauthn() {
        // 1. WebAuthn Passkeys create + get + ASN.1/COSE ECDSA P-256 verify + disk persistence
        let mut b1 = AeroJsBridge::new();
        b1.eval_script(
            r#"
            globalThis.__waCreateOk = false;
            globalThis.__waGetOk = false;
            globalThis.__waSpkiHex = '';
            globalThis.__waAuthDataHex = '';
            globalThis.__waClientDataHex = '';
            globalThis.__waSigHex = '';
            function __toHex(buf) {
                let u = new Uint8Array(buf);
                let out = '';
                for (let i = 0; i < u.length; i++) out += (u[i] < 16 ? '0' : '') + u[i].toString(16);
                return out;
            }
            PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable().then(avail => {
                if (!avail) return;
                return navigator.credentials.create({
                    publicKey: {
                        challenge: new Uint8Array([1, 2, 3, 4]),
                        rp: { id: 'example.com', name: 'Example' },
                        user: { id: new Uint8Array([9, 8]), name: 'alice@example.com', displayName: 'Alice' },
                        pubKeyCredParams: [{ type: 'public-key', alg: -7 }]
                    }
                }).then(cred => {
                    let att = new Uint8Array(cred.response.attestationObject);
                    let spki = cred.response.getPublicKey();
                    globalThis.__waSpkiHex = __toHex(spki);
                    globalThis.__waCreateOk = !!(cred && cred.type === 'public-key' && cred.rawId instanceof ArrayBuffer && att[0] === 0xa3 && spki.byteLength === 91);
                    return navigator.credentials.get({
                        publicKey: { challenge: new Uint8Array([5, 6, 7, 8]), rpId: 'example.com' }
                    });
                }).then(assertion => {
                    globalThis.__waAuthDataHex = __toHex(assertion.response.authenticatorData);
                    globalThis.__waClientDataHex = __toHex(assertion.response.clientDataJSON);
                    globalThis.__waSigHex = __toHex(assertion.response.signature);
                    globalThis.__waGetOk = !!(assertion && assertion.response.signature instanceof ArrayBuffer && assertion.response.signature.byteLength >= 68);
                });
            });
            "#,
        ).unwrap();
        for _ in 0..10 {
            b1.tick(16);
            if !b1.has_pending_work() { break; }
        }
        assert_eq!(b1.eval_script("__waCreateOk").unwrap(), "true");
        assert_eq!(b1.eval_script("__waGetOk").unwrap(), "true");

        let hex_dec = |h: &str| -> Vec<u8> {
            (0..h.len() / 2)
                .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap())
                .collect()
        };
        let spki = hex_dec(&b1.eval_script("__waSpkiHex").unwrap());
        let auth_data = hex_dec(&b1.eval_script("__waAuthDataHex").unwrap());
        let client_data = hex_dec(&b1.eval_script("__waClientDataHex").unwrap());
        let sig = hex_dec(&b1.eval_script("__waSigHex").unwrap());
        let mut msg = auth_data;
        msg.extend_from_slice(&crypto::sha256(&client_data));
        assert!(webauthn::verify_es256_spki(&spki, &msg, &sig), "WebAuthn ECDSA P-256 DER signature must verify");

        // New instance restores passkey from disk and signs assertion
        let mut b2 = AeroJsBridge::new();
        b2.eval_script(
            r#"
            globalThis.__waPersistOk = false;
            navigator.credentials.get({
                publicKey: { challenge: new Uint8Array([10, 11, 12]), rpId: 'example.com' }
            }).then(a => {
                globalThis.__waPersistOk = !!(a && a.rawId instanceof ArrayBuffer && a.response.signature.byteLength >= 68);
            });
            "#,
        ).unwrap();
        for _ in 0..10 {
            b2.tick(16);
            if !b2.has_pending_work() { break; }
        }
        assert_eq!(b2.eval_script("__waPersistOk").unwrap(), "true");

        // 2. Persistent ServiceWorker registration + http:// script fetch + MSE codecs
        let sw_http: SharedHttpFn = std::sync::Arc::new(|_m, url, _b, _h| {
            if url.ends_with("/sw-step7.js") {
                Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "application/javascript".into())],
                    body: b"self.addEventListener('fetch', e => { if (e.request.url.includes('/sw-ping')) e.respondWith(new Response('sw-ok', { status: 200 })); });".to_vec(),
                    final_url: url.to_string(),
                })
            } else {
                None
            }
        });
        let mut b3 = AeroJsBridge::with_page("https://app.test/", "<!doctype html><html><body><video id='v'></video></body></html>", sw_http, None);
        b3.eval_script(
            r#"
            globalThis.__swFetchOk = false;
            globalThis.__mseOk = false;
            navigator.serviceWorker.register('/sw-step7.js', { scope: '/api/' }).then(() => {
                return fetch('https://app.test/api/sw-ping').then(r => r.text()).then(t => {
                    globalThis.__swFetchOk = (t === 'sw-ok');
                });
            });
            const v = document.getElementById('v');
            const ms = new MediaSource();
            ms.addEventListener('sourceopen', () => {
                const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
                sb.appendBuffer(new Uint8Array([0, 0, 0, 8, 0x66, 0x74, 0x79, 0x70]));
                globalThis.__mseOk = MediaSource.isTypeSupported('video/webm; codecs="vp09.00.10.08"')
                    && MediaSource.isTypeSupported('video/mp4; codecs="av01.0.04M.08"');
            });
            v.src = URL.createObjectURL(ms);
            "#,
        ).unwrap();
        for _ in 0..10 {
            b3.tick(16);
            if !b3.has_pending_work() { break; }
        }
        assert_eq!(b3.eval_script("__swFetchOk").unwrap(), "true");
        assert_eq!(b3.eval_script("__mseOk").unwrap(), "true");

        // New instance on same origin sees persisted ServiceWorker registration
        let mut b4 = AeroJsBridge::with_page("https://app.test/", "<!doctype html><html><body></body></html>", std::sync::Arc::new(|_,_,_,_| None), None);
        b4.eval_script("globalThis.__swRegCount = 0; navigator.serviceWorker.getRegistrations().then(rs => { globalThis.__swRegCount = rs.length; });").unwrap();
        for _ in 0..5 { b4.tick(16); }
        assert_eq!(b4.eval_script("__swRegCount").unwrap(), "1");
    }

    #[test]
    fn step1_tools_repro_fetch_semantics() {
        let html_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/repro/fetch_semantics.html");
        let html = std::fs::read_to_string(html_path).unwrap();
        let echo_http: SharedHttpFn = std::sync::Arc::new(|method, url, body, hdrs| {
            let path = url.split("://").nth(1).and_then(|s| s.find('/').map(|i| &s[i..])).unwrap_or("/");
            if url.starts_with("http://127.0.0.1:1/") {
                return None;
            }
            if path == "/bin" {
                let mut b: Vec<u8> = (0u8..=255).collect();
                b.extend_from_slice(&[0xff, 0xfe, 0x80]);
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![
                        ("content-type".into(), "application/octet-stream".into()),
                        ("x-test".into(), "abc".into()),
                        ("x-goog-thing".into(), "1".into()),
                    ],
                    body: b,
                    final_url: url.to_string(),
                });
            }
            if path == "/json" {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "application/json; charset=utf-8".into())],
                    body: b"{\"a\":[1,2,3],\"u\":\"\xc3\xa9\xe2\x82\xac\"}".to_vec(),
                    final_url: url.to_string(),
                });
            }
            if path == "/404" {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 404,
                    headers: vec![("content-type".into(), "text/plain".into())],
                    body: b"nope".to_vec(),
                    final_url: url.to_string(),
                });
            }
            if path == "/204" {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 204,
                    headers: vec![],
                    body: Vec::new(),
                    final_url: url.to_string(),
                });
            }
            if path == "/redir" {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "application/json; charset=utf-8".into())],
                    body: br#"{"a":[1,2,3]}"#.to_vec(),
                    final_url: "http://127.0.0.1:8769/json".into(),
                });
            }
            if path == "/echo" {
                let mut h_map = Vec::new();
                for (k, v) in hdrs {
                    let kl = k.to_ascii_lowercase();
                    if matches!(kl.as_str(), "content-type" | "x-a" | "x-b" | "accept") {
                        h_map.push(format!("\"{kl}\":\"{}\"", v.replace('"', "\\\"")));
                    }
                }
                let b_hex: String = body.unwrap_or(&[]).iter().map(|b| format!("{b:02x}")).collect();
                let resp = format!("{{\"m\":\"{method}\",\"h\":{{{}}},\"b\":\"{b_hex}\"}}", h_map.join(","));
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "application/json".into())],
                    body: resp.into_bytes(),
                    final_url: url.to_string(),
                });
            }
            None
        });
        let mut b = AeroJsBridge::with_page("http://127.0.0.1:8769/fetch_semantics.html", &html, echo_http, None);
        b.step_scripts(100);
        b.tick(32);
        for _ in 0..100 {
            b.tick(16);
            if b.eval_script("String(!!window.__done)").unwrap_or_default() == "true" {
                break;
            }
        }
        assert_eq!(b.eval_script("String(!!window.__done)").unwrap(), "true");
        let txt = b.eval_script("document.getElementById('out').textContent").unwrap();
        assert!(txt.contains("bin.len/sum: [259,33277,255,255,254,128]"), "got: {txt}");
        assert!(txt.contains("post.u8: {'m':'POST','h':{},'b':'0001feff80'}"), "got: {txt}");
        assert!(txt.contains("Response.clone: ['abc','abc']"), "got: {txt}");
        assert!(txt.contains("Headers.iter: [['a','2'],['b','1, 3']]"), "got: {txt}");
    }

    #[test]
    fn step2_repro_await_fetch_returns_response() {
        let html_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/repro/await_fetch_returns_response.html");
        let html = std::fs::read_to_string(html_path).unwrap();
        let echo_http: SharedHttpFn = std::sync::Arc::new(|_method, url, _body, _hdrs| {
            let path = url.split("://").nth(1).and_then(|s| s.find('/').map(|i| &s[i..])).unwrap_or("/");
            if path == "/bin" {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![
                        ("content-type".into(), "application/octet-stream".into()),
                        ("x-test".into(), "abc".into()),
                    ],
                    body: vec![1, 2, 3],
                    final_url: url.to_string(),
                });
            }
            None
        });
        let mut b = AeroJsBridge::with_page("http://127.0.0.1:8769/await_fetch_returns_response.html", &html, echo_http, None);
        b.step_scripts(100);
        b.tick(32);
        for _ in 0..100 {
            b.tick(16);
            let txt = b.eval_script("document.getElementById('o').innerHTML").unwrap_or_default();
            if txt.matches("<div>").count() >= 6 {
                break;
            }
        }
        let txt = b.eval_script("document.getElementById('o').innerHTML").unwrap();
        let expected = "<div>0 ARR false</div><div>1 ARR false</div><div>2 ARR false</div><div>3 ARR false</div><div>4 ARR false</div><div>5 ARR false</div>";
        assert_eq!(txt, expected, "got: {txt}");
    }

    #[test]
    fn step4_cooperative_slicing_never_drops_scripts_or_timers() {
        let html = r#"<!doctype html><body>
            <script>window.__s = []; window.__t = 0;</script>
            <script>window.__s.push(1);</script>
            <script>window.__s.push(2);</script>
            <script>window.__s.push(3);</script>
            <script>window.__s.push(4);</script>
            <script>
                for (let i = 0; i < 8; i++) {
                    setTimeout(() => { window.__t++; }, 1);
                }
            </script>
        </body>"#;
        let noop_http: SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut b = AeroJsBridge::new_deferred("http://127.0.0.1/slice.html", html, 800, 600, 1.0, noop_http, None);
        for _ in 0..30 {
            b.step_scripts_sliced(0);
            b.tick(1);
            if !b.has_pending_work() {
                break;
            }
        }
        assert!(!b.has_pending_work(), "pending_scripts or timers still left!");
        assert_eq!(b.eval_script("window.__s.join(',')").unwrap(), "1,2,3,4");
        assert_eq!(b.eval_script("String(window.__t)").unwrap(), "8");
    }

    #[test]
    fn custom_elements_shadow_dom_spa_and_web_apis() {
        let html = r#"<!doctype html><body>
            <x-app>
                <x-searchbox id="sb"></x-searchbox>
                <x-dropdown id="dd"></x-dropdown>
                <div id="results"></div>
            </x-app>
            <script>
                window.__events = [];
                class XSearchbox extends HTMLElement {
                    connectedCallback() {
                        const shadow = this.attachShadow({ mode: 'open' });
                        const form = document.createElement('form');
                        const inp = document.createElement('input');
                        inp.id = 'search';
                        form.appendChild(inp);
                        shadow.appendChild(form);
                        inp.addEventListener('input', (e) => window.__events.push('input:' + inp.value));
                        inp.addEventListener('keydown', (e) => window.__events.push('key:' + e.key));
                        form.addEventListener('submit', (e) => {
                            e.preventDefault();
                            window.__events.push('submit:' + inp.value);
                            history.pushState({ q: inp.value }, '', '/results?search_query=' + encodeURIComponent(inp.value));
                            const res = document.getElementById('results');
                            for (let i = 0; i < 12; i++) {
                                const card = document.createElement('x-result-card');
                                card.textContent = 'Rust Item ' + i;
                                res.appendChild(card);
                            }
                        });
                    }
                }
                class XDropdown extends HTMLElement {
                    connectedCallback() { this.__upgraded = true; }
                }
                customElements.define('x-searchbox', XSearchbox);
                customElements.define('x-dropdown', XDropdown);

                // Also test dynamic custom element inserted after define()
                const dyn = document.createElement('x-result-card');
                document.body.appendChild(dyn);
                class XResultCard extends HTMLElement {
                    connectedCallback() { this.setAttribute('data-upgraded', '1'); }
                }
                customElements.define('x-result-card', XResultCard);

                // Observers + requestIdleCallback
                const ro = new ResizeObserver((entries) => { window.__ro = entries.length; });
                ro.observe(document.getElementById('results'));
                const io = new IntersectionObserver((entries) => { window.__io = entries.length; });
                io.observe(document.getElementById('results'));
                requestIdleCallback(() => { window.__idle = true; });

                // WebAssembly minimal module: (func (export "bg") (param i32) (result i32) local.get 0 i32.const 1 i32.add)
                const wasmBytes = new Uint8Array([
                    0x00,0x61,0x73,0x6d, 0x01,0x00,0x00,0x00,
                    0x01,0x06,0x01,0x60,0x01,0x7f,0x01,0x7f,
                    0x03,0x02,0x01,0x00,
                    0x07,0x06,0x01,0x02,0x62,0x67,0x00,0x00,
                    0x0a,0x09,0x01,0x07,0x00,0x20,0x00,0x41,0x01,0x6a,0x0b
                ]);
                WebAssembly.instantiate(wasmBytes).then(({ instance }) => {
                    window.__wasm = instance.exports.bg(41);
                });

                // crypto.subtle SHA-256
                crypto.subtle.digest('SHA-256', new Uint8Array([1, 2, 3])).then((buf) => {
                    window.__sha = new Uint8Array(buf).length;
                });

                // POST JSON fetch
                fetch('/api/v1/player', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ id: 'sample123' })
                }).then(r => { window.__playerStatus = r.status; });
            </script>
        </body>"#;
        let http_fn: SharedHttpFn = std::sync::Arc::new(|method, url, body, _hdrs| {
            if method == "POST" && url.ends_with("/api/v1/player") && body.is_some() {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 200,
                    headers: vec![("content-type".into(), "application/json".into())],
                    body: br#"{"status":"OK"}"#.to_vec(),
                    final_url: url.to_string(),
                });
            }
            None
        });
        let mut b = AeroJsBridge::new_deferred("https://example.org/", html, 1280, 720, 1.0, http_fn, None);
        b.step_scripts_sliced(50);
        // Type "rust" + Enter in x-searchbox shadow input
        let typed = b.eval_script(
            "(() => {
                const sb = document.getElementById('sb');
                const inp = sb.shadowRoot.querySelector('input');
                const form = sb.shadowRoot.querySelector('form');
                inp.value = 'rust';
                inp.dispatchEvent(new Event('input', { bubbles: true }));
                inp.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
                form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
                return location.pathname + location.search;
            })()"
        ).unwrap();
        assert_eq!(typed, "/results?search_query=rust");
        for _ in 0..40 {
            b.tick(16);
            if !b.has_in_flight_work() && b.eval_script("String(!!window.__idle && !!window.__wasm && !!window.__sha && !!window.__playerStatus)").unwrap_or_default() == "true" {
                break;
            }
        }
        assert_eq!(b.eval_script("String(document.getElementById('dd').__upgraded)").unwrap(), "true");
        assert_eq!(b.eval_script("String(document.querySelectorAll('#results x-result-card').length >= 10)").unwrap(), "true");
        assert_eq!(b.eval_script("String(document.querySelector('x-result-card').getAttribute('data-upgraded'))").unwrap(), "1");
        assert_eq!(b.eval_script("window.__events.join('|')").unwrap(), "input:rust|key:Enter|submit:rust");
        assert_eq!(b.eval_script("String(window.__idle)").unwrap(), "true");
        assert_eq!(b.eval_script("String(window.__wasm)").unwrap(), "42");
        assert_eq!(b.eval_script("String(window.__sha)").unwrap(), "32");
        assert_eq!(b.eval_script("String(window.__playerStatus)").unwrap(), "200");
        assert!(b.eval_script("Number(window.__ro) >= 1 && Number(window.__io) >= 1").unwrap() == "true");
    }

    #[test]
    fn step1_http_response_range_206_set_cookie_and_no_fake_200() {
        // 1. Without http_cb, fetch() must reject (never fake 200 {}).
        let mut no_net = AeroJsBridge::new();
        no_net
            .eval_script(
                "window.__noNetErr = '';
                 fetch('https://example.com/api').then(
                     () => { window.__noNetErr = 'resolved'; },
                     (e) => { window.__noNetErr = e.name + ':' + e.message; }
                 );",
            )
            .unwrap();
        for _ in 0..20 {
            no_net.tick(16);
            if no_net.eval_script("window.__noNetErr").unwrap_or_default() != "" {
                break;
            }
        }
        let err = no_net.eval_script("window.__noNetErr").unwrap();
        assert!(err.starts_with("TypeError:"), "expected TypeError on missing http_cb, got {err}");

        // 2. Range/206 + Content-Range + Set-Cookie + redirected/final_url roundtrip via HttpResponse.
        let http_fn: SharedHttpFn = std::sync::Arc::new(|_method, url, _body, hdrs| {
            let range = hdrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("range"))
                .map(|(_, v)| v.clone());
            if range.as_deref() == Some("bytes=0-3") {
                return Some(aero_engine::js::HttpFetchResponse {
                    status: 206,
                    final_url: "https://cdn.example.com/final.bin".to_string(),
                    headers: vec![
                        ("content-type".into(), "application/octet-stream".into()),
                        ("content-range".into(), "bytes 0-3/16".into()),
                        ("set-cookie".into(), "sid=abc; Path=/".into()),
                        ("set-cookie".into(), "pref=1; Path=/".into()),
                    ],
                    body: vec![10, 20, 30, 40],
                });
            }
            Some(aero_engine::js::HttpFetchResponse::text(url, 200, vec![], "ok"))
        });
        let mut b = AeroJsBridge::with_page("https://example.com/", "<!doctype html><html></html>", http_fn, None);
        b.eval_script(
            "window.__r206 = '';
             fetch('https://example.com/video.bin', { headers: { Range: 'bytes=0-3' } })
               .then(async r => {
                   const u8 = new Uint8Array(await r.arrayBuffer());
                   window.__r206 = [
                       r.status, r.ok, r.redirected, r.url,
                       r.headers.get('content-range'),
                       r.headers.getSetCookie().join('|'),
                       Array.from(u8).join(',')
                   ].join('||');
               });",
        )
        .unwrap();
        for _ in 0..30 {
            b.tick(16);
            if b.eval_script("window.__r206").unwrap_or_default() != "" {
                break;
            }
        }
        assert_eq!(
            b.eval_script("window.__r206").unwrap(),
            "206||true||true||https://cdn.example.com/final.bin||bytes 0-3/16||sid=abc; Path=/|pref=1; Path=/||10,20,30,40"
        );
    }

    #[test]
    fn step2_spec_request_response_formdata_multipart_and_readable_stream() {
        let http_fn: SharedHttpFn = std::sync::Arc::new(|method, url, body, hdrs| {
            if url.ends_with("/stream") {
                let mut payload = Vec::with_capacity(131080);
                for i in 0..131080usize {
                    payload.push((i & 0xff) as u8);
                }
                return Some(aero_engine::js::HttpFetchResponse::bytes(
                    url,
                    200,
                    vec![("content-type".into(), "application/octet-stream".into())],
                    payload,
                ));
            }
            let ct = hdrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let b_str = body.map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
            let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "\\r").replace('\n', "\\n");
            let json = format!(
                "{{\"method\":\"{}\",\"ct\":\"{}\",\"body\":\"{}\"}}",
                esc(method),
                esc(&ct),
                esc(&b_str)
            );
            Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                vec![("content-type".into(), "application/json".into())],
                json,
            ))
        });
        let mut b = AeroJsBridge::with_page("https://example.com/", "<!doctype html><html></html>", http_fn, None);
        b.eval_script(
            r#"
            window.__s2 = '';
            (async () => {
                // 1. ReadableStream response.body.getReader() across multiple 64 KiB chunks
                const rStream = await fetch('https://example.com/stream');
                const reader = rStream.body.getReader();
                let totalBytes = 0;
                let chunks = 0;
                while (true) {
                    const { value, done } = await reader.read();
                    if (done) break;
                    chunks++;
                    totalBytes += value.byteLength;
                }

                // 2. FormData multipart/form-data boundary + File entry
                const fd = new FormData();
                fd.append('field', 'hello');
                fd.append('file', new File(['abc'], 'a.txt', { type: 'text/plain' }));
                const rFd = await (await fetch('https://example.com/upload', { method: 'POST', body: fd })).json();

                // 3. Response.error() and Response.redirect()
                const errR = Response.error();
                const redR = Response.redirect('https://example.com/next', 307);

                window.__s2 = [
                    totalBytes, chunks >= 3,
                    rFd.ct.startsWith('multipart/form-data; boundary='),
                    rFd.body.includes('name="field"') && rFd.body.includes('filename="a.txt"') && rFd.body.includes('abc'),
                    errR.type === 'error' && errR.status === 0,
                    redR.status === 307 && redR.headers.get('location') === 'https://example.com/next'
                ].join('|');
            })();
            "#,
        )
        .unwrap();
        for _ in 0..40 {
            b.tick(16);
            if b.eval_script("window.__s2").unwrap_or_default() != "" {
                break;
            }
        }
        assert_eq!(
            b.eval_script("window.__s2").unwrap(),
            "131080|true|true|true|true|true"
        );
    }

    #[test]
    fn step4_location_reload_meta_refresh_and_native_function_tostring() {
        let mut b = AeroJsBridge::with_page(
            "https://example.com/challenge",
            "<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"0;url=/verified\"></head><body>Challenge</body></html>",
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        // 1. Meta refresh resolves relative to current page and is taken once.
        assert_eq!(
            b.take_pending_navigation().as_deref(),
            Some("https://example.com/verified")
        );
        assert_eq!(b.take_pending_navigation(), None);

        // 2. location.reload() queues current URL for navigation.
        b.eval_script("location.reload();").unwrap();
        assert_eq!(
            b.take_pending_navigation().as_deref(),
            Some("https://example.com/challenge")
        );

        // 3. location.href = x setter queues navigation, whereas history.pushState does not.
        b.eval_script("history.pushState({}, '', '/spa/route');").unwrap();
        assert_eq!(b.take_pending_navigation(), None);
        b.eval_script("location.href = '/next-page';").unwrap();
        assert_eq!(
            b.take_pending_navigation_with_initiator(),
            Some((
                "https://example.com/next-page".to_owned(),
                "location.href".to_owned()
            ))
        );

        // 4. <meta http-equiv="refresh"> inside <noscript> or <body> is NEVER triggered.
        let mut b_noscript = AeroJsBridge::with_page(
            "https://github.com/",
            "<!doctype html><html><head><noscript><meta http-equiv=\"refresh\" content=\"0;url=/500\"></noscript></head><body><meta http-equiv=\"refresh\" content=\"0;url=/bad\">OK</body></html>",
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        assert_eq!(b_noscript.take_pending_navigation(), None);

        // 5. Function.prototype.toString on native/host functions looks native.
        let native_ts = b.eval_script("Function.prototype.toString.call(Array.isArray)").unwrap();
        assert!(native_ts.contains("[native code]"), "got: {native_ts}");
    }

    #[test]
    fn step8_web_platform_api_blockers() {
        let mut b = AeroJsBridge::with_page(
            "https://example.com/",
            "<!doctype html><html><body><div id=\"root\" data-x=\"1\" class=\"a\"><span>mid</span></div></body></html>",
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        let res = b
            .eval_script(
                r#"
                const esc = escape('hello world! @*_+-./');
                const unesc = unescape('%u0041%20%42');
                const el = document.getElementById('root');
                const attrNames = el.getAttributeNames().sort().join(',');
                el.insertAdjacentHTML('beforeend', '<b>end</b>');
                el.insertAdjacentHTML('afterbegin', '<i>start</i>');
                el.insertAdjacentText('beforeend', '!');
                const p = document.createElement('p');
                el.insertAdjacentElement('beforebegin', p);
                const pol = trustedTypes.createPolicy('p1', { createHTML: s => s });
                const th = pol.createHTML('<span>ok</span>');
                const ttOk = trustedTypes.isHTML(th) && isCspTrustedType(th) && trustedTypes.isCspTrustedType(th) && !isCspTrustedType('raw');
                const tes = new TextEncoderStream();
                const tds = new TextDecoderStream();
                const gmt = new Date(0).toGMTString();
                const p2d = new Path2D('M10 10 L20 20 Z');
                p2d.arc(5, 5, 2, 0, Math.PI * 2);
                const c2d = document.createElement('canvas').getContext('2d');
                c2d.fill(p2d);
                let idbIdxOk = false;
                const req = indexedDB.open('step4db', 1);
                req.onupgradeneeded = (e) => {
                    const st = e.target.result.createObjectStore('items');
                    const idx = st.createIndex('by_name', 'name');
                    idbIdxOk = idx && idx.name === 'by_name' && e.target.result.objectStoreNames.contains('items');
                };
                const navOk = Array.isArray(navigator.languages) && navigator.languages.length > 0
                    && typeof navigator.appVersion === 'string' && navigator.appVersion.length > 0
                    && typeof navigator.userAgentData === 'object' && Array.isArray(navigator.userAgentData.brands);
                JSON.stringify({
                    esc,
                    unesc,
                    attrNames,
                    html: el.innerHTML,
                    prevTag: el.previousElementSibling ? el.previousElementSibling.tagName : null,
                    ttOk,
                    tesOk: !!(tes.readable && tes.writable),
                    tdsOk: !!(tds.readable && tds.writable),
                    gmt,
                    p2dOps: p2d.__ops.length,
                    navOk
                });
                "#,
            )
            .unwrap();
        b.runtime.run_microtasks();
        let idb_ok = b.eval_script("idbIdxOk").unwrap();
        assert_eq!(idb_ok, "true");
        assert!(res.contains("\"gmt\":\"Thu, 01 Jan 1970 00:00:00 GMT\""), "got: {res}");
        assert!(res.contains("\"p2dOps\":4"), "got: {res}");
        assert!(res.contains("\"navOk\":true"), "got: {res}");
        assert!(res.contains("\"unesc\":\"A B\""), "got: {res}");
        assert!(res.contains("\"attrNames\":\"class,data-x,id\""), "got: {res}");
        assert!(res.contains("<i>start</i><span>mid</span><b>end</b>!"), "got: {res}");
        assert!(res.contains("\"prevTag\":\"P\""), "got: {res}");
        assert!(res.contains("\"ttOk\":true"), "got: {res}");
        assert!(res.contains("\"tesOk\":true"), "got: {res}");
        assert!(res.contains("\"tdsOk\":true"), "got: {res}");

        let mut b2 = AeroJsBridge::with_page(
            "https://example.com/",
            "<!doctype html><html><body><script>window.__csOk = (document.currentScript instanceof HTMLScriptElement) && (document.currentScript instanceof Element);</script></body></html>",
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b2.step_scripts(100);
        let cs_ok = b2.eval_script("String(!!window.__csOk)").unwrap();
        assert_eq!(cs_ok, "true");
    }

    #[test]
    fn p1_input_events_battery_exact_chromium_match() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/input_events_battery");
        let html = std::fs::read_to_string(root.join("page.html")).expect("page.html");
        let expected = std::fs::read_to_string(root.join("chromium_expected.txt")).expect("chromium_expected.txt");
        let mut b = AeroJsBridge::with_page(
            "https://example.com/",
            &html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(100);
        b.tick(32);
        assert!(b.dispatch_dom_event("q", "focus"));
        b.eval_script("globalThis.__aeroDispatchKey(65, 'a', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(66, 'b', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(37, '', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(88, 'X', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(8, '', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(13, '', false, false, false, false);").unwrap();
        let actual = b.eval_script("window.__log.join('\\n')").unwrap();
        assert_eq!(actual.trim(), expected.trim());
    }

    #[test]
    fn p1_mouse_pointer_wheel_ime_shadow_focus_and_contenteditable() {
        let html = r#"<!doctype html><html><body>
            <div id="wrap"><button id="btn">Go</button></div>
            <div id="host"></div>
            <div id="ed1" contenteditable="true">hi</div>
            <div id="ed2" contenteditable="plaintext-only">ab</div>
            <div id="ed3" contenteditable="false">no</div>
            <input id="inp" type="text" value="">
            <script>
                window.__p1EvLog = [];
                const btn = document.getElementById('btn');
                for (const t of ['pointerover','mouseover','pointerenter','mouseenter','pointermove','mousemove','pointerout','mouseout','pointerleave','mouseleave','pointerdown','mousedown','pointerup','mouseup','click','dblclick','contextmenu','wheel']) {
                    btn.addEventListener(t, (e) => window.__p1EvLog.push(e.type + ':' + e.clientX + ',' + e.clientY + ':' + (e.deltaY || 0) + ':' + (e.pointerType || '')));
                }
                const host = document.getElementById('host');
                const sr = host.attachShadow({ mode: 'open' });
                const sbtn = document.createElement('button');
                sbtn.id = 'sbtn';
                sr.appendChild(sbtn);
                window.__sr = sr;
                window.__sbtn = sbtn;

                const inp = document.getElementById('inp');
                window.__ime = [];
                for (const t of ['compositionstart','compositionupdate','beforeinput','input','compositionend']) {
                    inp.addEventListener(t, (e) => window.__ime.push(t + ':' + (e.data ?? '') + ':' + !!e.isComposing));
                }
            </script>
        </body></html>"#;
        let mut b = AeroJsBridge::with_page(
            "https://example.com/",
            html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(100);
        b.tick(32);

        // 1. Mouse / Pointer / Hover / Wheel
        let btn_nid = b.eval_script("String(document.getElementById('btn').__nid)").unwrap();
        let wrap_nid = b.eval_script("String(document.getElementById('wrap').__nid)").unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchMouse('mousemove', 10, 20, 0, 0, 0, false, false, false, false, {btn_nid});")).unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchMouse('mousedown', 10, 20, 0, 1, 1, false, false, false, false, {btn_nid});")).unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchMouse('mouseup', 10, 20, 0, 0, 2, false, false, false, false, {btn_nid});")).unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchMouse('mouseup', 10, 20, 2, 0, 1, false, false, false, false, {btn_nid});")).unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchWheel(10, 20, 0, 120, 0, false, false, false, false, {btn_nid});")).unwrap();
        b.eval_script(&format!("globalThis.__aeroDispatchMouse('mousemove', 50, 50, 0, 0, 0, false, false, false, false, {wrap_nid});")).unwrap();
        let ev_log = b.eval_script("window.__p1EvLog.join('|')").unwrap();
        for expected_tok in [
            "pointerover:10,20:0:mouse",
            "mouseover:10,20:0:",
            "pointerenter:10,20:0:mouse",
            "mouseenter:10,20:0:",
            "pointermove:10,20:0:mouse",
            "mousemove:10,20:0:",
            "pointerdown:10,20:0:mouse",
            "mousedown:10,20:0:",
            "pointerup:10,20:0:mouse",
            "mouseup:10,20:0:",
            "click:10,20:0:",
            "dblclick:10,20:0:",
            "contextmenu:10,20:0:",
            "wheel:10,20:120:",
            "pointerout:50,50:0:mouse",
            "mouseout:50,50:0:",
            "pointerleave:50,50:0:mouse",
            "mouseleave:50,50:0:",
        ] {
            assert!(ev_log.contains(expected_tok), "missing {expected_tok} in {ev_log}");
        }

        // 2. ShadowRoot activeElement + document.activeElement retargeting
        let shadow_res = b.eval_script(
            "(() => { window.__sbtn.focus(); return (document.activeElement === document.getElementById('host')) + ',' + (window.__sr.activeElement === window.__sbtn); })()"
        ).unwrap();
        assert_eq!(shadow_res, "true,true");

        // 3. contentEditable / isContentEditable + key/paste editing
        let ce_res = b.eval_script(
            "(() => { \
                const e1 = document.getElementById('ed1'); \
                const e2 = document.getElementById('ed2'); \
                const e3 = document.getElementById('ed3'); \
                const flags = [e1.isContentEditable, e1.contentEditable, e2.isContentEditable, e2.contentEditable, e3.isContentEditable, e3.contentEditable].join(','); \
                e1.focus(); \
                globalThis.__aeroDispatchKey(33, '!', false, false, false, false); \
                globalThis.__aeroDispatchPaste('?'); \
                e2.focus(); \
                globalThis.__aeroDispatchKey(8, '', false, false, false, false); \
                globalThis.__aeroDispatchKey(13, '', false, false, false, false); \
                globalThis.__aeroDispatchKey(90, 'z', false, false, false, false); \
                return flags + '|' + e1.textContent + '|' + JSON.stringify(e2.textContent); \
            })()"
        ).unwrap();
        assert_eq!(ce_res, "true,true,true,plaintext-only,false,false|hi!?|\"a\\nz\"");

        // 4. IME compositionstart / compositionupdate / compositionend
        let ime_res = b.eval_script(
            "(() => { \
                const inp = document.getElementById('inp'); \
                inp.focus(); \
                globalThis.__aeroDispatchComposition('start', ''); \
                globalThis.__aeroDispatchComposition('update', 'ni'); \
                globalThis.__aeroDispatchComposition('end', '你'); \
                return inp.value + '|' + window.__ime.join(','); \
            })()"
        ).unwrap();
        assert_eq!(
            ime_res,
            "你|compositionstart::false,compositionupdate:ni:false,beforeinput:ni:true,input:ni:true,beforeinput:你:false,input:你:false,compositionend:你:false"
        );
    }

    #[test]
    fn test_phase5_web_api_repros() {
        let html = r#"<!doctype html><html><body><img id="im"><svg id="sv"><rect/></svg></body></html>"#;
        let seen_worker_url = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let seen_c = seen_worker_url.clone();
        let http: aero_engine::js::SharedHttpFn = std::sync::Arc::new(move |_m, url, _b, _h| {
            *seen_c.lock().unwrap() = url.to_string();
            Some(aero_engine::js::HttpFetchResponse {
                status: 200,
                final_url: url.to_string(),
                headers: vec![("content-type".to_string(), "application/javascript".to_string())],
                body: b"self.onmessage = function(e) { self.postMessage(e.data); };".to_vec(),
            })
        });
        let mut b = AeroJsBridge::with_page("https://www.netlify.com/docs/", html, http, None);
        b.eval_script(
            r#"
            window.__p5 = '';
            const im = document.getElementById('im');
            const sv = document.getElementById('sv');
            const w = new Worker('/pagefind/pagefind-worker.js');
            Promise.all([
                im.decode().then(() => 'dec'),
                crypto.subtle.digest('SHA-256', new Uint8Array([1, 2, 3]).buffer).then(b => (b instanceof ArrayBuffer) ? 'dig' : 'bad'),
                crypto.subtle.importKey('raw', new Uint8Array(16), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']).then(k => crypto.subtle.sign('HMAC', k, new Uint8Array([4, 5]))).then(s => (s instanceof ArrayBuffer && s.byteLength === 32) ? 'sig' : 'bad')
            ]).then(arr => {
                const box = sv.getBBox();
                const kr = IDBKeyRange.only('k');
                window.__p5 = [
                    arr.join(','),
                    typeof console.debug,
                    typeof postMessage,
                    typeof CSSStyleRule,
                    typeof navigator.mimeTypes.length,
                    typeof navigator.plugins.length,
                    typeof box.width,
                    kr.lower,
                    w.scriptUrl
                ].join('|');
            });
            "#,
        ).unwrap();
        b.tick(16);
        let res = b.eval_script("window.__p5").unwrap();
        assert_eq!(
            res,
            "dec,dig,sig|function|function|function|number|number|number|k|https://www.netlify.com/pagefind/pagefind-worker.js"
        );
        assert_eq!(*seen_worker_url.lock().unwrap(), "https://www.netlify.com/pagefind/pagefind-worker.js");
    }

    #[test]
    fn phase8_synthetic_spa_input_and_mse_flows() {
        // 1. Synthetic SPA flow using real P1 input path: focus -> type "rust" -> suggestions -> Enter -> >=10 results -> click card -> watch video+audio MSE
        let spa_html = r#"<!doctype html><body>
            <form id="search-form">
                <input id="spa-search" type="text" value="">
            </form>
            <div id="suggestions" style="display:none"></div>
            <div id="results"></div>
            <div id="watch" style="display:none">
                <video id="player"></video>
            </div>
            <script>
                window.__spaFlow = [];
                const inp = document.getElementById('spa-search');
                const dd = document.getElementById('suggestions');
                const res = document.getElementById('results');
                const form = document.getElementById('search-form');
                const watch = document.getElementById('watch');
                const vid = document.getElementById('player');
                inp.addEventListener('input', () => {
                    dd.style.display = 'block';
                    dd.innerHTML = '<div class="sugg">' + inp.value + ' lang</div>';
                    window.__spaFlow.push('sugg:' + inp.value);
                });
                inp.addEventListener('keydown', (e) => {
                    if (e.key === 'Enter') {
                        window.__spaFlow.push('enter');
                    }
                });
                form.addEventListener('submit', (e) => {
                    e.preventDefault();
                    dd.style.display = 'none';
                    history.pushState({ q: inp.value }, '', '/results?search_query=' + encodeURIComponent(inp.value));
                    res.innerHTML = '';
                    for (let i = 0; i < 12; i++) {
                        const card = document.createElement('x-media-card');
                        card.id = 'card-' + i;
                        card.textContent = 'Rust Video ' + i;
                        card.addEventListener('click', () => {
                            history.pushState({ v: i }, '', '/watch?v=vid_' + i);
                            watch.style.display = 'block';
                            const ms = new MediaSource();
                            vid.src = URL.createObjectURL(ms);
                            ms.addEventListener('sourceopen', () => {
                                const sbV = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
                                const sbA = ms.addSourceBuffer('audio/mp4; codecs="mp4a.40.2"');
                                sbV.appendBuffer(new Uint8Array([0,0,0,8,102,116,121,112]));
                                sbA.appendBuffer(new Uint8Array([0,0,0,8,102,116,121,112]));
                                window.__spaFlow.push('watch:av:' + ms.sourceBuffers.length);
                            });
                            vid.play();
                        });
                        res.appendChild(card);
                    }
                    window.__spaFlow.push('cards:' + res.children.length);
                });
            </script>
        </body>"#;
        let mut spa = AeroJsBridge::with_page(
            "https://example.org/",
            spa_html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        spa.step_scripts(50);
        assert!(spa.dispatch_dom_event("spa-search", "focus"));
        for (kc, ch) in [(82, "r"), (85, "u"), (83, "s"), (84, "t")] {
            spa.eval_script(&format!("globalThis.__aeroDispatchKey({kc}, '{ch}', false, false, false, false);")).unwrap();
        }
        spa.eval_script("globalThis.__aeroDispatchKey(13, '', false, false, false, false);").unwrap();
        assert!(spa.dispatch_dom_event("card-0", "click"));
        spa.tick(16);
        let spa_out = spa.eval_script("window.__spaFlow.join('|') + '@' + location.pathname + location.search").unwrap();
        assert!(spa_out.contains("sugg:rust|enter|cards:12|watch:av:2@/watch?v=vid_0"), "spa_out={spa_out}");

        // 2. GitHub, Gmail, X P1 input flows
        for (name, url, html, id, keys, btn) in [
            (
                "github",
                "https://github.com/",
                r#"<!doctype html><body><form id="f"><input id="q"><button id="b" type="button">Search</button></form><div id="out"></div><script>
                    const q=document.getElementById('q'),o=document.getElementById('out');
                    document.getElementById('b').addEventListener('click',()=>{history.pushState({},'','/search?q='+q.value);o.textContent='gh:'+q.value;});
                </script></body>"#,
                "q",
                vec![(82, "r"), (85, "u"), (83, "s"), (84, "t")],
                "b",
            ),
            (
                "gmail",
                "https://accounts.google.com/ServiceLogin?service=mail",
                r#"<!doctype html><body><input id="email" type="email"><button id="next">Next</button><div id="out"></div><script>
                    const em=document.getElementById('email'),o=document.getElementById('out');
                    document.getElementById('next').addEventListener('click',()=>{o.textContent='gm:'+em.value;});
                </script></body>"#,
                "email",
                vec![(65, "a"), (64, "@"), (66, "b"), (190, "."), (67, "c")],
                "next",
            ),
            (
                "x",
                "https://x.com/",
                r#"<!doctype html><body><input id="post"><button id="send">Post</button><div id="out"></div><script>
                    const p=document.getElementById('post'),o=document.getElementById('out');
                    document.getElementById('send').addEventListener('click',()=>{o.textContent='x:'+p.value;});
                </script></body>"#,
                "post",
                vec![(72, "h"), (73, "i")],
                "send",
            ),
        ] {
            let mut b = AeroJsBridge::with_page(url, html, std::sync::Arc::new(|_, _, _, _| None), None);
            b.step_scripts(50);
            assert!(b.dispatch_dom_event(id, "focus"), "{name} focus");
            for (kc, ch) in keys {
                b.eval_script(&format!("globalThis.__aeroDispatchKey({kc}, '{ch}', false, false, false, false);")).unwrap();
            }
            assert!(b.dispatch_dom_event(btn, "click"), "{name} click");
            let out = b.eval_script("document.getElementById('out').textContent").unwrap();
            let expected = match name {
                "github" => "gh:rust",
                "gmail" => "gm:a@b.c",
                _ => "x:hi",
            };
            assert_eq!(out, expected, "{name} out");
        }
    }

    #[test]
    fn step5_smooth_scroll_infinite_feed_and_keyboard_shortcuts() {
        let html = r#"<!doctype html><html><body style="margin:0;">
            <div style="position:fixed;top:0;left:0;width:1280px;height:56px;">
                <input id="q" type="text">
            </div>
            <div id="feed" style="padding-top:60px;">
                <div style="height:2400px;">Spacer</div>
                <div id="sentinel" style="height:40px;">Load more</div>
            </div>
            <script>
                window.__events = [];
                window.addEventListener('scroll', () => {
                    window.__events.push('scroll:' + window.scrollY + ':' + document.documentElement.scrollTop);
                });
                document.addEventListener('keydown', (e) => {
                    if (e.key === '/' && document.activeElement !== document.getElementById('q')) {
                        e.preventDefault();
                        document.getElementById('q').focus();
                    }
                });
                const sentinel = document.getElementById('sentinel');
                const io = new IntersectionObserver((entries) => {
                    for (const en of entries) {
                        if (en.isIntersecting) {
                            window.__events.push('io:hit:' + Math.round(en.boundingClientRect.top));
                            for (let i = 0; i < 4; i++) {
                                const card = document.createElement('div');
                                card.className = 'card';
                                card.textContent = 'item-' + i;
                                document.getElementById('feed').appendChild(card);
                            }
                        }
                    }
                });
                io.observe(sentinel);
            </script>
        </body></html>"#;

        let mut b = AeroJsBridge::with_page(
            "https://example.invalid/",
            html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(50);

        // Before scroll: sentinel is offscreen (~2460px), so no cards appended yet
        let before_cards = b.eval_script("document.querySelectorAll('.card').length").unwrap();
        assert_eq!(before_cards, "0");

        // Scroll down 2100px: fires scroll event, shifts getBoundingClientRect, triggers IntersectionObserver
        b.eval_script("window.scrollTo(0, 2100);").unwrap();
        b.step_scripts(50);
        let after_cards = b.eval_script("document.querySelectorAll('.card').length").unwrap();
        assert_eq!(after_cards, "4", "IntersectionObserver should load 4 cards on scroll");
        let events = b.eval_script("window.__events.join(',')").unwrap();
        assert!(events.contains("scroll:1780:1780"), "missing scroll event: {events}");
        assert!(events.contains("io:hit:"), "missing intersection hit: {events}");

        // Global shortcut '/' focuses #q, then typing + Enter works
        b.eval_script("globalThis.__aeroDispatchKey(191, '/', false, false, false, false);").unwrap();
        let active_id = b.eval_script("document.activeElement && document.activeElement.id").unwrap();
        assert_eq!(active_id, "q");
        b.eval_script("globalThis.__aeroDispatchKey(82, 'r', false, false, false, false);").unwrap();
        b.eval_script("globalThis.__aeroDispatchKey(85, 'u', false, false, false, false);").unwrap();
        let val = b.eval_script("document.getElementById('q').value").unwrap();
        assert_eq!(val, "ru");
    }

    #[test]
    fn step6_drawer_and_right_aligned_popup_menus() {
        let html = r#"<!doctype html><html><head><style>
            * { box-sizing: border-box; margin: 0; padding: 0; }
            #hdr { position: fixed; top: 0; left: 0; right: 0; height: 56px; display: flex; align-items: center; justify-content: space-between; padding: 0 16px; }
            #ham { width: 40px; height: 40px; }
            #dots { width: 40px; height: 40px; }
            #drawer { position: fixed; top: 56px; left: 0; width: 240px; height: 664px; transform: translate3d(-100%, 0, 0); visibility: hidden; }
            #drawer[opened] { transform: none; visibility: visible; }
            #dropdown { position: fixed; display: none; }
            #dropdown[opened] { display: block; }
            #menu { width: 300px; }
            .menu-item { height: 40px; }
        </style></head><body>
            <header id="hdr">
                <button id="ham">M</button>
                <button id="dots">:</button>
            </header>
            <aside id="drawer">
                <div class="guide-item">Home</div>
                <div class="guide-item">Shorts</div>
                <div class="guide-item">More</div>
            </aside>
            <div id="dropdown">
                <div id="menu">
                    <div id="appearance" class="menu-item">Appearance: Light</div>
                    <div id="sub-dark" class="menu-item" style="display:none;">Dark theme</div>
                </div>
            </div>
            <script>
                const drawer = document.getElementById('drawer');
                document.getElementById('ham').addEventListener('click', () => {
                    if (drawer.hasAttribute('opened')) drawer.removeAttribute('opened');
                    else drawer.setAttribute('opened', '');
                });
                const dd = document.getElementById('dropdown');
                const dots = document.getElementById('dots');
                dots.addEventListener('click', () => {
                    dd.setAttribute('opened', '');
                    const tr = dots.getBoundingClientRect();
                    const mr = document.getElementById('menu').getBoundingClientRect();
                    dd.style.left = (tr.right - mr.width) + 'px';
                    dd.style.top = tr.bottom + 'px';
                });
                document.getElementById('appearance').addEventListener('click', () => {
                    document.getElementById('sub-dark').style.display = 'block';
                });
            </script>
        </body></html>"#;

        let mut b = AeroJsBridge::with_page(
            "https://example.invalid/",
            html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(50);

        // Closed drawer sits offscreen via transform: translate3d(-100%, 0, 0)
        let closed_left: f64 = b
            .eval_script("document.getElementById('drawer').getBoundingClientRect().left")
            .unwrap()
            .parse()
            .unwrap();
        assert!((closed_left + 240.0).abs() <= 2.0, "closed drawer left={closed_left}");

        // Hamburger click opens drawer at x=0, width=240
        assert!(b.dispatch_dom_event("ham", "click"));
        let opened_rect = b
            .eval_script("(() => { const r = document.getElementById('drawer').getBoundingClientRect(); return r.left + ',' + r.top + ',' + r.width; })()")
            .unwrap();
        assert_eq!(opened_rect, "0,56,240", "opened drawer rect={opened_rect}");

        // Hamburger click collapses drawer back to -240
        assert!(b.dispatch_dom_event("ham", "click"));
        let collapsed_left: f64 = b
            .eval_script("document.getElementById('drawer').getBoundingClientRect().left")
            .unwrap()
            .parse()
            .unwrap();
        assert!((collapsed_left + 240.0).abs() <= 2.0, "collapsed drawer left={collapsed_left}");

        // Three-dot click opens right-aligned popup under trigger button
        assert!(b.dispatch_dom_event("dots", "click"));
        let dd_rect = b
            .eval_script("(() => { const tr = document.getElementById('dots').getBoundingClientRect(); const dr = document.getElementById('dropdown').getBoundingClientRect(); return Math.abs(dr.right - tr.right) + ',' + Math.abs(dr.top - tr.bottom) + ',' + dr.width; })()")
            .unwrap();
        let parts: Vec<f64> = dd_rect.split(',').map(|s| s.parse().unwrap()).collect();
        assert!(parts[0] <= 2.0 && parts[1] <= 2.0 && (parts[2] - 300.0).abs() <= 2.0, "popup alignment={dd_rect}");

        // Clicking submenu item opens submenu with 0 script errors
        assert!(b.dispatch_dom_event("appearance", "click"));
        let sub_h: f64 = b
            .eval_script("document.getElementById('sub-dark').getBoundingClientRect().height")
            .unwrap()
            .parse()
            .unwrap();
        assert!((sub_h - 40.0).abs() <= 2.0, "submenu item height={sub_h}");
        assert!(b.issues().is_empty(), "expected 0 script errors: {:?}", b.issues());
    }

    #[test]
    fn step7_mediasource_video_playback_captions_and_quality() {
        let html = r#"<!doctype html><html><body>
            <video id="v"></video>
            <script>
                window.__s7 = {};
                window.__s7.sup = [
                    MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E, mp4a.40.2"'),
                    MediaSource.isTypeSupported('video/webm; codecs="vp09.00.10.08, opus"'),
                    MediaSource.isTypeSupported('video/ogg; codecs="theora"'),
                    MediaSource.isTypeSupported('video/x-ms-wmv')
                ].join(',');

                const v = document.getElementById('v');
                const ms = new MediaSource();
                const log = [];
                ms.addEventListener('sourceopen', () => {
                    const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
                    sb.timestampOffset = 2;
                    sb.addEventListener('updateend', () => {
                        if (!log.some(x => x.startsWith('appended:'))) {
                            const br = sb.buffered.length > 0 ? (sb.buffered.start(0) + '-' + sb.buffered.end(0)) : 'empty';
                            log.push('appended:' + sb.buffered.length + ':' + br);
                            sb.remove(4, 8);
                        } else if (!log.some(x => x.startsWith('removed:'))) {
                            const br = sb.buffered.length > 0 ? (sb.buffered.start(0) + '-' + sb.buffered.end(0)) : 'empty';
                            log.push('removed:' + sb.buffered.length + ':' + br);
                            ms.endOfStream();
                        }
                    });
                    // Minimal valid ftyp+moof bytes to exercise appendBuffer & updateend
                    sb.appendBuffer(new Uint8Array([0,0,0,8,102,116,121,112]));
                });
                v.src = URL.createObjectURL(ms);
                v.volume = 0.5;
                v.muted = true;
                v.playbackRate = 1.5;
                v.currentTime = 3.5;
                v.play().then(() => { log.push('played:' + (!v.paused)); });
                v.requestVideoFrameCallback((_now, meta) => {
                    log.push('rvfc:' + meta.presentedFrames + ':' + v.getVideoPlaybackQuality().totalVideoFrames);
                });
                const tt = v.addTextTrack('captions', 'English', 'en');
                tt.addCue(new VTTCue(0, 5, 'Hello WebVTT'));
                v.requestFullscreen().then(() => { log.push('fs:' + (document.fullscreenElement === v)); });
                window.__s7.bi = (BigInt(1) << BigInt(40)).toString();
                window.__s7.log = log;
            </script>
        </body></html>"#;

        let mut b = AeroJsBridge::with_page(
            "https://example.invalid/",
            html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(100);
        b.tick(32);
        let sup = b.eval_script("window.__s7.sup").unwrap();
        assert_eq!(sup, "true,true,false,false", "truthful isTypeSupported failed: {sup}");
        let bi = b.eval_script("window.__s7.bi").unwrap();
        assert_eq!(bi, "1099511627776");
        let log = b.eval_script("window.__s7.log.join('|')").unwrap();
        assert!(log.contains("played:true"), "play() promise failed: {log}");
        assert!(log.contains("rvfc:1:1"), "requestVideoFrameCallback/quality failed: {log}");
        assert!(log.contains("fs:true"), "requestFullscreen failed: {log}");
        assert!(b.issues().is_empty(), "expected 0 script errors: {:?}", b.issues());
    }

    #[test]
    fn step8_perf_cache_jit_and_incremental_layout_gate() {
        // 1. Verify cached getComputedStyle / getBoundingClientRect + non-CSS attr filter
        //    do not trigger repeated layout recomputations or slow regex camelization.
        let mut cards = String::new();
        for i in 0..80 {
            cards.push_str(&format!(
                "<div id=\"c{i}\" class=\"card\"><span class=\"lbl\">Item {i}</span></div>"
            ));
        }
        let html = format!(
            "<!doctype html><html><head><style>.card{{display:block;width:200px;height:40px}}.lbl{{display:inline}}</style></head><body><div id=\"root\">{cards}</div></body></html>"
        );
        let mut b = AeroJsBridge::with_page(
            "https://example.invalid/",
            &html,
            std::sync::Arc::new(|_, _, _, _| None),
            None,
        );
        b.step_scripts(100);
        // Warm stylesheet_cache once, then verify non-CSS attrs do not invalidate layout rev.
        let _ = b.eval_script("getComputedStyle(document.getElementById('c0')).display");
        let rev_before = b.eval_script("__aeroLiveLayoutRev()").unwrap();
        // Mutating non-CSS attributes (aria-label, data-idx) must NOT invalidate layout rev.
        let t0 = std::time::Instant::now();
        let res = b
            .eval_script(
                "(() => {
                    let root = document.getElementById('root');
                    for (let i = 0; i < 80; i++) {
                        let c = document.getElementById('c' + i);
                        c.setAttribute('aria-label', 'label-' + i);
                        c.setAttribute('data-idx', String(i));
                        let cs = getComputedStyle(c);
                        let r = c.getBoundingClientRect();
                        if (cs.display !== 'block' || r.width !== 200) return 'bad:' + i;
                    }
                    return 'ok:' + __aeroLiveLayoutRev();
                })()",
            )
            .unwrap();
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(res, format!("ok:{rev_before}"), "non-CSS attrs must not invalidate layout");
        assert!(
            elapsed_ms < 500,
            "80 interleaved non-CSS attr + getComputedStyle + getBoundingClientRect took {elapsed_ms}ms (expected < 500ms)"
        );

        // 2. Verify hot JS loop executes quickly with value_jit enabled on macOS/Linux/Windows.
        let t_jit = std::time::Instant::now();
        let sum = b
            .eval_script(
                "(() => {
                    function hot(n) {
                        let s = 0;
                        for (let i = 0; i < n; i++) s += (i & 7);
                        return s;
                    }
                    let acc = 0;
                    for (let k = 0; k < 200; k++) acc += hot(500);
                    return acc;
                })()",
            )
            .unwrap();
        let jit_ms = t_jit.elapsed().as_millis();
        assert_eq!(sum, "348400");
        assert!(jit_ms < 1000, "hot JS loop took {jit_ms}ms (expected < 1000ms)");
        assert!(b.issues().is_empty(), "expected 0 script errors: {:?}", b.issues());
    }
}
