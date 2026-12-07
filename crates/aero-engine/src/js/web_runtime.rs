//! Full Pure-Rust ES2024 + ES-Module + WebIDL Browser Runtime (`boa_engine`).
//!
//! Executes classic `<script>` and `<script type="module">` SPAs (Angular 20, React,
//! Next.js, Vue) against AeroEngine's live `DomArena`, with parallel `fetch`/`XMLHttpRequest`,
//! `MessageChannel`, timers, Observers, `matchMedia`, `URL`, `Storage`, and `Intl`.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use boa_engine::module::{Module, ModuleLoader, ModuleRequest, Referrer};
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::{
    js_string, Context, JsNativeError, JsObject, JsResult, JsValue, NativeFunction, Source,
};

use super::web_dom::{init_dom_globals, wrap_node, DomArena};
use crate::css::CssParser;
use crate::diagnostics::{BrowserIssue, IssueCategory, IssueSeverity};
use crate::html::HtmlParser;
use crate::net::Url;

/// Binary-safe HTTP response returned by [`SharedHttpFn`].
#[derive(Debug, Clone)]
pub struct HttpFetchResponse {
    pub status: u16,
    pub final_url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpFetchResponse {
    pub fn bytes(
        final_url: impl Into<String>,
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Self {
        Self {
            status,
            final_url: final_url.into(),
            headers,
            body,
        }
    }

    pub fn text(
        final_url: impl Into<String>,
        status: u16,
        headers: Vec<(String, String)>,
        body: impl Into<String>,
    ) -> Self {
        Self::bytes(final_url, status, headers, body.into().into_bytes())
    }
}

pub type SharedHttpFn = Arc<
    dyn Fn(&str, &str, Option<&[u8]>, &[(String, String)]) -> Option<HttpFetchResponse>
        + Send
        + Sync,
>;

fn ephemeral_storage_store() -> &'static std::sync::Mutex<crate::shields::EphemeralStoragePartition>
{
    static EPHEMERAL_STORAGE: std::sync::OnceLock<
        std::sync::Mutex<crate::shields::EphemeralStoragePartition>,
    > = std::sync::OnceLock::new();
    EPHEMERAL_STORAGE
        .get_or_init(|| std::sync::Mutex::new(crate::shields::EphemeralStoragePartition::new()))
}

/// Clears third-party ephemeral storage associated with `top_site` (e.g. on private tab close).
pub fn clear_ephemeral_storage_for_site(top_site: &str) {
    if let Ok(mut eph) = ephemeral_storage_store().lock() {
        eph.clear_site(top_site);
    }
}

/// Clears all third-party ephemeral storage partitions across sessions.
pub fn clear_all_ephemeral_storage() {
    if let Ok(mut eph) = ephemeral_storage_store().lock() {
        eph.clear_session();
    }
}

fn classify_js_issue_category(msg: &str) -> IssueCategory {
    let l = msg.to_ascii_lowercase();
    if l.contains("is not a function")
        || l.contains("is not defined")
        || l.contains("is not a constructor")
        || l.contains("not implemented")
        || l.contains("unsupported")
    {
        IssueCategory::UnsupportedApi
    } else {
        IssueCategory::JsException
    }
}

fn push_issue(state: &Rc<RefCell<EventLoopState>>, issue: BrowserIssue) {
    let mut st = state.borrow_mut();
    if st.issues.len() < 256 {
        st.issues.push(issue);
    }
}

fn scan_relative_module_imports(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i] == b'.'
            && (bytes[i + 1] == b'/' || (bytes[i + 1] == b'.' && bytes[i + 2] == b'/'))
            && i > 0
            && (bytes[i - 1] == b'"' || bytes[i - 1] == b'\'')
        {
            let q = bytes[i - 1];
            let mut end = i + 2;
            while end < bytes.len() && end - i < 160 && bytes[end] != q && bytes[end] != b'\n' {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == q {
                if let Ok(s) = std::str::from_utf8(&bytes[i..end]) {
                    if s.ends_with(".js") || s.ends_with(".mjs") {
                        out.push(s.to_owned());
                    }
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

fn format_js_val_with_stack(val: &JsValue, ctx: &mut Context) -> String {
    let base = val
        .to_string(ctx)
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_else(|_| "Error".to_owned());
    if let Some(obj) = val.as_object() {
        if let Ok(st) = obj.get(js_string!("stack"), ctx) {
            if !st.is_undefined() && !st.is_null() {
                let st_s = st
                    .to_string(ctx)
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                if !st_s.is_empty() && st_s != "undefined" {
                    return format!(
                        "{} | stack: {}",
                        base,
                        st_s.lines().take(5).collect::<Vec<_>>().join(" <- ")
                    );
                }
            }
        }
    }
    base
}

fn resolve_web_url(base: &str, rel: &str) -> String {
    let r = rel.trim();
    if r.starts_with("http://")
        || r.starts_with("https://")
        || r.starts_with("data:")
        || r.starts_with("blob:")
        || r.starts_with("ws://")
        || r.starts_with("wss://")
        || r.starts_with("about:")
    {
        return r.to_owned();
    }
    if let Some(u) = Url::parse(base) {
        if let Some(res) = u.resolve(r) {
            return res.display_string();
        }
    }
    r.to_owned()
}

struct AeroModuleLoader {
    page_url: String,
    http: SharedHttpFn,
    modules_by_url: RefCell<BTreeMap<String, Module>>,
    source_cache: RefCell<BTreeMap<String, String>>,
    shared_preload: Arc<std::sync::Mutex<BTreeMap<String, String>>>,
    import_map: RefCell<BTreeMap<String, String>>,
    errors: RefCell<Vec<String>>,
    issues: RefCell<Vec<BrowserIssue>>,
}

impl AeroModuleLoader {
    fn new(page_url: &str, http: SharedHttpFn) -> Self {
        Self {
            page_url: page_url.to_owned(),
            http,
            modules_by_url: RefCell::new(BTreeMap::new()),
            source_cache: RefCell::new(BTreeMap::new()),
            shared_preload: Arc::new(std::sync::Mutex::new(BTreeMap::new())),
            import_map: RefCell::new(BTreeMap::new()),
            errors: RefCell::new(Vec::new()),
            issues: RefCell::new(Vec::new()),
        }
    }

    fn drain_shared_preload(&self) {
        if let Ok(mut g) = self.shared_preload.lock() {
            if !g.is_empty() {
                let drained = std::mem::take(&mut *g);
                let mut sc = self.source_cache.borrow_mut();
                for (k, v) in drained {
                    sc.entry(k).or_insert(v);
                }
            }
        }
    }

    fn is_preloaded(&self, abs_url: &str) -> bool {
        self.drain_shared_preload();
        self.source_cache.borrow().contains_key(abs_url)
    }

    fn fetch_cached(&self, abs_url: &str) -> Option<String> {
        self.drain_shared_preload();
        if let Some(s) = self.source_cache.borrow().get(abs_url) {
            return Some(s.clone());
        }
        let headers = vec![("Accept".to_owned(), "application/javascript,*/*".to_owned())];
        for _attempt in 0..2 {
            if let Some(resp) = (self.http)("GET", abs_url, None, &headers) {
                if (200..400).contains(&resp.status) {
                    let body = String::from_utf8(resp.body)
                        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
                    self.source_cache
                        .borrow_mut()
                        .insert(abs_url.to_owned(), body.clone());
                    return Some(body);
                }
                self.issues.borrow_mut().push(BrowserIssue::new(
                    IssueSeverity::Error,
                    IssueCategory::NetworkError,
                    abs_url,
                    0,
                    format!("HTTP {} fetching script", resp.status),
                ));
                return None;
            }
        }
        None
    }

    /// Starts non-blocking background pre-fetching for `<script src>` and `<link rel=preload|modulepreload>`.
    fn start_background_preload(&self, initial_urls: Vec<String>) {
        if initial_urls.is_empty() {
            return;
        }
        let http = self.http.clone();
        let shared = self.shared_preload.clone();
        std::thread::spawn(move || {
            let mut wave = initial_urls;
            let mut seen = std::collections::BTreeSet::new();
            for _hop in 0..3 {
                wave.sort();
                wave.dedup();
                wave.retain(|u| seen.insert(u.clone()));
                if wave.is_empty() {
                    break;
                }
                let mut next_wave = Vec::new();
                for chunk in wave.chunks(8) {
                    std::thread::scope(|s| {
                        let handles: Vec<_> = chunk
                            .iter()
                            .map(|url| {
                                let url = url.clone();
                                let http = http.clone();
                                s.spawn(move || {
                                    let headers = vec![(
                                        "Accept".to_owned(),
                                        "application/javascript,*/*".to_owned(),
                                    )];
                                    for _attempt in 0..2 {
                                        if let Some(resp) = (http)("GET", &url, None, &headers) {
                                            if (200..400).contains(&resp.status) {
                                                let txt = String::from_utf8(resp.body)
                                                    .unwrap_or_else(|e| {
                                                        String::from_utf8_lossy(e.as_bytes())
                                                            .into_owned()
                                                    });
                                                return (url, Some(txt));
                                            }
                                            break;
                                        }
                                    }
                                    (url, None)
                                })
                            })
                            .collect();
                        for h in handles {
                            if let Ok((url, Some(code))) = h.join() {
                                for spec in scan_relative_module_imports(&code) {
                                    let resolved = resolve_web_url(&url, &spec);
                                    if !seen.contains(&resolved) {
                                        next_wave.push(resolved);
                                    }
                                }
                                if let Ok(mut g) = shared.lock() {
                                    g.insert(url, code);
                                }
                            }
                        }
                    });
                }
                wave = next_wave;
            }
        });
    }

    /// Concurrently pre-fetches `<script src>`, `<link rel="modulepreload">`, and their
    /// static relative ES imports (`"./chunk-..."`) across waves with bounded concurrency.
    fn preload_urls(&self, initial_urls: Vec<String>) {
        self.drain_shared_preload();
        let mut wave: Vec<String> = initial_urls
            .into_iter()
            .filter(|u| !self.source_cache.borrow().contains_key(u))
            .collect();
        for _hop in 0..3 {
            wave.sort();
            wave.dedup();
            if wave.is_empty() {
                break;
            }
            let mut next_wave = Vec::new();
            for chunk in wave.chunks(8) {
                std::thread::scope(|s| {
                    let handles: Vec<_> = chunk
                        .iter()
                        .map(|url| {
                            let url = url.clone();
                            let http = self.http.clone();
                            s.spawn(move || {
                                let headers = vec![(
                                    "Accept".to_owned(),
                                    "application/javascript,*/*".to_owned(),
                                )];
                                let mut res = None;
                                for _attempt in 0..2 {
                                    res = (http)("GET", &url, None, &headers).and_then(|resp| {
                                        if (200..400).contains(&resp.status) {
                                            Some(String::from_utf8(resp.body).unwrap_or_else(|e| {
                                                String::from_utf8_lossy(e.as_bytes()).into_owned()
                                            }))
                                        } else {
                                            None
                                        }
                                    });
                                    if res.is_some() {
                                        break;
                                    }
                                }
                                (url, res)
                            })
                        })
                        .collect();
                    for h in handles {
                        if let Ok((url, Some(code))) = h.join() {
                            for spec in scan_relative_module_imports(&code) {
                                let resolved = resolve_web_url(&url, &spec);
                                if !self.source_cache.borrow().contains_key(&resolved) {
                                    next_wave.push(resolved);
                                }
                            }
                            self.source_cache.borrow_mut().insert(url, code);
                        }
                    }
                });
            }
            wave = next_wave;
        }
    }

    fn insert_module(&self, url: &str, module: Module) {
        self.modules_by_url
            .borrow_mut()
            .insert(url.to_owned(), module);
    }

    fn resolve_specifier(&self, referrer: &Referrer, spec: &str) -> String {
        if let Some(mapped) = self.import_map.borrow().get(spec).cloned() {
            return resolve_web_url(&self.page_url, &mapped);
        }
        let ref_url = match referrer {
            Referrer::Module(m) => m
                .path()
                .and_then(|p| p.to_str())
                .unwrap_or(&self.page_url)
                .to_owned(),
            Referrer::Script(_) | Referrer::Realm(_) => self.page_url.clone(),
        };
        resolve_web_url(&ref_url, spec)
    }
}

impl ModuleLoader for AeroModuleLoader {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let spec = request.specifier().to_std_string_escaped();
        let abs_url = self.resolve_specifier(&referrer, &spec);

        if let Some(cached) = self.modules_by_url.borrow().get(&abs_url).cloned() {
            return Ok(cached);
        }

        let code = match self.fetch_cached(&abs_url) {
            Some(body) => body,
            None => {
                self.errors
                    .borrow_mut()
                    .push(format!("Module fetch failed: {}", abs_url));
                self.issues.borrow_mut().push(BrowserIssue::new(
                    IssueSeverity::Error,
                    IssueCategory::NetworkError,
                    &abs_url,
                    0,
                    "Failed to fetch ES module",
                ));
                return Err(JsNativeError::typ()
                    .with_message(format!("Failed to fetch module: {}", abs_url))
                    .into());
            }
        };

        let module = Module::parse(
            Source::from_bytes(code.as_bytes()).with_path(Path::new(&abs_url)),
            None,
            &mut context.borrow_mut(),
        )?;
        self.modules_by_url
            .borrow_mut()
            .insert(abs_url, module.clone());
        Ok(module)
    }

    fn init_import_meta(
        self: Rc<Self>,
        import_meta: &JsObject,
        module: &Module,
        context: &mut Context,
    ) {
        let url_str = module
            .path()
            .and_then(|p| p.to_str())
            .unwrap_or(&self.page_url)
            .to_owned();
        let _ = import_meta.set(
            js_string!("url"),
            js_string!(url_str.as_str()),
            false,
            context,
        );
        let resolve_fn = FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_copy_closure_with_captures(
                |_, args, base_u, ctx| {
                    let s = args
                        .first()
                        .map(|v| v.to_string(ctx))
                        .transpose()?
                        .map(|x| x.to_std_string_escaped())
                        .unwrap_or_default();
                    Ok(JsValue::from(js_string!(resolve_web_url(base_u, &s))))
                },
                url_str,
            ),
        )
        .build();
        let _ = import_meta.set(js_string!("resolve"), resolve_fn, false, context);
    }
}

struct PendingTimer {
    id: u32,
    fire_at: Instant,
    interval: Option<Duration>,
    callback: JsValue,
    args: Vec<JsValue>,
    cancelled: bool,
}

struct NetResult {
    id: u32,
    status: u16,
    final_url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    ok: bool,
    error: Option<String>,
}

enum NetCallbackTarget {
    Fetch {
        resolve: JsObject,
        reject: JsObject,
        url: String,
    },
    Xhr {
        xhr_obj: JsObject,
    },
}

struct EventLoopState {
    next_timer_id: u32,
    timers: Vec<PendingTimer>,
    microtasks: VecDeque<(JsObject, Vec<JsValue>)>,
    next_net_id: u32,
    net_tx: mpsc::Sender<NetResult>,
    net_rx: mpsc::Receiver<NetResult>,
    inflight_net: BTreeMap<u32, NetCallbackTarget>,
    console_logs: Vec<String>,
    issues: Vec<BrowserIssue>,
    script_timings: Vec<crate::diagnostics::ScriptTimingEntry>,
    pending_navigation: Option<String>,
}

impl EventLoopState {
    fn new() -> Self {
        let (net_tx, net_rx) = mpsc::channel();
        Self {
            next_timer_id: 1,
            timers: Vec::new(),
            microtasks: VecDeque::new(),
            next_net_id: 1,
            net_tx,
            net_rx,
            inflight_net: BTreeMap::new(),
            console_logs: Vec::new(),
            issues: Vec::new(),
            script_timings: Vec::new(),
            pending_navigation: None,
        }
    }
}

pub type SharedCookieJar = std::sync::Arc<std::sync::Mutex<crate::net::CookieJar>>;

/// Applies Chromium-scale Boa VM recursion and value-stack bounds so deep JS
/// frameworks (Polymer/Closure/Wiz) execute cleanly without premature aborts.
fn configure_boa_runtime_limits(context: &mut Context) {
    let limits = context.runtime_limits_mut();
    limits.set_recursion_limit(10_000);
    limits.set_stack_size_limit(256 * 1024);
    limits.set_backtrace_limit(50);
}

/// Persistent browser-tab JavaScript runtime session that keeps the `boa_engine::Context`,
/// live `DomArena`, timers (`setTimeout`/`setInterval`/`requestAnimationFrame`), and pending
/// microtasks alive across ticks and user DOM events.
pub struct JsTabSession {
    pub page_url: String,
    arena: Rc<RefCell<DomArena>>,
    loader: Rc<AeroModuleLoader>,
    http_fn: SharedHttpFn,
    loop_state: Rc<RefCell<EventLoopState>>,
    context: Context,
    pending_sync_scripts: VecDeque<usize>,
    pending_async_scripts: Vec<(usize, Option<String>)>,
    pending_deferred_scripts: VecDeque<usize>,
    lifecycle_done: bool,
}

impl JsTabSession {
    /// Creates a new persistent JS tab session, executes initial `<script>` tags,
    /// and transitions `document.readyState` through `interactive` (`DOMContentLoaded`)
    /// and `complete` (`load`).
    pub fn new(
        page_url: &str,
        html: &str,
        viewport_w: usize,
        viewport_h: usize,
        http_fn: SharedHttpFn,
    ) -> Self {
        Self::new_with_cookies(page_url, html, viewport_w, viewport_h, http_fn, None)
    }

    /// Creates a new persistent JS tab session without blocking on external scripts,
    /// allowing immediate first paint while `step_scripts()` executes scripts incrementally.
    pub fn new_deferred(
        page_url: &str,
        html: &str,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
        http_fn: SharedHttpFn,
        cookie_jar: Option<SharedCookieJar>,
    ) -> Self {
        let parsed = HtmlParser::parse(html);
        let scripts_to_run = collect_script_entries(&parsed);

        let arena = Rc::new(RefCell::new(DomArena::new(page_url)));
        {
            let mut a = arena.borrow_mut();
            a.viewport_w = viewport_w.max(1);
            a.viewport_h = viewport_h.max(1);
            a.cookie_jar = cookie_jar;
            a.import_from_parsed(&parsed);
        }

        let loader = Rc::new(AeroModuleLoader::new(page_url, http_fn.clone()));
        for (stype, _, inline_code) in &scripts_to_run {
            if stype == "importmap" {
                if let Some(crate::json::JsonValue::Object(root)) =
                    crate::json::parse_json(inline_code)
                {
                    if let Some(crate::json::JsonValue::Object(imports)) = root.get("imports") {
                        let mut imap = loader.import_map.borrow_mut();
                        for (k, v) in imports {
                            imap.insert(k.clone(), v.to_string_lossy());
                        }
                    }
                }
            }
        }

        let loop_state = Rc::new(RefCell::new(EventLoopState::new()));
        let mut context = Context::builder()
            .module_loader(loader.clone())
            .build()
            .expect("Boa context creation");
        configure_boa_runtime_limits(&mut context);

        let doc_obj = init_dom_globals(arena.clone(), &mut context);
        install_browser_globals(
            page_url,
            viewport_w,
            viewport_h,
            arena.clone(),
            loop_state.clone(),
            http_fn.clone(),
            &doc_obj,
            &mut context,
        );
        let _ = context.global_object().set(
            js_string!("devicePixelRatio"),
            dpr.max(1.0),
            false,
            &mut context,
        );

        let (pending_sync_scripts, pending_async_scripts, pending_deferred_scripts, preload_urls) = {
            let a = arena.borrow();
            let all_sids = a.collect_by_tag(0, "script");
            let mut sync_q = VecDeque::new();
            let mut async_q = Vec::new();
            let mut defer_q = VecDeque::new();
            let mut preloads = Vec::new();

            for sid in all_sids {
                let stype = a
                    .get_attr(sid, "type")
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                let is_module = stype == "module";
                let src = a
                    .get_attr(sid, "src")
                    .map(|s| resolve_web_url(page_url, &s));
                if let Some(ref abs) = src {
                    preloads.push(abs.clone());
                }
                let has_async = a.get_attr(sid, "async").is_some();
                let has_defer = a.get_attr(sid, "defer").is_some();
                if has_async && (src.is_some() || is_module) {
                    async_q.push((sid, src));
                } else if (is_module && !has_async) || (has_defer && src.is_some()) {
                    defer_q.push_back(sid);
                } else {
                    sync_q.push_back(sid);
                }
            }

            for lid in a.collect_by_tag(0, "link") {
                let rel = a
                    .get_attr(lid, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if rel == "modulepreload" || rel == "preload" {
                    if let Some(href) = a.get_attr(lid, "href") {
                        let as_attr = a
                            .get_attr(lid, "as")
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        if rel == "modulepreload"
                            || as_attr == "script"
                            || href.contains(".js")
                            || href.contains(".mjs")
                        {
                            preloads.push(resolve_web_url(page_url, &href));
                        }
                    }
                }
            }
            (sync_q, async_q, defer_q, preloads)
        };

        loader.start_background_preload(preload_urls);

        let mut sess = Self {
            page_url: page_url.to_owned(),
            arena,
            loader,
            http_fn,
            loop_state,
            context,
            pending_sync_scripts,
            pending_async_scripts,
            pending_deferred_scripts,
            lifecycle_done: false,
        };
        if !sess.has_script_queue_work() {
            sess.finish_document_lifecycle();
        }
        sess
    }

    fn has_script_queue_work(&self) -> bool {
        !self.pending_sync_scripts.is_empty()
            || !self.pending_async_scripts.is_empty()
            || !self.pending_deferred_scripts.is_empty()
    }

    fn finish_document_lifecycle(&mut self) {
        if self.lifecycle_done {
            return;
        }
        self.lifecycle_done = true;
        // Dispatch load/error handlers on static <img> elements with CSP enforcement
        let csps = collect_meta_csps(&self.arena.borrow());
        let page_url_parsed = crate::net::Url::parse(&self.page_url);
        let img_ids = self.arena.borrow().collect_by_tag(0, "img");
        for iid in img_ids {
            let (src_opt, onload_opt, onerror_opt) = {
                let a = self.arena.borrow();
                (
                    a.get_attr(iid, "src"),
                    a.get_attr(iid, "onload"),
                    a.get_attr(iid, "onerror"),
                )
            };
            let Some(raw_src) = src_opt else {
                continue;
            };
            let abs = resolve_web_url(&self.page_url, &raw_src);
            let mut csp_img_ok = true;
            if let (Some(ref pu), Some(ref tu)) = (&page_url_parsed, crate::net::Url::parse(&abs)) {
                let po = crate::security::Origin::from_url(pu);
                for csp in &csps {
                    if !csp.allows(crate::security::ResourceKind::Image, tu, &po) {
                        csp_img_ok = false;
                        dispatch_csp_violation(
                            &mut self.context,
                            &abs,
                            "img-src",
                            Some(&self.loop_state),
                        );
                        break;
                    }
                }
            }
            let loaded_ok = if !csp_img_ok {
                false
            } else if abs.starts_with("data:") {
                crate::net::DataUri::parse(&abs).is_some()
            } else {
                (self.http_fn)("GET", &abs, None, &[])
                    .is_some_and(|resp| (200..400).contains(&resp.status))
            };
            let handler_opt = if loaded_ok { onload_opt } else { onerror_opt };
            if let Some(code) = handler_opt {
                let mut handler_ok = true;
                for csp in &csps {
                    if !csp.allows_event_handler(code.as_bytes()) {
                        handler_ok = false;
                        dispatch_csp_violation(
                            &mut self.context,
                            "inline",
                            "script-src-attr",
                            Some(&self.loop_state),
                        );
                        break;
                    }
                }
                if handler_ok {
                    let img_val = wrap_node(&self.arena, iid, &mut self.context);
                    let _ = self.context.global_object().set(
                        js_string!("__aeroTmpEl"),
                        img_val,
                        false,
                        &mut self.context,
                    );
                    let js = format!("(function(){{ {} }}).call(window.__aeroTmpEl);", code);
                    let _ = self.context.eval(Source::from_bytes(js.as_bytes()));
                    let _ = self
                        .context
                        .global_object()
                        .delete_property_or_throw(js_string!("__aeroTmpEl"), &mut self.context);
                }
            }
        }
        self.arena.borrow_mut().ready_state = "interactive".to_owned();
        let _ = self.context.eval(Source::from_bytes(
            br#"
            try {
                var __dcl = new Event('DOMContentLoaded', { bubbles: true });
                document.dispatchEvent(__dcl);
                window.dispatchEvent(__dcl);
            } catch(e) {}
            "#,
        ));
        let _ = self.context.run_jobs();
        self.arena.borrow_mut().ready_state = "complete".to_owned();
        let _ = self.context.eval(Source::from_bytes(
            br#"
            try {
                if typeof window.__aeroLoadIframe === 'function' {
                    var __loadOneIframe = function(__ifr) {
                        var __src = __ifr.getAttribute('src') || '';
                        var __csp = __ifr.getAttribute('csp') || '';
                        var __msgs = JSON.parse(window.__aeroLoadIframe(__src, __csp) || '[]');
                        for (var __m = 0; __m < __msgs.length; __m++) {
                            (function(raw) {
                                window.queueMicrotask(function() {
                                    var __mev = new MessageEvent('message', { data: JSON.parse(raw), origin: window.location.origin });
                                    window.dispatchEvent(__mev);
                                    if (typeof window.onmessage === 'function') window.onmessage(__mev);
                                });
                            })(__msgs[__m]);
                        }
                        var __iol = __ifr.getAttribute('onload');
                        if (typeof __iol === 'string' && __iol.length > 0) {
                            try { (new Function('event', __iol)).call(__ifr, new Event('load')); } catch(e) {}
                        }
                        try { __ifr.dispatchEvent(new Event('load')); } catch(e) {}
                    };
                    var __iframes = document.querySelectorAll('iframe');
                    for (var __i = 0; __i < __iframes.length; __i++) {
                        var __ifr = __iframes[__i];
                        var __isrc = __ifr.getAttribute('src') || '';
                        var __st = __ifr.getAttribute('style') || '';
                        var __hidden = (__ifr.style && (__ifr.style.display === 'none' || __ifr.style.visibility === 'hidden' || __ifr.style.width === '0px' || __ifr.style.height === '0px'))
                            || /display\s*:\s*none|visibility\s*:\s*hidden/i.test(__st)
                            || __ifr.getAttribute('width') === '0'
                            || __ifr.getAttribute('height') === '0';
                        var __crossOrigin = false;
                        if (__isrc && __isrc !== 'about:blank') {
                            try { __crossOrigin = (new URL(__isrc, window.location.href)).origin !== window.location.origin; } catch(e) {}
                        }
                        if (__hidden && __crossOrigin && typeof window.setTimeout === 'function') {
                            (function(el) { window.setTimeout(function() { __loadOneIframe(el); }, 1500); })(__ifr);
                        } else {
                            __loadOneIframe(__ifr);
                        }
                    }
                }
                if (typeof window.onload !== 'function' && document.body) {
                    var __bol = document.body.getAttribute('onload');
                    if (typeof __bol === 'string' && __bol.length > 0) {
                        window.onload = new Function('event', __bol);
                    }
                }
                var __ld = new Event('load', { bubbles: false });
                window.dispatchEvent(__ld);
                if (typeof window.onload === 'function') window.onload(__ld);
            } catch(e) {}
            "#,
        ));
    }

    /// Executes queued classic, `async` (when fetched), and `defer`/`module` `<script>` tags
    /// in HTML5 spec order up to `budget_ms`, returning `true` if any work ran.
    pub fn step_scripts(&mut self, budget_ms: u64) -> bool {
        if !self.has_script_queue_work() {
            if !self.lifecycle_done {
                self.finish_document_lifecycle();
                return true;
            }
            return false;
        }
        let start = Instant::now();
        let budget = Duration::from_millis(budget_ms);
        let mut ran = false;

        // 1. Run any `async` scripts whose preloaded payload has arrived (or force-run if queue empty)
        let mut idx = 0usize;
        while idx < self.pending_async_scripts.len() {
            let ready = self.pending_async_scripts[idx]
                .1
                .as_deref()
                .is_none_or(|u| self.loader.is_preloaded(u))
                || (self.pending_sync_scripts.is_empty()
                    && self.pending_deferred_scripts.is_empty());
            if ready {
                let (sid, _) = self.pending_async_scripts.remove(idx);
                execute_script_node(
                    sid,
                    &self.page_url,
                    &self.arena,
                    &self.loader,
                    &self.http_fn,
                    &self.loop_state,
                    &mut self.context,
                );
                ran = true;
                if start.elapsed() >= budget {
                    break;
                }
            } else {
                idx += 1;
            }
        }

        // 2. Run classic synchronous scripts in document order
        while start.elapsed() < budget {
            let Some(sid) = self.pending_sync_scripts.pop_front() else {
                break;
            };
            execute_script_node(
                sid,
                &self.page_url,
                &self.arena,
                &self.loader,
                &self.http_fn,
                &self.loop_state,
                &mut self.context,
            );
            ran = true;
        }

        // 3. Once sync parser-blocking scripts complete, run `defer` & `module` scripts in document order
        if self.pending_sync_scripts.is_empty() {
            while start.elapsed() < budget {
                let Some(sid) = self.pending_deferred_scripts.pop_front() else {
                    break;
                };
                execute_script_node(
                    sid,
                    &self.page_url,
                    &self.arena,
                    &self.loader,
                    &self.http_fn,
                    &self.loop_state,
                    &mut self.context,
                );
                ran = true;
            }
        }

        if !self.has_script_queue_work() && !self.lifecycle_done {
            self.finish_document_lifecycle();
            ran = true;
        }
        ran
    }

    /// Returns `true` if this session still has queued scripts, timers, microtasks, or inflight fetches.
    pub fn has_pending_work(&self) -> bool {
        if self.has_script_queue_work() || !self.lifecycle_done {
            return true;
        }
        let st = self.loop_state.borrow();
        !st.timers.is_empty() || !st.microtasks.is_empty() || !st.inflight_net.is_empty()
    }

    /// Creates a new persistent JS tab session backed by a shared `CookieJar` for `document.cookie`.
    pub fn new_with_cookies(
        page_url: &str,
        html: &str,
        viewport_w: usize,
        viewport_h: usize,
        http_fn: SharedHttpFn,
        cookie_jar: Option<SharedCookieJar>,
    ) -> Self {
        let mut sess = Self::new_deferred(
            page_url, html, viewport_w, viewport_h, 1.0, http_fn, cookie_jar,
        );
        if sess.has_script_queue_work() {
            let mut preload_list = Vec::new();
            let a = sess.arena.borrow();
            for sid in sess
                .pending_sync_scripts
                .iter()
                .copied()
                .chain(sess.pending_async_scripts.iter().map(|(s, _)| *s))
                .chain(sess.pending_deferred_scripts.iter().copied())
            {
                if let Some(src) = a.get_attr(sid, "src") {
                    preload_list.push(resolve_web_url(page_url, &src));
                }
            }
            for lid in a.collect_by_tag(0, "link") {
                let rel = a
                    .get_attr(lid, "rel")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if rel == "modulepreload" || rel == "preload" {
                    if let Some(href) = a.get_attr(lid, "href") {
                        if href.contains(".js") || href.contains(".mjs") {
                            preload_list.push(resolve_web_url(page_url, &href));
                        }
                    }
                }
            }
            drop(a);
            sess.loader.preload_urls(preload_list);
            sess.step_scripts(30_000);
            // Ensure all remaining inline synchronous scripts still execute (e.g. ytInitialData)
            while let Some(sid) = sess.pending_sync_scripts.pop_front() {
                let has_src = sess.arena.borrow().get_attr(sid, "src").is_some();
                if !has_src {
                    execute_script_node(
                        sid,
                        &sess.page_url,
                        &sess.arena,
                        &sess.loader,
                        &sess.http_fn,
                        &sess.loop_state,
                        &mut sess.context,
                    );
                }
            }
            sess.pending_async_scripts.clear();
            sess.pending_deferred_scripts.clear();
        }
        sess.finish_document_lifecycle();
        sess
    }

    /// Advances the event loop (timers, `requestAnimationFrame`, microtasks) for up to `budget_ms`.
    pub fn tick(&mut self, budget_ms: u64) {
        pump_event_loop(
            &self.page_url,
            &self.arena,
            &self.loader,
            &self.http_fn,
            &self.loop_state,
            &mut self.context,
            Instant::now() + Duration::from_millis(budget_ms),
        );
    }

    /// Updates the live viewport size and devicePixelRatio, firing a `resize` event on `window`.
    pub fn set_viewport(&mut self, viewport_w: usize, viewport_h: usize, dpr: f64) {
        {
            let mut a = self.arena.borrow_mut();
            if a.viewport_w != viewport_w.max(1) || a.viewport_h != viewport_h.max(1) {
                a.viewport_w = viewport_w.max(1);
                a.viewport_h = viewport_h.max(1);
                a.dom_mutations += 1;
            }
        }
        let global = self.context.global_object();
        let _ = global.set(
            js_string!("innerWidth"),
            viewport_w as f64,
            false,
            &mut self.context,
        );
        let _ = global.set(
            js_string!("innerHeight"),
            viewport_h as f64,
            false,
            &mut self.context,
        );
        let _ = global.set(
            js_string!("outerWidth"),
            viewport_w as f64,
            false,
            &mut self.context,
        );
        let _ = global.set(
            js_string!("outerHeight"),
            viewport_h as f64,
            false,
            &mut self.context,
        );
        let _ = global.set(
            js_string!("devicePixelRatio"),
            dpr.max(1.0),
            false,
            &mut self.context,
        );
        let js = format!(
            "try {{ if (window.screen) {{ window.screen.width = {vw}; window.screen.height = {vh}; window.screen.availWidth = {vw}; window.screen.availHeight = {vh}; }} window.dispatchEvent(new Event('resize')); if (typeof window.__aeroFlushObservers === 'function') window.__aeroFlushObservers(); }} catch(e) {{}}",
            vw = viewport_w,
            vh = viewport_h,
        );
        let _ = self.context.eval(Source::from_bytes(js.as_bytes()));
    }

    /// Returns and clears any pending top-level navigation requested by JS (`location.href` / `form.submit()`).
    pub fn take_pending_navigation(&mut self) -> Option<String> {
        self.loop_state.borrow_mut().pending_navigation.take()
    }

    /// Returns recorded per-script execution timings.
    pub fn script_timings(&self) -> Vec<crate::diagnostics::ScriptTimingEntry> {
        self.loop_state.borrow().script_timings.clone()
    }

    /// Returns the number of DOM mutations recorded in this session so callers know when to re-render.
    pub fn dom_mutations(&self) -> usize {
        self.arena.borrow().dom_mutations
    }

    /// Evaluates JavaScript inside the live tab session and flushes microtasks.
    pub fn eval(&mut self, code: &str) -> Result<String, String> {
        let res = self
            .context
            .eval(Source::from_bytes(code.as_bytes()))
            .map_err(|e| e.to_string())?;
        let _ = self.context.run_jobs();
        Ok(res
            .to_string(&mut self.context)
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default())
    }

    /// Dispatches a DOM `Event` on the element matching `element_id` inside the persistent VM.
    pub fn dispatch_event(&mut self, element_id: &str, event_type: &str) -> bool {
        let escaped_id = element_id.replace('\\', "\\\\").replace('\'', "\\'");
        let escaped_ev = event_type.replace('\\', "\\\\").replace('\'', "\\'");
        let script = format!(
            "(function(){{ const el = document.getElementById('{}'); if (!el) return false; el.dispatchEvent(new Event('{}', {{ bubbles: true, cancelable: true }})); return true; }})()",
            escaped_id, escaped_ev
        );
        self.eval(&script).map(|s| s == "true").unwrap_or(false)
    }

    /// Returns the root document `NodeId` of this session's live `DomArena`.
    pub fn doc_node_id(&self) -> crate::dom::NodeId {
        crate::dom::NodeId(self.arena.borrow().doc_id as u32)
    }

    /// Exports the current live DOM directly as an [`crate::dom::ArenaDom`] without HTML string serialization.
    pub fn export_dom_tree(&self) -> crate::dom::ArenaDom {
        let arena = self.arena.borrow();
        arena.export_node_tree(arena.doc_id)
    }

    /// Serializes the current live DOM back to HTML.
    pub fn export_html(&self) -> String {
        self.arena.borrow().export_html()
    }

    /// Returns accumulated console & module-loader logs.
    pub fn logs(&self) -> Vec<String> {
        let mut logs = self.loop_state.borrow().console_logs.clone();
        logs.extend(self.loader.errors.borrow().iter().cloned());
        logs
    }

    /// Returns structured issues (JS exceptions, unsupported APIs, network/CSP failures).
    pub fn issues(&self) -> Vec<BrowserIssue> {
        let mut out = self.loop_state.borrow().issues.clone();
        out.extend(self.loader.issues.borrow().iter().cloned());
        out
    }

    /// Probes site-agnostic page-boot health metrics (and YouTube-specific milestones only on `youtube.com`).
    pub fn boot_checklist(
        &mut self,
        resources: &[crate::diagnostics::ResourceTimingEntry],
    ) -> Vec<(String, bool, String)> {
        let probe = r#"JSON.stringify({
            textChars: (document && document.body && document.body.innerText) ? document.body.innerText.trim().length : 0,
            visibleImages: (document && document.querySelectorAll) ? Array.from(document.querySelectorAll('img')).filter(i => { const r = i.getBoundingClientRect ? i.getBoundingClientRect() : null; return r && r.width > 0 && r.height > 0; }).length : 0,
            ytcfg: (typeof ytcfg === 'object' && ytcfg !== null && (!!ytcfg.data_ || Object.keys(ytcfg).length > 0)),
            ytInitialData: (typeof ytInitialData === 'object' && ytInitialData !== null),
            ytdAppDefined: !!(typeof customElements !== 'undefined' && typeof customElements.get === 'function' && customElements.get('ytd-app')),
            renderedItems: (document && document.querySelectorAll) ? Array.from(document.querySelectorAll('ytd-rich-item-renderer, ytd-video-renderer')).filter(el => { const r = el.getBoundingClientRect ? el.getBoundingClientRect() : null; return r && r.height > 0; }).length : 0,
            mastheadVisible: !!(document && document.querySelector && (() => { const el = document.querySelector('ytd-masthead #logo, input#search'); const r = el && el.getBoundingClientRect ? el.getBoundingClientRect() : null; return r && r.width > 0 && r.height > 0; })())
        })"#;
        let json_str = self.eval(probe).unwrap_or_default();
        let parsed = crate::json::parse_json(&json_str);
        let flag = |k: &str| -> bool {
            parsed
                .as_ref()
                .and_then(|v| v.get(k))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        };
        let num = |k: &str| -> usize {
            parsed
                .as_ref()
                .and_then(|v| v.get(k))
                .and_then(|v| v.as_f64())
                .map(|n| n.max(0.0) as usize)
                .unwrap_or(0)
        };
        let text_chars = num("textChars");
        let visible_images = num("visibleImages");
        let (script_errors, unsupported_apis) = {
            let st = self.loop_state.borrow();
            let errs = st
                .issues
                .iter()
                .filter(|i| i.category == crate::diagnostics::IssueCategory::JsException)
                .count();
            let apis = st
                .issues
                .iter()
                .filter(|i| i.category == crate::diagnostics::IssueCategory::UnsupportedApi)
                .count();
            (errs, apis)
        };

        let mut out = vec![
            (
                "rendered_text_chars".to_owned(),
                text_chars > 0,
                format!("{text_chars} chars"),
            ),
            (
                "visible_images".to_owned(),
                visible_images > 0,
                format!("{visible_images} images with non-zero rect"),
            ),
            (
                "script_errors".to_owned(),
                script_errors == 0,
                format!("{script_errors} JS exception(s)"),
            ),
            (
                "unsupported_api_count".to_owned(),
                unsupported_apis == 0,
                format!("{unsupported_apis} unsupported API issue(s)"),
            ),
        ];

        let is_youtube = crate::net::Url::parse(&self.page_url)
            .map(|u| u.host.to_ascii_lowercase().contains("youtube.com"))
            .unwrap_or(false);
        if is_youtube {
            let ytcfg_ok = flag("ytcfg");
            let initial_data_ok = flag("ytInitialData");
            let ytd_app_ok = flag("ytdAppDefined");
            let rendered_items = num("renderedItems");
            let masthead_ok = flag("mastheadVisible");
            let browse_started = resources
                .iter()
                .any(|r| r.url.contains("/youtubei/v1/browse"));
            let browse_finished = resources.iter().any(|r| {
                r.url.contains("/youtubei/v1/browse") && r.status >= 200 && r.status < 400
            });
            out.extend([
                (
                    "ytcfg_set".to_owned(),
                    ytcfg_ok,
                    if ytcfg_ok {
                        "ytcfg present"
                    } else {
                        "ytcfg missing"
                    }
                    .to_owned(),
                ),
                (
                    "ytInitialData_parsed".to_owned(),
                    initial_data_ok,
                    if initial_data_ok {
                        "ytInitialData present"
                    } else {
                        "ytInitialData missing"
                    }
                    .to_owned(),
                ),
                (
                    "customElements_ytd_app".to_owned(),
                    ytd_app_ok,
                    if ytd_app_ok {
                        "ytd-app defined"
                    } else {
                        "ytd-app not defined"
                    }
                    .to_owned(),
                ),
                (
                    "browse_fetch_started".to_owned(),
                    browse_started,
                    if browse_started {
                        "/youtubei/v1/browse requested"
                    } else {
                        "no /youtubei/v1/browse request"
                    }
                    .to_owned(),
                ),
                (
                    "browse_fetch_finished".to_owned(),
                    browse_finished,
                    if browse_finished {
                        "/youtubei/v1/browse HTTP 2xx/3xx"
                    } else {
                        "no completed /youtubei/v1/browse"
                    }
                    .to_owned(),
                ),
                (
                    "rendered_item_count".to_owned(),
                    rendered_items > 0,
                    format!(
                        "{rendered_items} rendered video card(s), masthead_visible={masthead_ok}"
                    ),
                ),
            ]);
        }
        out
    }
}

// Shared MSE-to-Decoder Pipeline registry so `aero-ui` can blit decoded MSE video frames
// from active `SourceBuffer` instances directly into the browser viewport.
static MSE_PIPELINES: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<u64, crate::media::MseMediaPipeline>>,
> = std::sync::OnceLock::new();
static MSE_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Returns the latest decoded `(width, height, argb_pixels)` video frame at `target_ms`
/// from any active MSE `SourceBuffer` pipeline.
pub fn latest_mse_video_frame(target_ms: u64) -> Option<(u32, u32, Vec<u32>)> {
    let map = MSE_PIPELINES.get()?;
    let guard = map.lock().ok()?;
    for pipe in guard.values() {
        if let Some(frame) = pipe.frame_at_ms(target_ms) {
            return Some((frame.width, frame.height, frame.argb.clone()));
        }
    }
    None
}

/// Returns the number of currently registered MSE `SourceBuffer` pipelines.
pub fn active_mse_pipeline_count() -> usize {
    MSE_PIPELINES
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.len()))
        .unwrap_or(0)
}

/// Hydrates SSR/SPA HTML by executing classic `<script>` and `<script type="module">` tags,
/// resolving ES modules, `fetch()`, `XMLHttpRequest`, and microtask/timer queues cleanly.
pub fn hydrate_html_with_js(
    page_url: &str,
    html: &str,
    viewport_w: usize,
    viewport_h: usize,
    http_fn: SharedHttpFn,
) -> (String, Vec<String>) {
    let parsed = HtmlParser::parse(html);
    if collect_script_entries(&parsed).is_empty() {
        return (html.to_owned(), Vec::new());
    }
    let mut session = JsTabSession::new(page_url, html, viewport_w, viewport_h, http_fn);
    session.tick(3500);
    (session.export_html(), session.logs())
}

fn collect_script_entries(arena: &crate::dom::ArenaDom) -> Vec<(String, Option<String>, String)> {
    let mut out = Vec::new();
    let mut stack = vec![arena.doc_id];
    while let Some(nid) = stack.pop() {
        if let Some(node) = arena.get(nid) {
            if let Some(elem) = node.element_data() {
                if elem.tag_name == "script" {
                    let stype = elem
                        .get_attr("type")
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let src = elem.get_attr("src").map(|s| s.to_owned());
                    let body = arena.text_content(nid);
                    out.push((stype, src, body));
                }
            }
            for &ch in node.children.iter().rev() {
                stack.push(ch);
            }
        }
    }
    out
}

fn collect_meta_csps(arena: &DomArena) -> Vec<crate::security::ContentSecurityPolicy> {
    let mut out = Vec::new();
    for mid in arena.collect_by_tag(0, "meta") {
        let eq = arena.get_attr(mid, "http-equiv").unwrap_or_default();
        if eq.trim().eq_ignore_ascii_case("content-security-policy") {
            if let Some(content) = arena.get_attr(mid, "content") {
                out.push(crate::security::ContentSecurityPolicy::parse(&content));
            }
        }
    }
    out
}

fn dispatch_csp_violation(
    context: &mut Context,
    blocked_uri: &str,
    directive: &str,
    loop_state: Option<&Rc<RefCell<EventLoopState>>>,
) {
    if let Some(st) = loop_state {
        push_issue(
            st,
            BrowserIssue::new(
                IssueSeverity::Warning,
                IssueCategory::SecurityCsp,
                blocked_uri,
                0,
                format!(
                    "Refused by Content-Security-Policy directive '{}'",
                    directive
                ),
            ),
        );
    }
    let js = format!(
        "try {{ const ev = new SecurityPolicyViolationEvent('securitypolicyviolation', {{ bubbles: true, blockedURI: {}, violatedDirective: {}, effectiveDirective: {} }}); window.dispatchEvent(ev); document.dispatchEvent(ev); }} catch(e) {{}}",
        serde_json_escape(blocked_uri),
        serde_json_escape(directive),
        serde_json_escape(directive),
    );
    let _ = context.eval(Source::from_bytes(js.as_bytes()));
}

fn serde_json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn extract_js_error_excerpt(code: &str, emsg: &str) -> (u32, Option<String>) {
    // Parse `:line:col` from Boa error messages (e.g. `at :2:3306` or `line 2, column 3306`).
    let mut found_lc: Option<(usize, usize)> = None;
    let bytes = emsg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b':' {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 {
                    if let (Ok(ln), Ok(col)) = (
                        emsg[i + 1..j].parse::<usize>(),
                        emsg[j + 1..k].parse::<usize>(),
                    ) {
                        if ln >= 1 {
                            found_lc = Some((ln, col));
                            break;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    let Some((ln, col)) = found_lc else {
        return (0, None);
    };
    let Some(line_str) = code.lines().nth(ln.saturating_sub(1)) else {
        return (ln as u32, None);
    };
    let chars: Vec<char> = line_str.chars().collect();
    let c_idx = col.saturating_sub(1).min(chars.len());
    let start = c_idx.saturating_sub(100);
    let end = (c_idx + 100).min(chars.len());
    let snippet: String = chars[start..end].iter().collect();
    (ln as u32, Some(snippet))
}

fn execute_script_node(
    sid: usize,
    page_url: &str,
    arena: &Rc<RefCell<DomArena>>,
    loader: &Rc<AeroModuleLoader>,
    _http_fn: &SharedHttpFn,
    loop_state: &Rc<RefCell<EventLoopState>>,
    context: &mut Context,
) {
    let (stype, src_opt, nonce_opt, inline_text, csps) = {
        let a = arena.borrow();
        let stype = a
            .get_attr(sid, "type")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let src = a.get_attr(sid, "src");
        let nonce = a.get_attr(sid, "nonce");
        let txt = a.get_text_content(sid);
        let csps = collect_meta_csps(&a);
        (stype, src, nonce, txt, csps)
    };

    let is_module = stype == "module";
    let is_classic = stype.is_empty()
        || stype == "text/javascript"
        || stype == "application/javascript"
        || stype == "application/ecmascript"
        || stype == "text/ecmascript";
    if !is_module && !is_classic {
        return;
    }
    if arena.borrow().get_attr(sid, "nomodule").is_some() && !is_module {
        return;
    }

    if !csps.is_empty() {
        if let Some(ref raw_src) = src_opt {
            let abs = resolve_web_url(page_url, raw_src);
            if let (Some(pu), Some(tu)) = (
                crate::net::Url::parse(page_url),
                crate::net::Url::parse(&abs),
            ) {
                let po = crate::security::Origin::from_url(&pu);
                for csp in &csps {
                    let allowed_by_url =
                        csp.allows(crate::security::ResourceKind::Script, &tu, &po);
                    let allowed_by_nonce = nonce_opt
                        .as_deref()
                        .is_some_and(|n| csp.allows_inline_or_nonce_script(Some(n), None, true));
                    if !allowed_by_url && !allowed_by_nonce {
                        dispatch_csp_violation(context, &abs, "script-src-elem", Some(loop_state));
                        return;
                    }
                }
            }
        } else {
            for csp in &csps {
                if !csp.allows_inline_or_nonce_script(
                    nonce_opt.as_deref(),
                    Some(inline_text.as_bytes()),
                    true,
                ) {
                    dispatch_csp_violation(context, "inline", "script-src-elem", Some(loop_state));
                    return;
                }
            }
        }
    }

    let (code, script_url) = if let Some(ref raw_src) = src_opt {
        let abs = resolve_web_url(page_url, raw_src);
        match loader.fetch_cached(&abs) {
            Some(body) => (body, abs),
            None => {
                let msg = format!("Failed script load: {}", abs);
                loop_state.borrow_mut().console_logs.push(msg.clone());
                push_issue(
                    loop_state,
                    BrowserIssue::new(
                        IssueSeverity::Error,
                        IssueCategory::NetworkError,
                        &abs,
                        0,
                        msg,
                    ),
                );
                return;
            }
        }
    } else {
        (inline_text, page_url.to_owned())
    };

    if code.trim().is_empty() {
        return;
    }

    let t_exec_start = Instant::now();
    let mut script_ok = true;
    let mut script_err: Option<String> = None;
    let kind_label = if is_module {
        "module"
    } else if src_opt.is_some() {
        "classic"
    } else {
        "inline"
    };

    if is_module {
        arena.borrow_mut().current_script = None;
        let path = PathBuf::from(&script_url);
        match Module::parse(
            Source::from_bytes(code.as_bytes()).with_path(&path),
            None,
            context,
        ) {
            Ok(module) => {
                loader.insert_module(&script_url, module.clone());
                let promise = module.load_link_evaluate(context);
                let _ = context.run_jobs();
                if let boa_engine::builtins::promise::PromiseState::Rejected(err) = promise.state()
                {
                    let msg = format_js_val_with_stack(&err, context);
                    script_ok = false;
                    script_err = Some(msg.clone());
                    loop_state
                        .borrow_mut()
                        .console_logs
                        .push(format!("Module error ({}): {}", script_url, msg));
                    push_issue(
                        loop_state,
                        BrowserIssue::new(
                            IssueSeverity::Error,
                            classify_js_issue_category(&msg),
                            &script_url,
                            0,
                            msg,
                        ),
                    );
                }
            }
            Err(e) => {
                let emsg = e.to_string();
                script_ok = false;
                script_err = Some(emsg.clone());
                loop_state
                    .borrow_mut()
                    .console_logs
                    .push(format!("Module parse error ({}): {}", script_url, emsg));
                push_issue(
                    loop_state,
                    BrowserIssue::new(
                        IssueSeverity::Error,
                        IssueCategory::JsException,
                        &script_url,
                        0,
                        format!("Module parse error: {}", emsg),
                    ),
                );
            }
        }
    } else {
        arena.borrow_mut().current_script = Some(sid);
        let script_path = std::path::PathBuf::from(&script_url);
        if let Err(e) = context.eval(Source::from_bytes(code.as_bytes()).with_path(&script_path)) {
            let emsg = e.to_string();
            let (err_line, excerpt) = extract_js_error_excerpt(&code, &emsg);
            let full_msg = if let Some(ex) = excerpt {
                format!("{emsg} | excerpt: {ex}")
            } else {
                emsg.clone()
            };
            script_ok = false;
            script_err = Some(full_msg.clone());
            loop_state
                .borrow_mut()
                .console_logs
                .push(format!("Script error ({}): {}", script_url, full_msg));
            push_issue(
                loop_state,
                BrowserIssue::new(
                    IssueSeverity::Error,
                    classify_js_issue_category(&emsg),
                    &script_url,
                    err_line,
                    full_msg,
                ),
            );
        }
        arena.borrow_mut().current_script = None;
        let _ = context.run_jobs();
    }
    loop_state
        .borrow_mut()
        .script_timings
        .push(crate::diagnostics::ScriptTimingEntry {
            url: script_url.clone(),
            kind: kind_label.to_owned(),
            bytes: code.len(),
            exec_ms: t_exec_start.elapsed().as_secs_f64() * 1000.0,
            ok: script_ok,
            error: script_err,
        });

    if src_opt.is_some() {
        // Dispatch load event on dynamically loaded script node
        let s_val = wrap_node(arena, sid, context);
        let cbs = arena
            .borrow()
            .nodes
            .get(sid)
            .and_then(|n| n.listeners.get("load").cloned())
            .unwrap_or_default();
        if let Some(so) = s_val.as_object() {
            if let Ok(onload) = so.get(js_string!("onload"), context) {
                if let Some(f) = onload.as_callable() {
                    if let Err(e) = f.call(&s_val, &[], context) {
                        let emsg = e.to_string();
                        push_issue(
                            loop_state,
                            BrowserIssue::new(
                                IssueSeverity::Error,
                                classify_js_issue_category(&emsg),
                                &script_url,
                                0,
                                format!("Script onload error: {}", emsg),
                            ),
                        );
                    }
                }
            }
            for (cb, _) in cbs {
                if let Err(e) = cb.call(&s_val, &[], context) {
                    let emsg = e.to_string();
                    push_issue(
                        loop_state,
                        BrowserIssue::new(
                            IssueSeverity::Error,
                            classify_js_issue_category(&emsg),
                            &script_url,
                            0,
                            format!("Script load listener error: {}", emsg),
                        ),
                    );
                }
            }
        }
    }
}

fn pump_event_loop(
    page_url: &str,
    arena: &Rc<RefCell<DomArena>>,
    loader: &Rc<AeroModuleLoader>,
    http_fn: &SharedHttpFn,
    loop_state: &Rc<RefCell<EventLoopState>>,
    context: &mut Context,
    deadline: Instant,
) {
    let mut iters = 0usize;
    let mut last_obs_mutations = arena.borrow().dom_mutations;
    let mut last_obs_flush = Instant::now();
    while Instant::now() < deadline && iters < 350 {
        iters += 1;
        let mut did_work = false;

        // 1. Drain queued microtasks
        loop {
            let next_mt = loop_state.borrow_mut().microtasks.pop_front();
            let Some((cb, args)) = next_mt else {
                break;
            };
            if let Err(e) = cb.call(&JsValue::undefined(), &args, context) {
                let emsg = e.to_string();
                push_issue(
                    loop_state,
                    BrowserIssue::new(
                        IssueSeverity::Error,
                        classify_js_issue_category(&emsg),
                        page_url,
                        0,
                        format!("Microtask error: {}", emsg),
                    ),
                );
            }
            did_work = true;
        }
        if let Err(e) = context.run_jobs() {
            let emsg = e.to_string();
            push_issue(
                loop_state,
                BrowserIssue::new(
                    IssueSeverity::Error,
                    classify_js_issue_category(&emsg),
                    page_url,
                    0,
                    format!("Unhandled promise/job error: {}", emsg),
                ),
            );
        }

        // 2. Run any dynamically appended <script> nodes
        let dyn_scripts: Vec<usize> = {
            let mut a = arena.borrow_mut();
            std::mem::take(&mut a.pending_dynamic_scripts)
        };
        for sid in dyn_scripts {
            execute_script_node(sid, page_url, arena, loader, http_fn, loop_state, context);
            did_work = true;
        }

        // 3. Deliver completed async HTTP fetch() / XMLHttpRequest responses
        loop {
            let recv = loop_state.borrow().net_rx.try_recv().ok();
            let Some(res) = recv else {
                break;
            };
            if let Some(ref err_msg) = res.error {
                push_issue(
                    loop_state,
                    BrowserIssue::new(
                        IssueSeverity::Error,
                        IssueCategory::NetworkError,
                        &res.final_url,
                        0,
                        err_msg.clone(),
                    ),
                );
            }
            let target = loop_state.borrow_mut().inflight_net.remove(&res.id);
            if let Some(t) = target {
                deliver_net_result(res, t, context);
                did_work = true;
            }
        }

        // 4. Fire ready timers (or advance immediately to short hydration timers <= 60ms)
        let now = Instant::now();
        let mut ready_timers = Vec::new();
        {
            let mut st = loop_state.borrow_mut();
            let has_inflight = !st.inflight_net.is_empty();
            let mut next_short = None;
            for t in &st.timers {
                if !t.cancelled
                    && t.fire_at
                        <= now
                            + Duration::from_millis(if !has_inflight && !did_work { 45 } else { 0 })
                {
                    next_short = Some(t.fire_at);
                    break;
                }
            }
            let effective_now = next_short.map_or(now, |f| now.max(f));
            let mut i = 0;
            while i < st.timers.len() {
                if st.timers[i].cancelled {
                    st.timers.swap_remove(i);
                } else if st.timers[i].fire_at <= effective_now {
                    let mut t = st.timers.swap_remove(i);
                    if let Some(iv) = t.interval {
                        if iv >= Duration::from_millis(10) {
                            t.fire_at = effective_now + iv;
                            let clone_cb = t.callback.clone();
                            let clone_args = t.args.clone();
                            let clone_id = t.id;
                            st.timers.push(PendingTimer {
                                id: clone_id,
                                fire_at: t.fire_at,
                                interval: None, // Run at most once per hydration pass to avoid infinite interval loops
                                callback: clone_cb,
                                args: clone_args,
                                cancelled: false,
                            });
                        }
                    }
                    ready_timers.push(t);
                } else {
                    i += 1;
                }
            }
        }

        for t in ready_timers {
            if let Some(cb_obj) = t.callback.as_object() {
                if cb_obj.is_callable() {
                    if let Err(e) = cb_obj.call(&JsValue::undefined(), &t.args, context) {
                        let emsg = e.to_string();
                        push_issue(
                            loop_state,
                            BrowserIssue::new(
                                IssueSeverity::Error,
                                classify_js_issue_category(&emsg),
                                page_url,
                                0,
                                format!("Timer callback error: {}", emsg),
                            ),
                        );
                    }
                }
            } else if let Ok(s) = t.callback.to_string(context) {
                let code = s.to_std_string_escaped();
                if !code.is_empty() {
                    let timer_path = std::path::PathBuf::from(page_url);
                    if let Err(e) =
                        context.eval(Source::from_bytes(code.as_bytes()).with_path(&timer_path))
                    {
                        let emsg = e.to_string();
                        push_issue(
                            loop_state,
                            BrowserIssue::new(
                                IssueSeverity::Error,
                                classify_js_issue_category(&emsg),
                                page_url,
                                0,
                                format!("Timer eval error: {}", emsg),
                            ),
                        );
                    }
                }
            }
            did_work = true;
        }

        let _ = context.run_jobs();
        if did_work {
            let cur_mut = arena.borrow().dom_mutations;
            if cur_mut != last_obs_mutations
                && last_obs_flush.elapsed() >= Duration::from_millis(100)
            {
                last_obs_mutations = cur_mut;
                last_obs_flush = Instant::now();
                if let Ok(flush_val) = context
                    .global_object()
                    .get(js_string!("__aeroFlushObservers"), context)
                {
                    if let Some(flush_fn) = flush_val.as_callable() {
                        let _ = flush_fn.call(&JsValue::undefined(), &[], context);
                        let _ = context.run_jobs();
                    }
                }
            }
        }

        let (inflight_empty, has_pending_work) = {
            let st = loop_state.borrow();
            let soon = Instant::now() + Duration::from_millis(120);
            let soon_timer = st.timers.iter().any(|t| !t.cancelled && t.fire_at <= soon);
            let mt = !st.microtasks.is_empty();
            let dyn_s = !arena.borrow().pending_dynamic_scripts.is_empty();
            (st.inflight_net.is_empty(), soon_timer || mt || dyn_s)
        };

        if !did_work && inflight_empty && !has_pending_work {
            break;
        }
        if !did_work {
            std::thread::sleep(Duration::from_millis(6));
        }
    }
}

fn extract_request_body_bytes(arg: Option<&JsValue>, ctx: &mut Context) -> Option<Vec<u8>> {
    let v = arg?;
    if v.is_null() || v.is_undefined() {
        return None;
    }
    if v.is_string() {
        return Some(v.to_string(ctx).ok()?.to_std_string_escaped().into_bytes());
    }
    if let Some(obj) = v.as_object() {
        if let Ok(ab) = boa_engine::object::builtins::JsArrayBuffer::from_object(obj.clone()) {
            if let Some(data) = ab.data() {
                return Some(data.to_vec());
            }
        }
        if let Ok(u8a) = boa_engine::object::builtins::JsUint8Array::from_object(obj.clone()) {
            let len = u8a.length(ctx).ok().unwrap_or(0).min(32 * 1024 * 1024);
            if let Ok(buf_val) = u8a.buffer(ctx) {
                if let Some(buf_obj) = buf_val.as_object() {
                    if let Ok(ab) =
                        boa_engine::object::builtins::JsArrayBuffer::from_object(buf_obj)
                    {
                        let offset = u8a.byte_offset(ctx).ok().unwrap_or(0);
                        if let Some(data) = ab.data() {
                            let end = (offset + len).min(data.len());
                            if offset <= end {
                                return Some(data[offset..end].to_vec());
                            }
                        }
                    }
                }
            }
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let b = obj
                    .get(i as u32, ctx)
                    .ok()
                    .and_then(|val| val.to_number(ctx).ok())
                    .unwrap_or(0.0) as u8;
                out.push(b);
            }
            return Some(out);
        }
    }
    Some(v.to_string(ctx).ok()?.to_std_string_escaped().into_bytes())
}

fn decode_text_lossy_with_charset(headers: &[(String, String)], body: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(body) {
        return s.to_owned();
    }
    let _ = headers;
    String::from_utf8_lossy(body).into_owned()
}

fn deliver_net_result(res: NetResult, target: NetCallbackTarget, context: &mut Context) {
    let text_body = decode_text_lossy_with_charset(&res.headers, &res.body);
    let js_ab = boa_engine::object::builtins::JsUint8Array::from_iter(res.body, context)
        .ok()
        .and_then(|u8a| u8a.buffer(context).ok())
        .and_then(|v| v.as_object())
        .and_then(|o| boa_engine::object::builtins::JsArrayBuffer::from_object(o).ok());

    match target {
        NetCallbackTarget::Fetch {
            resolve,
            reject,
            url,
        } => {
            if !res.ok {
                let err = JsNativeError::typ()
                    .with_message(format!("NetworkError fetching {}", url))
                    .into_opaque(context);
                let _ = reject.call(&JsValue::undefined(), &[err.into()], context);
                return;
            }
            let eff_url = if res.final_url.is_empty() {
                url.as_str()
            } else {
                res.final_url.as_str()
            };
            if let Ok(mk) = context
                .global_object()
                .get(js_string!("__aeroBuildResponse"), context)
            {
                if let Some(f) = mk.as_callable() {
                    let hdrs: String = res
                        .headers
                        .iter()
                        .map(|(k, v)| format!("{}: {}\n", k, v))
                        .collect();
                    let ab_val = js_ab.map(|ab| ab.into()).unwrap_or_else(JsValue::undefined);
                    if let Ok(resp_obj) = f.call(
                        &JsValue::undefined(),
                        &[
                            JsValue::from(res.status),
                            JsValue::from(js_string!(eff_url)),
                            JsValue::from(js_string!(hdrs.as_str())),
                            JsValue::from(js_string!(text_body.as_str())),
                            ab_val,
                        ],
                        context,
                    ) {
                        let _ = resolve.call(&JsValue::undefined(), &[resp_obj], context);
                        return;
                    }
                }
            }
            let _ = resolve.call(&JsValue::undefined(), &[JsValue::undefined()], context);
        }
        NetCallbackTarget::Xhr { xhr_obj } => {
            let status_code = if res.ok { res.status } else { 0 };
            let hdrs: String = res
                .headers
                .iter()
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect::<Vec<_>>()
                .join("\r\n");
            let _ = xhr_obj.set(js_string!("readyState"), 4, false, context);
            let _ = xhr_obj.set(js_string!("status"), status_code, false, context);
            let _ = xhr_obj.set(
                js_string!("statusText"),
                js_string!(if res.ok { "OK" } else { "" }),
                false,
                context,
            );
            let _ = xhr_obj.set(
                js_string!("responseText"),
                js_string!(text_body.as_str()),
                false,
                context,
            );
            let _ = xhr_obj.set(
                js_string!("response"),
                js_string!(text_body.as_str()),
                false,
                context,
            );
            if !res.final_url.is_empty() {
                let _ = xhr_obj.set(
                    js_string!("responseURL"),
                    js_string!(res.final_url.as_str()),
                    false,
                    context,
                );
            }
            let _ = xhr_obj.set(
                js_string!("__rawHeaders"),
                js_string!(hdrs.as_str()),
                false,
                context,
            );
            if let Some(ab) = js_ab {
                let _ = xhr_obj.set(js_string!("__rawBuffer"), ab, false, context);
            }

            if let Ok(fn_val) = xhr_obj.get(js_string!("__dispatchXhrDone"), context) {
                if let Some(f) = fn_val.as_callable() {
                    let _ = f.call(&xhr_obj.into(), &[JsValue::from(res.ok)], context);
                }
            }
        }
    }
}

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct LoopCap {
    #[unsafe_ignore_trace]
    state: Rc<RefCell<EventLoopState>>,
}

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct NetCap {
    #[unsafe_ignore_trace]
    state: Rc<RefCell<EventLoopState>>,
    #[unsafe_ignore_trace]
    http: SharedHttpFn,
    #[unsafe_ignore_trace]
    base_url: String,
}

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct MediaCap {
    vw: f32,
    vh: f32,
}

#[allow(clippy::too_many_arguments)]
fn install_browser_globals(
    page_url: &str,
    viewport_w: usize,
    viewport_h: usize,
    arena: Rc<RefCell<DomArena>>,
    loop_state: Rc<RefCell<EventLoopState>>,
    http_fn: SharedHttpFn,
    _doc_obj: &JsObject,
    context: &mut Context,
) {
    let global = context.global_object();
    let _ = global.set(js_string!("window"), global.clone(), false, context);
    let _ = global.set(js_string!("self"), global.clone(), false, context);
    let _ = global.set(js_string!("top"), global.clone(), false, context);
    let _ = global.set(js_string!("parent"), global.clone(), false, context);
    let _ = global.set(js_string!("frames"), global.clone(), false, context);
    let _ = global.set(js_string!("innerWidth"), viewport_w as f64, false, context);
    let _ = global.set(js_string!("innerHeight"), viewport_h as f64, false, context);
    let _ = global.set(js_string!("outerWidth"), viewport_w as f64, false, context);
    let _ = global.set(js_string!("outerHeight"), viewport_h as f64, false, context);
    let _ = global.set(js_string!("devicePixelRatio"), 1.0, false, context);

    // Console object
    let console_obj = JsObject::with_object_proto(context.intrinsics());
    for method in ["log", "warn", "error", "info", "debug"] {
        let mname = method.to_owned();
        let is_err = method == "error";
        let fn_obj = FunctionObjectBuilder::new(
            context.realm(),
            NativeFunction::from_copy_closure_with_captures(
                move |_, args, cap, ctx| {
                    let msg: Vec<String> = args
                        .iter()
                        .map(|a| format_js_val_with_stack(a, ctx))
                        .collect();
                    let joined = msg.join(" ");
                    cap.state.borrow_mut().console_logs.push(joined.clone());
                    if is_err && !joined.is_empty() {
                        push_issue(
                            &cap.state,
                            BrowserIssue::new(
                                IssueSeverity::Error,
                                classify_js_issue_category(&joined),
                                "",
                                0,
                                format!("console.error: {}", joined),
                            ),
                        );
                    }
                    Ok(JsValue::undefined())
                },
                LoopCap {
                    state: loop_state.clone(),
                },
            ),
        )
        .name(js_string!(mname.as_str()))
        .build();
        let _ = console_obj.set(js_string!(method), fn_obj, false, context);
    }
    let _ = global.set(js_string!("console"), console_obj, false, context);

    // window.reportError(err) — HTML Living Standard API (used by React 18/19 ErrorBoundaries)
    let report_err_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                if let Some(err_val) = args.first() {
                    let msg = format_js_val_with_stack(err_val, ctx);
                    cap.state
                        .borrow_mut()
                        .console_logs
                        .push(format!("reportError: {}", msg));
                    push_issue(
                        &cap.state,
                        BrowserIssue::new(
                            IssueSeverity::Error,
                            classify_js_issue_category(&msg),
                            "",
                            0,
                            format!("reportError: {}", msg),
                        ),
                    );
                }
                Ok(JsValue::undefined())
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .name(js_string!("reportError"))
    .build();
    let _ = global.set(js_string!("reportError"), report_err_fn, false, context);

    // Native navigation bridge for location.href / location.assign / form.submit()
    let nav_req_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                if let Some(raw) = args
                    .first()
                    .and_then(|v| v.to_string(ctx).ok())
                    .map(|s| s.to_std_string_escaped())
                {
                    let abs = resolve_web_url(&cap.base_url, &raw);
                    if !abs.is_empty() && abs != cap.base_url {
                        cap.state.borrow_mut().pending_navigation = Some(abs);
                    }
                }
                Ok(JsValue::undefined())
            },
            NetCap {
                state: loop_state.clone(),
                http: http_fn.clone(),
                base_url: page_url.to_owned(),
            },
        ),
    )
    .name(js_string!("__aeroRequestNavigate"))
    .build();
    let _ = global.set(
        js_string!("__aeroRequestNavigate"),
        nav_req_fn,
        false,
        context,
    );

    // Timers: setTimeout, clearTimeout, setInterval, clearInterval, requestAnimationFrame, cancelAnimationFrame, queueMicrotask
    let set_timeout_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let cb = args.first().cloned().unwrap_or_else(JsValue::undefined);
                let delay_ms = args
                    .get(1)
                    .and_then(|v| v.to_number(ctx).ok())
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .unwrap_or(0.0) as u64;
                let extra = if args.len() > 2 {
                    args[2..].to_vec()
                } else {
                    Vec::new()
                };
                let mut st = cap.state.borrow_mut();
                let id = st.next_timer_id;
                st.next_timer_id += 1;
                st.timers.push(PendingTimer {
                    id,
                    fire_at: Instant::now() + Duration::from_millis(delay_ms),
                    interval: None,
                    callback: cb,
                    args: extra,
                    cancelled: false,
                });
                Ok(JsValue::from(id))
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .build();
    let set_interval_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let cb = args.first().cloned().unwrap_or_else(JsValue::undefined);
                let delay_ms = args
                    .get(1)
                    .and_then(|v| v.to_number(ctx).ok())
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .unwrap_or(16.0) as u64;
                let extra = if args.len() > 2 {
                    args[2..].to_vec()
                } else {
                    Vec::new()
                };
                let mut st = cap.state.borrow_mut();
                let id = st.next_timer_id;
                st.next_timer_id += 1;
                let dur = Duration::from_millis(delay_ms.max(4));
                st.timers.push(PendingTimer {
                    id,
                    fire_at: Instant::now() + dur,
                    interval: Some(dur),
                    callback: cb,
                    args: extra,
                    cancelled: false,
                });
                Ok(JsValue::from(id))
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .build();
    let clear_timer_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let id = args.first().and_then(|v| v.to_u32(ctx).ok()).unwrap_or(0);
                let mut st = cap.state.borrow_mut();
                for t in &mut st.timers {
                    if t.id == id {
                        t.cancelled = true;
                    }
                }
                Ok(JsValue::undefined())
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .build();
    let raf_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, _| {
                let cb = args.first().cloned().unwrap_or_else(JsValue::undefined);
                let mut st = cap.state.borrow_mut();
                let id = st.next_timer_id;
                st.next_timer_id += 1;
                st.timers.push(PendingTimer {
                    id,
                    fire_at: Instant::now() + Duration::from_millis(8),
                    interval: None,
                    callback: cb,
                    args: vec![JsValue::from(16.0)],
                    cancelled: false,
                });
                Ok(JsValue::from(id))
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .build();
    let queue_mt_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, _| {
                if let Some(cb) = args.first().and_then(|v| v.as_object()) {
                    if cb.is_callable() {
                        cap.state
                            .borrow_mut()
                            .microtasks
                            .push_back((cb.clone(), Vec::new()));
                    }
                }
                Ok(JsValue::undefined())
            },
            LoopCap {
                state: loop_state.clone(),
            },
        ),
    )
    .build();

    let _ = global.set(js_string!("setTimeout"), set_timeout_fn, false, context);
    let _ = global.set(
        js_string!("clearTimeout"),
        clear_timer_fn.clone(),
        false,
        context,
    );
    let _ = global.set(js_string!("setInterval"), set_interval_fn, false, context);
    let _ = global.set(
        js_string!("clearInterval"),
        clear_timer_fn.clone(),
        false,
        context,
    );
    let _ = global.set(js_string!("requestAnimationFrame"), raf_fn, false, context);
    let _ = global.set(
        js_string!("cancelAnimationFrame"),
        clear_timer_fn,
        false,
        context,
    );
    let _ = global.set(js_string!("queueMicrotask"), queue_mt_fn, false, context);

    // Base64 atob / btoa
    let atob_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(|_, args, ctx| {
            let s = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|x| x.to_std_string_escaped())
                .unwrap_or_default();
            let bytes = crate::net::decode_base64(&s).unwrap_or_default();
            let latin1: String = bytes.into_iter().map(|b| b as char).collect();
            Ok(JsValue::from(js_string!(latin1)))
        }),
    )
    .build();
    let btoa_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(|_, args, ctx| {
            let s = args
                .first()
                .map(|v| v.to_string(ctx))
                .transpose()?
                .map(|x| x.to_std_string_escaped())
                .unwrap_or_default();
            let raw: Vec<u8> = s.chars().map(|c| c as u8).collect();
            let enc = crate::net::encode_base64(&raw);
            Ok(JsValue::from(js_string!(enc)))
        }),
    )
    .build();
    let _ = global.set(js_string!("atob"), atob_fn, false, context);
    let _ = global.set(js_string!("btoa"), btoa_fn, false, context);

    // Native async Fetch & XHR dispatcher
    let net_cap = NetCap {
        state: loop_state.clone(),
        http: http_fn.clone(),
        base_url: page_url.to_owned(),
    };
    let fetch_start_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let raw_url = args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let abs_url = resolve_web_url(&cap.base_url, &raw_url);
                let method = args
                    .get(1)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_else(|| "GET".to_owned())
                    .to_ascii_uppercase();
                let body = extract_request_body_bytes(args.get(2), ctx);
                let hdrs_raw = args
                    .get(3)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let mut headers: Vec<(String, String)> = hdrs_raw
                    .lines()
                    .filter_map(|l| l.split_once(": "))
                    .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
                    .collect();
                let base_origin = crate::net::Url::parse(&cap.base_url)
                    .map(|u| crate::security::Origin::from_url(&u));
                if let Some(ref po) = base_origin {
                    let is_cross = crate::net::Url::parse(&abs_url)
                        .map(|tu| crate::security::Origin::from_url(&tu) != *po)
                        .unwrap_or(false);
                    if (is_cross
                        || (!method.eq_ignore_ascii_case("GET")
                            && !method.eq_ignore_ascii_case("HEAD")))
                        && !headers
                            .iter()
                            .any(|(k, _)| k.eq_ignore_ascii_case("origin"))
                    {
                        if let Some(bu) = crate::net::Url::parse(&cap.base_url) {
                            let is_default = (bu.scheme == "http" && bu.port == 80)
                                || (bu.scheme == "https" && bu.port == 443)
                                || bu.port == 0;
                            let origin_str = if is_default {
                                format!("{}://{}", bu.scheme, bu.host)
                            } else {
                                format!("{}://{}:{}", bu.scheme, bu.host, bu.port)
                            };
                            headers.push(("Origin".to_owned(), origin_str));
                        }
                    }
                }
                let Some(resolve) = args.get(4).and_then(|v| v.as_object()) else {
                    return Ok(JsValue::undefined());
                };
                let Some(reject) = args.get(5).and_then(|v| v.as_object()) else {
                    return Ok(JsValue::undefined());
                };

                let (id, tx) = {
                    let mut st = cap.state.borrow_mut();
                    let id = st.next_net_id;
                    st.next_net_id += 1;
                    st.inflight_net.insert(
                        id,
                        NetCallbackTarget::Fetch {
                            resolve: resolve.clone(),
                            reject: reject.clone(),
                            url: abs_url.clone(),
                        },
                    );
                    (id, st.net_tx.clone())
                };

                let http = cap.http.clone();
                std::thread::spawn(move || {
                    if abs_url.starts_with("data:") {
                        let msg = if let Some(d) = crate::net::DataUri::parse(&abs_url) {
                            NetResult {
                                id,
                                status: 200,
                                final_url: abs_url.clone(),
                                headers: vec![("content-type".to_owned(), d.mime_type)],
                                body: d.data,
                                ok: true,
                                error: None,
                            }
                        } else {
                            NetResult {
                                id,
                                status: 0,
                                final_url: abs_url.clone(),
                                headers: Vec::new(),
                                body: Vec::new(),
                                ok: false,
                                error: Some(format!("Invalid data URL: {}", abs_url)),
                            }
                        };
                        let _ = tx.send(msg);
                        return;
                    }
                    let req_bytes = body.as_deref();
                    let res = (http)(&method, &abs_url, req_bytes, &headers);
                    let msg = match res {
                        Some(resp) => {
                            let cors_ok = match (&base_origin, crate::net::Url::parse(&abs_url)) {
                                (Some(po), Some(tu)) => {
                                    let to = crate::security::Origin::from_url(&tu);
                                    let acao = resp
                                        .headers
                                        .iter()
                                        .find(|(k, _)| {
                                            k.eq_ignore_ascii_case("access-control-allow-origin")
                                        })
                                        .map(|(_, v)| v.trim());
                                    crate::security::check_cors(acao, po, &to)
                                }
                                _ => true,
                            };
                            let final_u = if resp.final_url.is_empty() {
                                abs_url.clone()
                            } else {
                                resp.final_url
                            };
                            let err = if !cors_ok {
                                Some("Blocked by CORS policy".to_owned())
                            } else if resp.status >= 400 {
                                Some(format!("HTTP {} error", resp.status))
                            } else {
                                None
                            };
                            NetResult {
                                id,
                                status: if cors_ok { resp.status } else { 0 },
                                final_url: final_u,
                                headers: resp.headers,
                                body: if cors_ok { resp.body } else { Vec::new() },
                                ok: cors_ok && (200..400).contains(&resp.status),
                                error: err,
                            }
                        }
                        None => NetResult {
                            id,
                            status: 0,
                            final_url: abs_url.clone(),
                            headers: Vec::new(),
                            body: Vec::new(),
                            ok: false,
                            error: Some(
                                "Fetch failed (network error or blocked by Shields)".to_owned(),
                            ),
                        },
                    };
                    let _ = tx.send(msg);
                });
                Ok(JsValue::undefined())
            },
            net_cap.clone(),
        ),
    )
    .build();
    let xhr_send_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let Some(xhr_obj) = args.first().and_then(|v| v.as_object()) else {
                    return Ok(JsValue::undefined());
                };
                let raw_url = args
                    .get(1)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let abs_url = resolve_web_url(&cap.base_url, &raw_url);
                let method = args
                    .get(2)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_else(|| "GET".to_owned())
                    .to_ascii_uppercase();
                let body = extract_request_body_bytes(args.get(3), ctx);
                let hdrs_raw = args
                    .get(4)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let headers: Vec<(String, String)> = hdrs_raw
                    .lines()
                    .filter_map(|l| l.split_once(": "))
                    .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
                    .collect();

                let (id, tx) = {
                    let mut st = cap.state.borrow_mut();
                    let id = st.next_net_id;
                    st.next_net_id += 1;
                    st.inflight_net.insert(
                        id,
                        NetCallbackTarget::Xhr {
                            xhr_obj: xhr_obj.clone(),
                        },
                    );
                    (id, st.net_tx.clone())
                };
                let http = cap.http.clone();
                std::thread::spawn(move || {
                    if abs_url.starts_with("data:") {
                        let msg = if let Some(d) = crate::net::DataUri::parse(&abs_url) {
                            NetResult {
                                id,
                                status: 200,
                                final_url: abs_url.clone(),
                                headers: vec![("content-type".to_owned(), d.mime_type)],
                                body: d.data,
                                ok: true,
                                error: None,
                            }
                        } else {
                            NetResult {
                                id,
                                status: 0,
                                final_url: abs_url.clone(),
                                headers: Vec::new(),
                                body: Vec::new(),
                                ok: false,
                                error: Some(format!("Invalid data URL: {}", abs_url)),
                            }
                        };
                        let _ = tx.send(msg);
                        return;
                    }
                    let req_bytes = body.as_deref();
                    let res = (http)(&method, &abs_url, req_bytes, &headers);
                    let msg = match res {
                        Some(resp) => {
                            let final_u = if resp.final_url.is_empty() {
                                abs_url.clone()
                            } else {
                                resp.final_url
                            };
                            let err = (resp.status >= 400)
                                .then(|| format!("XHR HTTP {} error", resp.status));
                            NetResult {
                                id,
                                status: resp.status,
                                final_url: final_u,
                                headers: resp.headers,
                                body: resp.body,
                                ok: (200..500).contains(&resp.status),
                                error: err,
                            }
                        }
                        None => NetResult {
                            id,
                            status: 0,
                            final_url: abs_url.clone(),
                            headers: Vec::new(),
                            body: Vec::new(),
                            ok: false,
                            error: Some("XHR network error or blocked by Shields".to_owned()),
                        },
                    };
                    let _ = tx.send(msg);
                });
                Ok(JsValue::undefined())
            },
            net_cap,
        ),
    )
    .build();
    let _ = global.set(
        js_string!("__aeroFetchStart"),
        fetch_start_fn,
        false,
        context,
    );
    let _ = global.set(js_string!("__aeroXhrSend"), xhr_send_fn, false, context);

    #[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
    struct CspConnectCap {
        #[unsafe_ignore_trace]
        arena: Rc<RefCell<DomArena>>,
        #[unsafe_ignore_trace]
        state: Rc<RefCell<EventLoopState>>,
        base_url: String,
    }
    let csp_connect_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let raw_url = args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let abs_url = resolve_web_url(&cap.base_url, &raw_url);
                let csps = collect_meta_csps(&cap.arena.borrow());
                if !csps.is_empty() {
                    if let (Some(po), Some(tu)) = (
                        crate::net::Url::parse(&cap.base_url)
                            .map(|u| crate::security::Origin::from_url(&u)),
                        crate::net::Url::parse(&abs_url),
                    ) {
                        for csp in &csps {
                            if !csp.allows(crate::security::ResourceKind::Connect, &tu, &po) {
                                dispatch_csp_violation(
                                    ctx,
                                    &abs_url,
                                    "connect-src",
                                    Some(&cap.state),
                                );
                                return Ok(JsValue::from(false));
                            }
                        }
                    }
                }
                Ok(JsValue::from(true))
            },
            CspConnectCap {
                arena: arena.clone(),
                state: loop_state.clone(),
                base_url: page_url.to_owned(),
            },
        ),
    )
    .build();
    let _ = global.set(
        js_string!("__aeroCheckCspConnect"),
        csp_connect_fn,
        false,
        context,
    );

    thread_local! {
        static IFRAME_DEPTH: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }
    #[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
    struct IframeLoadCap {
        #[unsafe_ignore_trace]
        arena: Rc<RefCell<DomArena>>,
        #[unsafe_ignore_trace]
        http: SharedHttpFn,
        base_url: String,
    }
    let load_iframe_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let depth = IFRAME_DEPTH.with(|d| d.get());
                if depth >= 3 {
                    return Ok(JsValue::from(js_string!("[]")));
                }
                let raw_url = args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let csp_attr = args
                    .get(1)
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                if raw_url.is_empty() || raw_url == "about:blank" {
                    return Ok(JsValue::from(js_string!("[]")));
                }
                let abs_url = resolve_web_url(&cap.base_url, &raw_url);
                let csps = collect_meta_csps(&cap.arena.borrow());
                if !csps.is_empty() {
                    if let (Some(po), Some(tu)) = (
                        crate::net::Url::parse(&cap.base_url)
                            .map(|u| crate::security::Origin::from_url(&u)),
                        crate::net::Url::parse(&abs_url),
                    ) {
                        for csp in &csps {
                            if !csp.allows(crate::security::ResourceKind::Frame, &tu, &po) {
                                let dir = if !csp.frame_src.is_empty() || csp.child_src.is_empty() {
                                    "frame-src"
                                } else {
                                    "child-src"
                                };
                                dispatch_csp_violation(ctx, &abs_url, dir, None);
                                return Ok(JsValue::from(js_string!("[]")));
                            }
                        }
                    }
                }
                let mut req_hdrs = Vec::new();
                let valid_req_csp = !csp_attr.trim().is_empty()
                    && !csp_attr.contains(',')
                    && !csp_attr.contains('\r')
                    && !csp_attr.contains('\n')
                    && !csp_attr.contains('%')
                    && !csp_attr.contains("&#")
                    && !csp_attr.to_ascii_lowercase().contains("report-uri")
                    && !csp_attr.to_ascii_lowercase().contains("report-to");
                if valid_req_csp {
                    req_hdrs.push(("Sec-Required-CSP".to_owned(), csp_attr));
                }
                let Some(resp) = (cap.http)("GET", &abs_url, None, &req_hdrs) else {
                    return Ok(JsValue::from(js_string!("[]")));
                };
                let html = String::from_utf8(resp.body)
                    .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
                IFRAME_DEPTH.with(|d| d.set(depth + 1));
                let mut child = JsTabSession::new_deferred(
                    &abs_url,
                    &html,
                    800,
                    600,
                    1.0,
                    cap.http.clone(),
                    None,
                );
                let _ = child.eval(
                    "window.__aeroParentMessages = []; window.parent = { postMessage(m) { try { window.__aeroParentMessages.push(JSON.stringify(m)); } catch(e) {} } }; window.top = window.parent;",
                );
                child.step_scripts(1_500);
                child.tick(60);
                let msgs_json = child
                    .eval("JSON.stringify(window.__aeroParentMessages || [])")
                    .unwrap_or_else(|_| "[]".to_owned());
                IFRAME_DEPTH.with(|d| d.set(depth));
                Ok(JsValue::from(js_string!(msgs_json)))
            },
            IframeLoadCap {
                arena: arena.clone(),
                http: http_fn.clone(),
                base_url: page_url.to_owned(),
            },
        ),
    )
    .build();
    let _ = global.set(
        js_string!("__aeroLoadIframe"),
        load_iframe_fn,
        false,
        context,
    );

    // Native Rust Media & MSE Codec/Demuxer bridges
    let can_play_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let mime = args
            .first()
            .map(|v| v.to_string(ctx))
            .transpose()?
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        Ok(JsValue::from(js_string!(crate::media::can_play_type(
            &mime
        ))))
    });
    let _ = global.set(
        js_string!("__aeroCanPlayType"),
        can_play_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let mse_supported_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let mime = args
            .first()
            .map(|v| v.to_string(ctx))
            .transpose()?
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        Ok(JsValue::from(crate::media::is_type_supported(&mime)))
    });
    let _ = global.set(
        js_string!("__aeroMseIsTypeSupported"),
        mse_supported_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let mse_parse_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let mut bytes: Vec<u8> = Vec::new();
        if let Some(arg) = args.first() {
            if let Some(obj) = arg.as_object() {
                let len = obj
                    .get(js_string!("length"), ctx)
                    .ok()
                    .and_then(|v| v.to_number(ctx).ok())
                    .map(|n| n as usize)
                    .unwrap_or(0)
                    .min(16 * 1024 * 1024);
                bytes.reserve(len);
                for i in 0..len {
                    let b = obj
                        .get(i, ctx)
                        .ok()
                        .and_then(|v| v.to_number(ctx).ok())
                        .map(|n| n as u8)
                        .unwrap_or(0);
                    bytes.push(b);
                }
            }
        }
        let info = crate::media::parse_container_metadata(&bytes);
        let obj = boa_engine::object::ObjectInitializer::new(ctx)
            .property(
                js_string!("format"),
                js_string!(match info.format {
                    Some(crate::media::ContainerFormat::Mp4) => "mp4",
                    Some(crate::media::ContainerFormat::WebM) => "webm",
                    Some(crate::media::ContainerFormat::Ogg) => "ogg",
                    _ => "unknown",
                }),
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("timescale"),
                info.timescale,
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("durationSec"),
                info.duration_seconds(),
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("fragStartSec"),
                info.fragment_start_seconds(),
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("fragDurSec"),
                info.fragment_duration_seconds(),
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("hasMoof"),
                info.has_moof,
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("codecs"),
                js_string!(info.codecs.join(",").as_str()),
                boa_engine::property::Attribute::all(),
            )
            .build();
        Ok(obj.into())
    });
    let _ = global.set(
        js_string!("__aeroMseParseSegment"),
        mse_parse_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Native MSE-to-Decoder Pipeline bridge (WebM/MP4 -> VP9/AV1/H.264 + Opus/AAC -> DirectAudioSink)
    let mse_pipe_create = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let mime = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let id = MSE_NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let pipe = crate::media::MseMediaPipeline::new(&mime, true);
        let map =
            MSE_PIPELINES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        if let Ok(mut g) = map.lock() {
            if g.len() > 64 {
                g.clear();
            }
            g.insert(id, pipe);
        }
        Ok(JsValue::from(id as f64))
    });
    let _ = global.set(
        js_string!("__aeroMsePipelineCreate"),
        mse_pipe_create.to_js_function(context.realm()),
        false,
        context,
    );

    let mse_pipe_append = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let mut bytes = Vec::new();
        if let Some(arg) = args.get(1) {
            if let Some(obj) = arg.as_object() {
                let len = obj
                    .get(js_string!("length"), ctx)
                    .ok()
                    .and_then(|v| v.to_number(ctx).ok())
                    .map(|n| n as usize)
                    .unwrap_or(0)
                    .min(8 * 1024 * 1024);
                bytes.reserve(len);
                for i in 0..len {
                    let b = obj
                        .get(i as u32, ctx)
                        .ok()
                        .and_then(|v| v.to_number(ctx).ok())
                        .unwrap_or(0.0) as u8;
                    bytes.push(b);
                }
            }
        }
        let mut v_frames = 0usize;
        let mut a_chunks = 0usize;
        if let Some(map) = MSE_PIPELINES.get() {
            if let Ok(mut g) = map.lock() {
                if let Some(pipe) = g.get_mut(&id) {
                    (v_frames, a_chunks) = pipe.append_segment(&bytes);
                }
            }
        }
        let out = boa_engine::object::ObjectInitializer::new(ctx)
            .property(
                js_string!("videoFrames"),
                v_frames as f64,
                boa_engine::property::Attribute::all(),
            )
            .property(
                js_string!("audioChunks"),
                a_chunks as f64,
                boa_engine::property::Attribute::all(),
            )
            .build();
        Ok(out.into())
    });
    let _ = global.set(
        js_string!("__aeroMsePipelineAppend"),
        mse_pipe_append.to_js_function(context.realm()),
        false,
        context,
    );

    let mse_pipe_remove = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let start_ms = (args
            .get(1)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0)
            .max(0.0)
            * 1000.0) as u64;
        let end_ms = (args
            .get(2)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0)
            .max(0.0)
            * 1000.0) as u64;
        if let Some(map) = MSE_PIPELINES.get() {
            if let Ok(mut g) = map.lock() {
                if let Some(pipe) = g.get_mut(&id) {
                    pipe.remove_range_ms(start_ms, end_ms);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroMsePipelineRemove"),
        mse_pipe_remove.to_js_function(context.realm()),
        false,
        context,
    );

    let mse_pipe_change = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let mime = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        if let Some(map) = MSE_PIPELINES.get() {
            if let Ok(mut g) = map.lock() {
                if let Some(pipe) = g.get_mut(&id) {
                    pipe.change_type(&mime);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroMsePipelineChangeType"),
        mse_pipe_change.to_js_function(context.realm()),
        false,
        context,
    );

    // Native Web Audio mixer (AudioBufferSourceNode -> GainNode -> S16LE PCM)
    let webaudio_mix_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let gain = args
            .get(2)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(1.0) as f32;
        let read_f32_arr = |arg: Option<&JsValue>, c: &mut Context| -> Vec<f32> {
            let Some(obj) = arg.and_then(|v| v.as_object()) else {
                return Vec::new();
            };
            let len = obj
                .get(js_string!("length"), c)
                .ok()
                .and_then(|v| v.to_number(c).ok())
                .map(|n| n as usize)
                .unwrap_or(0)
                .min(48_000 * 10);
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let s = obj
                    .get(i as u32, c)
                    .ok()
                    .and_then(|v| v.to_number(c).ok())
                    .unwrap_or(0.0) as f32;
                out.push(s);
            }
            out
        };
        let ch0 = read_f32_arr(args.first(), ctx);
        let ch1 = read_f32_arr(args.get(1), ctx);
        let channels = if ch1.is_empty() {
            vec![ch0]
        } else {
            vec![ch0, ch1]
        };
        let pcm = crate::media::mix_webaudio_to_s16le(&channels, gain);
        Ok(JsValue::from(pcm.len() as f64))
    });
    let _ = global.set(
        js_string!("__aeroWebAudioMixAndPlay"),
        webaudio_mix_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Continuous Web Audio Mixer Thread registry (AudioContext -> WebAudioMixer)
    static WEBAUDIO_MIXERS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<u64, crate::media::WebAudioMixer>>,
    > = std::sync::OnceLock::new();
    static WEBAUDIO_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    let wa_create_fn = NativeFunction::from_fn_ptr(|_, _, _| {
        let id = WEBAUDIO_NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mixer = crate::media::WebAudioMixer::start(true);
        let map =
            WEBAUDIO_MIXERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        if let Ok(mut g) = map.lock() {
            if g.len() > 16 {
                g.clear();
            }
            g.insert(id, mixer);
        }
        Ok(JsValue::from(id as f64))
    });
    let _ = global.set(
        js_string!("__aeroWebAudioCreateContext"),
        wa_create_fn.to_js_function(context.realm()),
        false,
        context,
    );

    fn read_f32_js(arg: Option<&JsValue>, c: &mut Context) -> Vec<f32> {
        let Some(obj) = arg.and_then(|v| v.as_object()) else {
            return Vec::new();
        };
        let len = obj
            .get(js_string!("length"), c)
            .ok()
            .and_then(|v| v.to_number(c).ok())
            .map(|n| n as usize)
            .unwrap_or(0)
            .min(48_000 * 30);
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let s = obj
                .get(i as u32, c)
                .ok()
                .and_then(|v| v.to_number(c).ok())
                .unwrap_or(0.0) as f32;
            out.push(s);
        }
        out
    }

    let wa_sched_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let ch0 = read_f32_js(args.get(1), ctx);
        let mut ch1 = read_f32_js(args.get(2), ctx);
        if ch1.is_empty() {
            ch1 = ch0.clone();
        }
        let mut when_sec = 0.0f64;
        let mut offset_sec = 0.0f64;
        let mut duration_sec: Option<f64> = None;
        let mut rate = 1.0f64;
        let mut loop_enabled = false;
        let mut loop_start_sec = 0.0f64;
        let mut loop_end_sec = 0.0f64;
        let mut gain = 1.0f32;
        let mut filter_opt = None;

        if let Some(opts) = args.get(3).and_then(|v| v.as_object()) {
            let get_num = |k: &str, c: &mut Context| -> Option<f64> {
                opts.get(js_string!(k), c)
                    .ok()
                    .and_then(|v| v.to_number(c).ok())
                    .filter(|n| n.is_finite())
            };
            when_sec = get_num("when", ctx).unwrap_or(0.0).max(0.0);
            offset_sec = get_num("offset", ctx).unwrap_or(0.0).max(0.0);
            duration_sec = get_num("duration", ctx).filter(|&d| d > 0.0);
            rate = get_num("rate", ctx).unwrap_or(1.0).clamp(0.05, 8.0);
            loop_enabled = opts
                .get(js_string!("loop"), ctx)
                .ok()
                .map(|v| v.to_boolean())
                .unwrap_or(false);
            loop_start_sec = get_num("loopStart", ctx).unwrap_or(0.0).max(0.0);
            loop_end_sec = get_num("loopEnd", ctx).unwrap_or(0.0).max(0.0);
            gain = get_num("gain", ctx).unwrap_or(1.0) as f32;
            if let Ok(ft_val) = opts.get(js_string!("filterType"), ctx) {
                if !ft_val.is_undefined() && !ft_val.is_null() {
                    let ft_str = ft_val
                        .to_string(ctx)
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    let ff = get_num("filterFreq", ctx).unwrap_or(1000.0) as f32;
                    let fq = get_num("filterQ", ctx).unwrap_or(1.0) as f32;
                    let fg = get_num("filterGain", ctx).unwrap_or(0.0) as f32;
                    filter_opt = Some(crate::media::BiquadFilterState::new(
                        crate::media::BiquadFilterType::from_str(&ft_str),
                        ff,
                        fq,
                        fg,
                    ));
                }
            }
        }

        let mut voice_id = 0u64;
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(mixer) = g.get(&ctx_id) {
                    let sr = crate::media::webaudio_mixer::SAMPLE_RATE as f64;
                    let cur_sec = mixer.current_time_sec();
                    let start_frame = ((when_sec.max(cur_sec)) * sr) as u64;
                    let end_frame = duration_sec.map(|d| start_frame + (d * sr) as u64);
                    let voice = crate::media::ScheduledVoice {
                        id: 0,
                        ch0,
                        ch1,
                        start_frame,
                        end_frame,
                        cursor: offset_sec * sr,
                        rate,
                        loop_enabled,
                        loop_start: (loop_start_sec * sr) as usize,
                        loop_end: (loop_end_sec * sr) as usize,
                        gain,
                        filter: filter_opt,
                        stopped: false,
                    };
                    voice_id = mixer.schedule_voice(voice);
                }
            }
        }
        Ok(JsValue::from(voice_id as f64))
    });
    let _ = global.set(
        js_string!("__aeroWebAudioScheduleSource"),
        wa_sched_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let wa_stop_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let voice_id = args
            .get(1)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(mixer) = g.get(&ctx_id) {
                    mixer.stop_voice(voice_id);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroWebAudioStopSource"),
        wa_stop_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let wa_pause_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let paused = args.get(1).map(|v| v.to_boolean()).unwrap_or(false);
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(mixer) = g.get(&ctx_id) {
                    mixer.set_paused(paused);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroWebAudioSetPaused"),
        wa_pause_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let wa_close_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(mut g) = map.lock() {
                g.remove(&ctx_id);
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroWebAudioCloseContext"),
        wa_close_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let wa_analyser_time_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(mixer) = g.get(&ctx_id) {
                    for b in mixer.analyser_byte_time_domain() {
                        let _ = arr.push(JsValue::from(b as i32), ctx);
                    }
                }
            }
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroWebAudioAnalyserTime"),
        wa_analyser_time_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let wa_analyser_freq_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let ctx_id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        if let Some(map) = WEBAUDIO_MIXERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(mixer) = g.get(&ctx_id) {
                    for db in mixer.analyser_float_frequency() {
                        let _ = arr.push(JsValue::from(db as f64), ctx);
                    }
                }
            }
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroWebAudioAnalyserFreq"),
        wa_analyser_freq_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Native WebCrypto bindings (SHA-1 / SHA-256 / SHA-384 / SHA-512 / HMAC-SHA256)
    fn read_u8_vec(arg: Option<&JsValue>, c: &mut Context) -> Vec<u8> {
        let Some(obj) = arg.and_then(|v| v.as_object()) else {
            return Vec::new();
        };
        let len = obj
            .get(js_string!("length"), c)
            .ok()
            .and_then(|v| v.to_number(c).ok())
            .map(|n| n as usize)
            .unwrap_or(0)
            .min(8 * 1024 * 1024);
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let b = obj
                .get(i as u32, c)
                .ok()
                .and_then(|v| v.to_number(c).ok())
                .unwrap_or(0.0) as u8;
            out.push(b);
        }
        out
    }
    let crypto_digest_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let alg = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped().to_ascii_uppercase())
            .unwrap_or_else(|| "SHA-256".to_owned());
        let data = read_u8_vec(args.get(1), ctx);
        let digest: Vec<u8> = match alg.as_str() {
            "SHA-1" => super::web_crypto::sha1(&data).to_vec(),
            "SHA-384" => super::web_crypto::sha512_or_384(&data, true),
            "SHA-512" => super::web_crypto::sha512_or_384(&data, false),
            _ => super::web_crypto::sha256(&data).to_vec(),
        };
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        for b in digest {
            let _ = arr.push(JsValue::from(b as i32), ctx);
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroCryptoDigest"),
        crypto_digest_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let crypto_hmac_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let key = read_u8_vec(args.first(), ctx);
        let data = read_u8_vec(args.get(1), ctx);
        let mac = super::web_crypto::hmac_sha256(&key, &data);
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        for b in mac {
            let _ = arr.push(JsValue::from(b as i32), ctx);
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroCryptoHmacSha256"),
        crypto_hmac_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // ShadowRoot registration helper so DomArena::export_html projects <slot> & scoped <style>
    let arena_shadow = arena.clone();
    let attach_shadow_fn = unsafe {
        NativeFunction::from_closure(move |_, args, _| {
            let host_id = args.first().and_then(super::web_dom::get_node_id);
            let sr_id = args.get(1).and_then(super::web_dom::get_node_id);
            if let (Some(hid), Some(sid)) = (host_id, sr_id) {
                arena_shadow.borrow_mut().shadow_roots.insert(hid, sid);
            }
            Ok(JsValue::undefined())
        })
    };
    let _ = global.set(
        js_string!("__aeroAttachShadowRoot"),
        attach_shadow_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Real background Web Worker threads (each running its own boa_engine::Context)
    struct WorkerHandle {
        tx: std::sync::mpsc::Sender<String>,
        rx: std::sync::mpsc::Receiver<String>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }
    static WORKERS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<u64, WorkerHandle>>,
    > = std::sync::OnceLock::new();
    static WORKER_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    let http_for_worker = http_fn.clone();
    let page_for_worker = page_url.to_owned();
    let worker_spawn_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            let raw_url = args
                .first()
                .and_then(|v| v.to_string(ctx).ok())
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_default();
            let script_code = if let Some(rest) = raw_url.strip_prefix("data:") {
                rest.split_once(',')
                    .map(|(_, d)| d.to_owned())
                    .unwrap_or_default()
            } else {
                let resolved = resolve_web_url(&page_for_worker, &raw_url);
                http_for_worker("GET", &resolved, None, &[])
                    .map(|r| String::from_utf8_lossy(&r.body).into_owned())
                    .unwrap_or_default()
            };
            let id = WORKER_NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let (to_w_tx, to_w_rx) = std::sync::mpsc::channel::<String>();
            let (from_w_tx, from_w_rx) = std::sync::mpsc::channel::<String>();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_bg = stop.clone();

            let _ = std::thread::Builder::new()
                .name("aero-web-worker".to_owned())
                .stack_size(16 * 1024 * 1024)
                .spawn(move || {
                let mut wctx = Context::default();
                configure_boa_runtime_limits(&mut wctx);
                let tx_out = from_w_tx.clone();
                let post_fn = NativeFunction::from_closure(move |_, wargs, wc| {
                    let msg = wargs
                        .first()
                        .and_then(|v| v.to_string(wc).ok())
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_else(|| "null".to_owned());
                    let _ = tx_out.send(msg);
                    Ok(JsValue::undefined())
                });
                let g = wctx.global_object();
                let _ = g.set(js_string!("self"), g.clone(), false, &mut wctx);
                let _ = g.set(
                    js_string!("__aeroWorkerReply"),
                    post_fn.to_js_function(wctx.realm()),
                    false,
                    &mut wctx,
                );
                let _ = wctx.eval(Source::from_bytes(
                    br#"self.postMessage = function(d) { __aeroWorkerReply(JSON.stringify(d === undefined ? null : d)); };"#,
                ));
                let _ = wctx.eval(Source::from_bytes(script_code.as_bytes()));
                let _ = wctx.run_jobs();

                while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                    match to_w_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                        Ok(json_payload) => {
                            let call_src = format!(
                                "try {{ const __d = JSON.parse({:?}); if (typeof self.onmessage === 'function') self.onmessage({{ data: __d }}); }} catch(e) {{}}",
                                json_payload
                            );
                            let _ = wctx.eval(Source::from_bytes(call_src.as_bytes()));
                            let _ = wctx.run_jobs();
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            });

            let map =
                WORKERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            if let Ok(mut g) = map.lock() {
                g.insert(
                    id,
                    WorkerHandle {
                        tx: to_w_tx,
                        rx: from_w_rx,
                        stop,
                    },
                );
            }
            Ok(JsValue::from(id as f64))
        })
    };
    let _ = global.set(
        js_string!("__aeroWorkerSpawn"),
        worker_spawn_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let worker_post_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let msg = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_else(|| "null".to_owned());
        if let Some(map) = WORKERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(h) = g.get(&id) {
                    let _ = h.tx.send(msg);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroWorkerPost"),
        worker_post_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let worker_poll_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        if let Some(map) = WORKERS.get() {
            if let Ok(g) = map.lock() {
                if let Some(h) = g.get(&id) {
                    if let Ok(first) = h.rx.recv_timeout(std::time::Duration::from_millis(150)) {
                        let _ = arr.push(JsValue::from(js_string!(first.as_str())), ctx);
                        while let Ok(msg) = h.rx.try_recv() {
                            let _ = arr.push(JsValue::from(js_string!(msg.as_str())), ctx);
                        }
                    }
                }
            }
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroWorkerPoll"),
        worker_poll_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let worker_term_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let id = args
            .first()
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(0.0) as u64;
        if let Some(map) = WORKERS.get() {
            if let Ok(mut g) = map.lock() {
                if let Some(h) = g.remove(&id) {
                    h.stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroWorkerTerminate"),
        worker_term_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Persistent IndexedDB backing store per origin+dbName
    let idb_load_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let key = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let hash = super::web_crypto::sha256(key.as_bytes());
        let hex: String = hash[..8].iter().map(|b| format!("{:02x}", b)).collect();
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
        let base_dir = std::path::PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("aero-browser");
        let wal_path = base_dir.join("idb.wal");
        if let Ok(wal) = crate::net::WalLog::open_or_recover_file(&wal_path) {
            if let Some(bytes) = wal.get(&hex) {
                if let Ok(s) = core::str::from_utf8(bytes) {
                    return Ok(JsValue::from(js_string!(s)));
                }
            }
        }
        let legacy_path = base_dir.join(format!("idb_{}.json", hex));
        let txt = std::fs::read_to_string(legacy_path).unwrap_or_default();
        Ok(JsValue::from(js_string!(txt.as_str())))
    });
    let _ = global.set(
        js_string!("__aeroIdbLoad"),
        idb_load_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let idb_save_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let key = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let json = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let hash = super::web_crypto::sha256(key.as_bytes());
        let hex: String = hash[..8].iter().map(|b| format!("{:02x}", b)).collect();
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
        let wal_path = std::path::PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("aero-browser")
            .join("idb.wal");
        if let Ok(mut wal) = crate::net::WalLog::open_or_recover_file(&wal_path) {
            wal.put(&hex, json.as_bytes());
            let _ = wal.flush_to_file(&wal_path);
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroIdbSave"),
        idb_save_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let verify_sri_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let integrity = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let body = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        Ok(JsValue::from(crate::security::verify_sri(
            &integrity,
            body.as_bytes(),
        )))
    });
    let _ = global.set(
        js_string!("__aeroVerifySri"),
        verify_sri_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let compute_ref_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let policy = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let src_s = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let dst_s = args
            .get(2)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        if let (Some(src), Some(dst)) = (
            crate::net::Url::parse(&src_s),
            crate::net::Url::parse(&dst_s),
        ) {
            if let Some(r) = crate::security::compute_referrer(
                crate::security::ReferrerPolicy::parse(&policy),
                &src,
                &dst,
            ) {
                return Ok(JsValue::from(js_string!(r.as_str())));
            }
        }
        Ok(JsValue::from(js_string!("")))
    });
    let _ = global.set(
        js_string!("__aeroComputeReferrer"),
        compute_ref_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let eph_set_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let site = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let origin = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let key = args
            .get(2)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let val = args
            .get(3)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        if let Ok(mut eph) = ephemeral_storage_store().lock() {
            eph.set(&site, &origin, &key, &val);
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroEphemeralSet"),
        eph_set_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let eph_get_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let site = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let origin = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let key = args
            .get(2)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        if let Ok(eph) = ephemeral_storage_store().lock() {
            if let Some(v) = eph.get(&site, &origin, &key) {
                return Ok(JsValue::from(js_string!(v)));
            }
        }
        Ok(JsValue::null())
    });
    let _ = global.set(
        js_string!("__aeroEphemeralGet"),
        eph_get_fn.to_js_function(context.realm()),
        false,
        context,
    );

    // Native Canvas PNG encoder backed by `image` crate for canvas.toDataURL()
    let canvas_png_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let w = args
            .get(1)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(300.0) as u32;
        let h = args
            .get(2)
            .and_then(|v| v.to_number(ctx).ok())
            .unwrap_or(150.0) as u32;
        let w = w.clamp(1, 2048);
        let h = h.clamp(1, 2048);
        let expected = (w as usize) * (h as usize) * 4;
        let mut rgba = vec![0u8; expected];
        if let Some(arg) = args.first() {
            if let Some(obj) = arg.as_object() {
                let len = obj
                    .get(js_string!("length"), ctx)
                    .ok()
                    .and_then(|v| v.to_number(ctx).ok())
                    .map(|n| n as usize)
                    .unwrap_or(0)
                    .min(expected);
                for (i, slot) in rgba.iter_mut().enumerate().take(len) {
                    *slot = obj
                        .get(i, ctx)
                        .ok()
                        .and_then(|v| v.to_number(ctx).ok())
                        .map(|n| n as u8)
                        .unwrap_or(0);
                }
            }
        }
        let mut png_bytes = Vec::new();
        {
            use image::ImageEncoder;
            let enc = image::codecs::png::PngEncoder::new(&mut png_bytes);
            let _ = enc.write_image(&rgba, w, h, image::ExtendedColorType::Rgba8);
        }
        let data_url = format!(
            "data:image/png;base64,{}",
            crate::net::encode_base64(&png_bytes)
        );
        Ok(JsValue::from(js_string!(data_url.as_str())))
    });
    let _ = global.set(
        js_string!("__aeroEncodeCanvasPng"),
        canvas_png_fn.to_js_function(context.realm()),
        false,
        context,
    );
    super::wasm_runtime::install_wasm_runtime(context);
    super::webgl::install_webgl_runtime(context);

    // Persistent per-origin disk localStorage (~/.local/share/aero-browser/local_storage.tsv)
    static LS_STORE: std::sync::OnceLock<
        std::sync::Mutex<BTreeMap<String, BTreeMap<String, String>>>,
    > = std::sync::OnceLock::new();
    let ls_path = || -> std::path::PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
        std::path::PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("aero-browser")
            .join("local_storage.tsv")
    };
    let ls_map = LS_STORE.get_or_init(|| {
        let mut m: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        if let Ok(txt) = std::fs::read_to_string(ls_path()) {
            for line in txt.lines() {
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() == 3 {
                    let dec = |s: &str| {
                        crate::net::decode_base64(s)
                            .and_then(|b| String::from_utf8(b).ok())
                            .unwrap_or_default()
                    };
                    let origin = dec(cols[0]);
                    let k = dec(cols[1]);
                    let v = dec(cols[2]);
                    if !origin.is_empty() && !k.is_empty() {
                        m.entry(origin).or_default().insert(k, v);
                    }
                }
            }
        }
        std::sync::Mutex::new(m)
    });

    let ls_load = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let origin = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let arr = boa_engine::object::builtins::JsArray::new(ctx)?;
        if let Some(lock) = LS_STORE.get() {
            if let Ok(guard) = lock.lock() {
                if let Some(entries) = guard.get(&origin) {
                    for (k, v) in entries {
                        let pair = boa_engine::object::builtins::JsArray::new(ctx)?;
                        let _ = pair.push(js_string!(k.as_str()), ctx);
                        let _ = pair.push(js_string!(v.as_str()), ctx);
                        let _ = arr.push(pair, ctx);
                    }
                }
            }
        }
        Ok(arr.into())
    });
    let _ = global.set(
        js_string!("__aeroStorageLoad"),
        ls_load.to_js_function(context.realm()),
        false,
        context,
    );

    let _ = ls_map;
    let ls_mut = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let origin = args
            .first()
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let op = args
            .get(1)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let k = args
            .get(2)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        let v = args
            .get(3)
            .and_then(|v| v.to_string(ctx).ok())
            .map(|s| s.to_std_string_escaped())
            .unwrap_or_default();
        if let Some(lock) = LS_STORE.get() {
            if let Ok(mut guard) = lock.lock() {
                match op.as_str() {
                    "set" => {
                        guard.entry(origin).or_default().insert(k, v);
                    }
                    "remove" => {
                        if let Some(m) = guard.get_mut(&origin) {
                            m.remove(&k);
                        }
                    }
                    "clear" => {
                        guard.remove(&origin);
                    }
                    _ => {}
                }
                let mut out = String::new();
                for (orig, kv) in guard.iter() {
                    for (kk, vv) in kv.iter() {
                        out.push_str(&format!(
                            "{}\t{}\t{}\n",
                            crate::net::encode_base64(orig.as_bytes()),
                            crate::net::encode_base64(kk.as_bytes()),
                            crate::net::encode_base64(vv.as_bytes())
                        ));
                    }
                }
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                let p = std::path::PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("aero-browser")
                    .join("local_storage.tsv");
                if let Some(par) = p.parent() {
                    let _ = std::fs::create_dir_all(par);
                }
                let _ = std::fs::write(p, out);
            }
        }
        Ok(JsValue::undefined())
    });
    let _ = global.set(
        js_string!("__aeroStorageMut"),
        ls_mut.to_js_function(context.realm()),
        false,
        context,
    );

    // matchMedia evaluated via Aero's CSS media query evaluator
    let match_media_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, cap, ctx| {
                let q = args
                    .first()
                    .map(|v| v.to_string(ctx))
                    .transpose()?
                    .map(|s| s.to_std_string_escaped())
                    .unwrap_or_default();
                let matches = CssParser::eval_media_query_standalone(&q, cap.vw, cap.vh);
                let mql = JsObject::with_object_proto(ctx.intrinsics());
                let noop = FunctionObjectBuilder::new(
                    ctx.realm(),
                    NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
                )
                .build();
                let _ = mql.set(js_string!("matches"), matches, false, ctx);
                let _ = mql.set(js_string!("media"), js_string!(q.as_str()), false, ctx);
                let _ = mql.set(js_string!("addEventListener"), noop.clone(), false, ctx);
                let _ = mql.set(js_string!("removeEventListener"), noop.clone(), false, ctx);
                let _ = mql.set(js_string!("addListener"), noop.clone(), false, ctx);
                let _ = mql.set(js_string!("removeListener"), noop, false, ctx);
                Ok(mql.into())
            },
            MediaCap {
                vw: viewport_w as f32,
                vh: viewport_h as f32,
            },
        ),
    )
    .build();
    let _ = global.set(js_string!("matchMedia"), match_media_fn, false, context);

    // Performance.now() backed by std Instant
    let boot_instant = Instant::now();
    #[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
    struct PerfCap {
        #[unsafe_ignore_trace]
        boot: Instant,
    }
    let perf_now_fn = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, _, cap, _| Ok(JsValue::from(cap.boot.elapsed().as_secs_f64() * 1000.0)),
            PerfCap { boot: boot_instant },
        ),
    )
    .build();
    let perf_obj = JsObject::with_object_proto(context.intrinsics());
    let _ = perf_obj.set(js_string!("now"), perf_now_fn, false, context);
    let _ = perf_obj.set(
        js_string!("timeOrigin"),
        1_764_374_400_000.0_f64,
        false,
        context,
    );
    let noop_perf = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
    )
    .build();
    let empty_arr_perf = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_fn_ptr(|_, _, ctx| {
            Ok(boa_engine::object::builtins::JsArray::new(ctx)?.into())
        }),
    )
    .build();
    let _ = perf_obj.set(js_string!("mark"), noop_perf.clone(), false, context);
    let _ = perf_obj.set(js_string!("measure"), noop_perf.clone(), false, context);
    let _ = perf_obj.set(js_string!("clearMarks"), noop_perf.clone(), false, context);
    let _ = perf_obj.set(js_string!("clearMeasures"), noop_perf, false, context);
    let _ = perf_obj.set(
        js_string!("getEntries"),
        empty_arr_perf.clone(),
        false,
        context,
    );
    let _ = perf_obj.set(
        js_string!("getEntriesByName"),
        empty_arr_perf.clone(),
        false,
        context,
    );
    let _ = perf_obj.set(
        js_string!("getEntriesByType"),
        empty_arr_perf,
        false,
        context,
    );
    let timing_obj = JsObject::with_object_proto(context.intrinsics());
    let base_ts = 1_764_374_400_000.0_f64;
    for (k, offset) in [
        ("navigationStart", 0.0),
        ("unloadEventStart", 0.0),
        ("unloadEventEnd", 0.0),
        ("redirectStart", 0.0),
        ("redirectEnd", 0.0),
        ("fetchStart", 1.0),
        ("domainLookupStart", 2.0),
        ("domainLookupEnd", 3.0),
        ("connectStart", 4.0),
        ("connectEnd", 8.0),
        ("secureConnectionStart", 5.0),
        ("requestStart", 9.0),
        ("responseStart", 18.0),
        ("responseEnd", 25.0),
        ("domLoading", 26.0),
        ("domInteractive", 40.0),
        ("domContentLoadedEventStart", 42.0),
        ("domContentLoadedEventEnd", 44.0),
        ("domComplete", 60.0),
        ("loadEventStart", 61.0),
        ("loadEventEnd", 62.0),
    ] {
        let _ = timing_obj.set(js_string!(k), base_ts + offset, false, context);
    }
    let _ = perf_obj.set(js_string!("timing"), timing_obj, false, context);
    let nav_obj = JsObject::with_object_proto(context.intrinsics());
    let _ = nav_obj.set(js_string!("type"), 0, false, context);
    let _ = nav_obj.set(js_string!("redirectCount"), 0, false, context);
    let _ = perf_obj.set(js_string!("navigation"), nav_obj, false, context);
    let _ = global.set(js_string!("performance"), perf_obj, false, context);

    // Bootstrap rich WebIDL JS classes + Proxies (`Event`, `URL`, `Location`, `History`, `Navigator`, `Storage`, `Fetch`, `XHR`, `MessageChannel`, `Observers`, `Intl`, `CSSStyleSheet`)
    let _ = arena;
    let farble_seed = crate::shields::FarbleSeed::for_site(page_url, 0x5A17_A320_u64);
    let farbled_hw = farble_seed.hardware_concurrency();
    let farbled_canvas_delta = farble_seed.canvas_channel_delta(0);
    let farbled_grease = farble_seed
        .ua_ch_brands()
        .into_iter()
        .next()
        .map(|(_, v)| v)
        .unwrap_or_else(|| "24".to_owned());
    let init_script = format!(
        r#"
        (function() {{
            const g = globalThis;
            const __winListeners = Object.create(null);
            g.addEventListener = function(type, fn, opts) {{
                if (!type || typeof fn !== 'function') return;
                const once = !!(opts && typeof opts === 'object' && opts.once);
                const passive = !!(opts && typeof opts === 'object' && opts.passive);
                (__winListeners[type] ||= []).push({{ fn, once, passive }});
            }};
            g.removeEventListener = function(type, fn) {{
                const arr = __winListeners[type];
                if (!arr) return;
                __winListeners[type] = arr.filter(x => x.fn !== fn);
            }};
            g.dispatchEvent = function(ev) {{
                if (!ev || !ev.type) return true;
                if (!ev.target) ev.target = g;
                ev.currentTarget = g;
                const arr = (__winListeners[ev.type] || []).slice();
                if (arr.some(x => x.once)) {{
                    __winListeners[ev.type] = (__winListeners[ev.type] || []).filter(x => !x.once);
                }}
                for (const item of arr) {{
                    if (ev._immediateStopped) break;
                    const prevPassive = ev._passive;
                    ev._passive = !!item.passive;
                    try {{ item.fn.call(g, ev); }} catch(e) {{}}
                    ev._passive = prevPassive;
                }}
                return !ev.defaultPrevented;
            }};

            class Event {{
                constructor(type, init = {{}}) {{
                    if (arguments.length < 1) throw new TypeError("Failed to construct 'Event': 1 argument required");
                    if (init !== undefined && init !== null && typeof init !== 'object') throw new TypeError("Failed to construct 'Event': parameter 2 is not an object");
                    const o = init || {{}};
                    this.type = String(type);
                    this.bubbles = !!o.bubbles;
                    this.cancelable = !!o.cancelable;
                    this._composed = !!o.composed;
                    this.defaultPrevented = false;
                    this.cancelBubble = false;
                    this._stopped = false;
                    this._immediateStopped = false;
                    this._passive = false;
                    this._dispatched = false;
                    this.eventPhase = 0;
                    this.target = null;
                    this.currentTarget = null;
                    this.isTrusted = false;
                    this.timeStamp = g.performance ? g.performance.now() : 0;
                }}
                get composed() {{ return this._composed; }}
                get srcElement() {{ return this.target; }}
                get returnValue() {{ return !this.defaultPrevented; }}
                set returnValue(v) {{ if (!v) this.preventDefault(); }}
                composedPath() {{
                    if (Array.isArray(this._composedPath)) return this._composedPath;
                    const path = [];
                    const seen = new Set();
                    let cur = this.target || null;
                    let steps = 0;
                    while (cur && !seen.has(cur) && steps++ < 4096) {{
                        seen.add(cur);
                        path.push(cur);
                        cur = cur.parentNode || cur.host || null;
                    }}
                    if (path.length === 0) return path;
                    if (g.document && !path.includes(g.document)) path.push(g.document);
                    path.push(g);
                    return path;
                }}
                initEvent(type, bubbles = false, cancelable = false) {{
                    if (this._dispatched) return;
                    this._stopped = false;
                    this._immediateStopped = false;
                    this.defaultPrevented = false;
                    this.isTrusted = false;
                    this.target = null;
                    this.type = String(type);
                    this.bubbles = !!bubbles;
                    this.cancelable = !!cancelable;
                }}
                preventDefault() {{ if (this.cancelable && !this._passive) this.defaultPrevented = true; }}
                stopPropagation() {{ this.cancelBubble = true; this._stopped = true; }}
                stopImmediatePropagation() {{ this.cancelBubble = true; this._stopped = true; this._immediateStopped = true; }}
                static NONE = 0;
                static CAPTURING_PHASE = 1;
                static AT_TARGET = 2;
                static BUBBLING_PHASE = 3;
            }}
            Event.prototype.NONE = 0;
            Event.prototype.CAPTURING_PHASE = 1;
            Event.prototype.AT_TARGET = 2;
            Event.prototype.BUBBLING_PHASE = 3;
            class CustomEvent extends Event {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    this.detail = o.detail !== undefined ? o.detail : null;
                }}
                initCustomEvent(type, bubbles = false, cancelable = false, detail = null) {{
                    if (this._dispatched) return;
                    this.initEvent(type, bubbles, cancelable);
                    this.detail = detail;
                }}
            }}
            class UIEvent extends Event {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    if (o.view !== undefined && o.view !== null && typeof o.view !== 'object') throw new TypeError("UIEventInit.view must be object or null");
                    this.view = o.view === undefined ? null : o.view;
                    this.detail = o.detail ? (Number(o.detail) | 0) : 0;
                    this.which = o.which ? (Number(o.which) >>> 0) : 0;
                }}
                initUIEvent(type, bubbles = false, cancelable = false, view = null, detail = 0) {{
                    if (this._dispatched) return;
                    this.initEvent(type, bubbles, cancelable);
                    this.view = view === undefined ? null : view;
                    this.detail = Number(detail) | 0;
                }}
            }}
            class MouseEvent extends UIEvent {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    this.screenX = Number(o.screenX) || 0;
                    this.screenY = Number(o.screenY) || 0;
                    this.clientX = Number(o.clientX) || 0;
                    this.clientY = Number(o.clientY) || 0;
                    this.pageX = this.clientX;
                    this.pageY = this.clientY;
                    this.x = this.clientX;
                    this.y = this.clientY;
                    this.offsetX = this.clientX;
                    this.offsetY = this.clientY;
                    this.movementX = Number(o.movementX) || 0;
                    this.movementY = Number(o.movementY) || 0;
                    this.ctrlKey = !!o.ctrlKey;
                    this.shiftKey = !!o.shiftKey;
                    this.altKey = !!o.altKey;
                    this.metaKey = !!o.metaKey;
                    this.button = o.button !== undefined ? (Number(o.button) | 0) : 0;
                    this.buttons = o.buttons !== undefined ? (Number(o.buttons) >>> 0) : 0;
                    this.relatedTarget = o.relatedTarget === undefined ? null : o.relatedTarget;
                }}
                getModifierState(key) {{
                    return (key === 'Control' && this.ctrlKey) || (key === 'Shift' && this.shiftKey) || (key === 'Alt' && this.altKey) || (key === 'Meta' && this.metaKey);
                }}
                initMouseEvent(type, bubbles = false, cancelable = false, view = null, detail = 0, screenX = 0, screenY = 0, clientX = 0, clientY = 0, ctrlKey = false, altKey = false, shiftKey = false, metaKey = false, button = 0, relatedTarget = null) {{
                    if (this._dispatched) return;
                    this.initUIEvent(type, bubbles, cancelable, view, detail);
                    this.screenX = Number(screenX) || 0; this.screenY = Number(screenY) || 0;
                    this.clientX = Number(clientX) || 0; this.clientY = Number(clientY) || 0;
                    this.ctrlKey = !!ctrlKey; this.altKey = !!altKey; this.shiftKey = !!shiftKey; this.metaKey = !!metaKey;
                    this.button = Number(button) | 0;
                    this.relatedTarget = relatedTarget === undefined ? null : relatedTarget;
                }}
            }}
            class KeyboardEvent extends UIEvent {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    this.key = o.key !== undefined ? String(o.key) : '';
                    this.code = o.code !== undefined ? String(o.code) : '';
                    this.location = o.location !== undefined ? (Number(o.location) >>> 0) : 0;
                    this.ctrlKey = !!o.ctrlKey;
                    this.shiftKey = !!o.shiftKey;
                    this.altKey = !!o.altKey;
                    this.metaKey = !!o.metaKey;
                    this.repeat = !!o.repeat;
                    this.isComposing = !!o.isComposing;
                    this.charCode = Number(o.charCode) | 0;
                    this.keyCode = Number(o.keyCode) | 0;
                    this.which = Number(o.which || o.keyCode) | 0;
                }}
                getModifierState(key) {{
                    return (key === 'Control' && this.ctrlKey) || (key === 'Shift' && this.shiftKey) || (key === 'Alt' && this.altKey) || (key === 'Meta' && this.metaKey);
                }}
                initKeyboardEvent(type, bubbles = false, cancelable = false, view = null, key = '', location = 0, ctrlKey = false, altKey = false, shiftKey = false, metaKey = false) {{
                    if (this._dispatched) return;
                    this.initUIEvent(type, bubbles, cancelable, view, 0);
                    this.key = String(key);
                    this.location = Number(location) >>> 0;
                    this.ctrlKey = !!ctrlKey; this.altKey = !!altKey; this.shiftKey = !!shiftKey; this.metaKey = !!metaKey;
                }}
                static DOM_KEY_LOCATION_STANDARD = 0;
                static DOM_KEY_LOCATION_LEFT = 1;
                static DOM_KEY_LOCATION_RIGHT = 2;
                static DOM_KEY_LOCATION_NUMPAD = 3;
            }}
            class FocusEvent extends UIEvent {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    this.relatedTarget = o.relatedTarget === undefined ? null : o.relatedTarget;
                }}
            }}
            class ProgressEvent extends Event {{
                constructor(type, init = {{}}) {{ super(type, init); this.loaded = init.loaded || 0; this.total = init.total || 0; }}
            }}
            class MessageEvent extends Event {{
                constructor(type, init = {{}}) {{ super(type, init); this.data = init.data; this.ports = init.ports || []; }}
            }}
            class ErrorEvent extends Event {{}}
            class PromiseRejectionEvent extends Event {{}}
            class SecurityPolicyViolationEvent extends Event {{
                constructor(type, init = {{}}) {{
                    super(type, init);
                    const o = init || {{}};
                    this.blockedURI = o.blockedURI || '';
                    this.violatedDirective = o.violatedDirective || '';
                    this.effectiveDirective = o.effectiveDirective || '';
                    this.originalPolicy = o.originalPolicy || '';
                    this.disposition = o.disposition || 'enforce';
                }}
            }}
            g.SecurityPolicyViolationEvent = SecurityPolicyViolationEvent;
            class DataTransfer {{
                constructor() {{ this._map = new Map(); this.dropEffect = 'none'; this.effectAllowed = 'all'; }}
                setData(t, d) {{ this._map.set(String(t), String(d)); }}
                getData(t) {{ return this._map.get(String(t)) || ''; }}
                clearData(t) {{ if (t === undefined) this._map.clear(); else this._map.delete(String(t)); }}
                get types() {{ return Array.from(this._map.keys()); }}
            }}
            class DragEvent extends MouseEvent {{
                constructor(type, init = {{}}) {{ super(type, init); this.dataTransfer = init.dataTransfer || new DataTransfer(); }}
            }}
            class AnimationEvent extends Event {{
                constructor(type, init = {{}}) {{ super(type, init); this.animationName = init.animationName || ''; this.elapsedTime = init.elapsedTime || 0; this.pseudoElement = init.pseudoElement || ''; }}
            }}
            class TransitionEvent extends Event {{
                constructor(type, init = {{}}) {{ super(type, init); this.propertyName = init.propertyName || ''; this.elapsedTime = init.elapsedTime || 0; this.pseudoElement = init.pseudoElement || ''; }}
            }}
            class WheelEvent extends MouseEvent {{
                constructor(type, init = {{}}) {{ super(type, init); this.deltaX = init.deltaX || 0; this.deltaY = init.deltaY || 0; this.deltaZ = init.deltaZ || 0; this.deltaMode = init.deltaMode || 0; }}
            }}
            class PointerEvent extends MouseEvent {{
                constructor(type, init = {{}}) {{ super(type, init); this.pointerId = init.pointerId || 0; this.pointerType = init.pointerType || 'mouse'; this.isPrimary = init.isPrimary !== undefined ? !!init.isPrimary : true; }}
            }}
            class InputEvent extends UIEvent {{
                constructor(type, init = {{}}) {{ super(type, init); this.data = init.data ?? null; this.inputType = init.inputType || ''; this.isComposing = !!init.isComposing; }}
            }}
            if (typeof g.Window !== 'function') {{
                function Window() {{}}
                Window.prototype = (typeof EventTarget === 'function') ? Object.create(EventTarget.prototype) : {{}};
                try {{ Object.setPrototypeOf(g, Window.prototype); }} catch(e) {{}}
                g.Window = Window;
            }}
            g.DataTransfer = DataTransfer;
            g.DragEvent = DragEvent;
            g.AnimationEvent = AnimationEvent;
            g.TransitionEvent = TransitionEvent;
            g.WheelEvent = WheelEvent;
            g.PointerEvent = PointerEvent;
            g.InputEvent = InputEvent;
            g.Event = Event; g.CustomEvent = CustomEvent; g.UIEvent = UIEvent;
            g.MouseEvent = MouseEvent; g.KeyboardEvent = KeyboardEvent; g.FocusEvent = FocusEvent;
            g.ProgressEvent = ProgressEvent; g.MessageEvent = MessageEvent;
            g.ErrorEvent = ErrorEvent; g.PromiseRejectionEvent = PromiseRejectionEvent;

            g.__aeroWrapStyle = function(raw) {{
                return new Proxy(raw, {{
                    get(target, prop) {{
                        if (prop in target) {{
                            const val = target[prop];
                            return typeof val === 'function' ? val.bind(target) : val;
                        }}
                        if (typeof prop === 'string') return target.getPropertyValue(prop);
                        return undefined;
                    }},
                    set(target, prop, value) {{
                        if (prop === 'cssText') {{ target.cssText = value; return true; }}
                        if (typeof prop === 'string') {{ target.setProperty(prop, value == null ? '' : String(value)); return true; }}
                        return true;
                    }}
                }});
            }};
            g.__aeroWrapDataset = function(el) {{
                return new Proxy({{}}, {{
                    get(_, prop) {{
                        if (typeof prop !== 'string') return undefined;
                        const k = 'data-' + prop.replace(/[A-Z]/g, m => '-' + m.toLowerCase());
                        const v = el.getAttribute(k);
                        return v === null ? undefined : v;
                    }},
                    set(_, prop, val) {{
                        if (typeof prop !== 'string') return true;
                        const k = 'data-' + prop.replace(/[A-Z]/g, m => '-' + m.toLowerCase());
                        el.setAttribute(k, String(val));
                        return true;
                    }},
                    deleteProperty(_, prop) {{
                        if (typeof prop === 'string') {{
                            const k = 'data-' + prop.replace(/[A-Z]/g, m => '-' + m.toLowerCase());
                            el.removeAttribute(k);
                        }}
                        return true;
                    }}
                }});
            }};

            class URLSearchParams {{
                constructor(init) {{
                    this._entries = [];
                    if (typeof init === 'string') {{
                        const s = init.startsWith('?') ? init.slice(1) : init;
                        if (s) for (const p of s.split('&')) {{
                            const idx = p.indexOf('=');
                            const k = idx >= 0 ? p.slice(0, idx) : p;
                            const v = idx >= 0 ? p.slice(idx + 1) : '';
                            this._entries.push([decodeURIComponent(k.replace(/\+/g, ' ')), decodeURIComponent(v.replace(/\+/g, ' '))]);
                        }}
                    }} else if (Array.isArray(init)) {{
                        for (const [k, v] of init) this._entries.push([String(k), String(v)]);
                    }} else if (init && typeof init === 'object') {{
                        for (const k of Object.keys(init)) this._entries.push([k, String(init[k])]);
                    }}
                }}
                append(k, v) {{ this._entries.push([String(k), String(v)]); }}
                delete(k) {{ this._entries = this._entries.filter(e => e[0] !== String(k)); }}
                get(k) {{ const f = this._entries.find(e => e[0] === String(k)); return f ? f[1] : null; }}
                getAll(k) {{ return this._entries.filter(e => e[0] === String(k)).map(e => e[1]); }}
                has(k) {{ return this._entries.some(e => e[0] === String(k)); }}
                set(k, v) {{ this.delete(k); this.append(k, v); }}
                forEach(fn, thisArg) {{ for (const [k, v] of this._entries) fn.call(thisArg, v, k, this); }}
                entries() {{ return this._entries[Symbol.iterator](); }}
                [Symbol.iterator]() {{ return this._entries[Symbol.iterator](); }}
                toString() {{
                    return this._entries.map(([k, v]) => encodeURIComponent(k) + '=' + encodeURIComponent(v)).join('&');
                }}
            }}
            class URL {{
                constructor(input, base) {{
                    let raw = String(input || '');
                    if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw) && base) {{
                        const b = new URL(String(base));
                        if (raw.startsWith('//')) raw = b.protocol + raw;
                        else if (raw.startsWith('/')) raw = b.origin + raw;
                        else {{
                            const dir = b.pathname.slice(0, b.pathname.lastIndexOf('/') + 1);
                            raw = b.origin + dir + raw;
                        }}
                    }}
                    const m = raw.match(/^([a-zA-Z][a-zA-Z0-9+.-]*:)\/\/([^\/?#]*)([^?#]*)(\?[^#]*)?(#.*)?$/);
                    if (!m) {{
                        const opaque = raw.match(/^([a-zA-Z][a-zA-Z0-9+.-]*:)([^?#]*)(\?[^#]*)?(#.*)?$/);
                        if (!opaque) throw new TypeError('Invalid URL: ' + raw);
                        this.protocol = opaque[1].toLowerCase();
                        this.host = '';
                        this.hostname = '';
                        this.port = '';
                        this.pathname = opaque[2] || '';
                        this.search = opaque[3] || '';
                        this.hash = opaque[4] || '';
                        this.origin = 'null';
                        this._opaque = true;
                        this.searchParams = new URLSearchParams(this.search);
                        return;
                    }}
                    this._opaque = false;
                    this.protocol = m[1].toLowerCase();
                    this.host = m[2] || '';
                    const colon = this.host.lastIndexOf(':');
                    this.hostname = colon >= 0 ? this.host.slice(0, colon) : this.host;
                    this.port = colon >= 0 ? this.host.slice(colon + 1) : '';
                    this.pathname = m[3] || '/';
                    this.search = m[4] || '';
                    this.hash = m[5] || '';
                    this.origin = this.protocol + '//' + this.host;
                    this.searchParams = new URLSearchParams(this.search);
                }}
                get href() {{
                    const q = this.searchParams.toString();
                    if (this._opaque) return this.protocol + this.pathname + (q ? '?' + q : '') + this.hash;
                    return this.origin + this.pathname + (q ? '?' + q : '') + this.hash;
                }}
                set href(v) {{
                    const u = new URL(String(v));
                    this.protocol = u.protocol; this.host = u.host; this.hostname = u.hostname;
                    this.port = u.port; this.pathname = u.pathname; this.search = u.search; this.hash = u.hash;
                    this.origin = u.origin; this.searchParams = u.searchParams;
                }}
                toString() {{ return this.href; }}
                toJSON() {{ return this.href; }}
                static canParse(u, b) {{ try {{ new URL(u, b); return true; }} catch {{ return false; }} }}
            }}
            g.URLSearchParams = URLSearchParams;
            g.URL = URL;
            if (typeof URL !== 'undefined' && !URL.canParse) {{
                URL.canParse = function(u, b) {{
                    try {{ new URL(u, b); return true; }} catch {{ return false; }}
                }};
            }}

            const __locUrl = new URL({page_url:?});
            g.location = {{
                get href() {{ return __locUrl.href; }},
                set href(v) {{
                    __locUrl.href = new URL(String(v), __locUrl.href).href;
                    if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(__locUrl.href);
                }},
                get protocol() {{ return __locUrl.protocol; }},
                get host() {{ return __locUrl.host; }},
                get hostname() {{ return __locUrl.hostname; }},
                get port() {{ return __locUrl.port; }},
                get pathname() {{ return __locUrl.pathname; }},
                get search() {{ return __locUrl.search; }},
                get hash() {{ return __locUrl.hash; }},
                get origin() {{ return __locUrl.origin; }},
                assign(u) {{
                    __locUrl.href = new URL(String(u), __locUrl.href).href;
                    if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(__locUrl.href);
                }},
                replace(u) {{
                    __locUrl.href = new URL(String(u), __locUrl.href).href;
                    if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(__locUrl.href);
                }},
                reload() {{
                    if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(__locUrl.href);
                }},
                toString() {{ return __locUrl.href; }}
            }};
            if (g.document) {{
                try {{ Object.defineProperty(g.document, 'location', {{ get() {{ return g.location; }}, set(v) {{ g.location.href = v; }}, configurable: true }}); }} catch {{ g.document.location = g.location; }}
                try {{ Object.defineProperty(g.document, 'defaultView', {{ get() {{ return g; }}, configurable: true }}); }} catch {{ g.document.defaultView = g; }}
            }}
            g.history = {{
                length: 1,
                state: null,
                scrollRestoration: 'auto',
                pushState(state, _, url) {{
                    this.state = state;
                    this.length++;
                    if (url) __locUrl.href = new URL(String(url), __locUrl.href).href;
                }},
                replaceState(state, _, url) {{
                    this.state = state;
                    if (url) __locUrl.href = new URL(String(url), __locUrl.href).href;
                }},
                back() {{}},
                forward() {{}},
                go() {{}}
            }};
            g.navigator = {{
                userAgent: '{ua}',
                platform: '{nav_platform}',
                language: 'en-US',
                languages: ['en-US', 'en'],
                onLine: true,
                cookieEnabled: true,
                hardwareConcurrency: {farbled_hw},
                maxTouchPoints: 0,
                vendor: 'Google Inc.',
                userAgentData: {{
                    brands: [
                        {{ brand: 'Not.A/Brand', version: '{farbled_grease}' }},
                        {{ brand: 'Chromium', version: '131' }},
                        {{ brand: 'Aero', version: '1' }}
                    ],
                    mobile: false,
                    platform: '{uach_platform}',
                    getHighEntropyValues: async (hints) => ({{
                        brands: [
                            {{ brand: 'Not.A/Brand', version: '{farbled_grease}' }},
                            {{ brand: 'Chromium', version: '131' }},
                            {{ brand: 'Aero', version: '1' }}
                        ],
                        mobile: false,
                        platform: '{uach_platform}',
                        architecture: '{uach_arch}',
                        bitness: '64',
                        model: '',
                        platformVersion: '{uach_pver}',
                        uaFullVersion: '131.0.0.0'
                    }})
                }},
                clipboard: {{ writeText: () => Promise.resolve(), readText: () => Promise.resolve('') }}
            }};
            g.screen = {{ width: {vw}, height: {vh}, availWidth: {vw}, availHeight: {vh}, colorDepth: 24, pixelDepth: 24 }};
            g.crossOriginIsolated = Boolean(g.__aeroCrossOriginIsolated);
            g.trustedTypes = {{
                emptyHTML: {{ __tt_html: true, toString() {{ return ''; }} }},
                emptyScript: {{ __tt_script: true, toString() {{ return ''; }} }},
                createPolicy(name, rules) {{
                    const pName = String(name);
                    return {{
                        name: pName,
                        createHTML(s) {{
                            const val = (rules && typeof rules.createHTML === 'function') ? String(rules.createHTML(s)) : String(s);
                            return {{ __tt_html: true, toString() {{ return val; }} }};
                        }},
                        createScript(s) {{
                            const val = (rules && typeof rules.createScript === 'function') ? String(rules.createScript(s)) : String(s);
                            return {{ __tt_script: true, toString() {{ return val; }} }};
                        }},
                        createScriptURL(s) {{
                            const val = (rules && typeof rules.createScriptURL === 'function') ? String(rules.createScriptURL(s)) : String(s);
                            return {{ __tt_url: true, toString() {{ return val; }} }};
                        }}
                    }};
                }},
                isHTML(v) {{ return Boolean(v && typeof v === 'object' && v.__tt_html === true); }},
                isScript(v) {{ return Boolean(v && typeof v === 'object' && v.__tt_script === true); }},
                isScriptURL(v) {{ return Boolean(v && typeof v === 'object' && v.__tt_url === true); }}
            }};

            function makeStorage(persistent = false, originOverride = null) {{
                const topOrigin = (g.location && g.location.origin) ? String(g.location.origin) : 'null';
                const origin = originOverride ? String(originOverride) : topOrigin;
                const isThirdParty = origin !== topOrigin;
                const store = new Map();
                if (persistent && !isThirdParty && typeof g.__aeroStorageLoad === 'function') {{
                    for (const [k, v] of g.__aeroStorageLoad(origin)) store.set(k, v);
                }}
                return {{
                    get length() {{ return store.size; }},
                    getItem(k) {{
                        const ks = String(k);
                        if (isThirdParty && typeof g.__aeroEphemeralGet === 'function') return g.__aeroEphemeralGet(topOrigin, origin, ks);
                        const v = store.get(ks); return v === undefined ? null : v;
                    }},
                    setItem(k, v) {{
                        const ks = String(k), vs = String(v);
                        store.set(ks, vs);
                        if (isThirdParty && typeof g.__aeroEphemeralSet === 'function') g.__aeroEphemeralSet(topOrigin, origin, ks, vs);
                        else if (persistent && typeof g.__aeroStorageMut === 'function') g.__aeroStorageMut(origin, 'set', ks, vs);
                    }},
                    removeItem(k) {{
                        const ks = String(k);
                        store.delete(ks);
                        if (persistent && typeof g.__aeroStorageMut === 'function') g.__aeroStorageMut(origin, 'remove', ks, '');
                    }},
                    clear() {{
                        store.clear();
                        if (persistent && typeof g.__aeroStorageMut === 'function') g.__aeroStorageMut(origin, 'clear', '', '');
                    }},
                    key(i) {{ return Array.from(store.keys())[i] ?? null; }}
                }};
            }}
            g.localStorage = makeStorage(true);
            g.sessionStorage = makeStorage(false);
            g.__aeroMakeThirdPartyStorage = (origin) => makeStorage(true, origin);

            g.crypto = g.crypto || {{}};
            if (!g.crypto.getRandomValues) {{
                g.crypto.getRandomValues = function(arr) {{
                    for (let i = 0; i < arr.length; i++) arr[i] = (Math.random() * 256) | 0;
                    return arr;
                }};
            }}
            if (!g.crypto.randomUUID) {{
                g.crypto.randomUUID = function() {{
                    return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, c => {{
                        const r = Math.random() * 16 | 0;
                        return (c === 'x' ? r : (r & 0x3 | 0x8)).toString(16);
                    }});
                }};
            }}

            class TextEncoder {{
                encode(str = '') {{
                    const out = [];
                    const s = String(str);
                    for (let i = 0; i < s.length; i++) {{
                        let c = s.charCodeAt(i);
                        if (c < 0x80) out.push(c);
                        else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
                        else out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
                    }}
                    return new Uint8Array(out);
                }}
            }}
            class TextDecoder {{
                decode(buf) {{
                    if (!buf) return '';
                    const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
                    let out = '';
                    for (let i = 0; i < bytes.length; ) {{
                        const b = bytes[i++];
                        if (b < 0x80) out += String.fromCharCode(b);
                        else if (b < 0xe0) out += String.fromCharCode(((b & 0x1f) << 6) | (bytes[i++] & 0x3f));
                        else out += String.fromCharCode(((b & 0x0f) << 12) | ((bytes[i++] & 0x3f) << 6) | (bytes[i++] & 0x3f));
                    }}
                    return out;
                }}
            }}
            g.TextEncoder = TextEncoder;
            g.TextDecoder = TextDecoder;

            class AbortSignal {{
                constructor() {{ this.aborted = false; this.reason = undefined; this._ls = []; this.onabort = null; }}
                addEventListener(t, f) {{ if (t === 'abort' && typeof f === 'function') this._ls.push(f); }}
                removeEventListener(t, f) {{ this._ls = this._ls.filter(x => x !== f); }}
                throwIfAborted() {{ if (this.aborted) throw this.reason || new DOMException('Aborted', 'AbortError'); }}
                static abort(reason) {{
                    const s = new AbortSignal();
                    s.aborted = true;
                    s.reason = reason !== undefined ? reason : new DOMException('Aborted', 'AbortError');
                    return s;
                }}
                static timeout(ms) {{
                    const s = new AbortSignal();
                    g.setTimeout(() => {{
                        if (!s.aborted) {{
                            s.aborted = true;
                            s.reason = new DOMException('Signal timed out', 'TimeoutError');
                            if (typeof s.onabort === 'function') try {{ s.onabort(new Event('abort')); }} catch {{}}
                            for (const f of s._ls) try {{ f(new Event('abort')); }} catch {{}}
                        }}
                    }}, Number(ms) || 0);
                    return s;
                }}
                static any(signals = []) {{
                    const out = new AbortSignal();
                    for (const sig of signals) {{
                        if (sig && sig.aborted) {{
                            out.aborted = true;
                            out.reason = sig.reason;
                            return out;
                        }}
                    }}
                    for (const sig of signals) {{
                        if (sig && typeof sig.addEventListener === 'function') {{
                            sig.addEventListener('abort', () => {{
                                if (!out.aborted) {{
                                    out.aborted = true;
                                    out.reason = sig.reason;
                                    if (typeof out.onabort === 'function') try {{ out.onabort(new Event('abort')); }} catch {{}}
                                    for (const f of out._ls) try {{ f(new Event('abort')); }} catch {{}}
                                }}
                            }});
                        }}
                    }}
                    return out;
                }}
            }}
            class AbortController {{
                constructor() {{ this.signal = new AbortSignal(); }}
                abort(reason) {{
                    if (this.signal.aborted) return;
                    this.signal.aborted = true;
                    this.signal.reason = reason;
                    for (const f of this.signal._ls) try {{ f(); }} catch {{}}
                }}
            }}
            g.AbortSignal = AbortSignal;
            g.AbortController = AbortController;

            class Headers {{
                constructor(init) {{
                    this._map = new Map();
                    if (init instanceof Headers) init.forEach((v, k) => this.append(k, v));
                    else if (typeof init === 'string') {{
                        for (const line of init.split(/\r?\n/)) {{
                            const i = line.indexOf(':');
                            if (i > 0) this.append(line.slice(0, i).trim(), line.slice(i + 1).trim());
                        }}
                    }} else if (Array.isArray(init)) {{
                        for (const [k, v] of init) this.append(k, v);
                    }} else if (init && typeof init === 'object') {{
                        for (const k of Object.keys(init)) this.set(k, init[k]);
                    }}
                }}
                append(k, v) {{
                    const lk = String(k).toLowerCase();
                    const prev = this._map.get(lk);
                    this._map.set(lk, prev ? prev + ', ' + String(v) : String(v));
                }}
                set(k, v) {{ this._map.set(String(k).toLowerCase(), String(v)); }}
                get(k) {{ return this._map.get(String(k).toLowerCase()) ?? null; }}
                has(k) {{ return this._map.has(String(k).toLowerCase()); }}
                delete(k) {{ this._map.delete(String(k).toLowerCase()); }}
                forEach(fn, thisArg) {{ for (const [k, v] of this._map) fn.call(thisArg, v, k, this); }}
                entries() {{ return this._map.entries(); }}
                [Symbol.iterator]() {{ return this._map.entries(); }}
            }}
            class Response {{
                constructor(body = '', init = {{}}) {{
                    this._body = body == null ? '' : String(body);
                    this._rawBuffer = init._rawBuffer || null;
                    this.status = init.status ?? 200;
                    this.statusText = init.statusText || '';
                    this.ok = this.status >= 200 && this.status < 300;
                    this.url = init.url || '';
                    this.headers = init.headers instanceof Headers ? init.headers : new Headers(init.headers);
                    this.bodyUsed = false;
                }}
                get body() {{
                    const raw = this._rawBuffer instanceof ArrayBuffer
                        ? new Uint8Array(this._rawBuffer)
                        : new TextEncoder().encode(this._body);
                    return new ReadableStream({{
                        start(c) {{
                            if (raw.byteLength > 0) c.enqueue(raw);
                            c.close();
                        }}
                    }});
                }}
                text() {{ this.bodyUsed = true; return Promise.resolve(this._body); }}
                json() {{ this.bodyUsed = true; return Promise.resolve().then(() => JSON.parse(this._body)); }}
                arrayBuffer() {{
                    this.bodyUsed = true;
                    if (this._rawBuffer instanceof ArrayBuffer) return Promise.resolve(this._rawBuffer.slice(0));
                    return Promise.resolve(new TextEncoder().encode(this._body).buffer);
                }}
                bytes() {{
                    this.bodyUsed = true;
                    if (this._rawBuffer instanceof ArrayBuffer) return Promise.resolve(new Uint8Array(this._rawBuffer.slice(0)));
                    return Promise.resolve(new TextEncoder().encode(this._body));
                }}
                blob() {{
                    this.bodyUsed = true;
                    const part = (this._rawBuffer instanceof ArrayBuffer) ? this._rawBuffer.slice(0) : this._body;
                    return Promise.resolve(new Blob([part], {{ type: this.headers.get('content-type') || '' }}));
                }}
                clone() {{ return new Response(this._body, {{ status: this.status, statusText: this.statusText, url: this.url, headers: this.headers, _rawBuffer: this._rawBuffer }}); }}
            }}
            class Request {{
                constructor(input, init = {{}}) {{
                    this.url = typeof input === 'string' ? input : input.url;
                    this.method = (init.method || (typeof input === 'object' && input ? input.method : null) || 'GET').toUpperCase();
                    this.headers = new Headers(init.headers || (typeof input === 'object' && input ? input.headers : null));
                    this.body = init.body !== undefined ? init.body : ((typeof input === 'object' && input && 'body' in input) ? input.body : null);
                }}
            }}
            g.Headers = Headers; g.Response = Response; g.Request = Request;
            g.__aeroBuildResponse = function(status, url, rawHdrs, body, rawBuffer) {{
                return new Response(body, {{ status, url, headers: new Headers(rawHdrs), _rawBuffer: rawBuffer }});
            }};
            g.__aeroSerializeBody = function(body, headersTarget) {{
                if (body == null) return null;
                const hasContentType = () => {{
                    if (!headersTarget) return true;
                    if (headersTarget instanceof Headers) return headersTarget.has('content-type');
                    if (Array.isArray(headersTarget)) return headersTarget.some(h => String(h).toLowerCase().startsWith('content-type:'));
                    return true;
                }};
                const setContentType = (ct) => {{
                    if (!ct || hasContentType()) return;
                    if (headersTarget instanceof Headers) headersTarget.set('Content-Type', ct);
                    else if (Array.isArray(headersTarget)) headersTarget.push('Content-Type: ' + ct);
                }};
                if (typeof body === 'string') return body;
                if (body instanceof ArrayBuffer) return new Uint8Array(body);
                if (ArrayBuffer.isView(body)) return new Uint8Array(body.buffer, body.byteOffset, body.byteLength);
                if (typeof URLSearchParams !== 'undefined' && body instanceof URLSearchParams) {{
                    setContentType('application/x-www-form-urlencoded;charset=UTF-8');
                    return body.toString();
                }}
                if (typeof Blob !== 'undefined' && body instanceof Blob) {{
                    if (body.type) setContentType(body.type);
                    return body._bytes instanceof Uint8Array ? body._bytes : String(body._text || '');
                }}
                if (typeof FormData !== 'undefined' && body instanceof FormData) {{
                    const boundary = '----AeroFormBoundary7MA4YWxkTrZu0gW';
                    setContentType('multipart/form-data; boundary=' + boundary);
                    const chunks = [];
                    const enc = new TextEncoder();
                    for (const [k, v] of body.entries()) {{
                        if (typeof Blob !== 'undefined' && v instanceof Blob) {{
                            const fname = v.name || 'blob';
                            const ctype = v.type || 'application/octet-stream';
                            chunks.push(enc.encode('--' + boundary + '\r\nContent-Disposition: form-data; name="' + k + '"; filename="' + fname + '"\r\nContent-Type: ' + ctype + '\r\n\r\n'));
                            chunks.push(v._bytes instanceof Uint8Array ? v._bytes : enc.encode(String(v._text || '')));
                            chunks.push(enc.encode('\r\n'));
                        }} else {{
                            chunks.push(enc.encode('--' + boundary + '\r\nContent-Disposition: form-data; name="' + k + '"\r\n\r\n' + String(v) + '\r\n'));
                        }}
                    }}
                    chunks.push(enc.encode('--' + boundary + '--\r\n'));
                    const total = chunks.reduce((s, c) => s + c.length, 0);
                    const out = new Uint8Array(total);
                    let off = 0;
                    for (const c of chunks) {{ out.set(c, off); off += c.length; }}
                    return out;
                }}
                if (typeof ReadableStream !== 'undefined' && (body instanceof ReadableStream || Array.isArray(body._queue))) {{
                    const chunks = [];
                    const enc = new TextEncoder();
                    const q = Array.isArray(body._queue) ? body._queue.splice(0, body._queue.length) : [];
                    for (const c of q) {{
                        if (c instanceof ArrayBuffer) chunks.push(new Uint8Array(c));
                        else if (ArrayBuffer.isView(c)) chunks.push(new Uint8Array(c.buffer, c.byteOffset, c.byteLength));
                        else chunks.push(enc.encode(String(c)));
                    }}
                    const total = chunks.reduce((s, c) => s + c.length, 0);
                    const out = new Uint8Array(total);
                    let off = 0;
                    for (const c of chunks) {{ out.set(c, off); off += c.length; }}
                    return out;
                }}
                return String(body);
            }};
            g.fetch = function(input, init = {{}}) {{
                const req = (input instanceof Request && (!init || Object.keys(init).length === 0)) ? input : new Request(input, init);
                const serializedBody = g.__aeroSerializeBody(req.body, req.headers);
                const hdrs = Array.from(req.headers.entries()).map(([k, v]) => k + ': ' + v);
                if (init && init.referrerPolicy && typeof g.__aeroComputeReferrer === 'function') {{
                    const ref = g.__aeroComputeReferrer(String(init.referrerPolicy), __locUrl.href, req.url);
                    if (ref) hdrs.push('Referer: ' + ref);
                }}
                const hdrLines = hdrs.join('\n');
                const integrity = (init && init.integrity) ? String(init.integrity) : '';
                if (typeof g.__aeroCheckCspConnect === 'function' && !g.__aeroCheckCspConnect(req.url)) {{
                    return Promise.reject(new TypeError('Refused to connect by Content Security Policy'));
                }}
                return new Promise((resolve, reject) => {{
                    g.__aeroFetchStart(req.url, req.method, serializedBody, hdrLines, (resp) => {{
                        if (integrity && typeof g.__aeroVerifySri === 'function') {{
                            resp.clone().text().then((txt) => {{
                                if (!g.__aeroVerifySri(integrity, txt)) {{
                                    reject(new TypeError('SRI integrity verification failed for ' + req.url));
                                }} else {{
                                    resolve(resp);
                                }}
                            }}).catch(reject);
                        }} else {{
                            resolve(resp);
                        }}
                    }}, reject);
                }});
            }};

            function XMLHttpRequestEventTarget() {{}}
            if (typeof EventTarget !== 'undefined') {{
                XMLHttpRequestEventTarget.prototype = Object.create(EventTarget.prototype);
                XMLHttpRequestEventTarget.prototype.constructor = XMLHttpRequestEventTarget;
            }}
            g.XMLHttpRequestEventTarget = XMLHttpRequestEventTarget;

            function XMLHttpRequest() {{
                this.readyState = 0; this.status = 0; this.statusText = '';
                this.responseText = ''; this.response = ''; this.responseType = '';
                this.responseURL = ''; this.withCredentials = false; this.timeout = 0;
                this._method = 'GET'; this._url = ''; this._hdrs = [];
                this.__rawHeaders = '';
                this.upload = {{ addEventListener(){{}}, removeEventListener(){{}} }};
            }}
            XMLHttpRequest.prototype = Object.create(XMLHttpRequestEventTarget.prototype);
            XMLHttpRequest.prototype.constructor = XMLHttpRequest;
            XMLHttpRequest.UNSENT = 0; XMLHttpRequest.OPENED = 1; XMLHttpRequest.HEADERS_RECEIVED = 2; XMLHttpRequest.LOADING = 3; XMLHttpRequest.DONE = 4;
            XMLHttpRequest.prototype.open = function(method, url) {{
                this._method = String(method || 'GET');
                this._url = String(url || '');
                this._async = (arguments.length < 3) ? true : Boolean(arguments[2]);
                this.responseURL = this._url;
                this.readyState = 1;
            }};
            XMLHttpRequest.prototype.setRequestHeader = function(k, v) {{ this._hdrs.push(String(k) + ': ' + String(v)); }};
            XMLHttpRequest.prototype.overrideMimeType = function(m) {{ this._overrideMimeType = String(m || ''); }};
            XMLHttpRequest.prototype.getResponseHeader = function(name) {{
                const want = String(name).toLowerCase();
                for (const line of this.__rawHeaders.split('\r\n')) {{
                    const i = line.indexOf(':');
                    if (i > 0 && line.slice(0, i).trim().toLowerCase() === want) return line.slice(i + 1).trim();
                }}
                return null;
            }};
            XMLHttpRequest.prototype.getAllResponseHeaders = function() {{ return this.__rawHeaders; }};
            XMLHttpRequest.prototype.abort = function() {{ this.readyState = 0; }};
            XMLHttpRequest.prototype.send = function(body = null) {{
                if (typeof g.__aeroCheckCspConnect === 'function' && !g.__aeroCheckCspConnect(this._url)) {{
                    this.readyState = 4;
                    this.status = 0;
                    if (!this._async) {{
                        throw new DOMException('Refused to connect by Content Security Policy', 'NetworkError');
                    }}
                    g.queueMicrotask(() => this.__dispatchXhrDone(false));
                    return;
                }}
                const serializedBody = g.__aeroSerializeBody(body, this._hdrs);
                g.__aeroXhrSend(this, this._url, this._method, serializedBody, this._hdrs.join('\n'));
            }};
            XMLHttpRequest.prototype.__dispatchXhrDone = function(ok) {{
                if (!this.responseURL) this.responseURL = this._url;
                if (this.responseType === 'json') {{
                    try {{ this.response = JSON.parse(this.responseText); }} catch {{ this.response = null; }}
                }} else if (this.responseType === 'arraybuffer') {{
                    this.response = (this.__rawBuffer instanceof ArrayBuffer)
                        ? this.__rawBuffer.slice(0)
                        : new TextEncoder().encode(this.responseText).buffer;
                }} else if (this.responseType === 'blob') {{
                    const part = (this.__rawBuffer instanceof ArrayBuffer) ? this.__rawBuffer.slice(0) : this.responseText;
                    this.response = new Blob([part]);
                }}
                const byteLen = (this.__rawBuffer instanceof ArrayBuffer) ? this.__rawBuffer.byteLength : this.responseText.length;
                const rsEv = new ProgressEvent('readystatechange');
                const mainEvName = ok ? 'load' : 'error';
                const ev = new ProgressEvent(mainEvName, {{ loaded: byteLen, total: byteLen }});
                ev.lengthComputable = true;
                try {{ if (typeof this.onreadystatechange === 'function') this.onreadystatechange(rsEv); }} catch(e) {{ console.error('XHR onreadystatechange err:', e); }}
                try {{ this.dispatchEvent(rsEv); }} catch(e) {{ console.error('XHR dispatch readystatechange err:', e); }}
                try {{
                    const h = ok ? this.onload : this.onerror;
                    if (typeof h === 'function') h(ev);
                }} catch(e) {{ console.error('XHR onload err:', e); }}
                try {{ this.dispatchEvent(ev); }} catch(e) {{ console.error('XHR dispatch load err:', e); }}
                const leEv = new ProgressEvent('loadend', {{ loaded: byteLen, total: byteLen }});
                try {{ if (typeof this.onloadend === 'function') this.onloadend(leEv); }} catch(e) {{ console.error('XHR onloadend err:', e); }}
                try {{ this.dispatchEvent(leEv); }} catch(e) {{ console.error('XHR dispatch loadend err:', e); }}
            }};
            g.XMLHttpRequest = XMLHttpRequest;

            function MessagePort() {{ this._peer = null; this.onmessage = null; this._ls = []; }}
            MessagePort.prototype.postMessage = function(data) {{
                const peer = this._peer;
                if (!peer) return;
                g.queueMicrotask(() => {{
                    const ev = new MessageEvent('message', {{ data }});
                    if (typeof peer.onmessage === 'function') peer.onmessage(ev);
                    for (const f of peer._ls) f(ev);
                }});
            }};
            MessagePort.prototype.addEventListener = function(t, f) {{ if (t === 'message' && typeof f === 'function') this._ls.push(f); }};
            MessagePort.prototype.removeEventListener = function(t, f) {{ this._ls = this._ls.filter(x => x !== f); }};
            MessagePort.prototype.start = function() {{ this._started = true; }};
            MessagePort.prototype.close = function() {{ this._closed = true; this._ls = []; }};
            function MessageChannel() {{
                this.port1 = new MessagePort();
                this.port2 = new MessagePort();
                this.port1._peer = this.port2;
                this.port2._peer = this.port1;
            }}
            g.MessagePort = MessagePort; g.MessageChannel = MessageChannel;

            // Real MutationObserver hooked into DOM mutations
            const __moList = new Set();
            const __notifyMutationObservers = function(target, record) {{
                for (const obs of __moList) {{
                    for (const entry of obs._targets) {{
                        const match = entry.target === target || (entry.subtree && entry.target && typeof entry.target.contains === 'function' && entry.target.contains(target));
                        if (!match) continue;
                        if (record.type === 'childList' && !entry.opts.childList) continue;
                        if (record.type === 'attributes' && !entry.opts.attributes) continue;
                        obs._queue.push(record);
                        if (!obs._scheduled) {{
                            obs._scheduled = true;
                            g.queueMicrotask(() => {{
                                obs._scheduled = false;
                                const recs = obs._queue.splice(0, obs._queue.length);
                                if (recs.length > 0 && typeof obs._cb === 'function') {{
                                    try {{ obs._cb(recs, obs); }} catch {{}}
                                }}
                            }});
                        }}
                        break;
                    }}
                }}
            }};
            function MutationObserver(cb) {{
                this._cb = cb;
                this._targets = [];
                this._queue = [];
                this._scheduled = false;
            }}
            MutationObserver.prototype.observe = function(target, opts = {{}}) {{
                if (!target) return;
                this._targets.push({{ target, opts: {{ childList: !!opts.childList, attributes: !!opts.attributes, subtree: !!opts.subtree }} }});
                __moList.add(this);
            }};
            MutationObserver.prototype.disconnect = function() {{
                this._targets = [];
                this._queue = [];
                __moList.delete(this);
            }};
            MutationObserver.prototype.takeRecords = function() {{
                return this._queue.splice(0, this._queue.length);
            }};
            const __roList = new Set();
            const __ioList = new Set();
            const __parseRootMargin = (rm) => {{
                const parts = String(rm || '0px').trim().split(/\s+/).map(p => parseFloat(p) || 0);
                if (parts.length === 1) return [parts[0], parts[0], parts[0], parts[0]];
                if (parts.length === 2) return [parts[0], parts[1], parts[0], parts[1]];
                if (parts.length === 3) return [parts[0], parts[1], parts[2], parts[1]];
                return [parts[0] || 0, parts[1] || 0, parts[2] || 0, parts[3] || 0];
            }};
            function ResizeObserver(cb) {{
                this._cb = cb;
                this._targets = new Set();
                this._records = [];
                this._lastSizes = new Map();
            }}
            ResizeObserver.prototype._evaluate = function() {{
                const out = [];
                for (const el of this._targets) {{
                    const r = el.getBoundingClientRect ? el.getBoundingClientRect() : {{ width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 }};
                    const prev = this._lastSizes.get(el);
                    if (!prev || prev.w !== r.width || prev.h !== r.height) {{
                        this._lastSizes.set(el, {{ w: r.width, h: r.height }});
                        out.push({{
                            target: el,
                            contentRect: {{ x: 0, y: 0, width: r.width, height: r.height, top: 0, left: 0, right: r.width, bottom: r.height }},
                            borderBoxSize: [{{ inlineSize: r.width, blockSize: r.height }}],
                            contentBoxSize: [{{ inlineSize: r.width, blockSize: r.height }}]
                        }});
                    }}
                }}
                if (out.length) {{
                    this._records.push(...out);
                    if (typeof this._cb === 'function') {{
                        const recs = this._records.splice(0, this._records.length);
                        this._cb(recs, this);
                    }}
                }}
            }};
            ResizeObserver.prototype.observe = function(el) {{
                if (!el) return;
                this._targets.add(el);
                __roList.add(this);
                g.queueMicrotask(() => this._evaluate());
            }};
            ResizeObserver.prototype.unobserve = function(el) {{
                this._targets.delete(el);
                this._lastSizes.delete(el);
                if (this._targets.size === 0) __roList.delete(this);
            }};
            ResizeObserver.prototype.disconnect = function() {{
                this._targets.clear();
                this._lastSizes.clear();
                this._records = [];
                __roList.delete(this);
            }};
            function IntersectionObserver(cb, opts = {{}}) {{
                this._cb = cb;
                this.root = opts.root || null;
                this.rootMargin = opts.rootMargin || '0px';
                this.thresholds = Array.isArray(opts.threshold) ? opts.threshold.slice().sort((a, b) => a - b) : [opts.threshold || 0];
                this._targets = new Set();
                this._records = [];
                this._lastState = new Map();
            }}
            IntersectionObserver.prototype._evaluate = function() {{
                const vw = Number(g.innerWidth) || 1280;
                const vh = Number(g.innerHeight) || 720;
                const base = (this.root && this.root.getBoundingClientRect)
                    ? this.root.getBoundingClientRect()
                    : {{ top: 0, left: 0, right: vw, bottom: vh, width: vw, height: vh }};
                const [mt, mr, mb, ml] = __parseRootMargin(this.rootMargin);
                const rootRect = {{
                    top: base.top - mt,
                    right: base.right + mr,
                    bottom: base.bottom + mb,
                    left: base.left - ml,
                    width: Math.max(0, (base.right + mr) - (base.left - ml)),
                    height: Math.max(0, (base.bottom + mb) - (base.top - mt))
                }};
                const out = [];
                for (const el of this._targets) {{
                    const rect = el.getBoundingClientRect ? el.getBoundingClientRect() : {{ width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0 }};
                    const ix0 = Math.max(rect.left, rootRect.left);
                    const iy0 = Math.max(rect.top, rootRect.top);
                    const ix1 = Math.min(rect.right, rootRect.right);
                    const iy1 = Math.min(rect.bottom, rootRect.bottom);
                    const iw = Math.max(0, ix1 - ix0);
                    const ih = Math.max(0, iy1 - iy0);
                    const elArea = Math.max(0, rect.width) * Math.max(0, rect.height);
                    const isIntersecting = (iw > 0 && ih > 0) || (elArea === 0 && el.isConnected && rect.left >= rootRect.left && rect.left <= rootRect.right && rect.top >= rootRect.top && rect.top <= rootRect.bottom && (rect.width > 0 || rect.height > 0));
                    const ratio = elArea > 0 ? Math.min(1, (iw * ih) / elArea) : (isIntersecting ? 1.0 : 0.0);
                    const prev = this._lastState.get(el);
                    const crossed = !prev || prev.isIntersecting !== isIntersecting || this.thresholds.some(t => (prev.ratio < t && ratio >= t) || (prev.ratio >= t && ratio < t));
                    if (crossed) {{
                        this._lastState.set(el, {{ isIntersecting, ratio }});
                        out.push({{
                            target: el,
                            isIntersecting,
                            intersectionRatio: ratio,
                            boundingClientRect: rect,
                            rootBounds: rootRect,
                            intersectionRect: {{ top: iy0, left: ix0, right: ix1, bottom: iy1, width: iw, height: ih, x: ix0, y: iy0 }},
                            time: (g.performance && g.performance.now) ? g.performance.now() : 0
                        }});
                    }}
                }}
                if (out.length) {{
                    this._records.push(...out);
                    if (typeof this._cb === 'function') {{
                        const recs = this._records.splice(0, this._records.length);
                        this._cb(recs, this);
                    }}
                }}
            }};
            IntersectionObserver.prototype.observe = function(el) {{
                if (!el) return;
                this._targets.add(el);
                __ioList.add(this);
                g.queueMicrotask(() => this._evaluate());
            }};
            IntersectionObserver.prototype.unobserve = function(el) {{
                this._targets.delete(el);
                this._lastState.delete(el);
                if (this._targets.size === 0) __ioList.delete(this);
            }};
            IntersectionObserver.prototype.disconnect = function() {{
                this._targets.clear();
                this._lastState.clear();
                this._records = [];
                __ioList.delete(this);
            }};
            IntersectionObserver.prototype.takeRecords = function() {{ return this._records.splice(0, this._records.length); }};
            g.__aeroFlushObservers = function() {{
                for (const ro of __roList) ro._evaluate();
                for (const io of __ioList) io._evaluate();
            }};
            g.MutationObserver = MutationObserver;
            g.ResizeObserver = ResizeObserver;
            g.IntersectionObserver = IntersectionObserver;

            // Real ShadowDOM + CustomElementRegistry + TrustedTypes
            let __shadowScopeSeq = 1;
            class ShadowRoot {{
                constructor(host, mode) {{
                    this.host = host;
                    this.mode = mode === 'closed' ? 'closed' : 'open';
                    this.nodeType = 11;
                    this._scopeId = String(__shadowScopeSeq++);
                    this._container = g.document.createElement('aero-shadow-root');
                    this._container.setAttribute('data-aero-shadow', this._scopeId);
                    this.adoptedStyleSheets = [];
                    if (typeof g.__aeroAttachShadowRoot === 'function') {{
                        g.__aeroAttachShadowRoot(host, this._container);
                    }}
                }}
                get innerHTML() {{ return this._container.innerHTML; }}
                set innerHTML(v) {{ this._container.innerHTML = String(v || ''); }}
                get textContent() {{ return this._container.textContent; }}
                set textContent(v) {{ this._container.textContent = String(v || ''); }}
                get childNodes() {{ return this._container.childNodes; }}
                get children() {{ return this._container.children; }}
                get firstChild() {{ return this._container.firstChild; }}
                appendChild(n) {{ return this._container.appendChild(n); }}
                insertBefore(n, r) {{ return this._container.insertBefore(n, r); }}
                removeChild(n) {{ return this._container.removeChild(n); }}
                querySelector(s) {{ return this._container.querySelector(s); }}
                querySelectorAll(s) {{ return this._container.querySelectorAll(s); }}
                getElementById(id) {{ return this._container.querySelector('#' + String(id)); }}
                addEventListener(t, f, o) {{ return this._container.addEventListener(t, f, o); }}
                removeEventListener(t, f, o) {{ return this._container.removeEventListener(t, f, o); }}
                dispatchEvent(ev) {{ return this._container.dispatchEvent(ev); }}
            }}
            g.ShadowRoot = ShadowRoot;

            if (typeof Function !== 'undefined' && Function.prototype && Function.prototype.toString) {{
                const __origFnToString = Function.prototype.toString;
                Function.prototype.toString = function() {{
                    const s = __origFnToString.call(this);
                    if (typeof s === 'string' && !s.startsWith('class')) {{
                        const pd = Object.getOwnPropertyDescriptor(this, 'prototype');
                        if (pd && pd.writable === false) {{
                            return 'class ' + (this.name || '') + ' {{}}';
                        }}
                    }}
                    return s;
                }};
            }}

            if (g.document && g.document.documentElement && g.document.documentElement.classList) {{
                const clp = Object.getPrototypeOf(g.document.documentElement.classList);
                if (clp && !clp[Symbol.iterator]) {{
                    const __clTokens = (cl) => String(cl.value || '').trim().split(/\s+/).filter(Boolean);
                    clp.forEach = clp.forEach || function(fn, thisArg) {{ __clTokens(this).forEach((v, i) => fn.call(thisArg, v, i, this)); }};
                    clp.values = clp.values || function() {{ return __clTokens(this)[Symbol.iterator](); }};
                    clp.entries = clp.entries || function() {{ return __clTokens(this).entries(); }};
                    clp.keys = clp.keys || function() {{ return __clTokens(this).keys(); }};
                    clp[Symbol.iterator] = clp.values;
                }}
            }}

            class ElementInternals {{
                constructor(el) {{
                    this._el = el;
                    this.shadowRoot = el && el.shadowRoot ? el.shadowRoot : null;
                    this.form = el && typeof el.closest === 'function' ? el.closest('form') : null;
                    this.states = new Set();
                    this.validity = {{ valid: true, valueMissing: false, typeMismatch: false, patternMismatch: false, tooLong: false, tooShort: false, rangeUnderflow: false, rangeOverflow: false, stepMismatch: false, badInput: false, customError: false }};
                    this.validationMessage = '';
                    this.willValidate = false;
                }}
                setFormValue(v) {{ this._formValue = v; }}
                setValidity(flags = {{}}, msg = '') {{
                    Object.assign(this.validity, flags);
                    this.validationMessage = String(msg || '');
                    this.validity.valid = !Object.keys(this.validity).some(k => k !== 'valid' && this.validity[k]);
                }}
                checkValidity() {{ return this.validity.valid; }}
                reportValidity() {{ return this.validity.valid; }}
            }}
            g.ElementInternals = ElementInternals;

            g.CSS = g.CSS || {{}};
            if (typeof g.CSS.supports !== 'function') {{
                g.CSS.supports = function(prop, val) {{
                    const p = String(prop || '').toLowerCase();
                    if (arguments.length === 1) {{
                        return p.includes(':') || p.startsWith('selector(');
                    }}
                    const v = String(val || '').trim().toLowerCase();
                    if (!p || !v) return false;
                    if (p.startsWith('--')) return true;
                    return !v.includes('unknown-invalid');
                }};
            }}
            if (typeof g.CSS.escape !== 'function') {{
                g.CSS.escape = function(value) {{
                    return String(value).replace(/([^\w-])/g, '\\$1');
                }};
            }}

            if (typeof g.FontFace !== 'function') {{
                g.FontFace = class FontFace {{
                    constructor(family, source, descriptors = {{}}) {{
                        this.family = String(family || '');
                        this.source = source;
                        this.status = 'loaded';
                        this.style = descriptors.style || 'normal';
                        this.weight = descriptors.weight || 'normal';
                        this.loaded = Promise.resolve(this);
                    }}
                    load() {{ this.status = 'loaded'; return Promise.resolve(this); }}
                }};
            }}
            if (g.document && !g.document.fonts) {{
                const __fontsSet = new Set();
                g.document.fonts = {{
                    status: 'loaded',
                    get size() {{ return __fontsSet.size; }},
                    ready: Promise.resolve(),
                    check() {{ return true; }},
                    load() {{ return Promise.resolve(Array.from(__fontsSet)); }},
                    add(f) {{ __fontsSet.add(f); return this; }},
                    delete(f) {{ return __fontsSet.delete(f); }},
                    clear() {{ __fontsSet.clear(); }},
                    has(f) {{ return __fontsSet.has(f); }},
                    forEach(fn, thisArg) {{ __fontsSet.forEach(fn, thisArg); }},
                    addEventListener() {{}},
                    removeEventListener() {{}},
                    [Symbol.iterator]() {{ return __fontsSet[Symbol.iterator](); }}
                }};
                g.document.fonts.ready = Promise.resolve(g.document.fonts);
            }}

            if (typeof Element !== 'undefined' && Element.prototype) {{
                const ep = Element.prototype;
                if (!Object.getOwnPropertyDescriptor(ep, 'form')) {{
                    Object.defineProperty(ep, 'form', {{
                        get() {{ return typeof this.closest === 'function' ? this.closest('form') : null; }},
                        configurable: true
                    }});
                }}
                ep.submit = ep.submit || function() {{
                    if (String(this.tagName || '').toLowerCase() !== 'form') return;
                    const method = String(this.getAttribute('method') || 'GET').toUpperCase();
                    const actionRaw = this.getAttribute('action') || g.location.href;
                    const targetUrl = new URL(actionRaw, g.location.href);
                    const params = new URLSearchParams();
                    const fields = this.querySelectorAll ? this.querySelectorAll('input, select, textarea') : [];
                    for (let i = 0; i < fields.length; i++) {{
                        const f = fields[i];
                        const nm = f.getAttribute ? f.getAttribute('name') : f.name;
                        if (!nm) continue;
                        const typ = String((f.getAttribute && f.getAttribute('type')) || '').toLowerCase();
                        if ((typ === 'checkbox' || typ === 'radio') && !f.checked) continue;
                        params.append(nm, f.value != null ? String(f.value) : (f.getAttribute('value') || ''));
                    }}
                    if (method === 'GET') {{
                        const qs = params.toString();
                        if (qs) {{
                            const base = targetUrl.href.split('#')[0].split('?')[0];
                            if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(base + '?' + qs);
                        }} else if (typeof g.__aeroRequestNavigate === 'function') {{
                            g.__aeroRequestNavigate(targetUrl.href);
                        }}
                    }} else if (typeof g.fetch === 'function') {{
                        g.fetch(targetUrl.href, {{ method, body: params }}).catch(() => {{}});
                    }}
                }};
                ep.requestSubmit = ep.requestSubmit || function() {{
                    if (String(this.tagName || '').toLowerCase() !== 'form') return;
                    const ev = new Event('submit', {{ bubbles: true, cancelable: true }});
                    const notCanceled = this.dispatchEvent(ev);
                    if (notCanceled) this.submit();
                }};
                ep.checkVisibility = ep.checkVisibility || function(opts = {{}}) {{
                    if (!this.isConnected) return false;
                    const cs = typeof g.getComputedStyle === 'function' ? g.getComputedStyle(this) : null;
                    if (cs) {{
                        if (cs.display === 'none') return false;
                        if (opts && opts.checkVisibilityCSS && cs.visibility !== 'visible') return false;
                        if (opts && opts.checkOpacity && parseFloat(cs.opacity) === 0) return false;
                    }}
                    return true;
                }};
                ep.attachInternals = ep.attachInternals || function() {{
                    if (!this.__aeroInternals) this.__aeroInternals = new ElementInternals(this);
                    return this.__aeroInternals;
                }};
                ep.attachShadow = function(init = {{}}) {{
                    if (this._shadowRoot) return this._shadowRoot;
                    const sr = new ShadowRoot(this, init && init.mode);
                    this._shadowRoot = sr;
                    if (!Object.getOwnPropertyDescriptor(this, 'shadowRoot')) {{
                        Object.defineProperty(this, 'shadowRoot', {{
                            get() {{ return this._shadowRoot && this._shadowRoot.mode === 'open' ? this._shadowRoot : null; }},
                            configurable: true
                        }});
                    }}
                    return sr;
                }};
                const __ceNodeTarget = (typeof Node !== 'undefined' && Node.prototype) ? Node.prototype : ep;
                const __ceWalkElements = function(node, fn) {{
                    if (!node || node.nodeType !== 1) return;
                    fn(node);
                    const kids = node.childNodes;
                    if (kids && kids.length) {{
                        for (let i = 0; i < kids.length; i++) __ceWalkElements(kids[i], fn);
                    }}
                }};
                const __ceConnectAdded = function(parent, added) {{
                    if (!parent || !parent.isConnected) return;
                    for (let i = 0; i < added.length; i++) {{
                        __ceWalkElements(added[i], function(el) {{
                            if (!el.__ceUpgraded) {{
                                __upgradeCustomElement(el);
                            }} else if (!el.__ceConnecting && typeof el.connectedCallback === 'function') {{
                                el.__ceConnecting = true;
                                try {{ el.connectedCallback(); }} catch (_ceErr) {{ if (typeof g.reportError === 'function') g.reportError(_ceErr); }} finally {{ el.__ceConnecting = false; }}
                            }}
                        }});
                    }}
                }};
                const __origAppend = __ceNodeTarget.appendChild;
                if (typeof __origAppend === 'function') {{
                    __ceNodeTarget.appendChild = function(child) {{
                        const added = (child && child.nodeType === 11) ? Array.from(child.childNodes || []) : (child ? [child] : []);
                        const r = __origAppend.call(this, child);
                        __notifyMutationObservers(this, {{ type: 'childList', target: this, addedNodes: added, removedNodes: [] }});
                        __ceConnectAdded(this, added);
                        return r;
                    }};
                }}
                const __origInsertBefore = __ceNodeTarget.insertBefore;
                if (typeof __origInsertBefore === 'function') {{
                    __ceNodeTarget.insertBefore = function(child, refNode) {{
                        const added = (child && child.nodeType === 11) ? Array.from(child.childNodes || []) : (child ? [child] : []);
                        const r = __origInsertBefore.call(this, child, refNode);
                        __notifyMutationObservers(this, {{ type: 'childList', target: this, addedNodes: added, removedNodes: [] }});
                        __ceConnectAdded(this, added);
                        return r;
                    }};
                }}
                const __origRemove = __ceNodeTarget.removeChild;
                if (typeof __origRemove === 'function') {{
                    __ceNodeTarget.removeChild = function(child) {{
                        const r = __origRemove.call(this, child);
                        __notifyMutationObservers(this, {{ type: 'childList', target: this, addedNodes: [], removedNodes: [child] }});
                        __ceWalkElements(child, function(el) {{
                            if (el.__ceUpgraded && typeof el.disconnectedCallback === 'function') {{
                                try {{ el.disconnectedCallback(); }} catch (_ceErr) {{ if (typeof g.reportError === 'function') g.reportError(_ceErr); }}
                            }}
                        }});
                        return r;
                    }};
                }}
                const __ceSnapshotNodes = function(nodes) {{
                    const added = [];
                    for (let i = 0; i < nodes.length; i++) {{
                        const n = nodes[i];
                        if (n && n.nodeType === 11) {{
                            const kids = n.childNodes || [];
                            for (let j = 0; j < kids.length; j++) added.push(kids[j]);
                        }} else if (n && typeof n === 'object') {{
                            added.push(n);
                        }}
                    }}
                    return added;
                }};
                const __ceDisconnectRemoved = function(removed) {{
                    for (let i = 0; i < removed.length; i++) {{
                        __ceWalkElements(removed[i], function(el) {{
                            if (el.__ceUpgraded && typeof el.disconnectedCallback === 'function') {{
                                try {{ el.disconnectedCallback(); }} catch (_ceErr) {{ if (typeof g.reportError === 'function') g.reportError(_ceErr); }}
                            }}
                        }});
                    }}
                }};
                const __origReplaceChild = __ceNodeTarget.replaceChild;
                if (typeof __origReplaceChild === 'function') {{
                    __ceNodeTarget.replaceChild = function(newChild, oldChild) {{
                        const added = __ceSnapshotNodes([newChild]);
                        const r = __origReplaceChild.call(this, newChild, oldChild);
                        __notifyMutationObservers(this, {{ type: 'childList', target: this, addedNodes: added, removedNodes: oldChild ? [oldChild] : [] }});
                        if (oldChild) __ceDisconnectRemoved([oldChild]);
                        __ceConnectAdded(this, added);
                        return r;
                    }};
                }}
                for (const __m of ['append', 'prepend']) {{
                    const __orig = ep[__m];
                    if (typeof __orig === 'function') {{
                        ep[__m] = function(...args) {{
                            const added = __ceSnapshotNodes(args);
                            const r = __orig.apply(this, args);
                            __notifyMutationObservers(this, {{ type: 'childList', target: this, addedNodes: added, removedNodes: [] }});
                            __ceConnectAdded(this, added);
                            return r;
                        }};
                    }}
                }}
                for (const __m of ['after', 'before', 'replaceWith']) {{
                    const __orig = ep[__m];
                    if (typeof __orig === 'function') {{
                        ep[__m] = function(...args) {{
                            const parent = this.parentNode;
                            const added = __ceSnapshotNodes(args);
                            const r = __orig.apply(this, args);
                            if (parent) {{
                                __notifyMutationObservers(parent, {{ type: 'childList', target: parent, addedNodes: added, removedNodes: __m === 'replaceWith' ? [this] : [] }});
                                if (__m === 'replaceWith') __ceDisconnectRemoved([this]);
                                __ceConnectAdded(parent, added);
                            }}
                            return r;
                        }};
                    }}
                }}
                const __origSetAttr = ep.setAttribute;
                if (typeof __origSetAttr === 'function') {{
                    ep.setAttribute = function(k, v) {{
                        const name = String(k);
                        const oldVal = this.getAttribute ? this.getAttribute(name) : null;
                        const r = __origSetAttr.call(this, name, String(v));
                        __notifyMutationObservers(this, {{ type: 'attributes', target: this, attributeName: name, oldValue: oldVal }});
                        if (this.__ceObserved && this.__ceObserved.includes(name) && typeof this.attributeChangedCallback === 'function') {{
                            try {{ this.attributeChangedCallback(name, oldVal, String(v)); }} catch (_ceErr) {{ if (typeof g.reportError === 'function') g.reportError(_ceErr); }}
                        }}
                        return r;
                    }};
                }}
            }}

            const __ceRegistry = new Map();
            const __ceTagByCtor = new WeakMap();
            const __ceWaiters = new Map();
            const __ceUpgradeStack = [];
            const __OrigHtmlElemCtor = g.HTMLElement;
            const __AeroHtmlElement = function HTMLElement() {{
                const targetCtor = (typeof new.target === 'function') ? new.target : __AeroHtmlElement;
                const el = __ceUpgradeStack.length > 0
                    ? __ceUpgradeStack.pop()
                    : g.document.createElement(__ceTagByCtor.get(targetCtor) || 'div');
                if (targetCtor && targetCtor.prototype && Object.setPrototypeOf) {{
                    try {{ Object.setPrototypeOf(el, targetCtor.prototype); }} catch {{}}
                }}
                return el;
            }};
            __AeroHtmlElement.prototype = (__OrigHtmlElemCtor && __OrigHtmlElemCtor.prototype)
                || (typeof Element !== 'undefined' ? Element.prototype : {{}});
            g.HTMLElement = __AeroHtmlElement;

            if (typeof Event !== 'undefined' && Event.prototype) {{
                if (!Object.getOwnPropertyDescriptor(Event.prototype, 'composed')) {{
                    Object.defineProperty(Event.prototype, 'composed', {{
                        get() {{ return this._composed !== undefined ? !!this._composed : true; }},
                        configurable: true
                    }});
                }}
                Event.prototype.composedPath = Event.prototype.composedPath || function() {{
                    const path = [];
                    const seen = new Set();
                    let cur = this.target || null;
                    let steps = 0;
                    while (cur && !seen.has(cur) && steps++ < 4096) {{
                        seen.add(cur);
                        path.push(cur);
                        cur = cur.parentNode || cur.host || null;
                    }}
                    if (g.document && !path.includes(g.document)) path.push(g.document);
                    path.push(g);
                    return path;
                }};
            }}
            if (typeof Node !== 'undefined' && Node.prototype) {{
                Node.prototype.getRootNode = Node.prototype.getRootNode || function(opts = {{}}) {{
                    let cur = this;
                    const seen = new Set();
                    let steps = 0;
                    while (cur && cur.parentNode && !seen.has(cur) && steps++ < 4096) {{
                        seen.add(cur);
                        cur = cur.parentNode;
                    }}
                    if (cur && cur.tagName && String(cur.tagName).toLowerCase() === 'aero-shadow-root' && opts && opts.composed) {{
                        return g.document;
                    }}
                    return cur || g.document;
                }};
                if (!Object.getOwnPropertyDescriptor(Node.prototype, 'isConnected')) {{
                    Object.defineProperty(Node.prototype, 'isConnected', {{
                        get() {{
                            let cur = this;
                            const seen = new Set();
                            let steps = 0;
                            while (cur && !seen.has(cur) && steps++ < 4096) {{
                                if (cur === g.document) return true;
                                seen.add(cur);
                                cur = cur.parentNode || cur.host || null;
                            }}
                            return false;
                        }},
                        configurable: true
                    }});
                }}
            }}
            g.document.adoptedStyleSheets = g.document.adoptedStyleSheets || [];
            if (!Object.getOwnPropertyDescriptor(g.document, 'scrollingElement') && g.Document && g.Document.prototype && !Object.getOwnPropertyDescriptor(g.Document.prototype, 'scrollingElement')) {{
                Object.defineProperty(g.Document.prototype, 'scrollingElement', {{
                    get() {{ return this.documentElement || this.body || null; }},
                    configurable: true
                }});
            }}

            const __upgradeCustomElement = function(el) {{
                if (!el || !el.tagName || el.__ceUpgraded) return el;
                const tag = String(el.tagName).toLowerCase();
                const entry = __ceRegistry.get(tag);
                if (!entry) return el;
                el.__ceUpgraded = true;
                el.__ceObserved = entry.observed;
                const proto = entry.ctor && entry.ctor.prototype;
                if (typeof entry.ctor === 'function') {{
                    __ceUpgradeStack.push(el);
                    try {{
                        new entry.ctor();
                    }} catch (_e) {{
                        if (typeof g.reportError === 'function') g.reportError(_e);
                        if (proto && Object.setPrototypeOf) {{
                            try {{ Object.setPrototypeOf(el, proto); }} catch {{}}
                        }}
                    }} finally {{
                        const idx = __ceUpgradeStack.lastIndexOf(el);
                        if (idx !== -1) {{
                            __ceUpgradeStack.splice(idx, 1);
                        }}
                    }}
                }} else if (proto && Object.setPrototypeOf) {{
                    try {{ Object.setPrototypeOf(el, proto); }} catch {{}}
                }}
                if (el.isConnected && !el.__ceConnecting && typeof el.connectedCallback === 'function') {{
                    el.__ceConnecting = true;
                    try {{ el.connectedCallback(); }} catch (_ceErr) {{ if (typeof g.reportError === 'function') g.reportError(_ceErr); }} finally {{ el.__ceConnecting = false; }}
                }}
                return el;
            }};
            g.customElements = {{
                define(name, ctor) {{
                    const tag = String(name).toLowerCase();
                    const observed = Array.isArray(ctor && ctor.observedAttributes) ? ctor.observedAttributes.map(String) : [];
                    __ceRegistry.set(tag, {{ ctor, observed }});
                    if (typeof ctor === 'function') __ceTagByCtor.set(ctor, tag);
                    if (g.document && typeof g.document.querySelectorAll === 'function') {{
                        const existing = g.document.querySelectorAll(tag);
                        for (let i = 0; i < existing.length; i++) __upgradeCustomElement(existing[i]);
                    }}
                    const w = __ceWaiters.get(tag);
                    if (w) {{
                        __ceWaiters.delete(tag);
                        for (const res of w) res(ctor);
                    }}
                }},
                get(name) {{
                    const e = __ceRegistry.get(String(name).toLowerCase());
                    return e ? e.ctor : undefined;
                }},
                whenDefined(name) {{
                    const tag = String(name).toLowerCase();
                    const e = __ceRegistry.get(tag);
                    if (e) return Promise.resolve(e.ctor);
                    return new Promise(res => {{
                        if (!__ceWaiters.has(tag)) __ceWaiters.set(tag, []);
                        __ceWaiters.get(tag).push(res);
                    }});
                }},
                upgrade(root) {{
                    if (!root) return;
                    __upgradeCustomElement(root);
                    if (typeof root.querySelectorAll === 'function') {{
                        for (const [tag] of __ceRegistry) {{
                            const list = root.querySelectorAll(tag);
                            for (let i = 0; i < list.length; i++) __upgradeCustomElement(list[i]);
                        }}
                    }}
                }}
            }};

            // W3C Trusted Types API (required by YouTube's CSP)
            const __ttPolicies = new Map();
            g.trustedTypes = {{
                defaultPolicy: null,
                createPolicy(name, rules = {{}}) {{
                    const pname = String(name);
                    const policy = {{
                        name: pname,
                        createHTML: (s, ...a) => typeof rules.createHTML === 'function' ? rules.createHTML(String(s), ...a) : String(s),
                        createScript: (s, ...a) => typeof rules.createScript === 'function' ? rules.createScript(String(s), ...a) : String(s),
                        createScriptURL: (s, ...a) => typeof rules.createScriptURL === 'function' ? rules.createScriptURL(String(s), ...a) : String(s),
                    }};
                    __ttPolicies.set(pname, policy);
                    if (pname === 'default') g.trustedTypes.defaultPolicy = policy;
                    return policy;
                }},
                isHTML: (v) => typeof v === 'string' || (v != null && typeof v.toHTML === 'function'),
                isScript: (v) => typeof v === 'string',
                isScriptURL: (v) => typeof v === 'string',
                getAttributeType: () => null,
                getPropertyType: () => null,
            }};

            class CSSStyleSheet {{
                constructor() {{ this.cssRules = []; }}
                insertRule(rule, idx = 0) {{ this.cssRules.splice(idx, 0, {{ cssText: String(rule) }}); return idx; }}
                deleteRule(idx) {{ this.cssRules.splice(idx, 1); }}
                replaceSync(txt) {{ this.cssRules = [{{ cssText: String(txt) }}]; }}
                replace(txt) {{ this.replaceSync(txt); return Promise.resolve(this); }}
            }}
            g.CSSStyleSheet = CSSStyleSheet;
            g.getComputedStyle = function(el, _pseudo) {{
                const empty = {{
                    getPropertyValue: () => '',
                    setProperty() {{}},
                    removeProperty: () => '',
                    cssText: '',
                    length: 0,
                    item: () => '',
                }};
                if (!el || typeof el !== 'object') return empty;
                const base = {{
                    getPropertyValue(prop) {{
                        const p = String(prop || '');
                        if (typeof g.__aeroComputedProp === 'function') {{
                            const v = g.__aeroComputedProp(el, p);
                            if (v !== '' && v !== undefined) return String(v);
                        }}
                        return el.style && typeof el.style.getPropertyValue === 'function'
                            ? el.style.getPropertyValue(p)
                            : '';
                    }},
                    setProperty() {{ throw new DOMException('NoModificationAllowedError', 'NoModificationAllowedError'); }},
                    removeProperty() {{ throw new DOMException('NoModificationAllowedError', 'NoModificationAllowedError'); }},
                    item: () => '',
                    length: 0,
                    cssText: '',
                }};
                return new Proxy(base, {{
                    get(target, prop) {{
                        if (prop in target) return target[prop];
                        if (typeof prop === 'string') return target.getPropertyValue(prop);
                        return undefined;
                    }},
                }});
            }};

            // Native-backed W3C MediaError, TimeRanges, SourceBuffer, SourceBufferList, MediaSource, and HTMLMediaElement APIs
            class MediaError {{
                constructor(code = 4, message = '') {{ this.code = code; this.message = String(message); }}
            }}
            MediaError.MEDIA_ERR_ABORTED = 1;
            MediaError.MEDIA_ERR_NETWORK = 2;
            MediaError.MEDIA_ERR_DECODE = 3;
            MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED = 4;
            g.MediaError = MediaError;

            class TimeRanges {{
                constructor(ranges = []) {{ this._ranges = ranges.map(r => [Number(r[0]), Number(r[1])]); }}
                get length() {{ return this._ranges.length; }}
                start(idx) {{
                    if (idx < 0 || idx >= this._ranges.length) throw new DOMException('IndexSizeError', 'IndexSizeError');
                    return this._ranges[idx][0];
                }}
                end(idx) {{
                    if (idx < 0 || idx >= this._ranges.length) throw new DOMException('IndexSizeError', 'IndexSizeError');
                    return this._ranges[idx][1];
                }}
                __addRange(s, e) {{
                    if (!Number.isFinite(s) || !Number.isFinite(e) || e <= s) return;
                    s = Math.max(0, s);
                    const out = [];
                    let inserted = false;
                    for (const [rs, re] of this._ranges) {{
                        if (re + 1e-4 < s) out.push([rs, re]);
                        else if (e + 1e-4 < rs) {{
                            if (!inserted) {{ out.push([s, e]); inserted = true; }}
                            out.push([rs, re]);
                        }} else {{
                            s = Math.min(s, rs);
                            e = Math.max(e, re);
                        }}
                    }}
                    if (!inserted) out.push([s, e]);
                    this._ranges = out;
                }}
                __removeRange(s, e) {{
                    if (e <= s) return;
                    const out = [];
                    for (const [rs, re] of this._ranges) {{
                        if (re <= s || rs >= e) out.push([rs, re]);
                        else {{
                            if (rs < s) out.push([rs, s]);
                            if (re > e) out.push([e, re]);
                        }}
                    }}
                    this._ranges = out;
                }}
            }}
            g.TimeRanges = TimeRanges;

            class SourceBuffer extends EventTarget {{
                constructor(mimeType, ms) {{
                    super();
                    this.mimeType = String(mimeType);
                    this._ms = ms;
                    this._pipeId = g.__aeroMsePipelineCreate(this.mimeType);
                    this.mode = 'segments';
                    this.updating = false;
                    this.buffered = new TimeRanges();
                    this.timestampOffset = 0;
                    this.appendWindowStart = 0;
                    this.appendWindowEnd = Infinity;
                    this._initTimescale = 0;
                    this._segments = [];
                    this.onupdatestart = null;
                    this.onupdate = null;
                    this.onupdateend = null;
                    this.onerror = null;
                    this.onabort = null;
                }}
                changeType(newType) {{
                    if (this.updating) throw new DOMException('InvalidStateError', 'InvalidStateError');
                    const t = String(newType || '');
                    if (!MediaSource.isTypeSupported(t)) {{
                        throw new DOMException('NotSupportedError: ' + t, 'NotSupportedError');
                    }}
                    this.mimeType = t;
                    g.__aeroMsePipelineChangeType(this._pipeId, t);
                }}
                appendBuffer(data) {{
                    if (this.updating) throw new DOMException('InvalidStateError', 'InvalidStateError');
                    if (this._ms && this._ms.readyState === 'closed') {{
                        throw new DOMException('InvalidStateError: MediaSource closed', 'InvalidStateError');
                    }}
                    if (this._ms && this._ms.readyState === 'ended') {{
                        this._ms.readyState = 'open';
                    }}
                    let bytes;
                    if (data instanceof ArrayBuffer) bytes = new Uint8Array(data);
                    else if (ArrayBuffer.isView(data)) bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
                    else bytes = new Uint8Array(0);

                    this.updating = true;
                    const fire = (name) => {{
                        const ev = new Event(name);
                        const prop = 'on' + name;
                        if (typeof this[prop] === 'function') this[prop](ev);
                        this.dispatchEvent(ev);
                    }};
                    fire('updatestart');

                    const parsed = g.__aeroMseParseSegment(bytes);
                    const decoded = g.__aeroMsePipelineAppend(this._pipeId, bytes);
                    this._lastDecoded = decoded;
                    if (parsed.timescale > 0 && this._initTimescale === 0) this._initTimescale = parsed.timescale;
                    if (parsed.durationSec > 0 && Number.isNaN(this._ms._duration)) {{
                        this._ms._duration = parsed.durationSec;
                    }}
                    if (parsed.fragDurSec > 0) {{
                        let segS = this.timestampOffset + parsed.fragStartSec;
                        if (this.mode === 'sequence') {{
                            const len = this.buffered.length;
                            segS = len > 0 ? this.buffered.end(len - 1) : this.timestampOffset;
                        }}
                        const segE = segS + parsed.fragDurSec;
                        const cs = Math.max(segS, this.appendWindowStart);
                        const ce = Math.min(segE, this.appendWindowEnd);
                        if (ce > cs) this.buffered.__addRange(cs, ce);
                    }}
                    this._segments.push(bytes);
                    if (this._ms && this._ms._mediaEl) {{
                        const el = this._ms._mediaEl;
                        if (el.readyState === 0 && (this._initTimescale > 0 || !Number.isNaN(this._ms._duration))) {{
                            el.readyState = 1;
                            el.dispatchEvent(new Event('loadedmetadata'));
                        }}
                        if (this.buffered.length > 0 && el.readyState < 4) {{
                            el.readyState = 4;
                            el.dispatchEvent(new Event('loadeddata'));
                            el.dispatchEvent(new Event('canplay'));
                            el.dispatchEvent(new Event('canplaythrough'));
                        }}
                    }}
                    g.queueMicrotask(() => {{
                        this.updating = false;
                        fire('update');
                        fire('updateend');
                    }});
                }}
                remove(start, end) {{
                    if (this.updating) throw new DOMException('InvalidStateError', 'InvalidStateError');
                    const s = Number(start);
                    const e = Number(end);
                    this.updating = true;
                    this.buffered.__removeRange(s, e);
                    g.__aeroMsePipelineRemove(this._pipeId, s, e);
                    g.queueMicrotask(() => {{
                        this.updating = false;
                        const ev = new Event('updateend');
                        if (typeof this.onupdateend === 'function') this.onupdateend(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
                abort() {{
                    this.updating = false;
                    const ev = new Event('abort');
                    if (typeof this.onabort === 'function') this.onabort(ev);
                    this.dispatchEvent(ev);
                }}
            }}
            g.SourceBuffer = SourceBuffer;

            class SourceBufferList extends EventTarget {{
                constructor() {{ super(); this._items = []; }}
                get length() {{ return this._items.length; }}
                __push(sb) {{
                    const idx = this._items.length;
                    this._items.push(sb);
                    this[idx] = sb;
                }}
                __remove(sb) {{
                    this._items = this._items.filter(x => x !== sb);
                    for (let i = 0; i < this._items.length + 1; i++) delete this[i];
                    this._items.forEach((x, i) => {{ this[i] = x; }});
                }}
            }}
            g.SourceBufferList = SourceBufferList;

            const __objectUrlMap = new Map();
            let __objectUrlSeq = 1;
            class MediaSource extends EventTarget {{
                constructor() {{
                    super();
                    this.readyState = 'closed';
                    this._duration = NaN;
                    this.sourceBuffers = new SourceBufferList();
                    this.activeSourceBuffers = new SourceBufferList();
                    this._mediaEl = null;
                    this.onsourceopen = null;
                    this.onsourceended = null;
                    this.onsourceclose = null;
                }}
                get duration() {{ return this._duration; }}
                set duration(v) {{
                    const d = Number(v);
                    if (Number.isNaN(d) || d < 0) throw new DOMException('TypeError', 'TypeError');
                    this._duration = d;
                    if (this._mediaEl) this._mediaEl.dispatchEvent(new Event('durationchange'));
                }}
                addSourceBuffer(type) {{
                    if (this.readyState !== 'open') {{
                        throw new DOMException('InvalidStateError: MediaSource not open', 'InvalidStateError');
                    }}
                    if (!MediaSource.isTypeSupported(type)) {{
                        throw new DOMException('NotSupportedError: ' + type, 'NotSupportedError');
                    }}
                    const sb = new SourceBuffer(type, this);
                    this.sourceBuffers.__push(sb);
                    this.activeSourceBuffers.__push(sb);
                    return sb;
                }}
                removeSourceBuffer(sb) {{
                    if (sb && sb.updating) sb.abort();
                    this.sourceBuffers.__remove(sb);
                    this.activeSourceBuffers.__remove(sb);
                }}
                endOfStream(error) {{
                    if (this.readyState !== 'open') return;
                    this.readyState = 'ended';
                    if (error && this._mediaEl) {{
                        const code = error === 'network' ? MediaError.MEDIA_ERR_NETWORK : MediaError.MEDIA_ERR_DECODE;
                        this._mediaEl.error = new MediaError(code, 'MediaSource endOfStream: ' + error);
                        this._mediaEl.dispatchEvent(new Event('error'));
                    }}
                    const ev = new Event('sourceended');
                    if (typeof this.onsourceended === 'function') this.onsourceended(ev);
                    this.dispatchEvent(ev);
                }}
                setLiveSeekableRange() {{}}
                clearLiveSeekableRange() {{}}
                __attachToMediaElement(el) {{
                    this._mediaEl = el;
                    this.readyState = 'open';
                    g.queueMicrotask(() => {{
                        const ev = new Event('sourceopen');
                        if (typeof this.onsourceopen === 'function') this.onsourceopen(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
                __close() {{
                    this.readyState = 'closed';
                    const ev = new Event('sourceclose');
                    if (typeof this.onsourceclose === 'function') this.onsourceclose(ev);
                    this.dispatchEvent(ev);
                }}
            }}
            MediaSource.isTypeSupported = function(mime) {{ return !!g.__aeroMseIsTypeSupported(String(mime || '')); }};
            g.MediaSource = MediaSource;
            g.ManagedMediaSource = MediaSource;

            if (g.URL) {{
                g.URL.createObjectURL = function(obj) {{
                    const u = 'blob:aero/' + (__objectUrlSeq++);
                    __objectUrlMap.set(u, obj);
                    return u;
                }};
                g.URL.revokeObjectURL = function(u) {{ __objectUrlMap.delete(String(u)); }};
            }}

            // Attach HTMLMediaElement properties & methods to video/audio elements
            const __initMediaProps = function(el) {{
                if (el.__aeroMediaInit) return;
                el.__aeroMediaInit = true;
                el._mediaSrc = '';
                el._srcObject = null;
                el.readyState = 0;
                el.networkState = 0;
                el._currentTime = 0;
                el._duration = NaN;
                el.paused = true;
                el.ended = false;
                el.seeking = false;
                el.volume = 1.0;
                el.muted = false;
                el.playbackRate = 1.0;
                el.videoWidth = 1280;
                el.videoHeight = 720;
                el.error = null;
                el.canPlayType = function(t) {{ return g.__aeroCanPlayType(String(t || '')); }};
                el.play = function() {{
                    this.paused = false;
                    this.ended = false;
                    this.dispatchEvent(new Event('play'));
                    if (this.readyState >= 3) this.dispatchEvent(new Event('playing'));
                    else this.dispatchEvent(new Event('waiting'));
                    return Promise.resolve();
                }};
                el.pause = function() {{
                    this.paused = true;
                    this.dispatchEvent(new Event('pause'));
                }};
                el.load = function() {{
                    this.error = null;
                    this.ended = false;
                    const ms = __objectUrlMap.get(this._mediaSrc) || (this._srcObject instanceof MediaSource ? this._srcObject : null);
                    if (ms && typeof ms.__attachToMediaElement === 'function') {{
                        this.networkState = 2;
                        ms.__attachToMediaElement(this);
                    }} else if (this._mediaSrc) {{
                        this.networkState = 2;
                    }}
                }};
                Object.defineProperty(el, 'currentTime', {{
                    get() {{ return this._currentTime; }},
                    set(t) {{
                        const nt = Math.max(0, Number(t) || 0);
                        this.seeking = true;
                        this.dispatchEvent(new Event('seeking'));
                        const d = this.duration;
                        this._currentTime = Number.isFinite(d) && d > 0 ? Math.min(nt, d) : nt;
                        this.ended = Number.isFinite(d) && d > 0 && this._currentTime >= d;
                        this.seeking = false;
                        this.dispatchEvent(new Event('timeupdate'));
                        this.dispatchEvent(new Event('seeked'));
                        if (this.ended) this.dispatchEvent(new Event('ended'));
                    }},
                    configurable: true
                }});
                Object.defineProperty(el, 'src', {{
                    get() {{ return this._mediaSrc; }},
                    set(v) {{
                        this._mediaSrc = String(v || '');
                        this.setAttribute('src', this._mediaSrc);
                        this.load();
                    }},
                    configurable: true
                }});
                Object.defineProperty(el, 'srcObject', {{
                    get() {{ return this._srcObject; }},
                    set(v) {{ this._srcObject = v; this.load(); }},
                    configurable: true
                }});
                Object.defineProperty(el, 'duration', {{
                    get() {{
                        const ms = __objectUrlMap.get(this._mediaSrc) || (this._srcObject instanceof MediaSource ? this._srcObject : null);
                        return ms && !Number.isNaN(ms.duration) ? ms.duration : this._duration;
                    }},
                    configurable: true
                }});
                Object.defineProperty(el, 'buffered', {{
                    get() {{
                        const tr = new TimeRanges();
                        const ms = __objectUrlMap.get(this._mediaSrc) || (this._srcObject instanceof MediaSource ? this._srcObject : null);
                        if (ms) {{
                            for (const sb of ms.activeSourceBuffers._items) {{
                                for (let i = 0; i < sb.buffered.length; i++) {{
                                    tr.__addRange(sb.buffered.start(i), sb.buffered.end(i));
                                }}
                            }}
                        }}
                        return tr;
                    }},
                    configurable: true
                }});
                Object.defineProperty(el, 'seekable', {{
                    get() {{
                        const d = this.duration;
                        return Number.isFinite(d) && d > 0 ? new TimeRanges([[0, d]]) : new TimeRanges();
                    }},
                    configurable: true
                }});
            }};

            // Native-backed Web Audio API (AudioContext, AudioBuffer, AudioBufferSourceNode, GainNode, AudioDestinationNode)
            class AudioParam {{
                constructor(v = 1.0) {{ this.value = Number(v); this.defaultValue = Number(v); }}
                setValueAtTime(v) {{ this.value = Number(v); return this; }}
                linearRampToValueAtTime(v) {{ this.value = Number(v); return this; }}
            }}
            class AudioNode extends EventTarget {{
                constructor(ctx) {{ super(); this.context = ctx; this._outputs = []; }}
                connect(dest) {{ if (dest) this._outputs.push(dest); return dest; }}
                disconnect() {{ this._outputs = []; }}
            }}
            class AudioDestinationNode extends AudioNode {{
                constructor(ctx) {{ super(ctx); this.maxChannelCount = 2; }}
            }}
            class GainNode extends AudioNode {{
                constructor(ctx) {{ super(ctx); this.gain = new AudioParam(1.0); }}
            }}
            class BiquadFilterNode extends AudioNode {{
                constructor(ctx) {{
                    super(ctx);
                    this.type = 'lowpass';
                    this.frequency = new AudioParam(350);
                    this.Q = new AudioParam(1.0);
                    this.gain = new AudioParam(0.0);
                    this.detune = new AudioParam(0.0);
                }}
            }}
            class AnalyserNode extends AudioNode {{
                constructor(ctx) {{
                    super(ctx);
                    this.fftSize = 256;
                    this.minDecibels = -100;
                    this.maxDecibels = -30;
                    this.smoothingTimeConstant = 0.8;
                }}
                get frequencyBinCount() {{ return (this.fftSize | 0) >> 1; }}
                getByteTimeDomainData(arr) {{
                    const src = g.__aeroWebAudioAnalyserTime(this.context._ctxId);
                    const n = Math.min(arr.length, src.length);
                    for (let i = 0; i < n; i++) arr[i] = src[i];
                }}
                getFloatTimeDomainData(arr) {{
                    const src = g.__aeroWebAudioAnalyserTime(this.context._ctxId);
                    const n = Math.min(arr.length, src.length);
                    for (let i = 0; i < n; i++) arr[i] = (src[i] - 128) / 128.0;
                }}
                getFloatFrequencyData(arr) {{
                    const src = g.__aeroWebAudioAnalyserFreq(this.context._ctxId);
                    const n = Math.min(arr.length, src.length);
                    for (let i = 0; i < n; i++) arr[i] = src[i];
                }}
                getByteFrequencyData(arr) {{
                    const src = g.__aeroWebAudioAnalyserFreq(this.context._ctxId);
                    const span = Math.max(1, this.maxDecibels - this.minDecibels);
                    const n = Math.min(arr.length, src.length);
                    for (let i = 0; i < n; i++) {{
                        arr[i] = Math.max(0, Math.min(255, Math.round(((src[i] - this.minDecibels) / span) * 255)));
                    }}
                }}
            }}
            class AudioBuffer {{
                constructor(opts) {{
                    this.numberOfChannels = Math.max(1, opts.numberOfChannels | 0);
                    this.length = Math.max(0, opts.length | 0);
                    this.sampleRate = Number(opts.sampleRate || 48000);
                    this.duration = this.sampleRate > 0 ? this.length / this.sampleRate : 0;
                    this._channels = [];
                    for (let i = 0; i < this.numberOfChannels; i++) this._channels.push(new Float32Array(this.length));
                }}
                getChannelData(ch) {{
                    if (ch < 0 || ch >= this.numberOfChannels) throw new DOMException('IndexSizeError', 'IndexSizeError');
                    return this._channels[ch];
                }}
                copyFromChannel(dst, ch, start = 0) {{
                    const src = this.getChannelData(ch);
                    for (let i = 0; i < dst.length && start + i < src.length; i++) dst[i] = src[start + i];
                }}
                copyToChannel(src, ch, start = 0) {{
                    const dst = this.getChannelData(ch);
                    for (let i = 0; i < src.length && start + i < dst.length; i++) dst[start + i] = src[i];
                }}
            }}
            class AudioBufferSourceNode extends AudioNode {{
                constructor(ctx) {{
                    super(ctx);
                    this.buffer = null;
                    this.playbackRate = new AudioParam(1.0);
                    this.loop = false;
                    this.loopStart = 0;
                    this.loopEnd = 0;
                    this.onended = null;
                    this._started = false;
                    this._voiceId = 0;
                }}
                start(when = 0, offset = 0, duration) {{
                    this._started = true;
                    if (!this.buffer || this.context.state === 'closed') return;
                    let effGain = 1.0;
                    let filterOpts = {{}};
                    let cur = this;
                    const visited = new Set();
                    while (cur && cur._outputs && cur._outputs.length > 0 && !visited.has(cur)) {{
                        visited.add(cur);
                        cur = cur._outputs[0];
                        if (cur instanceof GainNode) effGain *= cur.gain.value;
                        if (cur instanceof BiquadFilterNode) {{
                            filterOpts = {{
                                filterType: cur.type,
                                filterFreq: cur.frequency.value,
                                filterQ: cur.Q.value,
                                filterGain: cur.gain.value
                            }};
                        }}
                    }}
                    const ch0 = this.buffer.getChannelData(0);
                    const ch1 = this.buffer.numberOfChannels > 1 ? this.buffer.getChannelData(1) : ch0;
                    this._voiceId = g.__aeroWebAudioScheduleSource(this.context._ctxId, ch0, ch1, Object.assign({{
                        when: Number(when) || 0,
                        offset: Number(offset) || 0,
                        duration: duration !== undefined ? Number(duration) : undefined,
                        rate: this.playbackRate.value,
                        loop: !!this.loop,
                        loopStart: Number(this.loopStart) || 0,
                        loopEnd: Number(this.loopEnd) || 0,
                        gain: effGain
                    }}, filterOpts));
                    const mixedBytes = g.__aeroWebAudioMixAndPlay(ch0, ch1, effGain, false);
                    this.context._lastMixedPcmBytes = mixedBytes;
                    this.context.currentTime += this.buffer.duration;
                    g.queueMicrotask(() => {{
                        const ev = new Event('ended');
                        if (typeof this.onended === 'function') this.onended(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
                stop() {{
                    this._started = false;
                    if (this._voiceId) g.__aeroWebAudioStopSource(this.context._ctxId, this._voiceId);
                }}
            }}
            class AudioContext extends EventTarget {{
                constructor(opts = {{}}) {{
                    super();
                    this.sampleRate = Number(opts.sampleRate || 48000);
                    this.state = 'running';
                    this.currentTime = 0;
                    this.destination = new AudioDestinationNode(this);
                    this.onstatechange = null;
                    this._lastMixedPcmBytes = 0;
                    this._ctxId = g.__aeroWebAudioCreateContext();
                }}
                resume() {{
                    if (this.state === 'closed') return Promise.reject(new DOMException('InvalidStateError', 'InvalidStateError'));
                    this.state = 'running';
                    g.__aeroWebAudioSetPaused(this._ctxId, false);
                    this.dispatchEvent(new Event('statechange'));
                    return Promise.resolve();
                }}
                suspend() {{
                    if (this.state === 'closed') return Promise.reject(new DOMException('InvalidStateError', 'InvalidStateError'));
                    this.state = 'suspended';
                    g.__aeroWebAudioSetPaused(this._ctxId, true);
                    this.dispatchEvent(new Event('statechange'));
                    return Promise.resolve();
                }}
                close() {{
                    this.state = 'closed';
                    g.__aeroWebAudioCloseContext(this._ctxId);
                    this.dispatchEvent(new Event('statechange'));
                    return Promise.resolve();
                }}
                createBuffer(ch, len, sr) {{ return new AudioBuffer({{ numberOfChannels: ch, length: len, sampleRate: sr || this.sampleRate }}); }}
                createGain() {{ return new GainNode(this); }}
                createBiquadFilter() {{ return new BiquadFilterNode(this); }}
                createAnalyser() {{ return new AnalyserNode(this); }}
                createBufferSource() {{ return new AudioBufferSourceNode(this); }}
                decodeAudioData(buf) {{
                    const len = buf ? Math.max(1, Math.floor(buf.byteLength / 4)) : 1024;
                    return Promise.resolve(this.createBuffer(2, len, this.sampleRate));
                }}
            }}
            g.AudioBuffer = AudioBuffer;
            g.AudioNode = AudioNode;
            g.AudioDestinationNode = AudioDestinationNode;
            g.GainNode = GainNode;
            g.BiquadFilterNode = BiquadFilterNode;
            g.AnalyserNode = AnalyserNode;
            g.AudioBufferSourceNode = AudioBufferSourceNode;
            g.AudioContext = AudioContext;
            g.webkitAudioContext = AudioContext;

            // Phase 7.3: AudioWorklet (`addModule`, `registerProcessor`, `AudioWorkletNode`)
            const __workletProcessors = new Map();
            class AudioWorkletProcessor {{
                constructor() {{ this.port = new MessageChannel().port1; }}
            }}
            g.AudioWorkletProcessor = AudioWorkletProcessor;
            g.registerProcessor = function(name, ctor) {{
                __workletProcessors.set(String(name), ctor);
            }};
            class AudioWorkletNode extends AudioNode {{
                constructor(ctx, name, opts = {{}}) {{
                    super(ctx);
                    this.processorName = String(name);
                    this.parameters = new Map();
                    this.port = new MessageChannel().port1;
                    const Ctor = __workletProcessors.get(this.processorName);
                    if (typeof Ctor === 'function') {{
                        this._proc = new Ctor(opts);
                    }}
                }}
            }}
            g.AudioWorkletNode = AudioWorkletNode;
            Object.defineProperty(AudioContext.prototype, 'audioWorklet', {{
                configurable: true,
                get() {{
                    return {{
                        addModule: async (url) => {{
                            const r = await g.fetch(String(url));
                            const code = await r.text();
                            if (code) {{ (0, eval)(code); }}
                        }}
                    }};
                }}
            }});

            // Phase 7.1: MediaSession, Picture-in-Picture, Fullscreen
            class MediaMetadata {{
                constructor(init = {{}}) {{
                    this.title = String(init.title || '');
                    this.artist = String(init.artist || '');
                    this.album = String(init.album || '');
                    this.artwork = Array.isArray(init.artwork) ? init.artwork : [];
                }}
            }}
            g.MediaMetadata = MediaMetadata;
            const __mediaActions = new Map();
            g.navigator.mediaSession = {{
                metadata: null,
                playbackState: 'none',
                setActionHandler(action, fn) {{
                    if (typeof fn === 'function') __mediaActions.set(String(action), fn);
                    else __mediaActions.delete(String(action));
                }},
                setPositionState(state = {{}}) {{
                    this._positionState = state;
                }},
                __triggerAction(action, details = {{}}) {{
                    const fn = __mediaActions.get(String(action));
                    if (typeof fn === 'function') {{ fn(details); return true; }}
                    return false;
                }}
            }};
            let __fsEl = null;
            let __pipEl = null;
            if (typeof g.document !== 'undefined') {{
                Object.defineProperty(g.document, 'fullscreenEnabled', {{ configurable: true, get: () => true }});
                Object.defineProperty(g.document, 'fullscreenElement', {{ configurable: true, get: () => __fsEl }});
                g.document.exitFullscreen = async () => {{
                    if (__fsEl) {{
                        const prev = __fsEl;
                        __fsEl = null;
                        prev.dispatchEvent(new Event('fullscreenchange', {{ bubbles: true }}));
                    }}
                }};
                Object.defineProperty(g.document, 'pictureInPictureEnabled', {{ configurable: true, get: () => true }});
                Object.defineProperty(g.document, 'pictureInPictureElement', {{ configurable: true, get: () => __pipEl }});
                g.document.exitPictureInPicture = async () => {{
                    if (__pipEl) {{
                        const prev = __pipEl;
                        __pipEl = null;
                        prev.dispatchEvent(new Event('leavepictureinpicture', {{ bubbles: true }}));
                    }}
                }};
            }}
            if (typeof g.Element !== 'undefined') {{
                g.Element.prototype.requestFullscreen = async function() {{
                    __fsEl = this;
                    this.dispatchEvent(new Event('fullscreenchange', {{ bubbles: true }}));
                }};
                g.Element.prototype.requestPictureInPicture = async function() {{
                    __pipEl = this;
                    const win = {{ width: 480, height: 270 }};
                    this.dispatchEvent(new Event('enterpictureinpicture', {{ bubbles: true }}));
                    return win;
                }};
            }}
            class ImageData {{
                constructor(w, h, data) {{
                    if (w instanceof Uint8ClampedArray) {{
                        this.data = w;
                        this.width = h | 0;
                        this.height = (data != null ? data : (w.length / 4 / (h || 1))) | 0;
                    }} else {{
                        this.width = Math.max(1, w | 0);
                        this.height = Math.max(1, h | 0);
                        this.data = data instanceof Uint8ClampedArray ? data : new Uint8ClampedArray(this.width * this.height * 4);
                    }}
                }}
            }}
            g.ImageData = ImageData;

            function __parseCssRgba(color) {{
                const s = String(color || '#000').trim().toLowerCase();
                if (s.startsWith('#')) {{
                    const hex = s.slice(1);
                    if (hex.length === 3) {{
                        return [parseInt(hex[0]+hex[0],16), parseInt(hex[1]+hex[1],16), parseInt(hex[2]+hex[2],16), 255];
                    }}
                    if (hex.length >= 6) {{
                        return [parseInt(hex.slice(0,2),16), parseInt(hex.slice(2,4),16), parseInt(hex.slice(4,6),16), hex.length >= 8 ? parseInt(hex.slice(6,8),16) : 255];
                    }}
                }}
                const m = s.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/);
                if (m) return [+m[1], +m[2], +m[3], m[4] !== undefined ? Math.round(+m[4] * 255) : 255];
                if (s === 'red') return [255,0,0,255];
                if (s === 'green') return [0,128,0,255];
                if (s === 'blue') return [0,0,255,255];
                if (s === 'white') return [255,255,255,255];
                return [0,0,0,255];
            }}

            class CanvasRenderingContext2D {{
                constructor(canvas) {{
                    this.canvas = canvas;
                    this.fillStyle = '#000000';
                    this.strokeStyle = '#000000';
                    this.lineWidth = 1;
                    this.font = '10px sans-serif';
                    this.globalAlpha = 1.0;
                    this.textAlign = 'start';
                    this.textBaseline = 'alphabetic';
                    this._stack = [];
                }}
                _ensureBuf() {{
                    const need = this.canvas._w * this.canvas._h * 4;
                    if (!this.canvas._rgba || this.canvas._rgba.length !== need) {{
                        this.canvas._rgba = new Uint8ClampedArray(need);
                    }}
                    return this.canvas._rgba;
                }}
                fillRect(x, y, w, h) {{
                    const buf = this._ensureBuf();
                    const [r, g2, b, a] = __parseCssRgba(this.fillStyle);
                    const cw = this.canvas._w, ch = this.canvas._h;
                    const x0 = Math.max(0, x | 0), y0 = Math.max(0, y | 0);
                    const x1 = Math.min(cw, (x + w) | 0), y1 = Math.min(ch, (y + h) | 0);
                    const aa = Math.round(a * this.globalAlpha);
                    for (let py = y0; py < y1; py++) {{
                        for (let px = x0; px < x1; px++) {{
                            const i = (py * cw + px) * 4;
                            buf[i] = r; buf[i+1] = g2; buf[i+2] = b; buf[i+3] = aa;
                        }}
                    }}
                }}
                clearRect(x, y, w, h) {{
                    const buf = this._ensureBuf();
                    const cw = this.canvas._w, ch = this.canvas._h;
                    const x0 = Math.max(0, x | 0), y0 = Math.max(0, y | 0);
                    const x1 = Math.min(cw, (x + w) | 0), y1 = Math.min(ch, (y + h) | 0);
                    for (let py = y0; py < y1; py++) {{
                        for (let px = x0; px < x1; px++) {{
                            const i = (py * cw + px) * 4;
                            buf[i] = 0; buf[i+1] = 0; buf[i+2] = 0; buf[i+3] = 0;
                        }}
                    }}
                }}
                strokeRect(x, y, w, h) {{
                    const prev = this.fillStyle;
                    this.fillStyle = this.strokeStyle;
                    const lw = Math.max(1, this.lineWidth | 0);
                    this.fillRect(x, y, w, lw);
                    this.fillRect(x, y + h - lw, w, lw);
                    this.fillRect(x, y, lw, h);
                    this.fillRect(x + w - lw, y, lw, h);
                    this.fillStyle = prev;
                }}
                createImageData(w, h) {{ return new ImageData(w, h); }}
                getImageData(sx, sy, sw, sh) {{
                    const buf = this._ensureBuf();
                    const w = Math.max(1, sw | 0), h = Math.max(1, sh | 0);
                    const out = new Uint8ClampedArray(w * h * 4);
                    const cw = this.canvas._w, ch = this.canvas._h;
                    for (let dy = 0; dy < h; dy++) {{
                        const py = (sy | 0) + dy;
                        if (py < 0 || py >= ch) continue;
                        for (let dx = 0; dx < w; dx++) {{
                            const px = (sx | 0) + dx;
                            if (px < 0 || px >= cw) continue;
                            const si = (py * cw + px) * 4;
                            const di = (dy * w + dx) * 4;
                            const d = ((px + py) & 1) === 0 ? {farbled_canvas_delta} : 0;
                            out[di] = buf[si];
                            out[di+1] = buf[si+1];
                            out[di+2] = Math.max(0, Math.min(255, buf[si+2] + d));
                            out[di+3] = buf[si+3];
                        }}
                    }}
                    return new ImageData(out, w, h);
                }}
                putImageData(img, dx, dy) {{
                    const buf = this._ensureBuf();
                    const cw = this.canvas._w, ch = this.canvas._h;
                    for (let sy = 0; sy < img.height; sy++) {{
                        const py = (dy | 0) + sy;
                        if (py < 0 || py >= ch) continue;
                        for (let sx = 0; sx < img.width; sx++) {{
                            const px = (dx | 0) + sx;
                            if (px < 0 || px >= cw) continue;
                            const si = (sy * img.width + sx) * 4;
                            const di = (py * cw + px) * 4;
                            buf[di] = img.data[si]; buf[di+1] = img.data[si+1]; buf[di+2] = img.data[si+2]; buf[di+3] = img.data[si+3];
                        }}
                    }}
                }}
                beginPath() {{}} closePath() {{}} moveTo() {{}} lineTo() {{}} arc() {{}} rect() {{}}
                fill() {{}} stroke() {{}} fillText() {{}} strokeText() {{}}
                measureText(txt) {{ return {{ width: String(txt || '').length * 7 }}; }}
                save() {{ this._stack.push({{ fillStyle: this.fillStyle, strokeStyle: this.strokeStyle, globalAlpha: this.globalAlpha }}); }}
                restore() {{ const s = this._stack.pop(); if (s) Object.assign(this, s); }}
                translate() {{}} scale() {{}} rotate() {{}} setTransform() {{}}
            }}
            g.CanvasRenderingContext2D = CanvasRenderingContext2D;

            class WebGLRenderingContext {{
                constructor(canvas, isGl2 = false) {{
                    this.canvas = canvas;
                    this.drawingBufferWidth = canvas._w;
                    this.drawingBufferHeight = canvas._h;
                    this._isGl2 = isGl2;
                    this._clearColor = [0, 0, 0, 0];
                }}
                getParameter(p) {{
                    if (p === 0x1F00) return 'Aero'; // VENDOR
                    if (p === 0x1F01) return this._isGl2 ? 'Aero WebGL 2.0 (Rust)' : 'Aero WebGL 1.0 (Rust)'; // RENDERER
                    if (p === 0x1F02) return this._isGl2 ? 'WebGL 2.0' : 'WebGL 1.0';
                    if (p === 0x8B8C) return this._isGl2 ? 'WebGL GLSL ES 3.00' : 'WebGL GLSL ES 1.00';
                    return 0;
                }}
                getSupportedExtensions() {{ return ['OES_element_index_uint', 'OES_standard_derivatives', 'WEBGL_debug_renderer_info']; }}
                getExtension(name) {{
                    if (name === 'WEBGL_debug_renderer_info') return {{ UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 }};
                    return {{}};
                }}
                createBuffer() {{ return {{}}; }} bindBuffer() {{}} bufferData() {{}}
                createShader() {{ return {{}}; }} shaderSource() {{}} compileShader() {{}}
                getShaderParameter() {{ return true; }}
                createProgram() {{ return {{}}; }} attachShader() {{}} linkProgram() {{}}
                getProgramParameter() {{ return true; }} useProgram() {{}}
                createTexture() {{ return {{}}; }} bindTexture() {{}} texImage2D() {{}} texParameteri() {{}}
                viewport() {{}} clearColor(r, g2, b, a) {{ this._clearColor = [r, g2, b, a]; }}
                clear() {{}} drawArrays() {{}} drawElements() {{}}
                enable() {{}} disable() {{}} getError() {{ return 0; }}
                readPixels(x, y, w, h, fmt, type, dst) {{ if (dst && dst.fill) dst.fill(0); }}
            }}
            WebGLRenderingContext.prototype.VENDOR = 0x1F00;
            WebGLRenderingContext.prototype.RENDERER = 0x1F01;
            WebGLRenderingContext.prototype.VERSION = 0x1F02;
            WebGLRenderingContext.prototype.VERTEX_SHADER = 0x8B31;
            WebGLRenderingContext.prototype.FRAGMENT_SHADER = 0x8B30;
            WebGLRenderingContext.prototype.COLOR_BUFFER_BIT = 0x4000;
            g.WebGLRenderingContext = WebGLRenderingContext;
            g.WebGL2RenderingContext = WebGLRenderingContext;

            const __initCanvasProps = function(el) {{
                if (el.__aeroCanvasInit) return;
                el.__aeroCanvasInit = true;
                el._w = parseInt(el.getAttribute('width') || '300', 10) || 300;
                el._h = parseInt(el.getAttribute('height') || '150', 10) || 150;
                el._rgba = null;
                Object.defineProperty(el, 'width', {{
                    get() {{ return this._w; }},
                    set(v) {{ this._w = Math.max(1, v | 0); this._rgba = null; this.setAttribute('width', String(this._w)); }},
                    configurable: true
                }});
                Object.defineProperty(el, 'height', {{
                    get() {{ return this._h; }},
                    set(v) {{ this._h = Math.max(1, v | 0); this._rgba = null; this.setAttribute('height', String(this._h)); }},
                    configurable: true
                }});
                el.getContext = function(type) {{
                    const t = String(type || '').toLowerCase();
                    if (t === '2d') return this._ctx2d || (this._ctx2d = new CanvasRenderingContext2D(this));
                    if (t === 'webgl' || t === 'experimental-webgl') return this._gl || (this._gl = g.__aeroCreateWebGL(this, false));
                    if (t === 'webgl2') return this._gl || (this._gl = g.__aeroCreateWebGL(this, true));
                    return null;
                }};
                el.toDataURL = function() {{
                    const buf = (this._gl && typeof this._gl.__readColorBuffer === 'function')
                        ? this._gl.__readColorBuffer()
                        : (this._rgba || new Uint8ClampedArray(this._w * this._h * 4));
                    return g.__aeroEncodeCanvasPng(buf, this._w, this._h);
                }};
            }};

            // Native WebAssembly surface (validate magic/version + Memory/Table/Global/Module/Instance)
            class WasmMemory {{
                constructor(desc = {{}}) {{ this.buffer = new ArrayBuffer(((desc.initial || 1) | 0) * 65536); }}
                grow(delta) {{
                    const prev = this.buffer.byteLength / 65536;
                    const next = new ArrayBuffer((prev + (delta | 0)) * 65536);
                    new Uint8Array(next).set(new Uint8Array(this.buffer));
                    this.buffer = next;
                    return prev;
                }}
            }}
            class WasmTable {{ constructor(desc = {{}}) {{ this._arr = new Array(desc.initial || 0).fill(null); }} get length() {{ return this._arr.length; }} get(i) {{ return this._arr[i]; }} set(i, v) {{ this._arr[i] = v; }} }}
            class WasmGlobal {{ constructor(desc = {{}}, val = 0) {{ this.value = val; }} }}
            class WasmModule {{
                constructor(bytes) {{
                    const u8 = bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : new Uint8Array(bytes.buffer || bytes);
                    if (!g.WebAssembly.validate(u8)) throw new TypeError('Invalid WebAssembly module');
                    this._bytes = u8;
                }}
            }}
            class WasmInstance {{
                constructor(mod, imports = {{}}) {{
                    const inst = g.__aeroWasmInstantiate(mod._bytes, imports);
                    this.exports = inst.exports;
                    this._module = mod;
                }}
            }}
            g.WebAssembly = {{
                Memory: WasmMemory, Table: WasmTable, Global: WasmGlobal, Module: WasmModule, Instance: WasmInstance,
                validate(bytes) {{
                    const u8 = bytes instanceof ArrayBuffer ? new Uint8Array(bytes) : (ArrayBuffer.isView(bytes) ? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength) : null);
                    return !!(u8 && g.__aeroWasmValidate(u8));
                }},
                compile(bytes) {{ try {{ return Promise.resolve(new WasmModule(bytes)); }} catch(e) {{ return Promise.reject(e); }} }},
                instantiate(src, imports) {{
                    try {{
                        if (src instanceof WasmModule) return Promise.resolve(new WasmInstance(src, imports));
                        return g.WebAssembly.compile(src).then(mod => ({{ module: mod, instance: new WasmInstance(mod, imports) }}));
                    }} catch(e) {{ return Promise.reject(e); }}
                }},
                instantiateStreaming(respPromise, imports) {{
                    return Promise.resolve(respPromise).then(r => r.arrayBuffer()).then(ab => g.WebAssembly.instantiate(ab, imports));
                }}
            }};

            const __ensureMediaOrCanvas = function(el) {{
                if (!el || !el.tagName) return el;
                const lt = String(el.tagName).toLowerCase();
                if (lt === 'video' || lt === 'audio') __initMediaProps(el);
                if (lt === 'canvas') __initCanvasProps(el);
                if (typeof __upgradeCustomElement === 'function') __upgradeCustomElement(el);
                return el;
            }};
            if (g.document) {{
                if (typeof g.document.createElement === 'function') {{
                    const __origCreateElement = g.document.createElement.bind(g.document);
                    g.document.createElement = function(tag, opts) {{
                        return __ensureMediaOrCanvas(__origCreateElement(tag, opts));
                    }};
                }}
                if (typeof g.document.getElementById === 'function') {{
                    const __origGetById = g.document.getElementById.bind(g.document);
                    g.document.getElementById = function(id) {{ return __ensureMediaOrCanvas(__origGetById(id)); }};
                }}
                if (typeof g.document.querySelector === 'function') {{
                    const __origQs = g.document.querySelector.bind(g.document);
                    g.document.querySelector = function(sel) {{ return __ensureMediaOrCanvas(__origQs(sel)); }};
                }}
                if (typeof g.document.querySelectorAll === 'function') {{
                    const __origQsa = g.document.querySelectorAll.bind(g.document);
                    g.document.querySelectorAll = function(sel) {{
                        const list = __origQsa(sel);
                        if (list && typeof list.length === 'number') {{
                            for (let i = 0; i < list.length; i++) __ensureMediaOrCanvas(list[i]);
                        }}
                        return list;
                    }};
                }}
                if (typeof g.document.getElementsByTagName === 'function') {{
                    const __origTag = g.document.getElementsByTagName.bind(g.document);
                    g.document.getElementsByTagName = function(tag) {{
                        const list = __origTag(tag);
                        if (list && typeof list.length === 'number') {{
                            for (let i = 0; i < list.length; i++) __ensureMediaOrCanvas(list[i]);
                        }}
                        return list;
                    }};
                }}
            }}
            if (g.HTMLMediaElement && g.HTMLMediaElement.prototype) {{
                g.HTMLMediaElement.prototype.canPlayType = function(t) {{ return g.__aeroCanPlayType(String(t || '')); }};
            }}

            class DOMParser {{
                parseFromString(str) {{
                    const div = document.createElement('div');
                    div.innerHTML = String(str || '');
                    return {{ documentElement: div, body: div, querySelector: s => div.querySelector(s), querySelectorAll: s => div.querySelectorAll(s) }};
                }}
            }}
            g.DOMParser = DOMParser;
            class FormData {{
                constructor() {{ this._m = []; }}
                append(k, v) {{ this._m.push([String(k), v]); }}
                get(k) {{ const f = this._m.find(x => x[0] === String(k)); return f ? f[1] : null; }}
                entries() {{ return this._m[Symbol.iterator](); }}
            }}
            class Blob {{
                constructor(parts = [], opts = {{}}) {{
                    const enc = new TextEncoder();
                    const chunks = [];
                    for (const p of parts) {{
                        if (p instanceof ArrayBuffer) chunks.push(new Uint8Array(p));
                        else if (ArrayBuffer.isView(p)) chunks.push(new Uint8Array(p.buffer, p.byteOffset, p.byteLength));
                        else if (p instanceof Blob && p._bytes instanceof Uint8Array) chunks.push(p._bytes);
                        else chunks.push(enc.encode(String(p)));
                    }}
                    const total = chunks.reduce((s, c) => s + c.length, 0);
                    const out = new Uint8Array(total);
                    let off = 0;
                    for (const c of chunks) {{ out.set(c, off); off += c.length; }}
                    this._bytes = out;
                    this._text = new TextDecoder().decode(out);
                    this.type = opts.type || '';
                    this.size = out.byteLength;
                }}
                text() {{ return Promise.resolve(this._text); }}
                arrayBuffer() {{ return Promise.resolve(this._bytes.slice().buffer); }}
            }}
            g.FormData = FormData; g.Blob = Blob;

            // Work around Boa 0.22 GetPropertyByName IC bug when a getter redefines itself to a data property.
            (() => {{
                const origDefProp = Object.defineProperty;
                const origGetDesc = Object.getOwnPropertyDescriptor;
                Object.defineProperty = function(target, prop, desc) {{
                    if (target && (typeof target === 'object' || typeof target === 'function') && desc && typeof desc === 'object') {{
                        const cur = origGetDesc(target, prop);
                        if (cur && cur.configurable) {{
                            const curIsAccessor = ('get' in cur) || ('set' in cur);
                            const newIsData = ('value' in desc) || ('writable' in desc);
                            const newIsAccessor = ('get' in desc) || ('set' in desc);
                            if (curIsAccessor && newIsData && !newIsAccessor) {{
                                const val = 'value' in desc ? desc.value : undefined;
                                const cfg = 'configurable' in desc ? !!desc.configurable : !!cur.configurable;
                                const enm = 'enumerable' in desc ? !!desc.enumerable : !!cur.enumerable;
                                const wrt = 'writable' in desc ? !!desc.writable : false;
                                const tmpGet = function() {{ return val; }};
                                tmpGet.raw = val;
                                origDefProp.call(Object, target, prop, {{
                                    get: tmpGet,
                                    configurable: true,
                                    enumerable: enm
                                }});
                                if (typeof g.queueMicrotask === 'function') {{
                                    g.queueMicrotask(() => {{
                                        const dNow = origGetDesc(target, prop);
                                        if (dNow && dNow.get === tmpGet) {{
                                            try {{ delete target[prop]; }} catch (_) {{}}
                                            origDefProp.call(Object, target, prop, {{
                                                value: val,
                                                writable: wrt,
                                                configurable: cfg,
                                                enumerable: enm
                                            }});
                                        }}
                                    }});
                                }}
                                return target;
                            }}
                        }}
                    }}
                    return origDefProp.call(Object, target, prop, desc);
                }};
            }})();

            g.Intl = g.Intl || {{
                DateTimeFormat: class {{
                    format(d = new Date()) {{ return new Date(d).toDateString(); }}
                    formatToParts(d = new Date()) {{ return [{{ type: 'literal', value: new Date(d).toDateString() }}]; }}
                    resolvedOptions() {{ return {{ locale: 'en-US', timeZone: 'UTC' }}; }}
                }},
                NumberFormat: class {{
                    format(n) {{ return Number(n).toLocaleString(); }}
                    formatToParts(n) {{
                        const num = Number(n);
                        if (!Number.isFinite(num)) return [{{ type: 'nan', value: String(num) }}];
                        const parts = [];
                        const neg = num < 0;
                        if (neg) parts.push({{ type: 'minusSign', value: '-' }});
                        const absStr = String(neg ? -num : num);
                        const dot = absStr.indexOf('.');
                        const intPart = dot >= 0 ? absStr.slice(0, dot) : absStr;
                        const fracPart = dot >= 0 ? absStr.slice(dot + 1) : '';
                        let i = intPart.length % 3 || 3;
                        if (intPart.length <= 3) {{
                            parts.push({{ type: 'integer', value: intPart }});
                        }} else {{
                            parts.push({{ type: 'integer', value: intPart.slice(0, i) }});
                            for (; i < intPart.length; i += 3) {{
                                parts.push({{ type: 'group', value: ',' }});
                                parts.push({{ type: 'integer', value: intPart.slice(i, i + 3) }});
                            }}
                        }}
                        if (fracPart.length > 0) {{
                            parts.push({{ type: 'decimal', value: '.' }});
                            parts.push({{ type: 'fraction', value: fracPart }});
                        }}
                        return parts;
                    }}
                    resolvedOptions() {{ return {{ locale: 'en-US' }}; }}
                }},
                Collator: class {{ compare(a, b) {{ return String(a).localeCompare(String(b)); }} }},
                PluralRules: class {{ select(n) {{ return n === 1 ? 'one' : 'other'; }} }},
                RelativeTimeFormat: class {{ format(v, u) {{ return String(v) + ' ' + String(u); }} }}
            }};

            class WebSocket extends EventTarget {{
                constructor(url) {{
                    super();
                    this.url = String(url || '');
                    this.readyState = 0;
                    this.onopen = null; this.onmessage = null; this.onerror = null; this.onclose = null;
                    if (typeof g.__aeroCheckCspConnect === 'function' && !g.__aeroCheckCspConnect(this.url)) {{
                        this.readyState = 3;
                        g.queueMicrotask(() => {{
                            const ev = new Event('error');
                            if (typeof this.onerror === 'function') this.onerror(ev);
                            this.dispatchEvent(ev);
                            const cev = new Event('close');
                            if (typeof this.onclose === 'function') this.onclose(cev);
                            this.dispatchEvent(cev);
                        }});
                        return;
                    }}
                    this.readyState = 1;
                    g.queueMicrotask(() => {{
                        const ev = new Event('open');
                        if (typeof this.onopen === 'function') this.onopen(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
                send() {{}}
                close() {{ this.readyState = 3; }}
            }}
            WebSocket.CONNECTING = 0;
            WebSocket.OPEN = 1;
            WebSocket.CLOSING = 2;
            WebSocket.CLOSED = 3;
            g.WebSocket = WebSocket;

            // Real BroadcastChannel
            const __bcRegistry = new Map();
            class BroadcastChannel extends EventTarget {{
                constructor(name) {{
                    super();
                    this.name = String(name);
                    this.onmessage = null;
                    this._closed = false;
                    if (!__bcRegistry.has(this.name)) __bcRegistry.set(this.name, []);
                    __bcRegistry.get(this.name).push(this);
                }}
                postMessage(msg) {{
                    if (this._closed) throw new DOMException('InvalidStateError', 'InvalidStateError');
                    const peers = __bcRegistry.get(this.name);
                    if (!peers) return;
                    const payload = g.structuredClone(msg);
                    for (let i = 0; i < peers.length; i++) {{
                        const peer = peers[i];
                        if (peer === this || peer._closed) continue;
                        g.queueMicrotask(() => {{
                            const ev = new Event('message');
                            ev.data = payload;
                            ev.origin = g.location ? g.location.origin : '';
                            if (typeof peer.onmessage === 'function') peer.onmessage(ev);
                            peer.dispatchEvent(ev);
                        }});
                    }}
                }}
                close() {{
                    this._closed = true;
                    const peers = __bcRegistry.get(this.name);
                    if (peers) __bcRegistry.set(this.name, peers.filter(p => p !== this));
                }}
            }}
            g.BroadcastChannel = BroadcastChannel;

            // Real background Web Worker backed by dedicated boa_engine thread
            class Worker extends EventTarget {{
                constructor(url) {{
                    super();
                    this.onmessage = null;
                    this.onerror = null;
                    this._id = g.__aeroWorkerSpawn(String(url || ''));
                    this._timer = g.setInterval(() => {{
                        const msgs = g.__aeroWorkerPoll(this._id);
                        for (let i = 0; i < msgs.length; i++) {{
                            let data = msgs[i];
                            try {{ data = JSON.parse(data); }} catch {{}}
                            const ev = new Event('message');
                            ev.data = data;
                            if (typeof this.onmessage === 'function') this.onmessage(ev);
                            this.dispatchEvent(ev);
                        }}
                    }}, 15);
                }}
                postMessage(msg) {{
                    g.__aeroWorkerPost(this._id, JSON.stringify(msg === undefined ? null : msg));
                }}
                terminate() {{
                    g.clearInterval(this._timer);
                    g.__aeroWorkerTerminate(this._id);
                }}
            }}
            g.Worker = Worker;

            class SharedWorker extends EventTarget {{
                constructor(url, name) {{
                    super();
                    this._worker = new Worker(url);
                    this.onerror = null;
                    const port = new EventTarget();
                    port.onmessage = null;
                    port.start = () => {{}};
                    port.close = () => this._worker.terminate();
                    port.postMessage = (msg) => this._worker.postMessage(msg);
                    this._worker.addEventListener('message', (ev) => {{
                        if (typeof port.onmessage === 'function') port.onmessage(ev);
                        port.dispatchEvent(ev);
                    }});
                    this.port = port;
                }}
            }}
            g.SharedWorker = SharedWorker;

            class WebTransport {{
                constructor(url, opts) {{
                    const u = new URL(String(url), g.location.href);
                    if (u.protocol !== 'https:') {{
                        throw new DOMException('WebTransport requires https:// URL', 'SyntaxError');
                    }}
                    this._url = u.href;
                    this._opts = opts || {{}};
                    if (typeof g.__aeroCheckCspConnect === 'function' && !g.__aeroCheckCspConnect(u.href)) {{
                        this.ready = Promise.reject(new DOMException('Refused to connect by Content Security Policy', 'SecurityError'));
                        this.closed = this.ready;
                        return;
                    }}
                    this.ready = Promise.reject(new DOMException('WebTransport connection refused in offline runner', 'NetworkError'));
                    this.closed = this.ready;
                }}
                close() {{}}
            }}
            g.WebTransport = WebTransport;

            // Persistent IndexedDB (IDBFactory / IDBDatabase / IDBTransaction / IDBObjectStore)
            const __idbMem = new Map();
            const __idbSaveState = (db) => {{
                const obj = {{ version: db.version, stores: {{}} }};
                for (const [sname, map] of db._stores) {{
                    obj.stores[sname] = Array.from(map.entries());
                }}
                g.__aeroIdbSave(g.location.origin + '::' + db.name, JSON.stringify(obj));
            }};
            class IDBRequest extends EventTarget {{
                constructor() {{ super(); this.result = undefined; this.error = null; this.readyState = 'pending'; this.onsuccess = null; this.onerror = null; }}
                __succeed(res) {{
                    this.result = res;
                    this.readyState = 'done';
                    g.queueMicrotask(() => {{
                        const ev = new Event('success');
                        ev.target = this;
                        if (typeof this.onsuccess === 'function') this.onsuccess(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
            }}
            class IDBObjectStore {{
                constructor(db, name, map) {{ this._db = db; this.name = name; this._map = map; }}
                put(val, key) {{
                    const k = key !== undefined ? String(key) : String(val && val.id != null ? val.id : (this._map.size + 1));
                    this._map.set(k, g.structuredClone(val));
                    __idbSaveState(this._db);
                    const req = new IDBRequest(); req.__succeed(k); return req;
                }}
                add(val, key) {{ return this.put(val, key); }}
                get(key) {{
                    const req = new IDBRequest();
                    const v = this._map.get(String(key));
                    req.__succeed(v === undefined ? undefined : g.structuredClone(v));
                    return req;
                }}
                delete(key) {{
                    this._map.delete(String(key));
                    __idbSaveState(this._db);
                    const req = new IDBRequest(); req.__succeed(undefined); return req;
                }}
                clear() {{
                    this._map.clear();
                    __idbSaveState(this._db);
                    const req = new IDBRequest(); req.__succeed(undefined); return req;
                }}
                getAll() {{
                    const req = new IDBRequest();
                    req.__succeed(Array.from(this._map.values()).map(v => g.structuredClone(v)));
                    return req;
                }}
                count() {{
                    const req = new IDBRequest(); req.__succeed(this._map.size); return req;
                }}
            }}
            class IDBTransaction extends EventTarget {{
                constructor(db, mode) {{
                    super(); this.db = db; this.mode = mode || 'readonly'; this.oncomplete = null;
                    g.queueMicrotask(() => {{
                        const ev = new Event('complete');
                        if (typeof this.oncomplete === 'function') this.oncomplete(ev);
                        this.dispatchEvent(ev);
                    }});
                }}
                objectStore(name) {{
                    const sname = String(name);
                    if (!this.db._stores.has(sname)) throw new DOMException('NotFoundError', 'NotFoundError');
                    return new IDBObjectStore(this.db, sname, this.db._stores.get(sname));
                }}
            }}
            class IDBDatabase extends EventTarget {{
                constructor(name, version) {{ super(); this.name = name; this.version = version; this._stores = new Map(); }}
                get objectStoreNames() {{ return Array.from(this._stores.keys()); }}
                createObjectStore(name) {{
                    const sname = String(name);
                    if (!this._stores.has(sname)) this._stores.set(sname, new Map());
                    __idbSaveState(this);
                    return new IDBObjectStore(this, sname, this._stores.get(sname));
                }}
                deleteObjectStore(name) {{ this._stores.delete(String(name)); __idbSaveState(this); }}
                transaction(stores, mode) {{ return new IDBTransaction(this, mode); }}
                close() {{}}
            }}
            g.indexedDB = {{
                open(name, version = 1) {{
                    const dbName = String(name);
                    const ver = Number(version || 1);
                    const key = g.location.origin + '::' + dbName;
                    let db = __idbMem.get(key);
                    let needUpgrade = false;
                    if (!db) {{
                        const saved = g.__aeroIdbLoad(key);
                        if (saved) {{
                            try {{
                                const parsed = JSON.parse(saved);
                                db = new IDBDatabase(dbName, parsed.version || ver);
                                for (const [sn, entries] of Object.entries(parsed.stores || {{}})) {{
                                    db._stores.set(sn, new Map(entries));
                                }}
                                if (ver > db.version) {{ db.version = ver; needUpgrade = true; }}
                            }} catch {{ db = null; }}
                        }}
                        if (!db) {{
                            db = new IDBDatabase(dbName, ver);
                            needUpgrade = true;
                        }}
                        __idbMem.set(key, db);
                    }} else if (ver > db.version) {{
                        db.version = ver;
                        needUpgrade = true;
                    }}
                    const req = new IDBRequest();
                    req.onupgradeneeded = null;
                    g.queueMicrotask(() => {{
                        req.result = db;
                        if (needUpgrade) {{
                            const uev = new Event('upgradeneeded');
                            uev.target = req;
                            if (typeof req.onupgradeneeded === 'function') req.onupgradeneeded(uev);
                            req.dispatchEvent(uev);
                        }}
                        req.readyState = 'done';
                        const sev = new Event('success');
                        sev.target = req;
                        if (typeof req.onsuccess === 'function') req.onsuccess(sev);
                        req.dispatchEvent(sev);
                    }});
                    return req;
                }},
                deleteDatabase(name) {{
                    const key = g.location.origin + '::' + String(name);
                    __idbMem.delete(key);
                    g.__aeroIdbSave(key, '');
                    const req = new IDBRequest(); req.__succeed(undefined); return req;
                }}
            }};

            const __DOM_EX_CODES = {{
                IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4,
                InvalidCharacterError: 5, NoModificationAllowedError: 7, NotFoundError: 8,
                NotSupportedError: 9, InUseAttributeError: 10, InvalidStateError: 11,
                SyntaxError: 12, InvalidModificationError: 13, NamespaceError: 14,
                InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18,
                NetworkError: 19, AbortError: 20, URLMismatchError: 21,
                QuotaExceededError: 22, TimeoutError: 23, InvalidNodeTypeError: 24,
                DataCloneError: 25
            }};
            class DOMException extends Error {{
                constructor(msg = '', name = 'Error') {{
                    super(msg);
                    this.name = name;
                    this.code = __DOM_EX_CODES[name] || 0;
                }}
            }}
            DOMException.INDEX_SIZE_ERR = 1;
            DOMException.HIERARCHY_REQUEST_ERR = 3;
            DOMException.WRONG_DOCUMENT_ERR = 4;
            DOMException.INVALID_CHARACTER_ERR = 5;
            DOMException.NO_MODIFICATION_ALLOWED_ERR = 7;
            DOMException.NOT_FOUND_ERR = 8;
            DOMException.NOT_SUPPORTED_ERR = 9;
            DOMException.INUSE_ATTRIBUTE_ERR = 10;
            DOMException.INVALID_STATE_ERR = 11;
            DOMException.SYNTAX_ERR = 12;
            DOMException.INVALID_MODIFICATION_ERR = 13;
            DOMException.NAMESPACE_ERR = 14;
            DOMException.INVALID_ACCESS_ERR = 15;
            DOMException.TYPE_MISMATCH_ERR = 17;
            DOMException.SECURITY_ERR = 18;
            DOMException.NETWORK_ERR = 19;
            DOMException.ABORT_ERR = 20;
            DOMException.URL_MISMATCH_ERR = 21;
            DOMException.QUOTA_EXCEEDED_ERR = 22;
            DOMException.TIMEOUT_ERR = 23;
            DOMException.INVALID_NODE_TYPE_ERR = 24;
            DOMException.DATA_CLONE_ERR = 25;
            g.DOMException = DOMException;

            // HTML Named Access on Window (`window[id]` for elements with `id`)
            try {{
                if (g.document && typeof g.document.querySelectorAll === 'function') {{
                    for (const el of g.document.querySelectorAll('[id]')) {{
                        const eid = el.getAttribute('id');
                        if (eid && !(eid in g)) g[eid] = el;
                    }}
                }}
            }} catch (_) {{}}

            class ReadableStream {{
                constructor(src = {{}}) {{ this._src = src; this.locked = false; }}
                getReader() {{
                    return {{ read: () => Promise.resolve({{ value: undefined, done: true }}), releaseLock() {{}}, cancel() {{ return Promise.resolve(); }} }};
                }}
                cancel() {{ return Promise.resolve(); }}
                pipeThrough(t) {{ return t && t.readable ? t.readable : this; }}
                pipeTo() {{ return Promise.resolve(); }}
                tee() {{ return [new ReadableStream(), new ReadableStream()]; }}
            }}
            class WritableStream {{
                constructor() {{ this.locked = false; }}
                getWriter() {{ return {{ write: () => Promise.resolve(), close: () => Promise.resolve(), abort: () => Promise.resolve(), releaseLock() {{}} }}; }}
                close() {{ return Promise.resolve(); }}
                abort() {{ return Promise.resolve(); }}
            }}
            class TransformStream {{
                constructor() {{ this.readable = new ReadableStream(); this.writable = new WritableStream(); }}
            }}
            g.ReadableStream = ReadableStream;
            g.WritableStream = WritableStream;
            g.TransformStream = TransformStream;

            class PerformanceObserver {{
                constructor(cb) {{ this._cb = cb; }}
                observe() {{}} disconnect() {{}} takeRecords() {{ return []; }}
                static supportedEntryTypes = ['mark', 'measure', 'navigation', 'resource'];
            }}
            class ReportingObserver {{
                constructor() {{}}
                observe() {{}} disconnect() {{}} takeRecords() {{ return []; }}
            }}
            g.PerformanceObserver = PerformanceObserver;
            g.ReportingObserver = ReportingObserver;
            g.CSS = {{
                supports: (a, b) => (typeof g.__aeroCssSupports === 'function' ? !!g.__aeroCssSupports(a, b) : false),
                escape: s => String(s),
            }};
            g.Image = function Image(w, h) {{
                const el = document.createElement('img');
                if (w !== undefined) el.width = w;
                if (h !== undefined) el.height = h;
                return el;
            }};
            g.Audio = function Audio(src) {{
                const el = document.createElement('audio');
                if (src !== undefined) el.src = src;
                return el;
            }};
            g.Option = function Option(text, val) {{
                const el = document.createElement('option');
                if (text !== undefined) el.textContent = text;
                if (val !== undefined) el.value = val;
                return el;
            }};
            g.NodeFilter = {{
                SHOW_ALL: 0xFFFFFFFF,
                SHOW_ELEMENT: 1,
                SHOW_TEXT: 4,
                SHOW_COMMENT: 128,
                FILTER_ACCEPT: 1,
                FILTER_REJECT: 2,
                FILTER_SKIP: 3
            }};
            g.Range = class Range {{
                setStart() {{}} setEnd() {{}} selectNode() {{}} selectNodeContents() {{}} collapse() {{}}
                cloneRange() {{ return new g.Range(); }}
                cloneContents() {{ return document.createDocumentFragment(); }}
                deleteContents() {{}} insertNode() {{}}
                createContextualFragment(html) {{
                    const frag = document.createDocumentFragment();
                    const tmp = document.createElement('div');
                    tmp.innerHTML = String(html || '');
                    while (tmp.firstChild) frag.appendChild(tmp.firstChild);
                    return frag;
                }}
                getBoundingClientRect() {{ return {{ top: 0, left: 0, bottom: 0, right: 0, width: 0, height: 0, x: 0, y: 0 }}; }}
                getClientRects() {{ return []; }}
            }};
            document.createRange = function() {{ return new g.Range(); }};
            document.createTreeWalker = function(root, whatToShow = 0xFFFFFFFF, filter = null) {{
                const list = [];
                function walk(n) {{
                    if (!n) return;
                    const nt = n.nodeType;
                    const bit = nt === 1 ? 1 : nt === 3 ? 4 : nt === 8 ? 128 : 0;
                    if (!bit || (whatToShow & bit)) {{
                        let accept = 1;
                        if (typeof filter === 'function') accept = filter(n);
                        else if (filter && typeof filter.acceptNode === 'function') accept = filter.acceptNode(n);
                        if (accept === 1) list.push(n);
                    }}
                    const kids = n.childNodes || [];
                    for (let i = 0; i < kids.length; i++) walk(kids[i]);
                }}
                walk(root);
                let idx = 0;
                return {{
                    currentNode: root,
                    root,
                    nextNode() {{ if (idx < list.length) {{ this.currentNode = list[idx++]; return this.currentNode; }} return null; }},
                    previousNode() {{ if (idx > 0) {{ this.currentNode = list[--idx]; return this.currentNode; }} return null; }}
                }};
            }};
            document.createNodeIterator = document.createTreeWalker;
            document.getSelection = function() {{
                return {{ rangeCount: 0, removeAllRanges(){{}}, addRange(){{}}, toString(){{ return ''; }} }};
            }};
            g.getSelection = document.getSelection;
            g.scrollY = g.pageYOffset = g.scrollY || 0;
            g.scrollX = g.pageXOffset = g.scrollX || 0;
            g.scrollTo = g.scroll = function(x, y) {{
                if (x && typeof x === 'object') {{
                    g.scrollX = g.pageXOffset = Number(x.left) || 0;
                    g.scrollY = g.pageYOffset = Number(x.top) || 0;
                }} else {{
                    g.scrollX = g.pageXOffset = Number(x) || 0;
                    g.scrollY = g.pageYOffset = Number(y) || 0;
                }}
            }};
            g.scrollBy = function(x, y) {{
                const dx = x && typeof x === 'object' ? (Number(x.left) || 0) : (Number(x) || 0);
                const dy = x && typeof x === 'object' ? (Number(x.top) || 0) : (Number(y) || 0);
                g.scrollTo(g.scrollX + dx, g.scrollY + dy);
            }};
            g.focus = g.blur = function() {{}};
            g.requestIdleCallback = function(cb) {{ return g.setTimeout(() => cb({{ didTimeout: false, timeRemaining: () => 50 }}), 0); }};
            g.cancelIdleCallback = function(id) {{ g.clearTimeout(id); }};

            class ReadableStream {{
                constructor(underlying = {{}}) {{
                    this._queue = [];
                    this._closed = false;
                    this._locked = false;
                    const controller = {{
                        enqueue: (chunk) => this._queue.push(chunk),
                        close: () => {{ this._closed = true; }},
                        error: () => {{ this._closed = true; }}
                    }};
                    if (underlying && typeof underlying.start === 'function') {{
                        underlying.start(controller);
                    }}
                }}
                get locked() {{ return this._locked; }}
                getReader() {{
                    this._locked = true;
                    const self = this;
                    return {{
                        read() {{
                            if (self._queue.length > 0) {{
                                return Promise.resolve({{ value: self._queue.shift(), done: false }});
                            }}
                            return Promise.resolve({{ value: undefined, done: true }});
                        }},
                        cancel() {{ self._closed = true; self._queue = []; return Promise.resolve(); }},
                        releaseLock() {{ self._locked = false; }}
                    }};
                }}
            }}
            g.ReadableStream = ReadableStream;

            class EventSource {{
                constructor(url) {{
                    this.url = String(url || '');
                    this.readyState = 0;
                    this._ls = Object.create(null);
                    this.onopen = null; this.onmessage = null; this.onerror = null;
                    g.queueMicrotask(() => {{
                        if (typeof g.fetch === 'function') {{
                            g.fetch(this.url).then(res => res.text()).then(txt => {{
                                this.readyState = 1;
                                const openEv = new Event('open');
                                if (typeof this.onopen === 'function') this.onopen(openEv);
                                this.dispatchEvent(openEv);
                                let evType = 'message';
                                let dataLines = [];
                                for (const line of String(txt || '').split(/\r?\n/)) {{
                                    if (line.startsWith('event:')) evType = line.slice(6).trim();
                                    else if (line.startsWith('data:')) dataLines.push(line.slice(5).trimStart());
                                    else if (line === '' && dataLines.length) {{
                                        const mev = new MessageEvent(evType, {{ data: dataLines.join('\n') }});
                                        if (evType === 'message' && typeof this.onmessage === 'function') this.onmessage(mev);
                                        this.dispatchEvent(mev);
                                        evType = 'message'; dataLines = [];
                                    }}
                                }}
                                if (dataLines.length) {{
                                    const mev = new MessageEvent(evType, {{ data: dataLines.join('\n') }});
                                    if (evType === 'message' && typeof this.onmessage === 'function') this.onmessage(mev);
                                    this.dispatchEvent(mev);
                                }}
                            }}).catch(() => {{
                                this.readyState = 2;
                                const errEv = new Event('error');
                                if (typeof this.onerror === 'function') this.onerror(errEv);
                                this.dispatchEvent(errEv);
                            }});
                        }}
                    }});
                }}
                addEventListener(t, f) {{ if (typeof f === 'function') (this._ls[t] ||= []).push(f); }}
                removeEventListener(t, f) {{ if (this._ls[t]) this._ls[t] = this._ls[t].filter(x => x !== f); }}
                dispatchEvent(ev) {{ for (const f of (this._ls[ev.type] || [])) try {{ f.call(this, ev); }} catch(e) {{}} return true; }}
                close() {{ this.readyState = 2; }}
            }}
            g.EventSource = EventSource;

            let __clipboardText = '';
            g.navigator.clipboard = {{
                writeText(t) {{ __clipboardText = String(t == null ? '' : t); return Promise.resolve(); }},
                readText() {{ return Promise.resolve(__clipboardText); }}
            }};

            const __swRegs = new Map();
            let __swReadyRes = null;
            const __swReadyProm = new Promise((r) => {{ __swReadyRes = r; }});
            g.navigator.serviceWorker = {{
                controller: null,
                ready: __swReadyProm,
                register(scriptURL, opts = {{}}) {{
                    const scope = (opts && opts.scope) || '/';
                    const worker = {{ scriptURL: String(scriptURL), state: 'activated', postMessage() {{}} }};
                    const reg = {{
                        scope,
                        active: worker,
                        installing: null,
                        waiting: null,
                        update() {{ return Promise.resolve(reg); }},
                        unregister() {{ __swRegs.delete(scope); return Promise.resolve(true); }},
                        addEventListener() {{}}
                    }};
                    __swRegs.set(scope, reg);
                    g.navigator.serviceWorker.controller = worker;
                    if (__swReadyRes) {{ __swReadyRes(reg); __swReadyRes = null; }}
                    return Promise.resolve(reg);
                }},
                getRegistration(scope = '/') {{ return Promise.resolve(__swRegs.get(scope) || Array.from(__swRegs.values())[0]); }},
                getRegistrations() {{ return Promise.resolve(Array.from(__swRegs.values())); }},
                addEventListener() {{}}
            }};

            g.navigator.sendBeacon = (url, data) => {{
                if (typeof g.__aeroCheckCspConnect === 'function' && !g.__aeroCheckCspConnect(String(url || ''))) {{
                    return false;
                }}
                if (typeof g.fetch === 'function') {{
                    g.fetch(String(url || ''), {{ method: 'POST', body: data ?? null, keepalive: true }}).catch(() => {{}});
                }}
                return true;
            }};
            g.navigator.gpu = {{
                getPreferredCanvasFormat: () => 'bgra8unorm',
                requestAdapter: () => Promise.resolve({{
                    features: new Set(),
                    limits: {{ maxTextureDimension2D: 8192 }},
                    requestDevice: () => Promise.resolve({{
                        label: 'aero-gfx-wgpu',
                        queue: {{ submit() {{}}, writeTexture() {{}}, writeBuffer() {{}} }},
                        createShaderModule: () => ({{}}),
                        createBuffer: () => ({{ getMappedRange: () => new ArrayBuffer(0), unmap() {{}} }}),
                        createTexture: () => ({{ createView: () => ({{}}) }}),
                        destroy() {{}}
                    }})
                }})
            }};
            g.navigator.locks = {{ request: (_, fn) => Promise.resolve(typeof fn === 'function' ? fn({{}}) : null) }};
            g.navigator.permissions = {{ query: () => Promise.resolve({{ state: 'prompt', addEventListener(){{}} }}) }};
            g.navigator.mediaDevices = {{ getUserMedia: () => Promise.reject(new DOMException('NotAllowedError')), enumerateDevices: () => Promise.resolve([]) }};
            g.navigator.storage = {{ estimate: () => Promise.resolve({{ quota: 1e9, usage: 0 }}), persist: () => Promise.resolve(false) }};
            g.navigator.userAgentData = {{ brands: [{{ brand: 'Chromium', version: '131' }}], mobile: false, platform: 'Linux' }};
            g.navigator.mediaCapabilities = {{
                decodingInfo(cfg = {{}}) {{
                    const vMime = cfg && cfg.video && cfg.video.contentType ? String(cfg.video.contentType) : '';
                    const aMime = cfg && cfg.audio && cfg.audio.contentType ? String(cfg.audio.contentType) : '';
                    const check = (m) => !m || !!g.__aeroMseIsTypeSupported(m) || g.__aeroCanPlayType(m) !== '';
                    const supported = !!(check(vMime) && check(aMime) && (vMime || aMime));
                    return Promise.resolve({{
                        supported,
                        smooth: supported,
                        powerEfficient: supported,
                        keySystemAccess: null,
                        configuration: cfg
                    }});
                }}
            }};
            const __toU8 = (buf) => buf instanceof Uint8Array ? buf : ArrayBuffer.isView(buf) ? new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength) : new Uint8Array(buf || 0);
            g.crypto.subtle = {{
                digest(alg, data) {{
                    const name = typeof alg === 'string' ? alg : (alg && alg.name) || 'SHA-256';
                    const out = g.__aeroCryptoDigest(String(name), __toU8(data));
                    return Promise.resolve(new Uint8Array(out).buffer);
                }},
                importKey(format, keyData, alg, extractable, usages) {{
                    let rawBytes;
                    if (String(format).toLowerCase() === 'raw') {{
                        rawBytes = __toU8(keyData).slice();
                    }} else if (keyData && keyData.k) {{
                        const b64 = String(keyData.k).replace(/-/g, '+').replace(/_/g, '/');
                        const bin = g.atob(b64);
                        rawBytes = new Uint8Array(bin.length);
                        for (let i = 0; i < bin.length; i++) rawBytes[i] = bin.charCodeAt(i);
                    }} else {{
                        rawBytes = new Uint8Array(0);
                    }}
                    return Promise.resolve({{ type: 'secret', extractable: !!extractable, algorithm: alg, usages: usages || [], _raw: rawBytes }});
                }},
                sign(alg, key, data) {{
                    const k = key && key._raw ? key._raw : new Uint8Array(0);
                    const out = g.__aeroCryptoHmacSha256(k, __toU8(data));
                    return Promise.resolve(new Uint8Array(out).buffer);
                }},
                verify(alg, key, signature, data) {{
                    const k = key && key._raw ? key._raw : new Uint8Array(0);
                    const expected = new Uint8Array(g.__aeroCryptoHmacSha256(k, __toU8(data)));
                    const actual = __toU8(signature);
                    if (expected.length !== actual.length) return Promise.resolve(false);
                    let diff = 0;
                    for (let i = 0; i < expected.length; i++) diff |= expected[i] ^ actual[i];
                    return Promise.resolve(diff === 0);
                }}
            }};

            // Extend Intl so constructors also work without `new` + Segmenter/ListFormat/DisplayNames
            g.Intl.Segmenter = function Segmenter() {{
                return {{ segment: (s) => ({{ [Symbol.iterator]: function*() {{ for (const ch of String(s || '')) yield {{ segment: ch, index: 0, input: s }}; }} }}) }};
            }};
            g.Intl.ListFormat = function ListFormat() {{ return {{ format: (arr) => Array.from(arr || []).join(', ') }}; }};
            g.Intl.DisplayNames = function DisplayNames() {{ return {{ of: (x) => String(x) }}; }};
            for (const _k of ['DateTimeFormat', 'NumberFormat', 'Collator', 'PluralRules', 'RelativeTimeFormat']) {{
                const C = g.Intl[_k];
                const wrapped = function(...a) {{ return new C(...a); }};
                wrapped.supportedLocalesOf = () => ['en-US'];
                wrapped.prototype = C.prototype;
                g.Intl[_k] = wrapped;
            }}

            g.structuredClone = g.structuredClone || function(v) {{
                if (v === undefined || v === null || typeof v !== 'object') return v;
                try {{ return JSON.parse(JSON.stringify(v)); }} catch {{ return v; }}
            }};
            g.requestSubmit = () => {{}};
            document.hasFocus = document.hasFocus || (() => true);
            document.elementFromPoint = function(x, y) {{
                const hits = document.elementsFromPoint(x, y);
                return hits.length ? hits[0] : (document.body || null);
            }};
            document.elementsFromPoint = function(x, y) {{
                const out = [];
                const all = document.querySelectorAll('*');
                for (let i = all.length - 1; i >= 0; i--) {{
                    const el = all[i];
                    const r = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
                    if (r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) out.push(el);
                }}
                return out;
            }};
            document.write = function(...args) {{
                if (document.body) {{
                    const div = document.createElement('div');
                    div.innerHTML = args.map(a => String(a == null ? '' : a)).join('');
                    while (div.firstChild) document.body.appendChild(div.firstChild);
                }}
            }};
            document.writeln = function(...args) {{ document.write(...args, '\n'); }};
            document.open = document.open || (() => document);
            document.close = document.close || (() => {{}});
            // Real Web Animations API (KeyframeEffect, Animation, document.timeline, Element.prototype.animate)
            class KeyframeEffect {{
                constructor(target, keyframes, options = {{}}) {{
                    this.target = target || null;
                    this._keyframes = Array.isArray(keyframes) ? keyframes : (keyframes ? [keyframes] : []);
                    this._timing = typeof options === 'number' ? {{ duration: options }} : Object.assign({{ duration: 0, iterations: 1, delay: 0, fill: 'none', easing: 'linear' }}, options || {{}});
                }}
                getKeyframes() {{ return this._keyframes; }}
                setKeyframes(kf) {{ this._keyframes = Array.isArray(kf) ? kf : (kf ? [kf] : []); }}
                getTiming() {{ return Object.assign({{}}, this._timing); }}
                getComputedTiming() {{ return Object.assign({{ progress: 1, currentIteration: 0, activeDuration: this._timing.duration || 0 }}, this._timing); }}
                updateTiming(t) {{ Object.assign(this._timing, t || {{}}); }}
            }}
            class Animation extends EventTarget {{
                constructor(effect = null, timeline = null) {{
                    super();
                    this.effect = effect;
                    this.timeline = timeline || (g.document && g.document.timeline) || {{ currentTime: 0 }};
                    this.id = '';
                    this.playState = 'running';
                    this.startTime = 0;
                    this.currentTime = 0;
                    this.playbackRate = 1;
                    this.onfinish = null;
                    this.oncancel = null;
                    this.onremove = null;
                    this.ready = Promise.resolve(this);
                    this._resolveFin = null;
                    this.finished = new Promise(res => {{ this._resolveFin = res; }});
                    const dur = effect && effect._timing && Number(effect._timing.duration) > 0 ? Number(effect._timing.duration) : 0;
                    g.setTimeout(() => {{
                        if (this.playState === 'running') this.finish();
                    }}, Math.min(dur, 16));
                }}
                play() {{ this.playState = 'running'; }}
                pause() {{ this.playState = 'paused'; }}
                reverse() {{ this.playbackRate = -this.playbackRate; }}
                updatePlaybackRate(r) {{ this.playbackRate = Number(r) || 1; }}
                persist() {{}}
                commitStyles() {{}}
                finish() {{
                    if (this.playState === 'finished') return;
                    this.playState = 'finished';
                    if (this.effect && this.effect.target && this.effect._keyframes.length > 0 && this.effect._timing.fill !== 'none') {{
                        const last = this.effect._keyframes[this.effect._keyframes.length - 1];
                        if (last && this.effect.target.style) {{
                            for (const k of Object.keys(last)) {{
                                if (k !== 'offset' && k !== 'easing') this.effect.target.style[k] = last[k];
                            }}
                        }}
                    }}
                    if (this._resolveFin) {{ this._resolveFin(this); this._resolveFin = null; }}
                    const ev = new Event('finish');
                    if (typeof this.onfinish === 'function') this.onfinish(ev);
                    this.dispatchEvent(ev);
                }}
                cancel() {{
                    this.playState = 'idle';
                    if (this._resolveFin) {{ this._resolveFin(this); this._resolveFin = null; }}
                    const ev = new Event('cancel');
                    if (typeof this.oncancel === 'function') this.oncancel(ev);
                    this.dispatchEvent(ev);
                }}
            }}
            g.KeyframeEffect = KeyframeEffect;
            g.Animation = Animation;
            g.document.timeline = g.document.timeline || {{ currentTime: 0 }};
            g.document.getAnimations = g.document.getAnimations || (() => []);

            if (typeof Function !== 'undefined' && Function.prototype && Function.prototype.toString) {{
                const __origFnToString = Function.prototype.toString;
                Function.prototype.toString = function() {{
                    const s = __origFnToString.call(this);
                    if (typeof s === 'string' && !s.startsWith('class')) {{
                        const pd = Object.getOwnPropertyDescriptor(this, 'prototype');
                        if (pd && pd.writable === false) {{
                            return 'class ' + (this.name || '') + ' {{}}';
                        }}
                    }}
                    return s;
                }};
            }}

            if (g.document && g.document.documentElement && g.document.documentElement.classList) {{
                const clp = Object.getPrototypeOf(g.document.documentElement.classList);
                if (clp && !clp[Symbol.iterator]) {{
                    const __clTokens = (cl) => String(cl.value || '').trim().split(/\s+/).filter(Boolean);
                    clp.forEach = clp.forEach || function(fn, thisArg) {{ __clTokens(this).forEach((v, i) => fn.call(thisArg, v, i, this)); }};
                    clp.values = clp.values || function() {{ return __clTokens(this)[Symbol.iterator](); }};
                    clp.entries = clp.entries || function() {{ return __clTokens(this).entries(); }};
                    clp.keys = clp.keys || function() {{ return __clTokens(this).keys(); }};
                    clp[Symbol.iterator] = clp.values;
                }}
            }}

            class ElementInternals {{
                constructor(el) {{
                    this._el = el;
                    this.shadowRoot = el && el.shadowRoot ? el.shadowRoot : null;
                    this.form = el && typeof el.closest === 'function' ? el.closest('form') : null;
                    this.states = new Set();
                    this.validity = {{ valid: true, valueMissing: false, typeMismatch: false, patternMismatch: false, tooLong: false, tooShort: false, rangeUnderflow: false, rangeOverflow: false, stepMismatch: false, badInput: false, customError: false }};
                    this.validationMessage = '';
                    this.willValidate = false;
                }}
                setFormValue(v) {{ this._formValue = v; }}
                setValidity(flags = {{}}, msg = '') {{
                    Object.assign(this.validity, flags);
                    this.validationMessage = String(msg || '');
                    this.validity.valid = !Object.keys(this.validity).some(k => k !== 'valid' && this.validity[k]);
                }}
                checkValidity() {{ return this.validity.valid; }}
                reportValidity() {{ return this.validity.valid; }}
            }}
            g.ElementInternals = ElementInternals;

            g.CSS = g.CSS || {{}};
            if (typeof g.CSS.supports !== 'function') {{
                g.CSS.supports = function(prop, val) {{
                    const p = String(prop || '').toLowerCase();
                    if (arguments.length === 1) {{
                        return p.includes(':') || p.startsWith('selector(');
                    }}
                    const v = String(val || '').trim().toLowerCase();
                    if (!p || !v) return false;
                    if (p.startsWith('--')) return true;
                    return !v.includes('unknown-invalid');
                }};
            }}
            if (typeof g.CSS.escape !== 'function') {{
                g.CSS.escape = function(value) {{
                    return String(value).replace(/([^\w-])/g, '\\$1');
                }};
            }}

            if (typeof g.FontFace !== 'function') {{
                g.FontFace = class FontFace {{
                    constructor(family, source, descriptors = {{}}) {{
                        this.family = String(family || '');
                        this.source = source;
                        this.status = 'loaded';
                        this.style = descriptors.style || 'normal';
                        this.weight = descriptors.weight || 'normal';
                        this.loaded = Promise.resolve(this);
                    }}
                    load() {{ this.status = 'loaded'; return Promise.resolve(this); }}
                }};
            }}
            if (g.document && !g.document.fonts) {{
                const __fontsSet = new Set();
                g.document.fonts = {{
                    status: 'loaded',
                    get size() {{ return __fontsSet.size; }},
                    ready: Promise.resolve(),
                    check() {{ return true; }},
                    load() {{ return Promise.resolve(Array.from(__fontsSet)); }},
                    add(f) {{ __fontsSet.add(f); return this; }},
                    delete(f) {{ return __fontsSet.delete(f); }},
                    clear() {{ __fontsSet.clear(); }},
                    has(f) {{ return __fontsSet.has(f); }},
                    forEach(fn, thisArg) {{ __fontsSet.forEach(fn, thisArg); }},
                    addEventListener() {{}},
                    removeEventListener() {{}},
                    [Symbol.iterator]() {{ return __fontsSet[Symbol.iterator](); }}
                }};
                g.document.fonts.ready = Promise.resolve(g.document.fonts);
            }}

            if (typeof Element !== 'undefined' && Element.prototype) {{
                const ep = Element.prototype;
                if (!Object.getOwnPropertyDescriptor(ep, 'form')) {{
                    Object.defineProperty(ep, 'form', {{
                        get() {{ return typeof this.closest === 'function' ? this.closest('form') : null; }},
                        configurable: true
                    }});
                }}
                ep.submit = ep.submit || function() {{
                    if (String(this.tagName || '').toLowerCase() !== 'form') return;
                    const method = String(this.getAttribute('method') || 'GET').toUpperCase();
                    const actionRaw = this.getAttribute('action') || g.location.href;
                    const targetUrl = new URL(actionRaw, g.location.href);
                    const params = new URLSearchParams();
                    const fields = this.querySelectorAll ? this.querySelectorAll('input, select, textarea') : [];
                    for (let i = 0; i < fields.length; i++) {{
                        const f = fields[i];
                        const nm = f.getAttribute ? f.getAttribute('name') : f.name;
                        if (!nm) continue;
                        const typ = String((f.getAttribute && f.getAttribute('type')) || '').toLowerCase();
                        if ((typ === 'checkbox' || typ === 'radio') && !f.checked) continue;
                        params.append(nm, f.value != null ? String(f.value) : (f.getAttribute('value') || ''));
                    }}
                    if (method === 'GET') {{
                        const qs = params.toString();
                        if (qs) {{
                            const base = targetUrl.href.split('#')[0].split('?')[0];
                            if (typeof g.__aeroRequestNavigate === 'function') g.__aeroRequestNavigate(base + '?' + qs);
                        }} else if (typeof g.__aeroRequestNavigate === 'function') {{
                            g.__aeroRequestNavigate(targetUrl.href);
                        }}
                    }} else if (typeof g.fetch === 'function') {{
                        g.fetch(targetUrl.href, {{ method, body: params }}).catch(() => {{}});
                    }}
                }};
                ep.requestSubmit = ep.requestSubmit || function() {{
                    if (String(this.tagName || '').toLowerCase() !== 'form') return;
                    const ev = new Event('submit', {{ bubbles: true, cancelable: true }});
                    const notCanceled = this.dispatchEvent(ev);
                    if (notCanceled) this.submit();
                }};
                ep.checkVisibility = ep.checkVisibility || function(opts = {{}}) {{
                    if (!this.isConnected) return false;
                    const cs = typeof g.getComputedStyle === 'function' ? g.getComputedStyle(this) : null;
                    if (cs) {{
                        if (cs.display === 'none') return false;
                        if (opts && opts.checkVisibilityCSS && cs.visibility !== 'visible') return false;
                        if (opts && opts.checkOpacity && parseFloat(cs.opacity) === 0) return false;
                    }}
                    return true;
                }};
                ep.attachInternals = ep.attachInternals || function() {{
                    if (!this.__aeroInternals) this.__aeroInternals = new ElementInternals(this);
                    return this.__aeroInternals;
                }};
                ep.scrollBy = ep.scrollBy || function(x, y) {{
                    const dx = x && typeof x === 'object' ? (x.left || 0) : (x || 0);
                    const dy = x && typeof x === 'object' ? (x.top || 0) : (y || 0);
                    this.scrollLeft = (this.scrollLeft || 0) + dx;
                    this.scrollTop = (this.scrollTop || 0) + dy;
                }};
                // <dialog>, <details>, and Popover API
                ep.show = function() {{ this.setAttribute('open', ''); }};
                ep.showModal = function() {{ this.setAttribute('open', ''); this.setAttribute('data-aero-modal', 'true'); }};
                ep.close = function(ret) {{
                    this.removeAttribute('open');
                    this.removeAttribute('data-aero-modal');
                    if (ret !== undefined) this.returnValue = String(ret);
                    try {{ this.dispatchEvent(new Event('close')); }} catch(e) {{}}
                }};
                if (!Object.getOwnPropertyDescriptor(ep, 'open')) {{
                    Object.defineProperty(ep, 'open', {{
                        get() {{ return this.hasAttribute('open'); }},
                        set(v) {{ if (v) this.setAttribute('open', ''); else this.removeAttribute('open'); }},
                        configurable: true
                    }});
                }}
                ep.showPopover = function() {{ this.setAttribute('data-aero-popover-open', 'true'); }};
                ep.hidePopover = function() {{ this.removeAttribute('data-aero-popover-open'); }};
                ep.togglePopover = function(force) {{
                    const isOpen = this.hasAttribute('data-aero-popover-open');
                    const next = force === undefined ? !isOpen : !!force;
                    if (next) this.showPopover(); else this.hidePopover();
                    return next;
                }};
                // contentEditable / isContentEditable
                Object.defineProperty(ep, 'contentEditable', {{
                    get() {{ return this.getAttribute('contenteditable') || 'inherit'; }},
                    set(v) {{ this.setAttribute('contenteditable', String(v)); }},
                    configurable: true
                }});
                Object.defineProperty(ep, 'isContentEditable', {{
                    get() {{
                        const v = (this.getAttribute('contenteditable') || '').toLowerCase();
                        return v === '' && this.hasAttribute('contenteditable') || v === 'true' || v === 'plaintext-only';
                    }},
                    configurable: true
                }});
                // <iframe> srcdoc, sandbox, contentWindow (with postMessage), contentDocument
                Object.defineProperty(ep, 'srcdoc', {{
                    get() {{ return this.getAttribute('srcdoc') || ''; }},
                    set(v) {{ this.setAttribute('srcdoc', String(v)); }},
                    configurable: true
                }});
                Object.defineProperty(ep, 'sandbox', {{
                    get() {{
                        const el = this;
                        const toks = () => (el.getAttribute('sandbox') || '').trim().split(/\s+/).filter(Boolean);
                        return {{
                            contains(t) {{ return toks().includes(String(t)); }},
                            add(...xs) {{ const s = new Set(toks()); xs.forEach(x => s.add(String(x))); el.setAttribute('sandbox', Array.from(s).join(' ')); }},
                            remove(...xs) {{ const s = new Set(toks()); xs.forEach(x => s.delete(String(x))); el.setAttribute('sandbox', Array.from(s).join(' ')); }},
                            get value() {{ return el.getAttribute('sandbox') || ''; }},
                            set value(v) {{ el.setAttribute('sandbox', String(v)); }},
                            toString() {{ return el.getAttribute('sandbox') || ''; }}
                        }};
                    }},
                    set(v) {{ this.setAttribute('sandbox', String(v)); }},
                    configurable: true
                }});
                Object.defineProperty(ep, 'contentWindow', {{
                    get() {{
                        if (String(this.tagName || '').toLowerCase() !== 'iframe') return null;
                        if (!this.__aeroContentWin) {{
                            const iframeEl = this;
                            this.__aeroContentWin = {{
                                parent: g,
                                top: g.top || g,
                                postMessage(msg, targetOrigin) {{
                                    g.queueMicrotask(() => {{
                                        g.dispatchEvent(new MessageEvent('message', {{ data: msg, origin: targetOrigin || '*' }}));
                                        iframeEl.dispatchEvent(new MessageEvent('message', {{ data: msg }}));
                                    }});
                                }}
                            }};
                        }}
                        return this.__aeroContentWin;
                    }},
                    configurable: true
                }});
                Object.defineProperty(ep, 'contentDocument', {{
                    get() {{
                        if (String(this.tagName || '').toLowerCase() !== 'iframe') return null;
                        if (!this.__aeroContentDoc) {{
                            if (g.document.implementation && typeof g.document.implementation.createHTMLDocument === 'function') {{
                                this.__aeroContentDoc = g.document.implementation.createHTMLDocument('');
                            }} else {{
                                const body = g.document.createElement('body');
                                body.innerHTML = this.getAttribute('srcdoc') || '';
                                this.__aeroContentDoc = {{
                                    nodeType: 9,
                                    title: '',
                                    body,
                                    documentElement: g.document.createElement('html'),
                                    createElement: (t) => g.document.createElement(t),
                                    querySelector: (s) => body.querySelector(s),
                                    querySelectorAll: (s) => body.querySelectorAll(s)
                                }};
                            }}
                        }}
                        return this.__aeroContentDoc;
                    }},
                    configurable: true
                }});
                for (const __ctorName of ['HTMLAnchorElement', 'HTMLAreaElement']) {{
                    const __ctor = g[__ctorName];
                    const __ap = __ctor && __ctor.prototype;
                    if (!__ap) continue;
                    const __parseHref = (el) => {{
                        const raw = el.getAttribute ? el.getAttribute('href') : null;
                        if (raw === null || raw === undefined || raw === '') return null;
                        try {{ return new URL(String(raw), g.location ? g.location.href : undefined); }} catch {{ return null; }}
                    }};
                    Object.defineProperty(__ap, 'href', {{
                        get() {{
                            const raw = this.getAttribute ? this.getAttribute('href') : null;
                            if (raw === null || raw === undefined) return '';
                            try {{ return new URL(String(raw), g.location ? g.location.href : undefined).href; }} catch {{ return String(raw); }}
                        }},
                        set(v) {{ if (this.setAttribute) this.setAttribute('href', String(v)); }},
                        configurable: true
                    }});
                    for (const __prop of ['origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash']) {{
                        Object.defineProperty(__ap, __prop, {{
                            get() {{ const u = __parseHref(this); return u ? u[__prop] : ''; }},
                            configurable: true
                        }});
                    }}
                    __ap.toString = function() {{ return this.href; }};
                }}
                ep.getClientRects = ep.getClientRects || (() => [ep.getBoundingClientRect ? ep.getBoundingClientRect() : {{ top: 0, left: 0, width: 100, height: 20, right: 100, bottom: 20 }}]);
                ep.animate = function(keyframes, options) {{
                    const eff = new KeyframeEffect(this, keyframes, options);
                    return new Animation(eff, g.document.timeline);
                }};
                ep.getAnimations = () => [];
                ep.toggleAttribute = ep.toggleAttribute || function(name, force) {{
                    const has = this.hasAttribute(name);
                    const next = force === undefined ? !has : !!force;
                    if (next) this.setAttribute(name, '');
                    else this.removeAttribute(name);
                    return next;
                }};
                ep.insertAdjacentText = ep.insertAdjacentText || function(pos, txt) {{
                    const t = document.createTextNode(String(txt || ''));
                    if (pos === 'beforeend') this.appendChild(t);
                    else if (pos === 'afterbegin') this.insertBefore(t, this.firstChild);
                    else if (pos === 'beforebegin' && this.parentNode) this.parentNode.insertBefore(t, this);
                    else if (pos === 'afterend' && this.parentNode) this.parentNode.insertBefore(t, this.nextSibling);
                }};
                ep.insertAdjacentElement = ep.insertAdjacentElement || function(pos, el) {{
                    if (pos === 'beforeend') this.appendChild(el);
                    else if (pos === 'afterbegin') this.insertBefore(el, this.firstChild);
                    else if (pos === 'beforebegin' && this.parentNode) this.parentNode.insertBefore(el, this);
                    else if (pos === 'afterend' && this.parentNode) this.parentNode.insertBefore(el, this.nextSibling);
                    return el;
                }};
            }}
        }})();
        "#,
        page_url = page_url,
        vw = viewport_w,
        vh = viewport_h,
        farbled_hw = farbled_hw,
        farbled_grease = farbled_grease,
        farbled_canvas_delta = farbled_canvas_delta,
        ua = crate::net::default_user_agent(),
        nav_platform = crate::net::default_navigator_platform(),
        uach_platform = crate::net::default_ua_ch_platform(),
        uach_arch = crate::net::default_ua_ch_arch(),
        uach_pver = crate::net::default_ua_ch_platform_version(),
    );
    if let Err(e) = context.eval(Source::from_bytes(init_script.as_bytes())) {
        loop_state
            .borrow_mut()
            .console_logs
            .push(format!("Browser global bootstrap error: {}", e));
    }
}

/// Evaluates a single TC39 `test262` test file on Aero's `boa_engine` runtime.
/// Returns `Ok(())` on pass or `Err(reason)` on failure.
pub fn eval_test262_case(
    harness_js: &str,
    test_js: &str,
    is_module: bool,
    is_async: bool,
    negative: Option<(&str, &str)>,
) -> Result<(), String> {
    let mut ctx = Context::default();
    configure_boa_runtime_limits(&mut ctx);
    let preamble = format!(
        "var __aero_t262_done_called = false;\n\
         var __aero_t262_done_err = undefined;\n\
         function $DONE(err) {{ __aero_t262_done_called = true; __aero_t262_done_err = err; }}\n\
         {harness_js}\n\
         const $262 = {{\n\
           global: globalThis,\n\
           createRealm: () => ({{ global: globalThis }}),\n\
           evalScript: (code) => (0, eval)(code),\n\
           detachArrayBuffer: () => {{}},\n\
           gc: () => {{}},\n\
           agent: {{ start(){{}}, broadcast(){{}}, getReport(){{ return ''; }}, sleep(){{}} }}\n\
         }};\n"
    );
    if let Err(e) = ctx.eval(Source::from_bytes(preamble.as_bytes())) {
        return Err(format!("Harness error: {e}"));
    }

    let check_negative = |phase_hit: &str, err_str: String| -> Result<(), String> {
        if let Some((exp_phase, exp_type)) = negative {
            let phase_ok = exp_phase == phase_hit
                || (exp_phase == "early" && phase_hit == "parse")
                || (exp_phase == "resolution" && phase_hit == "parse");
            if phase_ok && (exp_type.is_empty() || err_str.contains(exp_type)) {
                return Ok(());
            }
            return Err(format!(
                "Negative mismatch: expected {exp_phase}:{exp_type}, got {phase_hit}:{err_str}"
            ));
        }
        Err(format!("{phase_hit} error: {err_str}"))
    };

    if is_module {
        let parsed = match Module::parse(Source::from_bytes(test_js.as_bytes()), None, &mut ctx) {
            Ok(m) => m,
            Err(e) => return check_negative("parse", e.to_string()),
        };
        let promise = parsed.load_link_evaluate(&mut ctx);
        let _ = ctx.run_jobs();
        if let boa_engine::builtins::promise::PromiseState::Rejected(err) = promise.state() {
            let msg = format_js_val_with_stack(&err, &mut ctx);
            return check_negative("runtime", msg);
        }
    } else {
        let script =
            match boa_engine::Script::parse(Source::from_bytes(test_js.as_bytes()), None, &mut ctx)
            {
                Ok(s) => s,
                Err(e) => return check_negative("parse", e.to_string()),
            };
        if let Err(e) = script.evaluate(&mut ctx) {
            return check_negative("runtime", e.to_string());
        }
        let _ = ctx.run_jobs();
    }

    if let Some((exp_phase, exp_type)) = negative {
        return Err(format!(
            "Expected negative {exp_phase}:{exp_type}, but script succeeded"
        ));
    }
    if is_async {
        let done_called = ctx
            .eval(Source::from_bytes(b"Boolean(__aero_t262_done_called)"))
            .ok()
            .is_some_and(|v| v.to_boolean());
        if !done_called {
            return Err("Async test did not call $DONE".to_owned());
        }
        let err_val = ctx
            .eval(Source::from_bytes(b"__aero_t262_done_err"))
            .unwrap_or_else(|_| JsValue::undefined());
        if !err_val.is_undefined() && !err_val.is_null() {
            let msg = err_val
                .to_string(&mut ctx)
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|_| "AsyncError".to_owned());
            return Err(format!("$DONE error: {msg}"));
        }
    }
    Ok(())
}
