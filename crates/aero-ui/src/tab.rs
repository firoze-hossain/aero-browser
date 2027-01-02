//! # Aero Tab Manager
//!
//! Handles multi-tab session state, navigation history stack, scroll offsets,
//! and page loading lifecycle for Aero Browser.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec::Vec,
};

use aero_engine::net::{
    default_sec_ch_ua, default_sec_ch_ua_full_version_list, default_sec_ch_ua_platform_header,
    default_user_agent, InternalPages, Url,
};
use aero_engine::shields::ShieldStats;

#[cfg(feature = "std")]
#[derive(Clone)]
pub struct SharedJsSession(pub std::rc::Rc<std::cell::RefCell<Box<dyn aero_engine::js::JsEngineBackend>>>);

#[cfg(feature = "std")]
impl SharedJsSession {
    pub fn new(session: aero_js_bridge::AeroJsBridge) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(Box::new(session))))
    }

    pub fn from_backend(backend: Box<dyn aero_engine::js::JsEngineBackend>) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(backend)))
    }
}

/// Returns `true` unconditionally now that `AeroJsBridge` (`engines/aero-js`) is
/// the default and only JavaScript engine (legacy `boa_engine` has been removed).
#[cfg(feature = "std")]
pub fn use_aero_js_engine() -> bool {
    true
}

/// Construct a standalone `AeroJsBridge` implementing `JsEngineBackend`.
#[cfg(feature = "std")]
pub fn new_aero_js_backend() -> Box<dyn aero_engine::js::JsEngineBackend> {
    Box::new(aero_js_bridge::AeroJsBridge::new())
}

#[cfg(feature = "std")]
impl std::fmt::Debug for SharedJsSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedJsSession").finish()
    }
}

#[cfg(feature = "std")]
pub enum JsWorkerCmd {
    Eval(String),
    SetViewport(usize, usize, f64),
    SpaTraverse(i32, String),
    Shutdown,
}

#[cfg(feature = "std")]
pub struct JsWorkerSnapshot {
    pub dom: aero_engine::dom::ArenaDom,
    pub title: Option<String>,
    pub favicon: Option<String>,
    pub issues: Vec<aero_engine::diagnostics::BrowserIssue>,
    pub pending_nav: Option<String>,
    pub spa_events: Vec<(String, String, String)>,
}

#[cfg(feature = "std")]
#[derive(Clone)]
pub struct JsWorkerHandle {
    pub cmd_tx: std::sync::mpsc::Sender<JsWorkerCmd>,
    pub snap_rx: std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<JsWorkerSnapshot>>>,
    pub busy_since_ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub interrupt: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
}

#[cfg(feature = "std")]
impl std::fmt::Debug for JsWorkerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JsWorkerHandle").finish()
    }
}

#[cfg(feature = "std")]
fn epoch_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
}

#[cfg(feature = "std")]
impl JsWorkerHandle {
    /// Returns `Some(elapsed_ms)` if the worker has been continuously busy in JS
    /// without yielding for at least 30 seconds.
    pub fn unresponsive_ms(&self) -> Option<u64> {
        let since = self.busy_since_ms.load(std::sync::atomic::Ordering::Relaxed);
        if since == 0 {
            return None;
        }
        let elapsed = epoch_ms_now().saturating_sub(since);
        (elapsed >= 30_000).then_some(elapsed)
    }

    /// User control: keep waiting for the unresponsive page (resets the 30s timer).
    pub fn continue_waiting(&self) {
        self.busy_since_ms
            .store(epoch_ms_now(), std::sync::atomic::Ordering::Relaxed);
    }

    /// User control: interrupt the running script and shut down the JS worker.
    pub fn stop_script(&self) {
        if let Ok(g) = self.interrupt.lock() {
            if let Some(flag) = g.as_ref() {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let _ = self.cmd_tx.send(JsWorkerCmd::Shutdown);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        effective_url: String,
        html_source: String,
        vp_w: usize,
        vp_h: usize,
        dpr: f64,
        http_fn: aero_engine::js::SharedHttpFn,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        scriptlet_js: String,
    ) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<JsWorkerCmd>();
        let (snap_tx, snap_rx) = std::sync::mpsc::channel::<JsWorkerSnapshot>();
        let busy_since_ms = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let busy_clone = busy_since_ms.clone();
        let interrupt_slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let interrupt_clone = interrupt_slot.clone();
        let _ = std::thread::Builder::new()
            .name("aero-js-tab".to_owned())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let mut sess = aero_js_bridge::AeroJsBridge::new_deferred(
                    &effective_url,
                    &html_source,
                    vp_w,
                    vp_h,
                    dpr,
                    http_fn,
                    cookie_jar,
                );
                if let Ok(mut g) = interrupt_clone.lock() {
                    *g = Some(sess.interrupt_handle());
                }
                if !scriptlet_js.is_empty() {
                    let _ = sess.eval(&scriptlet_js);
                }
                let mut last_mut = usize::MAX;
                let mut last_issue_len = usize::MAX;
                loop {
                    let mut had_cmd = false;
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        had_cmd = true;
                        match cmd {
                            JsWorkerCmd::Eval(js) => {
                                busy_clone.store(epoch_ms_now(), std::sync::atomic::Ordering::Relaxed);
                                let _ = sess.eval(&js);
                                busy_clone.store(0, std::sync::atomic::Ordering::Relaxed);
                            }
                            JsWorkerCmd::SetViewport(w, h, dpr) => {
                                aero_engine::js::JsEngineBackend::set_viewport(&mut sess, w, h, dpr);
                            }
                            JsWorkerCmd::SpaTraverse(delta, target_url) => {
                                busy_clone.store(epoch_ms_now(), std::sync::atomic::Ordering::Relaxed);
                                let _ = sess.traverse_spa_history(delta, &target_url);
                                busy_clone.store(0, std::sync::atomic::Ordering::Relaxed);
                            }
                            JsWorkerCmd::Shutdown => return,
                        }
                    }
                    busy_clone.store(epoch_ms_now(), std::sync::atomic::Ordering::Relaxed);
                    let ran = sess.step_scripts_sliced(if had_cmd { 2 } else { 8 });
                    aero_engine::js::JsEngineBackend::tick(&mut sess, if had_cmd { 2 } else { 8 });
                    busy_clone.store(0, std::sync::atomic::Ordering::Relaxed);
                    let cur_mut = sess.dom_mutations();
                    let issues = sess.issues();
                    let pending_nav = sess.take_pending_navigation();
                    let spa_events = sess.take_spa_nav_events();
                    if cur_mut != last_mut
                        || issues.len() != last_issue_len
                        || pending_nav.is_some()
                        || !spa_events.is_empty()
                    {
                        last_mut = cur_mut;
                        last_issue_len = issues.len();
                        let dom = sess.export_dom_tree();
                        let title = dom.title().filter(|t| !t.is_empty());
                        let favicon = sess.document_favicon();
                        if snap_tx
                            .send(JsWorkerSnapshot {
                                dom,
                                title,
                                favicon,
                                issues,
                                pending_nav,
                                spa_events,
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    if ran == 0 && !aero_engine::js::JsEngineBackend::has_pending_work(&sess) {
                        std::thread::sleep(std::time::Duration::from_millis(12));
                    } else if ran == 0 {
                        std::thread::sleep(std::time::Duration::from_millis(4));
                    }
                }
            });
        Self {
            cmd_tx,
            snap_rx: std::sync::Arc::new(std::sync::Mutex::new(snap_rx)),
            busy_since_ms,
            interrupt: interrupt_slot,
        }
    }
}

#[cfg(feature = "std")]
#[derive(Debug)]
pub enum NavProgressEvent {
    HtmlReady {
        request_id: u64,
        effective_url: String,
        title: String,
        html: String,
        html_ms: f64,
        trace_start: std::time::Instant,
    },
    CssAndPreloadReady {
        request_id: u64,
        effective_url: String,
        eff_host: String,
        title: String,
        html_with_css: String,
        scriptlet_js: String,
        css_ms: f64,
        html_ms: f64,
        trace_start: std::time::Instant,
    },
    Error {
        request_id: u64,
        url: String,
        err_msg: String,
    },
}

#[cfg(feature = "std")]
#[derive(Debug)]
pub struct NavPendingState {
    pub rx: std::sync::mpsc::Receiver<NavProgressEvent>,
    pub request_id: u64,
    pub cookie_jar: Option<aero_engine::js::SharedCookieJar>,
    pub cookies_path: Option<std::path::PathBuf>,
    pub viewport_w: usize,
    pub viewport_h: usize,
    pub dpr: f64,
    pub is_private: bool,
}

/// A single browser tab instance.
#[derive(Debug, Clone)]
pub struct Tab {
    pub id: usize,
    pub title: String,
    pub url: String,
    pub html_source: String,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub is_loading: bool,
    pub history: Vec<String>,
    pub history_doc_ids: Vec<u64>,
    pub history_index: usize,
    pub current_doc_id: u64,
    pub next_doc_id: u64,
    pub favicon_url: Option<String>,
    pub reader_mode: bool,
    pub reader_theme: aero_engine::reader::ReaderTheme,
    pub reader_font_size_px: usize,
    pub has_playing_audio: bool,
    pub is_private: bool,
    pub is_tor: bool,
    #[cfg(feature = "std")]
    pub js_session: Option<SharedJsSession>,
    #[cfg(feature = "std")]
    pub js_worker: Option<JsWorkerHandle>,
    pub live_dom: Option<aero_engine::dom::ArenaDom>,
    pub dom_version: u64,
    #[cfg(feature = "std")]
    pub pending_nav: Option<std::sync::Arc<std::sync::Mutex<NavPendingState>>>,
    pub nav_request_id: u64,
    pub group_id: Option<u32>,
    pub container_id: u32,
    pub discarded: bool,
    pub issues: Vec<aero_engine::diagnostics::BrowserIssue>,
    pub logged_issue_count: usize,
    pub nav_trace: aero_engine::diagnostics::NavigationTrace,
    #[cfg(feature = "std")]
    pub nav_telemetry: Option<SharedNavTelemetry>,
}

#[cfg(feature = "std")]
pub type SharedNavTelemetry = std::sync::Arc<
    std::sync::Mutex<(
        Vec<aero_engine::diagnostics::BrowserIssue>,
        Vec<aero_engine::diagnostics::ResourceTimingEntry>,
        std::time::Instant,
    )>,
>;

impl Tab {
    pub fn new(id: usize, url: &str, stats: &ShieldStats) -> Self {
        #[cfg(feature = "std")]
        let (title, html, js_session) =
            Self::load_page_with_session(url, stats, None, None, 1200, 780, 1.0);
        #[cfg(feature = "std")]
        let live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        #[cfg(not(feature = "std"))]
        let (title, html) = Self::load_page(url, stats);
        #[cfg(not(feature = "std"))]
        let live_dom = None;
        Tab {
            id,
            title,
            url: url.to_owned(),
            html_source: html,
            scroll_y: 0.0,
            max_scroll: 0.0,
            is_loading: false,
            history: vec![url.to_owned()],
            history_doc_ids: vec![1],
            history_index: 0,
            current_doc_id: 1,
            next_doc_id: 2,
            favicon_url: None,
            reader_mode: false,
            reader_theme: aero_engine::reader::ReaderTheme::Light,
            reader_font_size_px: 18,
            has_playing_audio: false,
            is_private: false,
            is_tor: false,
            #[cfg(feature = "std")]
            js_session,
            #[cfg(feature = "std")]
            js_worker: None,
            live_dom,
            dom_version: 0,
            #[cfg(feature = "std")]
            pending_nav: None,
            nav_request_id: 0,
            group_id: None,
            container_id: 0,
            discarded: false,
            issues: Vec::new(),
            logged_issue_count: 0,
            nav_trace: aero_engine::diagnostics::NavigationTrace::default(),
            #[cfg(feature = "std")]
            nav_telemetry: None,
        }
    }

    /// Merges new issues, deduplicating against already-recorded entries, and persists to `aero.log`
    /// unless this tab is Private/Tor.
    pub fn record_issues(&mut self, incoming: &[aero_engine::diagnostics::BrowserIssue]) {
        let mut added = false;
        for issue in incoming {
            if self.issues.len() >= 256 {
                break;
            }
            if !self.issues.iter().any(|existing| existing == issue) {
                self.issues.push(issue.clone());
                added = true;
            }
        }
        if added {
            self.flush_new_issues_to_log();
        }
    }

    /// Persists unlogged diagnostic issues to `aero.log` when not in a private/Tor tab.
    pub fn flush_new_issues_to_log(&mut self) {
        #[cfg(feature = "std")]
        if !self.is_private && !self.is_tor && self.logged_issue_count < self.issues.len() {
            let log_path = aero_engine::diagnostics::default_aero_log_path();
            aero_engine::diagnostics::append_issues_to_log(
                &log_path,
                &self.issues[self.logged_issue_count..],
            );
            self.logged_issue_count = self.issues.len();
        }
    }

    /// Memory-saver: discards heavy DOM/HTML buffers while preserving tab metadata.
    pub fn discard(&mut self) {
        self.html_source.clear();
        self.live_dom = None;
        #[cfg(feature = "std")]
        {
            self.js_session = None;
            if let Some(w) = self.js_worker.take() {
                let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
            }
            if let Some(w) = self.js_worker.take() {
                let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
            }
        }
        self.discarded = true;
    }

    /// Restores a discarded tab by reloading its stored URL.
    pub fn restore_if_discarded(&mut self, stats: &ShieldStats) {
        if self.discarded {
            self.discarded = false;
            let url = self.url.clone();
            self.navigate(&url, stats);
        }
    }

    pub fn navigate(&mut self, url: &str, stats: &ShieldStats) {
        #[cfg(feature = "std")]
        self.navigate_with_cookies(url, stats, None, None);
        #[cfg(not(feature = "std"))]
        {
            let (title, html) = Self::load_page(url, stats);
            self.url = url.to_owned();
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            if self.history_index + 1 < self.history.len() {
                self.history.truncate(self.history_index + 1);
                self.history_doc_ids.truncate(self.history_index + 1);
            }
            self.next_doc_id += 1;
            self.current_doc_id = self.next_doc_id;
            self.history.push(url.to_owned());
            self.history_doc_ids.push(self.current_doc_id);
            self.history_index = self.history.len() - 1;
        }
    }

    #[cfg(feature = "std")]
    pub fn navigate_with_cookies(
        &mut self,
        url: &str,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) {
        self.navigate_with_viewport(url, stats, cookie_jar, cookies_path, 1200, 780, 1.0);
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn navigate_with_viewport(
        &mut self,
        url: &str,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) {
        let (title, html, js_session) = Self::load_page_with_session(
            url,
            stats,
            cookie_jar,
            cookies_path,
            viewport_w,
            viewport_h,
            dpr,
        );
        self.url = url.to_owned();
        self.title = title;
        self.html_source = html;
        self.scroll_y = 0.0;
        self.reader_mode = false;
        self.is_loading = false;
        self.pending_nav = None;
        self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        self.dom_version = self.dom_version.wrapping_add(1);
        self.js_session = js_session;

        // Truncate forward history if navigating to new URL
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
            self.history_doc_ids.truncate(self.history_index + 1);
        }
        self.next_doc_id += 1;
        self.current_doc_id = self.next_doc_id;
        self.history.push(url.to_owned());
        self.history_doc_ids.push(self.current_doc_id);
        self.history_index = self.history.len() - 1;
        self.favicon_url = None;
    }

    pub fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    pub fn go_back(&mut self, stats: &ShieldStats) -> bool {
        #[cfg(feature = "std")]
        return self.go_back_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        if self.can_go_back() {
            self.history_index -= 1;
            let url = self.history[self.history_index].clone();
            let (title, html) = Self::load_page(&url, stats);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            true
        } else {
            false
        }
    }

    #[cfg(feature = "std")]
    pub fn go_back_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> bool {
        self.go_back_with_viewport(stats, cookie_jar, cookies_path, 1200, 780, 1.0)
    }

    #[cfg(feature = "std")]
    pub fn go_back_with_viewport(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) -> bool {
        if self.can_go_back() {
            let next_idx = self.history_index - 1;
            let target_url = self.history[next_idx].clone();
            let target_doc_id = self.history_doc_ids.get(next_idx).copied().unwrap_or(0);
            if target_doc_id == self.current_doc_id
                && (self.js_worker.is_some() || self.js_session.is_some())
            {
                self.history_index = next_idx;
                self.url = target_url.clone();
                if let Some(ref w) = self.js_worker {
                    let _ = w.cmd_tx.send(JsWorkerCmd::SpaTraverse(-1, target_url));
                } else if let Some(ref s) = self.js_session {
                    if let Ok(mut g) = s.0.try_borrow_mut() {
                        let _ = g.traverse_spa_history(-1, &target_url);
                    }
                }
                return true;
            }
            self.history_index = next_idx;
            let (title, html, js_session) = Self::load_page_with_session(
                &target_url,
                stats,
                cookie_jar,
                cookies_path,
                viewport_w,
                viewport_h,
                dpr,
            );
            self.url = target_url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            self.current_doc_id = target_doc_id;
            self.favicon_url = None;
            self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
            self.dom_version = self.dom_version.wrapping_add(1);
            self.js_session = js_session;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self, stats: &ShieldStats) -> bool {
        #[cfg(feature = "std")]
        return self.go_forward_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        if self.can_go_forward() {
            self.history_index += 1;
            let url = self.history[self.history_index].clone();
            let (title, html) = Self::load_page(&url, stats);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            true
        } else {
            false
        }
    }

    #[cfg(feature = "std")]
    pub fn go_forward_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> bool {
        self.go_forward_with_viewport(stats, cookie_jar, cookies_path, 1200, 780, 1.0)
    }

    #[cfg(feature = "std")]
    pub fn go_forward_with_viewport(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) -> bool {
        if self.can_go_forward() {
            let next_idx = self.history_index + 1;
            let target_url = self.history[next_idx].clone();
            let target_doc_id = self.history_doc_ids.get(next_idx).copied().unwrap_or(0);
            if target_doc_id == self.current_doc_id
                && (self.js_worker.is_some() || self.js_session.is_some())
            {
                self.history_index = next_idx;
                self.url = target_url.clone();
                if let Some(ref w) = self.js_worker {
                    let _ = w.cmd_tx.send(JsWorkerCmd::SpaTraverse(1, target_url));
                } else if let Some(ref s) = self.js_session {
                    if let Ok(mut g) = s.0.try_borrow_mut() {
                        let _ = g.traverse_spa_history(1, &target_url);
                    }
                }
                return true;
            }
            self.history_index = next_idx;
            let (title, html, js_session) = Self::load_page_with_session(
                &target_url,
                stats,
                cookie_jar,
                cookies_path,
                viewport_w,
                viewport_h,
                dpr,
            );
            self.url = target_url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            self.current_doc_id = target_doc_id;
            self.favicon_url = None;
            self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
            self.dom_version = self.dom_version.wrapping_add(1);
            self.js_session = js_session;
            true
        } else {
            false
        }
    }

    pub fn reload(&mut self, stats: &ShieldStats) {
        #[cfg(feature = "std")]
        self.reload_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        {
            let (title, html) = Self::load_page(&self.url, stats);
            self.title = title;
            self.html_source = html;
        }
    }

    #[cfg(feature = "std")]
    pub fn reload_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) {
        self.reload_with_viewport(stats, cookie_jar, cookies_path, 1200, 780, 1.0);
    }

    #[cfg(feature = "std")]
    pub fn reload_with_viewport(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) {
        let (title, html, js_session) = Self::load_page_with_session(
            &self.url,
            stats,
            cookie_jar,
            cookies_path,
            viewport_w,
            viewport_h,
            dpr,
        );
        self.title = title;
        self.html_source = html;
        self.next_doc_id += 1;
        self.current_doc_id = self.next_doc_id;
        if let Some(slot) = self.history_doc_ids.get_mut(self.history_index) {
            *slot = self.current_doc_id;
        }
        self.favicon_url = None;
        self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        self.dom_version = self.dom_version.wrapping_add(1);
        self.js_session = js_session;
    }

    /// Applies same-document SPA history events (`pushState`, `replaceState`,
    /// JS `history.back`/`forward`, and `hashchange`) to `Tab::url`, `history`,
    /// `history_index`, and `title`. Returns `true` if `self.url` changed.
    pub fn apply_spa_nav_events(&mut self, events: &[(String, String, String)]) -> bool {
        let mut url_changed = false;
        for (kind, url, title) in events {
            if url.is_empty() {
                continue;
            }
            match kind.as_str() {
                "push" => {
                    if self.history_index + 1 < self.history.len() {
                        self.history.truncate(self.history_index + 1);
                        self.history_doc_ids.truncate(self.history_index + 1);
                    }
                    self.history.push(url.clone());
                    self.history_doc_ids.push(self.current_doc_id);
                    self.history_index = self.history.len() - 1;
                    if self.url != *url {
                        self.url = url.clone();
                        url_changed = true;
                    }
                }
                "replace" => {
                    if let Some(slot) = self.history.get_mut(self.history_index) {
                        *slot = url.clone();
                    }
                    if self.url != *url {
                        self.url = url.clone();
                        url_changed = true;
                    }
                }
                "sync" => {
                    if let Some(pos) = self
                        .history
                        .iter()
                        .enumerate()
                        .position(|(i, u)| u == url && self.history_doc_ids.get(i).copied() == Some(self.current_doc_id))
                    {
                        self.history_index = pos;
                    }
                    if self.url != *url {
                        self.url = url.clone();
                        url_changed = true;
                    }
                }
                _ => {}
            }
            if !title.trim().is_empty() {
                self.title = title.clone();
            }
        }
        url_changed
    }

    pub fn toggle_reader_mode(&mut self) {
        self.reader_mode = !self.reader_mode;
    }

    pub fn set_reader_theme(&mut self, theme: aero_engine::reader::ReaderTheme) {
        self.reader_theme = theme;
    }

    pub fn set_reader_font_size(&mut self, px: usize) {
        self.reader_font_size_px = px.clamp(12, 36);
    }

    pub fn render_reader_html(&self) -> String {
        let dom = aero_engine::html::HtmlParser::parse(&self.html_source);
        let article = aero_engine::reader::ReaderEngine::extract(&dom);
        article.to_reader_html(self.reader_theme, self.reader_font_size_px)
    }

    #[cfg(feature = "std")]
    #[cfg(feature = "std")]
    fn css_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, String>>,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    #[cfg(feature = "std")]
    fn js_asset_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, String>>,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    #[cfg(feature = "std")]
    fn image_cache() -> &'static std::sync::Mutex<
        std::collections::HashMap<String, Option<aero_engine::media::ImageSurface>>,
    > {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<
                std::collections::HashMap<String, Option<aero_engine::media::ImageSurface>>,
            >,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    /// Monotonic epoch bumped whenever background-fetched images finish decoding.
    #[cfg(feature = "std")]
    pub fn image_cache_epoch() -> u64 {
        Self::image_epoch_counter().load(std::sync::atomic::Ordering::Relaxed)
    }

    #[cfg(feature = "std")]
    fn image_epoch_counter() -> &'static std::sync::atomic::AtomicU64 {
        static EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        &EPOCH
    }

    /// Resolves a cached (or live-fetched) external image URL into an `ImageSurface`.
    #[cfg(feature = "std")]
    pub fn resolve_cached_image(src: &str) -> Option<aero_engine::media::ImageSurface> {
        let key = src.trim();
        if key.is_empty() || key.starts_with("data:") {
            return None;
        }
        if let Ok(guard) = Self::image_cache().lock() {
            if let Some(cached) = guard.get(key) {
                return cached.clone();
            }
        }
        None
    }

    /// Resolves a cached external image URL, resolving relative URLs against `base_url`.
    #[cfg(feature = "std")]
    pub fn resolve_cached_image_for_base(
        base_url: &str,
        src: &str,
    ) -> Option<aero_engine::media::ImageSurface> {
        if let Some(surf) = Self::resolve_cached_image(src) {
            return Some(surf);
        }
        let key = src.trim();
        if key.is_empty() || key.starts_with("data:") {
            return None;
        }
        let abs = Self::resolve_web_url(base_url, key);
        if abs != key {
            return Self::resolve_cached_image(&abs);
        }
        None
    }

    #[cfg(feature = "std")]
    fn find_attr_value<'a>(
        tag_slice: &'a str,
        tag_lower: &str,
        attr_name: &str,
    ) -> Option<&'a str> {
        let mut search = 0usize;
        while let Some(pos) = tag_lower[search..].find(attr_name) {
            let abs = search + pos;
            let prev = if abs > 0 {
                tag_lower.as_bytes()[abs - 1]
            } else {
                b' '
            };
            if prev.is_ascii_whitespace() || prev == b'<' {
                let after = &tag_slice[abs + attr_name.len()..];
                let quote = after.chars().next().unwrap_or('"');
                let val = if quote == '"' || quote == '\'' {
                    after[1..].split(quote).next().unwrap_or("")
                } else {
                    after.split_whitespace().next().unwrap_or("")
                };
                return Some(val);
            }
            search = abs + attr_name.len();
        }
        None
    }

    #[cfg(feature = "std")]
    fn rewrite_css_urls(base_css_url: &str, css: &str) -> String {
        let mut out = String::with_capacity(css.len());
        let lower = css.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("url(") {
            let start = pos + rel;
            out.push_str(&css[pos..start + 4]);
            let after = &css[start + 4..];
            if let Some(end_rel) = after.find(')') {
                let raw_inner = after[..end_rel].trim();
                let quote = if raw_inner.starts_with('"')
                    && raw_inner.ends_with('"')
                    && raw_inner.len() >= 2
                {
                    "\""
                } else if raw_inner.starts_with('\'')
                    && raw_inner.ends_with('\'')
                    && raw_inner.len() >= 2
                {
                    "'"
                } else {
                    ""
                };
                let unquoted = raw_inner.trim_matches(|c| c == '"' || c == '\'').trim();
                if !unquoted.is_empty()
                    && !unquoted.starts_with("data:")
                    && !unquoted.starts_with('#')
                {
                    let abs = Self::resolve_web_url(base_css_url, unquoted);
                    out.push_str(quote);
                    out.push_str(&abs);
                    out.push_str(quote);
                } else {
                    out.push_str(raw_inner);
                }
                out.push(')');
                pos = start + 4 + end_rel + 1;
            } else {
                out.push_str(after);
                pos = css.len();
                break;
            }
        }
        if pos < css.len() {
            out.push_str(&css[pos..]);
        }
        out
    }

    #[cfg(feature = "std")]
    fn resolve_web_url(base: &str, rel: &str) -> String {
        let r = rel.trim();
        if r.starts_with("http://") || r.starts_with("https://") || r.starts_with("data:") {
            return r.to_owned();
        }
        if r.starts_with("//") {
            let scheme = if base.starts_with("http://") {
                "http:"
            } else {
                "https:"
            };
            return format!("{}{}", scheme, r);
        }
        if let Some(u) = Url::parse(base) {
            let port_part =
                if (u.scheme == "https" && u.port == 443) || (u.scheme == "http" && u.port == 80) {
                    String::new()
                } else {
                    format!(":{}", u.port)
                };
            let origin = format!("{}://{}{}", u.scheme, u.host, port_part);
            if r.starts_with('/') {
                return format!("{}{}", origin, r);
            }
            let dir = match u.path.rfind('/') {
                Some(idx) => &u.path[..=idx],
                None => "/",
            };
            return format!("{}{}{}", origin, dir, r);
        }
        r.to_owned()
    }

    #[cfg(feature = "std")]
    fn inject_external_stylesheets_and_urls_with_telemetry(
        base_url: &str,
        html: &str,
        telemetry: Option<&SharedNavTelemetry>,
    ) -> String {
        let mut candidates: Vec<(i32, String)> = Vec::new();
        let mut inline_data_css = String::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel_idx) = lower[pos..].find("<link") {
            let tag_start = pos + rel_idx;
            let Some(tag_end_rel) = lower[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + tag_end_rel + 1;
            let tag_slice = &html[tag_start..tag_end];
            let tag_lower = &lower[tag_start..tag_end];
            let is_print_only = (tag_lower.contains("media=\"print\"")
                || tag_lower.contains("media='print'"))
                && !tag_lower.contains("onload");
            if tag_lower.contains("stylesheet")
                && !is_print_only
                && !tag_lower.contains("media=\"not all\"")
            {
                if let Some(url_raw) = Self::find_attr_value(tag_slice, tag_lower, "href=") {
                    let url_decoded = aero_engine::html::decode_entities(url_raw);
                    let url_raw = url_decoded.trim();
                    if url_raw.starts_with("data:text/css") {
                        if let Some((_, payload)) = url_raw.split_once(',') {
                            let decoded = aero_engine::net::percent_decode(payload);
                            if let Ok(s) = String::from_utf8(decoded) {
                                inline_data_css.push_str(&s);
                                inline_data_css.push('\n');
                            }
                        }
                    } else if !url_raw.is_empty() {
                        let abs = Self::resolve_web_url(base_url, url_raw);
                        let abs_l = abs.to_ascii_lowercase();
                        // Skip only alternate accessibility / dark themes (keep primitives & all main/light sheets!)
                        if !abs_l.contains("high_contrast")
                            && !abs_l.contains("colorblind")
                            && !abs_l.contains("tritanopia")
                            && !abs_l.contains("dark_dimmed")
                            && !abs_l.contains("/dark-")
                        {
                            // Preserve exact HTML document order so CSS cascade tie-breaking works.
                            if !candidates.iter().any(|(_, u)| u == &abs) {
                                candidates.push((0, abs));
                            }
                        }
                    }
                }
            }
            pos = tag_end;
        }
        candidates.truncate(64);

        let site_key = Url::parse(base_url)
            .map(|u| u.host)
            .unwrap_or_else(|| base_url.to_owned());
        let shields = Self::shields_v2_engine();
        candidates.retain(|(_, abs)| {
            !shields.should_block(
                abs,
                &site_key,
                aero_engine::shields::RequestResourceType::Stylesheet,
            )
        });
        let fetched_css: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = candidates
                .iter()
                .map(|(_, abs)| {
                    let abs = abs.clone();
                    let site_key = site_key.clone();
                    s.spawn(move || {
                        let t0 = std::time::Instant::now();
                        if let Some(c) = Self::css_cache()
                            .lock()
                            .ok()
                            .and_then(|m| m.get(&abs).cloned())
                        {
                            if let Some(t) = telemetry {
                                if let Ok(mut g) = t.lock() {
                                    let dur = t0.elapsed().as_secs_f64() * 1000.0;
                                    let start =
                                        (g.2.elapsed().as_secs_f64() * 1000.0 - dur).max(0.0);
                                    g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                                        url: abs.clone(),
                                        kind: "css".to_owned(),
                                        status: 200,
                                        start_ms: start,
                                        duration_ms: dur,
                                        bytes: c.len(),
                                        from_cache: true,
                                        error: None,
                                    });
                                }
                            }
                            return Some(c);
                        }
                        let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
                        if let Ok(cache) = Self::partitioned_http_cache().lock() {
                            if let aero_engine::net::CacheLookup::Hit(resp) =
                                cache.lookup(&site_key, &abs, now_secs)
                            {
                                if let Ok(txt) = String::from_utf8(resp.body) {
                                    let rewritten = Self::rewrite_css_urls(&abs, &txt);
                                    if let Some(t) = telemetry {
                                        if let Ok(mut g) = t.lock() {
                                            let dur = t0.elapsed().as_secs_f64() * 1000.0;
                                            let start = (g.2.elapsed().as_secs_f64() * 1000.0
                                                - dur)
                                                .max(0.0);
                                            g.1.push(
                                                aero_engine::diagnostics::ResourceTimingEntry {
                                                    url: abs.clone(),
                                                    kind: "css".to_owned(),
                                                    status: 200,
                                                    start_ms: start,
                                                    duration_ms: dur,
                                                    bytes: rewritten.len(),
                                                    from_cache: true,
                                                    error: None,
                                                },
                                            );
                                        }
                                    }
                                    return Some(rewritten);
                                }
                            }
                        }
                        let resp_opt = Self::http2_client()
                            .get(&abs)
                            .header("sec-ch-ua", default_sec_ch_ua())
                            .header("sec-ch-ua-mobile", "?0")
                            .header("sec-ch-ua-platform", default_sec_ch_ua_platform_header())
                            .header("User-Agent", default_user_agent())
                            .header("Accept", "text/css,*/*;q=0.1")
                            .header("Sec-Fetch-Site", "same-origin")
                            .header("Sec-Fetch-Mode", "no-cors")
                            .header("Sec-Fetch-Dest", "style")
                            .header("Accept-Encoding", "gzip, deflate, br, zstd")
                            .header("Accept-Language", "en-US,en;q=0.9")
                            .header("Priority", "u=0")
                            .send()
                            .ok();
                        let mut status_code = 0u16;
                        let fetched_txt = if let Some(r) = resp_opt {
                            let st = r.status().as_u16();
                            status_code = st;
                            if r.status().is_success() || r.status().is_redirection() {
                                let cc_hdr = r
                                    .headers()
                                    .get("cache-control")
                                    .and_then(|v| v.to_str().ok())
                                    .unwrap_or("")
                                    .to_owned();
                                let etag_hdr = r
                                    .headers()
                                    .get("etag")
                                    .and_then(|v| v.to_str().ok())
                                    .map(|s| s.to_owned());
                                r.text().ok().inspect(|txt| {
                                    if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                                        cache.store(
                                            &site_key,
                                            &abs,
                                            st,
                                            txt.as_bytes().to_vec(),
                                            &cc_hdr,
                                            etag_hdr,
                                            now_secs,
                                        );
                                    }
                                })
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if let Some(txt) = fetched_txt {
                            let owned = if txt.len() > 8_000_000 {
                                let mut end = 8_000_000;
                                while end > 0 && !txt.is_char_boundary(end) {
                                    end -= 1;
                                }
                                let slice = &txt[..end];
                                if let Some(brace) = slice.rfind('}') {
                                    slice[..=brace].to_owned()
                                } else {
                                    String::new()
                                }
                            } else {
                                txt
                            };
                            let rewritten = Self::rewrite_css_urls(&abs, &owned);
                            if let Some(t) = telemetry {
                                if let Ok(mut g) = t.lock() {
                                    let dur = t0.elapsed().as_secs_f64() * 1000.0;
                                    let start =
                                        (g.2.elapsed().as_secs_f64() * 1000.0 - dur).max(0.0);
                                    g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                                        url: abs.clone(),
                                        kind: "css".to_owned(),
                                        status: status_code,
                                        start_ms: start,
                                        duration_ms: dur,
                                        bytes: rewritten.len(),
                                        from_cache: false,
                                        error: None,
                                    });
                                }
                            }
                            if let Ok(mut m) = Self::css_cache().lock() {
                                m.insert(abs, rewritten.clone());
                            }
                            return Some(rewritten);
                        }
                        if let Some(t) = telemetry {
                            if let Ok(mut g) = t.lock() {
                                let dur = t0.elapsed().as_secs_f64() * 1000.0;
                                let start = (g.2.elapsed().as_secs_f64() * 1000.0 - dur).max(0.0);
                                g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                                    url: abs,
                                    kind: "css".to_owned(),
                                    status: status_code,
                                    start_ms: start,
                                    duration_ms: dur,
                                    bytes: 0,
                                    from_cache: false,
                                    error: Some(if status_code > 0 {
                                        format!("HTTP {}", status_code)
                                    } else {
                                        "CSS fetch failed".to_owned()
                                    }),
                                });
                            }
                        }
                        None
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        });

        let mut combined_css = inline_data_css;
        for css in fetched_css {
            if combined_css.len() >= 6_000_000 {
                break;
            }
            combined_css.push_str(&css);
            combined_css.push('\n');
        }

        // Rewrite protocol-relative and root-relative src/href so external images and links resolve
        let mut out = html.to_owned();
        if let Some(u) = Url::parse(base_url) {
            let port_part =
                if (u.scheme == "https" && u.port == 443) || (u.scheme == "http" && u.port == 80) {
                    String::new()
                } else {
                    format!(":{}", u.port)
                };
            let origin = format!("{}://{}{}", u.scheme, u.host, port_part);
            let proto = format!("{}:", u.scheme);
            // Rewrite relative src/href ONLY inside HTML tags (never inside <script>/<style> JSON or JS!).
            let mut rewritten = String::with_capacity(out.len() + 1024);
            let lower_out = out.to_ascii_lowercase();
            let mut pos = 0usize;
            while let Some(rel) = lower_out[pos..].find('<') {
                let tag_start = pos + rel;
                rewritten.push_str(&out[pos..tag_start]);
                let Some(end_rel) = lower_out[tag_start..].find('>') else {
                    rewritten.push_str(&out[tag_start..]);
                    pos = out.len();
                    break;
                };
                let tag_end = tag_start + end_rel + 1;
                let tag = &out[tag_start..tag_end];
                let tag_l = &lower_out[tag_start..tag_end];
                let fixed_tag = tag
                    .replace("src=\"//", &format!("src=\"{}//", proto))
                    .replace("href=\"//", &format!("href=\"{}//", proto))
                    .replace("src='//", &format!("src='{}//", proto))
                    .replace("href='//", &format!("href='{}//", proto))
                    .replace("src=\"/", &format!("src=\"{}/", origin))
                    .replace("href=\"/", &format!("href=\"{}/", origin))
                    .replace("src='/", &format!("src='{}/", origin))
                    .replace("href='/", &format!("href='{}/", origin));
                rewritten.push_str(&fixed_tag);
                pos = tag_end;
                if tag_l.starts_with("<script") && !tag_l.ends_with("/>") {
                    if let Some(close_rel) = lower_out[pos..].find("</script") {
                        rewritten.push_str(&out[pos..pos + close_rel]);
                        pos += close_rel;
                    }
                } else if tag_l.starts_with("<style") && !tag_l.ends_with("/>") {
                    if let Some(close_rel) = lower_out[pos..].find("</style") {
                        rewritten.push_str(&out[pos..pos + close_rel]);
                        pos += close_rel;
                    }
                }
            }
            if pos < out.len() {
                rewritten.push_str(&out[pos..]);
            }
            out = Self::resolve_relative_img_srcs(base_url, &rewritten);
        }

        if !combined_css.is_empty() {
            let style_block = format!("<style>\n{}\n</style>", combined_css);
            if let Some(head_end) = out.to_ascii_lowercase().find("</head>") {
                out.insert_str(head_end, &style_block);
            } else {
                out = format!("{}{}", style_block, out);
            }
        }
        Self::prefetch_page_images(base_url, &out);
        Self::prefetch_web_fonts(base_url, &out);
        out
    }

    #[cfg(feature = "std")]
    fn extract_font_face_sources(base_url: &str, html: &str) -> Vec<(String, String)> {
        let mut results: Vec<(String, String)> = Vec::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while results.len() < 48 {
            let Some(rel) = lower[pos..].find("@font-face") else {
                break;
            };
            let after_at = pos + rel + "@font-face".len();
            let Some(open_rel) = html[after_at..].find('{') else {
                break;
            };
            let body_start = after_at + open_rel + 1;
            let Some(close_rel) = html[body_start..].find('}') else {
                break;
            };
            let block = &html[body_start..body_start + close_rel];
            let lblock = &lower[body_start..body_start + close_rel];
            pos = body_start + close_rel + 1;

            let family = lblock
                .find("font-family:")
                .and_then(|fi| {
                    let rest = &block[fi + "font-family:".len()..];
                    let val = rest.split(';').next().unwrap_or(rest).trim();
                    let cleaned = val
                        .split(',')
                        .next()
                        .unwrap_or(val)
                        .trim()
                        .trim_matches(['"', '\'', ' ']);
                    (!cleaned.is_empty()).then(|| cleaned.to_owned())
                })
                .unwrap_or_else(|| "webfont".to_owned());

            let Some(si) = lblock.find("src:") else {
                continue;
            };
            let src_rest = &block[si + "src:".len()..];
            let src_val = src_rest.split(';').next().unwrap_or(src_rest);
            let mut best_url: Option<String> = None;
            let mut u_pos = 0usize;
            while let Some(u_rel) = src_val[u_pos..].to_ascii_lowercase().find("url(") {
                let start = u_pos + u_rel + 4;
                let Some(end_rel) = src_val[start..].find(')') else {
                    break;
                };
                let raw = src_val[start..start + end_rel]
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'');
                u_pos = start + end_rel + 1;
                if raw.is_empty() || raw.starts_with('#') {
                    continue;
                }
                let rl = raw.to_ascii_lowercase();
                let is_supported = rl.ends_with(".woff2")
                    || rl.contains(".woff2?")
                    || rl.ends_with(".ttf")
                    || rl.contains(".ttf?")
                    || rl.ends_with(".otf")
                    || rl.contains(".otf?")
                    || rl.starts_with("data:font/woff2")
                    || rl.starts_with("data:font/ttf")
                    || rl.starts_with("data:font/otf")
                    || rl.starts_with("data:application/font-woff2");
                if is_supported {
                    best_url = Some(Self::resolve_web_url(base_url, raw));
                    break;
                }
            }
            if let Some(url) = best_url {
                if !results.iter().any(|(_, u)| u == &url) {
                    results.push((family, url));
                }
            }
        }
        results
    }

    #[cfg(feature = "std")]
    fn decode_data_font_bytes(data_url: &str) -> Option<Vec<u8>> {
        let (meta, payload) = data_url.split_once(',')?;
        if !meta.to_ascii_lowercase().contains(";base64") {
            return None;
        }
        const TABLE: [i8; 256] = {
            let mut t = [-1i8; 256];
            let b = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut i = 0usize;
            while i < b.len() {
                t[b[i] as usize] = i as i8;
                i += 1;
            }
            t
        };
        let mut out = Vec::with_capacity(payload.len() * 3 / 4);
        let mut buf = 0u32;
        let mut bits = 0u8;
        for byte in payload.bytes() {
            if byte == b'=' {
                break;
            }
            if byte.is_ascii_whitespace() {
                continue;
            }
            let val = TABLE[byte as usize];
            if val < 0 {
                return None;
            }
            buf = (buf << 6) | (val as u32);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((buf >> bits) & 0xFF) as u8);
            }
        }
        Some(out)
    }

    #[cfg(feature = "std")]
    fn prefetch_web_fonts(base_url: &str, html: &str) {
        Self::prefetch_web_fonts_impl(base_url, html, false);
    }

    #[cfg(feature = "std")]
    pub fn prefetch_web_fonts_sync(base_url: &str, html: &str) {
        Self::prefetch_web_fonts_impl(base_url, html, true);
    }

    #[cfg(feature = "std")]
    fn prefetch_web_fonts_impl(base_url: &str, html: &str, blocking: bool) {
        let mut fonts = Self::extract_font_face_sources(base_url, html);
        if fonts.is_empty() {
            return;
        }
        let shields = Self::shields_v2_engine();
        fonts.retain(|(_, u)| {
            u.starts_with("data:")
                || !shields.should_block(u, "", aero_engine::shields::RequestResourceType::Other)
        });
        if fonts.is_empty() {
            return;
        }
        let site_key = Url::parse(base_url)
            .map(|u| u.host)
            .unwrap_or_else(|| base_url.to_owned());
        let handle = std::thread::Builder::new()
            .name("aero-nav".to_owned())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                for (family, url) in fonts {
                    if url.starts_with("data:") {
                        if let Some(bytes) = Self::decode_data_font_bytes(&url) {
                            let _ = aero_engine::font::register_web_font(&family, &bytes);
                        }
                        continue;
                    }
                    let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
                    if let Ok(cache) = Self::partitioned_http_cache().lock() {
                        if let aero_engine::net::CacheLookup::Hit(resp) =
                            cache.lookup(&site_key, &url, now_secs)
                        {
                            let _ = aero_engine::font::register_web_font(&family, &resp.body);
                            continue;
                        }
                    }
                    if let Ok(resp) = Self::http2_client()
                        .get(&url)
                        .header("sec-ch-ua", default_sec_ch_ua())
                        .header("sec-ch-ua-mobile", "?0")
                        .header("sec-ch-ua-platform", default_sec_ch_ua_platform_header())
                        .header("User-Agent", default_user_agent())
                        .header("Accept", "*/*")
                        .header("Sec-Fetch-Site", "same-origin")
                        .header("Sec-Fetch-Mode", "cors")
                        .header("Sec-Fetch-Dest", "font")
                        .header("Accept-Encoding", "gzip, deflate, br, zstd")
                        .header("Accept-Language", "en-US,en;q=0.9")
                        .header("Priority", "u=0")
                        .send()
                    {
                        let st = resp.status().as_u16();
                        if (200..400).contains(&st) {
                            let cc_hdr = resp
                                .headers()
                                .get("cache-control")
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or("")
                                .to_owned();
                            let etag_hdr = resp
                                .headers()
                                .get("etag")
                                .and_then(|v| v.to_str().ok())
                                .map(|s| s.to_owned());
                            if let Ok(bytes) = resp.bytes() {
                                if bytes.len() <= 8 * 1024 * 1024 {
                                    let raw = bytes.to_vec();
                                    let _ = aero_engine::font::register_web_font(&family, &raw);
                                    if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                                        cache.store(
                                            &site_key, &url, st, raw, &cc_hdr, etag_hdr, now_secs,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            });
        if blocking {
            if let Ok(h) = handle {
                let _ = h.join();
            }
        }
    }

    #[cfg(feature = "std")]
    fn prefetch_page_images(base_url: &str, html: &str) {
        Self::prefetch_page_images_impl(base_url, html, false);
    }

    #[cfg(feature = "std")]
    pub fn prefetch_page_images_sync(base_url: &str, html: &str) {
        Self::prefetch_page_images_impl(base_url, html, true);
    }

    #[cfg(feature = "std")]
    fn prefetch_page_images_impl(base_url: &str, html: &str, blocking: bool) {
        let mut urls: Vec<String> = Vec::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<img") {
            let start = pos + rel;
            let Some(end_rel) = lower[start..].find('>') else {
                break;
            };
            let end = start + end_rel + 1;
            let slice = &html[start..end];
            let lslice = &lower[start..end];
            if let Some(src_raw) = Self::find_attr_value(slice, lslice, "src=").or_else(|| {
                Self::find_attr_value(slice, lslice, "srcset=")
                    .and_then(|ss| ss.split(',').next())
                    .and_then(|first| first.split_whitespace().next())
            }) {
                let src = aero_engine::html::decode_entities(src_raw);
                let src = src.trim();
                if !src.is_empty() && !src.starts_with("data:") {
                    let abs = Self::resolve_web_url(base_url, src);
                    if !urls.contains(&abs) {
                        urls.push(abs);
                    }
                }
            }
            pos = end;
            if urls.len() >= 128 {
                break;
            }
        }

        // Also scan CSS url(...) image assets
        let mut cpos = 0usize;
        while urls.len() < 128 {
            let Some(rel) = lower[cpos..].find("url(") else {
                break;
            };
            let start = cpos + rel + 4;
            let Some(end_rel) = html[start..].find(')') else {
                break;
            };
            let raw = html[start..start + end_rel]
                .trim()
                .trim_matches(|c| c == '"' || c == '\'');
            let rl = raw.to_ascii_lowercase();
            if !raw.is_empty()
                && !rl.starts_with("data:")
                && !rl.starts_with('#')
                && !rl.ends_with(".woff2")
                && !rl.ends_with(".woff")
                && !rl.ends_with(".ttf")
                && !rl.ends_with(".eot")
                && !rl.ends_with(".css")
                && !rl.ends_with(".js")
            {
                let abs = Self::resolve_web_url(base_url, raw);
                if !urls.contains(&abs) {
                    urls.push(abs);
                }
            }
            cpos = start + end_rel + 1;
        }

        Self::fetch_missing_images(base_url, urls, blocking);
    }

    #[cfg(feature = "std")]
    pub fn prefetch_dom_images(base_url: &str, dom: &aero_engine::dom::ArenaDom) {
        let mut urls: Vec<String> = Vec::new();
        for node in &dom.nodes {
            if let aero_engine::dom::NodeType::Element(ref elem) = node.node_type {
                if elem.tag_name.eq_ignore_ascii_case("img") {
                    let src_raw = elem
                        .get_attr("src")
                        .or_else(|| elem.get_attr("data-src"))
                        .or_else(|| {
                            elem.get_attr("srcset")
                                .and_then(|ss| ss.split(',').next())
                                .and_then(|first| first.split_whitespace().next())
                        });
                    if let Some(raw) = src_raw {
                        let src = raw.trim();
                        if !src.is_empty() && !src.starts_with("data:") {
                            let abs = Self::resolve_web_url(base_url, src);
                            if !urls.contains(&abs) {
                                urls.push(abs);
                            }
                        }
                    }
                    if urls.len() >= 128 {
                        break;
                    }
                }
            }
        }
        if !urls.is_empty() {
            Self::fetch_missing_images(base_url, urls, false);
        }
    }

    #[cfg(feature = "std")]
    fn fetch_missing_images(base_url: &str, urls: Vec<String>, blocking: bool) {
        let missing: Vec<String> = {
            let Ok(mut guard) = Self::image_cache().lock() else {
                return;
            };
            let shields = Self::shields_v2_engine();
            let mut out = Vec::new();
            for u in urls {
                if !guard.contains_key(&u)
                    && !shields.should_block(
                        &u,
                        "",
                        aero_engine::shields::RequestResourceType::Image,
                    )
                {
                    guard.insert(u.clone(), None);
                    out.push(u);
                }
            }
            out
        };
        if missing.is_empty() {
            return;
        }

        // Fetch images asynchronously in the background so first paint never stalls on image I/O.
        let site_key = Url::parse(base_url)
            .map(|u| u.host)
            .unwrap_or_else(|| base_url.to_owned());
        let handle = std::thread::Builder::new()
            .name("aero-nav".to_owned())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
            std::thread::scope(|s| {
                let handles: Vec<_> = missing
                    .into_iter()
                    .map(|img_url| {
                        let site_key = site_key.clone();
                        s.spawn(move || {
                            let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
                            if let Ok(cache) = Self::partitioned_http_cache().lock() {
                                if let aero_engine::net::CacheLookup::Hit(resp) =
                                    cache.lookup(&site_key, &img_url, now_secs)
                                {
                                    if let Some(surf) =
                                        aero_engine::media::ImageSurface::decode_auto(&resp.body)
                                    {
                                        return (img_url, Some(surf));
                                    }
                                }
                            }
                            let decoded = Self::http2_client()
                                .get(&img_url)
                                .header("sec-ch-ua", default_sec_ch_ua())
                                .header("sec-ch-ua-mobile", "?0")
                                .header("sec-ch-ua-platform", default_sec_ch_ua_platform_header())
                                .header("User-Agent", default_user_agent())
                                .header(
                                    "Accept",
                                    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
                                )
                                .header("Sec-Fetch-Site", "cross-site")
                                .header("Sec-Fetch-Mode", "no-cors")
                                .header("Sec-Fetch-Dest", "image")
                                .header("Accept-Encoding", "gzip, deflate, br, zstd")
                                .header("Accept-Language", "en-US,en;q=0.9")
                                .header("Priority", "u=1, i")
                                .send()
                                .ok()
                                .filter(|r| r.status().is_success() || r.status().is_redirection())
                                .and_then(|r| {
                                    let st = r.status().as_u16();
                                    let cc_hdr = r
                                        .headers()
                                        .get("cache-control")
                                        .and_then(|v| v.to_str().ok())
                                        .unwrap_or("")
                                        .to_owned();
                                    let etag_hdr = r
                                        .headers()
                                        .get("etag")
                                        .and_then(|v| v.to_str().ok())
                                        .map(|s| s.to_owned());
                                    r.bytes().ok().map(|b| (st, cc_hdr, etag_hdr, b))
                                })
                                .and_then(|(st, cc_hdr, etag_hdr, b)| {
                                    if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                                        cache.store(
                                            &site_key,
                                            &img_url,
                                            st,
                                            b.to_vec(),
                                            &cc_hdr,
                                            etag_hdr,
                                            now_secs,
                                        );
                                    }
                                    aero_engine::media::ImageSurface::decode_auto(&b)
                                });
                            (img_url, decoded)
                        })
                    })
                    .collect();
                if let Ok(mut guard) = Self::image_cache().lock() {
                    let mut any_new = false;
                    for h in handles {
                        if let Ok((u, surf)) = h.join() {
                            if surf.is_some() {
                                any_new = true;
                            }
                            guard.insert(u, surf);
                        }
                    }
                    if any_new {
                        Self::image_epoch_counter()
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        });
        if blocking {
            if let Ok(h) = handle {
                let _ = h.join();
            }
        }
    }

    #[cfg(feature = "std")]
    #[cfg(feature = "std")]
    fn extract_base_url(final_url: &str, html: &str) -> String {
        let scan_len = html.len().min(32_768);
        let slice = &html[..scan_len];
        let lower = slice.to_ascii_lowercase();
        if let Some(pos) = lower.find("<base") {
            if let Some(end_rel) = lower[pos..].find('>') {
                let tag_slice = &slice[pos..pos + end_rel + 1];
                let tag_lower = &lower[pos..pos + end_rel + 1];
                if let Some(href) = Self::find_attr_value(tag_slice, tag_lower, "href=") {
                    let href_dec = aero_engine::html::decode_entities(href);
                    let trimmed = href_dec.trim();
                    if !trimmed.is_empty() {
                        return Self::resolve_web_url(final_url, trimmed);
                    }
                }
            }
        }
        final_url.to_owned()
    }

    #[cfg(feature = "std")]
    fn resolve_relative_img_srcs(base_url: &str, html: &str) -> String {
        let lower = html.to_ascii_lowercase();
        let mut out = String::with_capacity(html.len());
        let mut cursor = 0usize;
        while let Some(rel) = lower[cursor..].find("<img") {
            let tag_start = cursor + rel;
            let Some(end_rel) = lower[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + end_rel + 1;
            out.push_str(&html[cursor..tag_start]);
            let tag_slice = &html[tag_start..tag_end];
            let tag_lower = &lower[tag_start..tag_end];
            let mut replaced = None;
            if let Some(raw_src) = Self::find_attr_value(tag_slice, tag_lower, "src=") {
                let dec_src = aero_engine::html::decode_entities(raw_src);
                let s = dec_src.trim();
                if !s.is_empty()
                    && !s.starts_with("http://")
                    && !s.starts_with("https://")
                    && !s.starts_with("data:")
                    && !s.starts_with("//")
                    && !s.starts_with('/')
                {
                    let abs = Self::resolve_web_url(base_url, s);
                    if let Some(pos) = tag_slice.find(raw_src) {
                        let mut new_tag = String::with_capacity(tag_slice.len() + abs.len());
                        new_tag.push_str(&tag_slice[..pos]);
                        new_tag.push_str(&abs);
                        new_tag.push_str(&tag_slice[pos + raw_src.len()..]);
                        replaced = Some(new_tag);
                    }
                }
            }
            if let Some(nt) = replaced {
                out.push_str(&nt);
            } else {
                out.push_str(tag_slice);
            }
            cursor = tag_end;
        }
        out.push_str(&html[cursor..]);
        out
    }

    #[cfg(feature = "std")]
    pub fn http3_request(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
    ) -> Option<HttpTextResponse> {
        let (status, hdrs, bytes) =
            crate::http3::request_h3(method, url, body.map(|s| s.as_bytes()), headers, 6)?;
        Some((status, hdrs, String::from_utf8_lossy(&bytes).into_owned()))
    }

    #[cfg(feature = "std")]
    pub fn select_abr_height(
        viewport_w: f32,
        viewport_h: f32,
        dpr: f32,
        estimated_bps: u64,
        available: &[u32],
    ) -> u32 {
        aero_engine::media::mse_pipeline::choose_abr_height_for_viewport(
            viewport_w,
            viewport_h,
            dpr,
            estimated_bps,
            available,
        )
    }

    #[cfg(feature = "std")]
    pub fn shields_v2_engine() -> &'static aero_engine::shields::CompiledFilterEngine {
        static ENGINE: std::sync::OnceLock<aero_engine::shields::CompiledFilterEngine> =
            std::sync::OnceLock::new();
        ENGINE.get_or_init(|| {
            let mut engine = aero_engine::shields::CompiledFilterEngine::compile_default_easylist();
            if let Ok(home) = std::env::var("HOME") {
                let custom =
                    std::path::PathBuf::from(home).join(".aero_browser/filters/custom.txt");
                if let Ok(extra) = std::fs::read_to_string(custom) {
                    for line in extra.lines() {
                        engine.add_rule_line(line);
                    }
                }
            }
            engine
        })
    }

    #[cfg(feature = "std")]
    pub fn partitioned_http_cache(
    ) -> &'static std::sync::Mutex<aero_engine::net::PartitionedHttpCache> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<aero_engine::net::PartitionedHttpCache>,
        > = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| std::sync::Mutex::new(aero_engine::net::PartitionedHttpCache::new(512)))
    }

    #[cfg(feature = "std")]
    pub fn resolve_dot(domain: &str) -> Result<Vec<String>, String> {
        use std::io::{Read, Write};
        use std::sync::Arc;

        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(root_store)
                .with_no_client_auth(),
        );
        let server_name = rustls::pki_types::ServerName::try_from("cloudflare-dns.com")
            .map_err(|e| format!("DoT SNI error: {e}"))?;
        let conn = rustls::ClientConnection::new(config, server_name)
            .map_err(|e| format!("DoT TLS error: {e}"))?;
        let tcp = std::net::TcpStream::connect_timeout(
            &"1.1.1.1:853".parse().unwrap(),
            std::time::Duration::from_secs(4),
        )
        .map_err(|e| format!("DoT TCP connect failed: {e}"))?;
        let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(4)));
        let _ = tcp.set_write_timeout(Some(std::time::Duration::from_secs(4)));
        let mut tls = rustls::StreamOwned::new(conn, tcp);

        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        for (qtype, is_v6) in [
            (aero_engine::net::DnsRecordType::Aaaa, true),
            (aero_engine::net::DnsRecordType::A, false),
        ] {
            let pkt = aero_engine::net::build_dns_query_packet(domain, qtype, 0x4454);
            let len_prefix = (pkt.len() as u16).to_be_bytes();
            tls.write_all(&len_prefix)
                .and_then(|_| tls.write_all(&pkt))
                .and_then(|_| tls.flush())
                .map_err(|e| format!("DoT write failed: {e}"))?;
            let mut rlen_buf = [0u8; 2];
            if tls.read_exact(&mut rlen_buf).is_ok() {
                let rlen = u16::from_be_bytes(rlen_buf) as usize;
                let mut rbuf = vec![0u8; rlen.min(4096)];
                if tls.read_exact(&mut rbuf).is_ok() {
                    let (mut r6, mut r4) = aero_engine::net::parse_dns_response_ips(&rbuf);
                    if is_v6 {
                        v6.append(&mut r6);
                    } else {
                        v4.append(&mut r4);
                    }
                }
            }
        }
        let ordered = aero_engine::net::happy_eyeballs_order(&v6, &v4);
        if ordered.is_empty() {
            Err(format!("DoT resolution returned no records for {}", domain))
        } else {
            Ok(ordered)
        }
    }

    #[cfg(feature = "std")]
    pub fn resolve_proxy_for_host(host: &str) -> String {
        aero_engine::net::ProxyConfig::from_env().resolve_for_host(host)
    }

    #[cfg(feature = "std")]
    pub fn resolve_doh(domain: &str) -> Result<Vec<String>, String> {
        let q_a = aero_engine::net::build_dns_query_packet(
            domain,
            aero_engine::net::DnsRecordType::A,
            0x4145,
        );
        let q_aaaa = aero_engine::net::build_dns_query_packet(
            domain,
            aero_engine::net::DnsRecordType::Aaaa,
            0x4146,
        );
        let client = Self::http2_client();
        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        for (pkt, is_v6) in [(q_aaaa, true), (q_a, false)] {
            if let Ok(resp) = client
                .post("https://cloudflare-dns.com/dns-query")
                .header("Content-Type", "application/dns-message")
                .header("Accept", "application/dns-message")
                .body(pkt)
                .send()
            {
                if let Ok(bytes) = resp.bytes() {
                    let (mut r6, mut r4) = aero_engine::net::parse_dns_response_ips(&bytes);
                    if is_v6 {
                        v6.append(&mut r6);
                    } else {
                        v4.append(&mut r4);
                    }
                }
            }
        }
        let ordered = aero_engine::net::happy_eyeballs_order(&v6, &v4);
        if ordered.is_empty() {
            Err(format!("DoH resolution returned no records for {}", domain))
        } else {
            Ok(ordered)
        }
    }

    #[cfg(feature = "std")]
    pub(crate) fn http2_client() -> &'static reqwest::blocking::Client {
        static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
        CLIENT.get_or_init(|| Self::build_network_client(None))
    }

    #[cfg(feature = "std")]
    fn chrome_like_tls_config() -> rustls::ClientConfig {
        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut provider = rustls::crypto::ring::default_provider();
        provider.cipher_suites = vec![
            rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256,
            rustls::crypto::ring::cipher_suite::TLS13_AES_256_GCM_SHA384,
            rustls::crypto::ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
            rustls::crypto::ring::cipher_suite::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
        ];
        let mut cfg = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(provider))
            .with_safe_default_protocol_versions()
            .expect("tls protocol versions")
            .with_root_certificates(root_store)
            .with_no_client_auth();
        cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        cfg
    }

    #[cfg(feature = "std")]
    fn build_network_client(
        dns_override: Option<(&str, &[std::net::SocketAddr])>,
    ) -> reqwest::blocking::Client {
        let mut builder = reqwest::blocking::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .pool_idle_timeout(std::time::Duration::from_secs(30))
            .pool_max_idle_per_host(6)
            .tcp_nodelay(true)
            .tcp_keepalive(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(8))
            .use_preconfigured_tls(Self::chrome_like_tls_config())
            .http2_initial_stream_window_size(6_291_456)
            .http2_initial_connection_window_size(15_728_640)
            .http2_max_frame_size(16_384)
            .http2_adaptive_window(true);

        let proxy_cfg = aero_engine::net::ProxyConfig::from_env();
        match &proxy_cfg.mode {
            aero_engine::net::ProxyMode::Http { host, port } => {
                if let Ok(mut px) = reqwest::Proxy::all(format!("http://{}:{}", host, port)) {
                    if !proxy_cfg.bypass_hosts.is_empty() {
                        px = px.no_proxy(reqwest::NoProxy::from_string(
                            &proxy_cfg.bypass_hosts.join(","),
                        ));
                    }
                    builder = builder.proxy(px);
                }
            }
            aero_engine::net::ProxyMode::Socks5 { host, port } => {
                if let Ok(mut px) = reqwest::Proxy::all(format!("socks5h://{}:{}", host, port)) {
                    if !proxy_cfg.bypass_hosts.is_empty() {
                        px = px.no_proxy(reqwest::NoProxy::from_string(
                            &proxy_cfg.bypass_hosts.join(","),
                        ));
                    }
                    builder = builder.proxy(px);
                }
            }
            aero_engine::net::ProxyMode::Direct | aero_engine::net::ProxyMode::PacRules { .. } => {}
        }

        if let Some((host, addrs)) = dns_override {
            if !addrs.is_empty() {
                builder = builder.resolve_to_addrs(host, addrs);
            }
        }
        builder
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    }

    #[cfg(feature = "std")]
    fn client_for_host(host: &str) -> reqwest::blocking::Client {
        let dns_mode = std::env::var("AERO_DNS_MODE")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let port = 443u16;
        if dns_mode == "doh" || dns_mode == "dot" {
            let ips_res = if dns_mode == "dot" {
                Self::resolve_dot(host)
            } else {
                Self::resolve_doh(host)
            };
            if let Ok(ips) = ips_res {
                let addrs: Vec<std::net::SocketAddr> = ips
                    .into_iter()
                    .filter_map(|ip| ip.parse::<std::net::IpAddr>().ok())
                    .map(|ip| std::net::SocketAddr::new(ip, port))
                    .collect();
                if !addrs.is_empty() {
                    return Self::build_network_client(Some((host, &addrs)));
                }
            }
        }
        Self::http2_client().clone()
    }

    /// Executes an HTTP request forwarding and persisting `CookieJar` cookies (binary-safe, never logged).
    #[cfg(feature = "std")]
    pub fn http_request_with_cookies_bytes(
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        headers: &[(String, String)],
        cookie_jar: Option<&aero_engine::js::SharedCookieJar>,
        cookies_path: Option<&std::path::Path>,
    ) -> Option<aero_engine::js::HttpFetchResponse> {
        let mut merged_headers = headers.to_vec();
        let has_cookie_hdr = merged_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
        if !has_cookie_hdr {
            if let (Some(jar_arc), Some(parsed)) = (cookie_jar, Url::parse(url)) {
                if let Ok(jar) = jar_arc.lock() {
                    if let Some(hdr) = jar.header_for_url(&parsed) {
                        let clean: String = hdr
                            .chars()
                            .filter(|c| *c >= ' ' && *c != '\x7f' && c.is_ascii())
                            .collect();
                        if !clean.is_empty() {
                            merged_headers.push(("Cookie".to_owned(), clean));
                        }
                    }
                }
            }
        }
        let resp = Self::http_request_raw_bytes(method, url, body, &merged_headers)?;
        if let (Some(jar_arc), Some(parsed)) = (
            cookie_jar,
            Url::parse(&resp.final_url).or_else(|| Url::parse(url)),
        ) {
            let mut updated = false;
            if let Ok(mut jar) = jar_arc.lock() {
                let now = aero_engine::net::CookieJar::current_epoch_secs();
                jar.prune_expired(now);
                for (k, v) in &resp.headers {
                    if k.eq_ignore_ascii_case("set-cookie") {
                        jar.set_from_header_for_url(v, &parsed, now, false, false);
                        updated = true;
                    }
                }
                if updated {
                    if let Some(path) = cookies_path {
                        jar.save_to_file(path);
                    }
                }
            }
        }
        Some(resp)
    }

    #[cfg(feature = "std")]
    pub fn http_request_with_cookies(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
        cookie_jar: Option<&aero_engine::js::SharedCookieJar>,
        cookies_path: Option<&std::path::Path>,
    ) -> Option<HttpTextResponse> {
        let r = Self::http_request_with_cookies_bytes(
            method,
            url,
            body.map(|s| s.as_bytes()),
            headers,
            cookie_jar,
            cookies_path,
        )?;
        Some((
            r.status,
            r.headers,
            String::from_utf8_lossy(&r.body).into_owned(),
        ))
    }

    #[cfg(feature = "std")]
    pub fn http_request_raw_bytes(
        method: &str,
        url: &str,
        body: Option<&[u8]>,
        headers: &[(String, String)],
    ) -> Option<aero_engine::js::HttpFetchResponse> {
        let method_up = method.trim().to_ascii_uppercase();
        let site_key = Url::parse(url)
            .map(|u| u.host)
            .unwrap_or_else(|| url.to_owned());
        let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
        let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
        let is_static_asset = path_part.ends_with(".js")
            || path_part.ends_with(".mjs")
            || path_part.ends_with(".css")
            || path_part.ends_with(".woff2")
            || path_part.ends_with(".woff")
            || path_part.ends_with(".ttf")
            || path_part.ends_with(".png")
            || path_part.ends_with(".jpg")
            || path_part.ends_with(".jpeg")
            || path_part.ends_with(".webp")
            || path_part.ends_with(".gif")
            || path_part.ends_with(".svg")
            || path_part.ends_with(".ico");
        let has_auth = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization"));
        let has_cookie = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
        let has_range = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("range"));
        let cacheable_get = method_up == "GET"
            && body.is_none()
            && !has_auth
            && !has_range
            && (is_static_asset || !has_cookie);
        if cacheable_get {
            if let Ok(cache) = Self::partitioned_http_cache().lock() {
                if let aero_engine::net::CacheLookup::Hit(resp) =
                    cache.lookup(&site_key, url, now_secs)
                {
                    return Some(aero_engine::js::HttpFetchResponse::bytes(
                        url,
                        resp.status,
                        vec![("x-aero-cache".to_owned(), "HIT".to_owned())],
                        resp.body,
                    ));
                }
            }
        }

        let is_static_js =
            cacheable_get && (path_part.ends_with(".js") || path_part.ends_with(".mjs"));
        if is_static_js {
            if let Ok(guard) = Self::js_asset_cache().lock() {
                if let Some(cached) = guard.get(url) {
                    return Some(aero_engine::js::HttpFetchResponse::text(
                        url,
                        200,
                        vec![
                            (
                                "content-type".to_owned(),
                                "application/javascript".to_owned(),
                            ),
                            ("x-aero-cache".to_owned(), "HIT".to_owned()),
                        ],
                        cached.clone(),
                    ));
                }
            }
        }

        // In-flight deduplication for cacheable GETs so concurrent callers share one wire request.
        type InflightSlot = std::sync::Arc<(
            std::sync::Mutex<Option<Option<aero_engine::js::HttpFetchResponse>>>,
            std::sync::Condvar,
        )>;
        static INFLIGHT_GETS: std::sync::OnceLock<
            std::sync::Mutex<std::collections::BTreeMap<String, InflightSlot>>,
        > = std::sync::OnceLock::new();
        let inflight_map =
            INFLIGHT_GETS.get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()));
        let mut owned_slot: Option<InflightSlot> = None;
        if cacheable_get {
            let mut wait_slot: Option<InflightSlot> = None;
            if let Ok(mut g) = inflight_map.lock() {
                if let Some(existing) = g.get(url) {
                    wait_slot = Some(existing.clone());
                } else {
                    let slot = std::sync::Arc::new((
                        std::sync::Mutex::new(None),
                        std::sync::Condvar::new(),
                    ));
                    g.insert(url.to_owned(), slot.clone());
                    owned_slot = Some(slot);
                }
            }
            if let Some(slot) = wait_slot {
                let (mtx, cv) = &*slot;
                if let Ok(mut res_g) = mtx.lock() {
                    while res_g.is_none() {
                        res_g = match cv.wait(res_g) {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                    }
                    if let Some(mut resp) = res_g.as_ref().cloned().flatten() {
                        resp.headers
                            .push(("x-aero-cache".to_owned(), "HIT".to_owned()));
                        return Some(resp);
                    }
                    return None;
                }
            }
        }

        let finish_inflight = |res: Option<aero_engine::js::HttpFetchResponse>| -> Option<aero_engine::js::HttpFetchResponse> {
            if let Some(slot) = owned_slot.as_ref() {
                if let Ok(mut g) = inflight_map.lock() {
                    g.remove(url);
                }
                let (mtx, cv) = &**slot;
                if let Ok(mut res_g) = mtx.lock() {
                    *res_g = Some(res.clone());
                    cv.notify_all();
                }
            }
            res
        };

        // Primary: pooled native Rust HTTP/2 + rustls client (with ProxyConfig & optional DoH/DoT)
        if let Ok(rmethod) = reqwest::Method::from_bytes(method_up.as_bytes()) {
            let client = Self::client_for_host(&site_key);
            let mut rreq = client.request(rmethod, url);
            let mut has_ua = false;
            let mut has_ch_ua = false;
            let mut has_ch_mobile = false;
            let mut has_ch_platform = false;
            let mut has_accept_enc = false;
            let mut has_accept_lang = false;
            let mut has_priority = false;
            for (k, v) in headers {
                if k.eq_ignore_ascii_case("user-agent") {
                    has_ua = true;
                } else if k.eq_ignore_ascii_case("sec-ch-ua") {
                    has_ch_ua = true;
                } else if k.eq_ignore_ascii_case("sec-ch-ua-mobile") {
                    has_ch_mobile = true;
                } else if k.eq_ignore_ascii_case("sec-ch-ua-platform") {
                    has_ch_platform = true;
                } else if k.eq_ignore_ascii_case("accept-encoding") {
                    has_accept_enc = true;
                } else if k.eq_ignore_ascii_case("accept-language") {
                    has_accept_lang = true;
                } else if k.eq_ignore_ascii_case("priority") {
                    has_priority = true;
                }
                rreq = rreq.header(k.as_str(), v.as_str());
            }
            if !has_ch_ua {
                rreq = rreq.header("sec-ch-ua", default_sec_ch_ua());
            }
            if !has_ch_mobile {
                rreq = rreq.header("sec-ch-ua-mobile", "?0");
            }
            if !has_ch_platform {
                rreq = rreq.header("sec-ch-ua-platform", default_sec_ch_ua_platform_header());
            }
            if !has_ua {
                rreq = rreq.header("User-Agent", default_user_agent());
            }
            if !has_accept_enc {
                rreq = rreq.header("Accept-Encoding", "gzip, deflate, br, zstd");
            }
            if !has_accept_lang {
                rreq = rreq.header("Accept-Language", "en-US,en;q=0.9");
            }
            if !has_priority {
                rreq = rreq.header("Priority", "u=1, i");
            }
            if let Some(b) = body {
                rreq = rreq.body(b.to_vec());
            }
            if let Ok(mut resp) = rreq.send() {
                if resp.status().as_u16() == 400
                    && (is_static_asset || has_cookie || method_up == "POST")
                {
                    if let Ok(rmethod_retry) = reqwest::Method::from_bytes(method_up.as_bytes()) {
                        let fresh = Self::build_network_client(None);
                        let mut retry = fresh.request(rmethod_retry, url);
                        for (k, v) in headers {
                            if !k.eq_ignore_ascii_case("cookie") {
                                retry = retry.header(k.as_str(), v.as_str());
                            }
                        }
                        retry = retry
                            .header("User-Agent", default_user_agent())
                            .header("Accept-Encoding", "gzip, deflate, br, zstd")
                            .header("Accept-Language", "en-US,en;q=0.9");
                        if let Some(b) = body {
                            retry = retry.body(b.to_vec());
                        }
                        if let Ok(retry_resp) = retry.send() {
                            resp = retry_resp;
                        }
                    }
                }
                let status = resp.status().as_u16();
                let final_url = resp.url().as_str().to_owned();
                let cc_hdr = resp
                    .headers()
                    .get("cache-control")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_owned();
                let etag_hdr = resp
                    .headers()
                    .get("etag")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_owned());
                let hdrs: Vec<(String, String)> = resp
                    .headers()
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.as_str().to_ascii_lowercase(),
                            v.to_str().unwrap_or("").to_owned(),
                        )
                    })
                    .collect();
                if let Ok(bytes) = resp.bytes() {
                    let raw_bytes = bytes.to_vec();
                    if cacheable_get && status != 206 && (200..400).contains(&status) {
                        if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                            cache.store(
                                &site_key,
                                url,
                                status,
                                raw_bytes.clone(),
                                &cc_hdr,
                                etag_hdr,
                                now_secs,
                            );
                        }
                    }
                    if is_static_js && (200..=299).contains(&status) && !raw_bytes.is_empty() {
                        if let Ok(text_js) = core::str::from_utf8(&raw_bytes) {
                            if let Ok(mut guard) = Self::js_asset_cache().lock() {
                                if guard.len() > 256 {
                                    guard.clear();
                                }
                                guard.insert(url.to_owned(), text_js.to_owned());
                            }
                        }
                    }
                    return finish_inflight(Some(aero_engine::js::HttpFetchResponse::bytes(
                        final_url, status, hdrs, raw_bytes,
                    )));
                }
            }
        }
        finish_inflight(None)
    }

    #[cfg(feature = "std")]
    pub fn http_request_raw(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
    ) -> Option<HttpTextResponse> {
        let r = Self::http_request_raw_bytes(method, url, body.map(|s| s.as_bytes()), headers)?;
        Some((
            r.status,
            r.headers,
            String::from_utf8_lossy(&r.body).into_owned(),
        ))
    }

    #[cfg(feature = "std")]
    pub fn fetch_live_web_with_logs(url: &str) -> Option<(String, String, Vec<String>)> {
        Self::fetch_live_web_with_cookies(url, None).ok()
    }

    /// Fetches a live web page using Aero's HTTP/2 + TLS client, forwarding & persisting
    /// `CookieJar` session cookies (never logged) and returning structured errors on HTTP 401/403
    /// or network failure.
    #[cfg(feature = "std")]
    pub fn fetch_live_web_with_cookies(
        url: &str,
        cookie_jar: Option<&mut aero_engine::net::CookieJar>,
    ) -> Result<(String, String, Vec<String>), String> {
        let shared = cookie_jar
            .as_ref()
            .map(|j| std::sync::Arc::new(std::sync::Mutex::new((*j).clone())));
        let res = Self::fetch_live_web_session(url, shared.clone(), None);
        if let (Some(dst), Some(src)) = (cookie_jar, shared) {
            if let Ok(g) = src.lock() {
                *dst = g.clone();
            }
        }
        res.map(|(t, b, l, _)| (t, b, l))
    }

    /// Fetches a live web page and returns `(title, html, js_logs, persistent_js_session)`,
    /// forwarding & persisting `CookieJar` session cookies across navigation, `fetch()`, `XHR`,
    /// and `document.cookie` (never logging cookie values).
    #[cfg(feature = "std")]
    pub fn fetch_live_web_session(
        url: &str,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> Result<(String, String, Vec<String>, Option<SharedJsSession>), String> {
        Self::fetch_live_web_session_with_viewport(
            url,
            cookie_jar,
            cookies_path,
            1200,
            780,
            1.0,
            false,
        )
    }

    #[cfg(feature = "std")]
    fn extract_charset_from_content_type(content_type: &str) -> Option<&str> {
        for part in content_type.split(';') {
            let trimmed = part.trim();
            if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("charset=") {
                let cs = trimmed[8..].trim().trim_matches(['"', '\'']);
                if !cs.is_empty() {
                    return Some(cs);
                }
            }
        }
        None
    }

    #[cfg(feature = "std")]
    pub(crate) fn fetch_html_document(
        url: &str,
        cookie_jar: &Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<&std::path::Path>,
    ) -> Result<(String, String, String, String), String> {
        let mut target = url.to_owned();
        if !target.starts_with("http://") && !target.starts_with("https://") {
            target = format!("https://{}", target);
        }
        target = aero_engine::shields::strip_tracking_params(&target);
        static HSTS_STORE: std::sync::OnceLock<std::sync::Mutex<aero_engine::net::HstsStore>> =
            std::sync::OnceLock::new();
        let hsts_arc =
            HSTS_STORE.get_or_init(|| std::sync::Mutex::new(aero_engine::net::HstsStore::new()));
        let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
        if let Ok(hsts) = hsts_arc.lock() {
            target = hsts.upgrade_url(&target, now_secs);
        }

        let site_key = Url::parse(&target)
            .map(|u| u.host)
            .unwrap_or_else(|| target.clone());
        let mut cache_hit_body: Option<String> = None;
        let mut revalidate_etag: Option<String> = None;
        let mut stale_cached_body: Option<String> = None;
        if let Ok(cache) = Self::partitioned_http_cache().lock() {
            match cache.lookup(&site_key, &target, now_secs) {
                aero_engine::net::CacheLookup::Hit(resp) => {
                    cache_hit_body = String::from_utf8(resp.body).ok();
                }
                aero_engine::net::CacheLookup::Revalidate { etag, stale } => {
                    revalidate_etag = etag;
                    stale_cached_body = String::from_utf8(stale.body).ok();
                }
                aero_engine::net::CacheLookup::Miss => {}
            }
        }

        let mut http_err: Option<String> = None;
        let h2_res = if let Some(hit_body) = cache_hit_body {
            Some((target.clone(), hit_body))
        } else {
            let client = Self::client_for_host(&site_key);
            let mut req = client
                .get(&target)
                .header("sec-ch-ua", default_sec_ch_ua())
                .header("sec-ch-ua-mobile", "?0")
                .header("sec-ch-ua-platform", default_sec_ch_ua_platform_header())
                .header("sec-ch-ua-full-version-list", default_sec_ch_ua_full_version_list())
                .header("Upgrade-Insecure-Requests", "1")
                .header("User-Agent", default_user_agent())
                .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7")
                .header("Sec-Fetch-Site", "none")
                .header("Sec-Fetch-Mode", "navigate")
                .header("Sec-Fetch-User", "?1")
                .header("Sec-Fetch-Dest", "document")
                .header("Accept-Encoding", "gzip, deflate, br, zstd")
                .header("Accept-Language", "en-US,en;q=0.9")
                .header("Priority", "u=0, i");
            if let Some(ref et) = revalidate_etag {
                req = req.header("If-None-Match", et.as_str());
            }

            let mut sent_cookie = false;
            if let (Some(ref jar_arc), Some(parsed)) = (cookie_jar, Url::parse(&target)) {
                if let Ok(jar) = jar_arc.lock() {
                    if let Some(hdr) = jar.header_for_url(&parsed) {
                        let clean: String = hdr
                            .chars()
                            .filter(|c| *c >= ' ' && *c != '\x7f' && c.is_ascii())
                            .collect();
                        if !clean.is_empty() {
                            req = req.header("Cookie", clean);
                            sent_cookie = true;
                        }
                    }
                }
            }

            let send_res = match req.send() {
                Ok(resp) if resp.status().as_u16() == 400 && sent_cookie => {
                    Self::build_network_client(None)
                        .get(&target)
                        .header("sec-ch-ua", default_sec_ch_ua())
                        .header("sec-ch-ua-mobile", "?0")
                        .header("sec-ch-ua-platform", default_sec_ch_ua_platform_header())
                        .header("sec-ch-ua-full-version-list", default_sec_ch_ua_full_version_list())
                        .header("Upgrade-Insecure-Requests", "1")
                        .header("User-Agent", default_user_agent())
                        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7")
                        .header("Accept-Encoding", "gzip, deflate, br, zstd")
                        .header("Accept-Language", "en-US,en;q=0.9")
                        .send()
                }
                other => other,
            };

            match send_res {
                Ok(resp) => {
                    let st = resp.status().as_u16();
                    let final_url = resp.url().as_str().to_owned();
                    if let Some(sts_hdr) = resp
                        .headers()
                        .get("strict-transport-security")
                        .and_then(|v| v.to_str().ok())
                    {
                        if let Some(parsed_final) = Url::parse(&final_url) {
                            if parsed_final.scheme.eq_ignore_ascii_case("https") {
                                if let Ok(mut hsts) = hsts_arc.lock() {
                                    hsts.record_header(&parsed_final.host, sts_hdr, now_secs);
                                }
                            }
                        }
                    }
                    if let (Some(ref jar_arc), Some(parsed)) = (cookie_jar, Url::parse(&final_url))
                    {
                        if let Ok(mut jar) = jar_arc.lock() {
                            let now = aero_engine::net::CookieJar::current_epoch_secs();
                            jar.prune_expired(now);
                            let mut updated = false;
                            for val in resp.headers().get_all("set-cookie") {
                                if let Ok(sc_str) = val.to_str() {
                                    jar.set_from_header_for_url(sc_str, &parsed, now, false, false);
                                    updated = true;
                                }
                            }
                            if updated {
                                if let Some(path) = cookies_path {
                                    jar.save_to_file(path);
                                }
                            }
                        }
                    }
                    if st == 304 {
                        stale_cached_body.map(|s| (final_url, s))
                    } else if (200..400).contains(&st) {
                        let cc_hdr = resp
                            .headers()
                            .get("cache-control")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned();
                        let etag_hdr = resp
                            .headers()
                            .get("etag")
                            .and_then(|v| v.to_str().ok())
                            .map(|s| s.to_owned());
                        let ct_charset = resp
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .and_then(Self::extract_charset_from_content_type)
                            .map(|s| s.to_owned());
                        let refresh_hdr = resp
                            .headers()
                            .get("refresh")
                            .and_then(|v| v.to_str().ok())
                            .map(|s| s.to_owned());
                        let mut raw_bytes = Vec::new();
                        let mut reader = resp;
                        let mut chunk = [0u8; 65536];
                        let mut read_ok = true;
                        loop {
                            match std::io::Read::read(&mut reader, &mut chunk) {
                                Ok(0) => break,
                                Ok(n) => raw_bytes.extend_from_slice(&chunk[..n]),
                                Err(_) => {
                                    read_ok = !raw_bytes.is_empty();
                                    break;
                                }
                            }
                        }
                        if read_ok {
                            let mut decoded = aero_engine::html::decode_html_bytes(
                                &raw_bytes,
                                ct_charset.as_deref(),
                            );
                            if let Some(ref refresh_val) = refresh_hdr {
                                if let Some((_, rhs)) = refresh_val.split_once("url=").or_else(|| refresh_val.split_once("URL=")) {
                                    let next = rhs.trim().trim_matches('"').trim_matches('\'');
                                    if !next.is_empty() {
                                        let meta = format!("<meta http-equiv=\"refresh\" content=\"0;url={next}\">");
                                        decoded.insert_str(0, &meta);
                                    }
                                }
                            }
                            if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                                cache.store(
                                    &site_key,
                                    &final_url,
                                    st,
                                    decoded.as_bytes().to_vec(),
                                    &cc_hdr,
                                    etag_hdr,
                                    now_secs,
                                );
                            }
                            Some((final_url, decoded))
                        } else {
                            None
                        }
                    } else {
                        // Render HTTP >= 400 HTML/error/challenge bodies directly (never convert to "Unable to connect").
                        let ct_charset = resp
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .and_then(Self::extract_charset_from_content_type)
                            .map(|s| s.to_owned());
                        let decoded = resp
                            .bytes()
                            .ok()
                            .map(|raw_bytes| {
                                aero_engine::html::decode_html_bytes(
                                    &raw_bytes,
                                    ct_charset.as_deref(),
                                )
                            })
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| {
                                format!(
                                    "<!doctype html><html><head><title>HTTP {st}</title></head><body><h1>HTTP {st}</h1><p>{final_url}</p></body></html>"
                                )
                            });
                        Some((final_url, decoded))
                    }
                }
                Err(e) => {
                    http_err = Some(format!("Network/TLS request failed: {}", e));
                    None
                }
            }
        };

        let (final_url, raw_body) = match h2_res {
            Some(pair) => pair,
            None => {
                return Err(http_err.unwrap_or_else(|| {
                    "Unable to load page: empty or unreadable response.".to_owned()
                }));
            }
        };
        let effective_url = Self::extract_base_url(&final_url, &raw_body);
        let eff_host = Url::parse(&effective_url)
            .map(|u| u.host)
            .unwrap_or(site_key);
        Ok((effective_url, eff_host, final_url, raw_body))
    }

    #[cfg(feature = "std")]
    fn neutered_tracker_stub_for(url: &str) -> String {
        let lower = url.to_ascii_lowercase();
        let mut s = String::from(
            "window.dataLayer=window.dataLayer||[];\
             if(!window.dataLayer.__aeroPatched){window.dataLayer.__aeroPatched=true;\
             var __origPush=window.dataLayer.push;\
             window.dataLayer.push=function(){for(var i=0;i<arguments.length;i++){var a=arguments[i];if(a&&typeof a.eventCallback==='function'){try{setTimeout(a.eventCallback,0);}catch(_e){}}}return __origPush.apply(this,arguments);};}\
             window.google_tag_manager=window.google_tag_manager||{};\
             window.gtag=window.gtag||function(){window.dataLayer.push(arguments);};\
             window.ga=window.ga||function(){};window.ga.q=window.ga.q||[];window.ga.l=+new Date();\
             window.ga.getAll=window.ga.getAll||function(){return[];};window.ga.getByName=window.ga.getByName||function(){return null;};window.ga.create=window.ga.create||function(){};window.ga.remove=window.ga.remove||function(){};\
             window.fbq=window.fbq||function(){};window.fbq.loaded=true;window.fbq.version='2.0';window.fbq.queue=window.fbq.queue||[];window.fbq.push=window.fbq;window._fbq=window._fbq||window.fbq;\
             window.adsbygoogle=window.adsbygoogle||[];",
        );
        if lower.contains("cookielaw.org") || lower.contains("onetrust") {
            s.push_str(
                "window.OneTrust=window.OneTrust||{\
                 IsAlertBoxClosed:function(){return true;},\
                 GetDomainData:function(){return{Groups:[]};},\
                 OnConsentChanged:function(){},ToggleInfoDisplay:function(){},LoadBanner:function(){}\
                 };window.Optanon=window.OneTrust;window.OptanonWrapper=window.OptanonWrapper||function(){};\
                 window.geofeed=window.geofeed||function(){};",
            );
        }
        if lower.contains("chartbeat") {
            s.push_str(
                "window._sf_async_config=window._sf_async_config||{};\
                 window.pSUPERFLY={virtualPage:function(){},activity:function(){}};",
            );
        }
        if lower.contains("doubleclick") || lower.contains("googlesyndication") || lower.contains("googletag") {
            s.push_str(
                "window.googletag=window.googletag||{cmd:[],\
                 pubads:function(){return{addEventListener:function(){},enableSingleRequest:function(){},refresh:function(){}};},\
                 enableServices:function(){},defineSlot:function(){return{addService:function(){}};}};",
            );
        }
        s
    }

    #[cfg(feature = "std")]
    fn inject_cosmetic_and_css(effective_url: &str, eff_host: &str, raw_body: &str) -> String {
        Self::inject_cosmetic_and_css_with_telemetry(effective_url, eff_host, raw_body, None)
    }

    #[cfg(feature = "std")]
    pub(crate) fn inject_cosmetic_and_css_with_telemetry(
        effective_url: &str,
        eff_host: &str,
        raw_body: &str,
        telemetry: Option<&SharedNavTelemetry>,
    ) -> String {
        let mut body = Self::inject_external_stylesheets_and_urls_with_telemetry(
            effective_url,
            raw_body,
            telemetry,
        );
        let shields_cosmetic =
            Self::shields_v2_engine().cosmetic_css_for_host(eff_host, Some(raw_body));
        if !shields_cosmetic.is_empty() {
            let style_tag = format!(
                "<style data-aero-shields=\"1\">{}</style>",
                shields_cosmetic
            );
            if let Some(pos) = body.to_ascii_lowercase().find("</head>") {
                body.insert_str(pos, &style_tag);
            } else {
                body.insert_str(0, &style_tag);
            }
        }
        body
    }

    #[cfg(feature = "std")]
    fn build_tab_http_fn_with_telemetry(
        eff_host: String,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        telemetry: Option<SharedNavTelemetry>,
    ) -> aero_engine::js::SharedHttpFn {
        std::sync::Arc::new(move |m, u, b, h| {
            let lower_u = u.to_ascii_lowercase();
            let (rt, kind) = if lower_u.ends_with(".css") {
                (aero_engine::shields::RequestResourceType::Stylesheet, "css")
            } else if lower_u.ends_with(".js") || lower_u.ends_with(".mjs") {
                (aero_engine::shields::RequestResourceType::Script, "js")
            } else if lower_u.ends_with(".png")
                || lower_u.ends_with(".jpg")
                || lower_u.ends_with(".jpeg")
                || lower_u.ends_with(".webp")
                || lower_u.ends_with(".gif")
                || lower_u.ends_with(".svg")
            {
                (aero_engine::shields::RequestResourceType::Image, "img")
            } else {
                (aero_engine::shields::RequestResourceType::Xhr, "fetch")
            };
            if Self::shields_v2_engine().should_block(u, &eff_host, rt) {
                if let Some(ref t) = telemetry {
                    if let Ok(mut g) = t.lock() {
                        g.0.push(aero_engine::diagnostics::BrowserIssue::new(
                            aero_engine::diagnostics::IssueSeverity::Info,
                            aero_engine::diagnostics::IssueCategory::ShieldsBlocked,
                            u,
                            0,
                            format!("Blocked {} subresource by Shields rule", kind),
                        ));
                    }
                }
                if rt == aero_engine::shields::RequestResourceType::Script {
                    let stub = Self::neutered_tracker_stub_for(u);
                    return Some(aero_engine::js::HttpFetchResponse {
                        status: 200,
                        final_url: u.to_owned(),
                        headers: vec![
                            ("content-type".to_owned(), "application/javascript; charset=utf-8".to_owned()),
                            ("x-aero-shields-stub".to_owned(), "1".to_owned()),
                        ],
                        body: stub.into_bytes(),
                    });
                }
                return None;
            }
            let t0 = std::time::Instant::now();
            let resp = Self::http_request_with_cookies_bytes(
                m,
                u,
                b,
                h,
                cookie_jar.as_ref(),
                cookies_path.as_deref(),
            );
            if let Some(ref t) = telemetry {
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                if let Ok(mut g) = t.lock() {
                    let start_ms = g.2.elapsed().as_secs_f64() * 1000.0 - elapsed_ms;
                    match &resp {
                        Some(r) => {
                            let from_cache = r
                                .headers
                                .iter()
                                .any(|(k, v)| k == "x-aero-cache" && v == "HIT");
                            let err = (r.status >= 400).then(|| format!("HTTP {}", r.status));
                            if let Some(ref em) = err {
                                let req_hdrs_s = h
                                    .iter()
                                    .map(|(k, v)| format!("{}: {}", k, v))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                let req_body_preview = b
                                    .map(|bytes| {
                                        let slice = &bytes[..bytes.len().min(400)];
                                        String::from_utf8_lossy(slice).into_owned()
                                    })
                                    .unwrap_or_default();
                                let resp_hdrs_s = r
                                    .headers
                                    .iter()
                                    .map(|(k, v)| format!("{}: {}", k, v))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                let resp_body_preview = {
                                    let slice = &r.body[..r.body.len().min(800)];
                                    String::from_utf8_lossy(slice).into_owned()
                                };
                                g.0.push(aero_engine::diagnostics::BrowserIssue::new(
                                    aero_engine::diagnostics::IssueSeverity::Error,
                                    aero_engine::diagnostics::IssueCategory::NetworkError,
                                    u,
                                    0,
                                    format!(
                                        "{} fetching {} | {} {} | req_hdrs=[{}] | req_body=[{}] | resp_hdrs=[{}] | resp_body=[{}]",
                                        em,
                                        kind,
                                        m,
                                        u,
                                        req_hdrs_s,
                                        req_body_preview,
                                        resp_hdrs_s,
                                        resp_body_preview
                                    ),
                                ));
                            }
                            if !(from_cache && g.1.iter().any(|e| e.url == u && e.kind == kind)) {
                                g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                                    url: u.to_owned(),
                                    kind: kind.to_owned(),
                                    status: r.status,
                                    start_ms: start_ms.max(0.0),
                                    duration_ms: elapsed_ms,
                                    bytes: r.body.len(),
                                    from_cache,
                                    error: err,
                                });
                            }
                        }
                        None => {
                            g.0.push(aero_engine::diagnostics::BrowserIssue::new(
                                aero_engine::diagnostics::IssueSeverity::Error,
                                aero_engine::diagnostics::IssueCategory::NetworkError,
                                u,
                                0,
                                format!("Transport error fetching {}", kind),
                            ));
                            g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                                url: u.to_owned(),
                                kind: kind.to_owned(),
                                status: 0,
                                start_ms: start_ms.max(0.0),
                                duration_ms: elapsed_ms,
                                bytes: 0,
                                from_cache: false,
                                error: Some("Transport failure".to_owned()),
                            });
                        }
                    }
                }
            }
            resp
        })
    }

    #[cfg(feature = "std")]
    pub(crate) fn build_tab_http_fn(
        eff_host: String,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> aero_engine::js::SharedHttpFn {
        Self::build_tab_http_fn_with_telemetry(eff_host, cookie_jar, cookies_path, None)
    }

    #[cfg(feature = "std")]
    pub fn trace_live_navigation(
        url: &str,
    ) -> (
        aero_engine::diagnostics::NavigationTrace,
        Vec<aero_engine::diagnostics::BrowserIssue>,
    ) {
        let (trace, issues, _) = Self::trace_live_navigation_with_dom(url);
        (trace, issues)
    }

    #[cfg(feature = "std")]
    pub fn trace_live_navigation_with_dom(
        url: &str,
    ) -> (
        aero_engine::diagnostics::NavigationTrace,
        Vec<aero_engine::diagnostics::BrowserIssue>,
        Option<aero_engine::dom::ArenaDom>,
    ) {
        let mut trace = aero_engine::diagnostics::NavigationTrace {
            url: url.to_owned(),
            ..Default::default()
        };
        let telemetry: SharedNavTelemetry = std::sync::Arc::new(std::sync::Mutex::new((
            Vec::new(),
            Vec::new(),
            std::time::Instant::now(),
        )));
        let t_total = std::time::Instant::now();
        let mut current_url = url.to_string();
        for _hop in 0..3 {
        let t_html = std::time::Instant::now();
        let Ok((effective_url, eff_host, _, raw_body)) =
            Self::fetch_html_document(&current_url, &None, None)
        else {
            trace.total_ready_ms = t_total.elapsed().as_secs_f64() * 1000.0;
            let issue = aero_engine::diagnostics::BrowserIssue::new(
                aero_engine::diagnostics::IssueSeverity::Error,
                aero_engine::diagnostics::IssueCategory::NetworkError,
                url,
                0,
                "Failed to fetch HTML document",
            );
            let issues = vec![issue];
            trace.issues = issues.clone();
            return (trace, issues, None);
        };
        trace.url = effective_url.clone();
        trace.html_fetch_ms = t_html.elapsed().as_secs_f64() * 1000.0;
        trace.html_first_paint_ms = trace.html_fetch_ms;
        if let Ok(mut g) = telemetry.lock() {
            g.1.push(aero_engine::diagnostics::ResourceTimingEntry {
                url: effective_url.clone(),
                kind: "document".to_owned(),
                status: 200,
                start_ms: 0.0,
                duration_ms: trace.html_fetch_ms,
                bytes: raw_body.len(),
                from_cache: false,
                error: None,
            });
        }
        let t_css = std::time::Instant::now();
        let body = Self::inject_cosmetic_and_css_with_telemetry(
            &effective_url,
            &eff_host,
            &raw_body,
            Some(&telemetry),
        );
        trace.css_fetch_ms = t_css.elapsed().as_secs_f64() * 1000.0;
        let t_js = std::time::Instant::now();
        let pf_url = effective_url.clone();
        let pf_body = body.clone();
        let font_handle = std::thread::spawn(move || Self::prefetch_web_fonts_sync(&pf_url, &pf_body));
        let pi_url = effective_url.clone();
        let pi_body = body.clone();
        let img_handle = std::thread::spawn(move || Self::prefetch_page_images_sync(&pi_url, &pi_body));
        let http_fn =
            Self::build_tab_http_fn_with_telemetry(eff_host, None, None, Some(telemetry.clone()));
        let trace_url_owned = effective_url.clone();
        let js_handle = std::thread::Builder::new()
            .name("aero-js-trace".to_owned())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                use aero_engine::js::JsEngineBackend as _;
                let mut sess = aero_js_bridge::AeroJsBridge::new_deferred(
                    &trace_url_owned,
                    &body,
                    1280,
                    720,
                    1.0,
                    http_fn,
                    None,
                );
                let dbg = std::env::var_os("AERO_DEBUG_TRACE").is_some();
                let trace_max_ms = std::env::var("AERO_TRACE_MAX_MS")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok());
                let mut iter = 0usize;
                let mut settled_ticks = 0usize;
                let mut pending_redirect: Option<String> = None;
                loop {
                    if dbg {
                        eprintln!(
                            "[DEBUG_TRACE] iter={iter} step_scripts start remaining={} elapsed={}ms",
                            sess.pending_script_count(),
                            t_js.elapsed().as_millis()
                        );
                    }
                    sess.step_scripts_sliced(8);
                    if dbg {
                        eprintln!(
                            "[DEBUG_TRACE] iter={iter} tick start remaining={} elapsed={}ms",
                            sess.pending_script_count(),
                            t_js.elapsed().as_millis()
                        );
                    }
                    sess.tick(16);
                    if let Some((nav_url, nav_init)) = sess.take_pending_navigation_with_initiator() {
                        eprintln!("[NAV] trace_pending_nav initiator={nav_init} from={trace_url_owned} to={nav_url}");
                        if nav_url != trace_url_owned
                            && !nav_url.starts_with("javascript:")
                            && !nav_url.starts_with('#')
                            && matches!(
                                nav_init.as_str(),
                                "location.replace" | "location.assign" | "location.href" | "meta-refresh" | "scheduler"
                            )
                        {
                            pending_redirect = Some(nav_url);
                            break;
                        }
                    }
                    if dbg {
                        eprintln!(
                            "[DEBUG_TRACE] iter={iter} done remaining={} elapsed={}ms pending={}",
                            sess.pending_script_count(),
                            t_js.elapsed().as_millis(),
                            sess.has_pending_work()
                        );
                    }
                    iter += 1;
                    if !sess.has_pending_work() {
                        break;
                    }
                    if !sess.has_in_flight_work() {
                        settled_ticks += 1;
                        if settled_ticks >= 16 {
                            break;
                        }
                    } else {
                        settled_ticks = 0;
                    }
                    if let Some(max_ms) = trace_max_ms {
                        if t_js.elapsed().as_millis() as u64 >= max_ms {
                            break;
                        }
                    }
                }
                if let Ok(eval_js) = std::env::var("AERO_TRACE_EVAL") {
                    let res = sess.eval(&eval_js);
                    for _ in 0..40 {
                        if !sess.has_in_flight_work() { break; }
                        sess.tick(50);
                    }
                    eprintln!("[TRACE_EVAL] {:?}", res);
                }
                if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                    eprintln!("[DEBUG_TRACE] remaining={} mut={}", sess.pending_script_count(), sess.dom_mutations());
                    let (ops, steps, top) = sess.dump_native_prof();
                    eprintln!("[DEBUG_NATIVES] ops={ops} steps={steps} top={:?}", top.iter().map(|(n, us, c)| format!("{n}:{}ms(x{c})", us / 1000)).collect::<Vec<_>>());
                    for l in sess.drain_console_logs().iter().take(20) {
                        eprintln!("[DEBUG_CONSOLE] {l}");
                    }
                }
                (
                    sess.drain_issues(),
                    Vec::new(),
                    sess.drain_script_timings(),
                    Some(sess.export_dom_tree()),
                    pending_redirect,
                )
            });
        let (mut issues, boot_checklist, script_timings, dom_opt, pending_redirect) = match js_handle {
            Ok(h) => h.join().unwrap_or_else(|_| {
                (
                    vec![aero_engine::diagnostics::BrowserIssue::new(
                        aero_engine::diagnostics::IssueSeverity::Error,
                        aero_engine::diagnostics::IssueCategory::JsException,
                        &effective_url,
                        0,
                        "JS trace worker panicked",
                    )],
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                )
            }),
            Err(e) => (
                vec![aero_engine::diagnostics::BrowserIssue::new(
                    aero_engine::diagnostics::IssueSeverity::Error,
                    aero_engine::diagnostics::IssueCategory::JsException,
                    &effective_url,
                    0,
                    format!("Failed to spawn JS trace worker: {e}"),
                )],
                Vec::new(),
                Vec::new(),
                None,
                None,
            ),
        };
        if let Some(next_url) = pending_redirect {
            let _ = font_handle.join();
            let _ = img_handle.join();
            current_url = next_url;
            continue;
        }
        let _ = font_handle.join();
        let _ = img_handle.join();
        trace.js_init_ms = t_js.elapsed().as_secs_f64() * 1000.0;
        trace.dom_interactive_ms = trace.html_fetch_ms + trace.css_fetch_ms + trace.js_init_ms;
        trace.load_ms = t_total.elapsed().as_secs_f64() * 1000.0;
        trace.total_ready_ms = trace.load_ms;
        trace.boot_checklist = boot_checklist;
        trace.script_timings = script_timings;
        if let Ok(g) = telemetry.lock() {
            issues.extend(g.0.iter().cloned());
            trace.resources = g.1.clone();
        }
        trace.issues = issues.clone();
        return (trace, issues, dom_opt);
        }
        (trace, Vec::new(), None)
    }

    #[cfg(feature = "std")]
    pub fn start_navigation_async(
        &mut self,
        url: &str,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) {
        self.nav_request_id = self.nav_request_id.wrapping_add(1);
        let req_id = self.nav_request_id;
        let url_owned = url.to_owned();
        let display_host = Url::parse(url)
            .map(|u| u.host)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| url.to_owned());

        self.url = url_owned.clone();
        self.title = format!("Loading {}...", display_host);
        self.html_source = Self::build_aero_shell_page(
            &format!("Loading {}", display_host),
            "Streaming HTML, CSS & resources in background...",
            "<p style=\"color:#94a3b8\">Fetching document...</p>",
        );
        self.scroll_y = 0.0;
        self.reader_mode = false;
        self.live_dom = None;
        self.js_session = None;
        if let Some(w) = self.js_worker.take() {
            let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
        }
        self.is_loading = true;
        self.issues.clear();
        self.logged_issue_count = 0;
        self.nav_trace = aero_engine::diagnostics::NavigationTrace {
            url: url_owned.clone(),
            ..Default::default()
        };
        let telemetry: SharedNavTelemetry = std::sync::Arc::new(std::sync::Mutex::new((
            Vec::new(),
            Vec::new(),
            std::time::Instant::now(),
        )));
        self.nav_telemetry = Some(telemetry);
        self.dom_version = self.dom_version.wrapping_add(1);
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
            self.history_doc_ids.truncate(self.history_index + 1);
        }
        self.next_doc_id += 1;
        self.current_doc_id = self.next_doc_id;
        self.history.push(url_owned.clone());
        self.history_doc_ids.push(self.current_doc_id);
        self.history_index = self.history.len() - 1;
        self.favicon_url = None;

        let (tx, rx) = std::sync::mpsc::channel();
        self.pending_nav = Some(std::sync::Arc::new(std::sync::Mutex::new(
            NavPendingState {
                rx,
                request_id: req_id,
                cookie_jar: cookie_jar.clone(),
                cookies_path: cookies_path.clone(),
                viewport_w,
                viewport_h,
                dpr,
                is_private: self.is_private || self.is_tor,
            },
        )));

        let _ = std::thread::Builder::new()
            .name("aero-nav".to_owned())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let t_total = std::time::Instant::now();
                let t_html = std::time::Instant::now();
                match Self::fetch_html_document(&url_owned, &cookie_jar, cookies_path.as_deref()) {
                    Ok((effective_url, eff_host, final_url, raw_body)) => {
                        let html_ms = t_html.elapsed().as_secs_f64() * 1000.0;
                        let initial_title = Self::extract_title_from_html(&raw_body)
                            .unwrap_or_else(|| {
                                Url::parse(&final_url)
                                    .map(|u| u.host)
                                    .unwrap_or_else(|| "Aero Web".to_owned())
                            });
                        // Stage 1: render parsed HTML immediately BEFORE external CSS/scripts complete
                        let _ = tx.send(NavProgressEvent::HtmlReady {
                            request_id: req_id,
                            effective_url: effective_url.clone(),
                            title: initial_title.clone(),
                            html: raw_body.clone(),
                            html_ms,
                            trace_start: t_total,
                        });

                        // Stage 2: parallel external CSS + cosmetic rules (scripts preload asynchronously in Stage 3)
                        let t_css = std::time::Instant::now();
                        let html_with_css =
                            Self::inject_cosmetic_and_css(&effective_url, &eff_host, &raw_body);
                        let scriptlet_js =
                            Self::shields_v2_engine().scriptlet_js_for_host(&eff_host);
                        let css_ms = t_css.elapsed().as_secs_f64() * 1000.0;
                        let styled_title =
                            Self::extract_title_from_html(&html_with_css).unwrap_or(initial_title);
                        let _ = tx.send(NavProgressEvent::CssAndPreloadReady {
                            request_id: req_id,
                            effective_url,
                            eff_host,
                            title: styled_title,
                            html_with_css,
                            scriptlet_js,
                            css_ms,
                            html_ms,
                            trace_start: t_total,
                        });
                    }
                    Err(err_msg) => {
                        let _ = tx.send(NavProgressEvent::Error {
                            request_id: req_id,
                            url: url_owned,
                            err_msg,
                        });
                    }
                }
            });
    }

    #[cfg(feature = "std")]
    pub fn poll_navigation(&mut self) -> bool {
        let Some(pending_arc) = self.pending_nav.clone() else {
            return false;
        };
        let mut events = Vec::new();
        let (cookie_jar, cookies_path, vp_w, vp_h, dpr, active_req_id) = {
            let Ok(guard) = pending_arc.lock() else {
                return false;
            };
            while let Ok(ev) = guard.rx.try_recv() {
                let yield_after_html = matches!(ev, NavProgressEvent::HtmlReady { .. });
                events.push(ev);
                if yield_after_html {
                    break;
                }
            }
            (
                guard.cookie_jar.clone(),
                guard.cookies_path.clone(),
                guard.viewport_w,
                guard.viewport_h,
                guard.dpr,
                guard.request_id,
            )
        };
        if active_req_id != self.nav_request_id {
            self.pending_nav = None;
            return false;
        }
        if events.is_empty() {
            return false;
        }

        let trace_enabled = std::env::var("AERO_TRACE").as_deref() == Ok("1");
        let mut changed = false;
        let mut done_loading = false;
        for ev in events {
            match ev {
                NavProgressEvent::HtmlReady {
                    request_id,
                    effective_url: _,
                    title,
                    html,
                    html_ms,
                    trace_start,
                } if request_id == self.nav_request_id => {
                    self.title = title;
                    self.html_source = html;
                    self.live_dom = None;
                    self.nav_trace.html_fetch_ms = html_ms;
                    self.nav_trace.html_first_paint_ms =
                        trace_start.elapsed().as_secs_f64() * 1000.0;
                    self.dom_version = self.dom_version.wrapping_add(1);
                    if trace_enabled {
                        eprintln!(
                            "[AERO_TRACE] url={} stage=html_first_paint fetch_html={:.1}ms elapsed={:.1}ms",
                            self.url,
                            html_ms,
                            self.nav_trace.html_first_paint_ms
                        );
                    }
                    changed = true;
                }
                NavProgressEvent::CssAndPreloadReady {
                    request_id,
                    effective_url,
                    eff_host,
                    title,
                    html_with_css,
                    scriptlet_js,
                    css_ms,
                    html_ms,
                    trace_start,
                } if request_id == self.nav_request_id => {
                    let t_js = std::time::Instant::now();
                    self.html_source = html_with_css;
                    self.title = title;
                    self.nav_trace.url = effective_url.clone();
                    self.nav_trace.html_fetch_ms = html_ms;
                    self.nav_trace.css_fetch_ms = css_ms;
                    if self.html_source.to_ascii_lowercase().contains("<script")
                        || !scriptlet_js.is_empty()
                    {
                        let http_fn = Self::build_tab_http_fn_with_telemetry(
                            eff_host,
                            cookie_jar.clone(),
                            cookies_path.clone(),
                            self.nav_telemetry.clone(),
                        );
                        self.js_session = None;
                        if let Some(w) = self.js_worker.take() {
                            let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
                        }
                        self.live_dom =
                            Some(aero_engine::html::HtmlParser::parse(&self.html_source));
                        self.js_worker = Some(JsWorkerHandle::spawn(
                            effective_url.clone(),
                            self.html_source.clone(),
                            vp_w,
                            vp_h,
                            dpr,
                            http_fn,
                            cookie_jar.clone(),
                            scriptlet_js,
                        ));
                    } else {
                        self.live_dom = None;
                        self.js_session = None;
                        if let Some(w) = self.js_worker.take() {
                            let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
                        }
                    }
                    let js_ms = t_js.elapsed().as_secs_f64() * 1000.0;
                    self.nav_trace.js_init_ms = js_ms;
                    self.nav_trace.total_ready_ms = trace_start.elapsed().as_secs_f64() * 1000.0;
                    if let Some(ref telem) = self.nav_telemetry {
                        let (net_issues, net_res) = {
                            if let Ok(mut g) = telem.lock() {
                                (std::mem::take(&mut g.0), g.1.clone())
                            } else {
                                (Vec::new(), Vec::new())
                            }
                        };
                        self.nav_trace.resources = net_res;
                        self.record_issues(&net_issues);
                    }
                    if trace_enabled {
                        eprintln!(
                            "[AERO_TRACE] url={} vp={}x{}@{}x fetch_html={:.1}ms fetch_css_preload={:.1}ms js_init={:.1}ms total_ready={:.1}ms",
                            effective_url,
                            vp_w,
                            vp_h,
                            dpr,
                            html_ms,
                            css_ms,
                            js_ms,
                            self.nav_trace.total_ready_ms
                        );
                    }
                    self.dom_version = self.dom_version.wrapping_add(1);
                    self.is_loading = false;
                    done_loading = true;
                    changed = true;
                }
                NavProgressEvent::Error {
                    request_id,
                    url,
                    err_msg,
                } if request_id == self.nav_request_id => {
                    self.title = Url::parse(&url)
                        .map(|u| format!("{} - Aero Browser", u.host))
                        .unwrap_or_else(|| "Unable to Connect - Aero".to_owned());
                    self.html_source = InternalPages::error_page(&url, &err_msg);
                    self.record_issues(&[aero_engine::diagnostics::BrowserIssue::new(
                        aero_engine::diagnostics::IssueSeverity::Error,
                        aero_engine::diagnostics::IssueCategory::NetworkError,
                        &url,
                        0,
                        err_msg,
                    )]);
                    self.live_dom = None;
                    self.js_session = None;
                    if let Some(w) = self.js_worker.take() {
                        let _ = w.cmd_tx.send(JsWorkerCmd::Shutdown);
                    }
                    self.dom_version = self.dom_version.wrapping_add(1);
                    self.is_loading = false;
                    done_loading = true;
                    changed = true;
                }
                _ => {}
            }
        }
        if done_loading {
            self.pending_nav = None;
        }
        changed
    }

    #[cfg(feature = "std")]
    pub fn fetch_live_web_session_with_viewport(
        url: &str,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
        progressive_js: bool,
    ) -> Result<(String, String, Vec<String>, Option<SharedJsSession>), String> {
        let trace_enabled = std::env::var("AERO_TRACE").as_deref() == Ok("1");
        let t_total = std::time::Instant::now();
        let t_html = std::time::Instant::now();
        let (effective_url, eff_host, final_url, raw_body) =
            Self::fetch_html_document(url, &cookie_jar, cookies_path.as_deref())?;
        let html_ms = t_html.elapsed().as_secs_f64() * 1000.0;
        let t_css = std::time::Instant::now();
        let body = Self::inject_cosmetic_and_css(&effective_url, &eff_host, &raw_body);
        let css_ms = t_css.elapsed().as_secs_f64() * 1000.0;

        let t_js = std::time::Instant::now();
        let scriptlet_js = Self::shields_v2_engine().scriptlet_js_for_host(&eff_host);
        let (live_title, js_logs, js_session) =
            if body.to_ascii_lowercase().contains("<script") || !scriptlet_js.is_empty() {
                let http_fn =
                    Self::build_tab_http_fn(eff_host, cookie_jar.clone(), cookies_path.clone());
                let mut s = aero_js_bridge::AeroJsBridge::new_deferred(
                    &effective_url,
                    &body,
                    viewport_w,
                    viewport_h,
                    dpr,
                    http_fn,
                    cookie_jar,
                );
                aero_engine::js::JsEngineBackend::set_viewport(&mut s, viewport_w, viewport_h, dpr);
                if !scriptlet_js.is_empty() {
                    let _ = aero_engine::js::JsEngineBackend::eval_script(&mut s, &scriptlet_js);
                }
                if progressive_js {
                    aero_engine::js::JsEngineBackend::step_scripts(&mut s, 8);
                    aero_engine::js::JsEngineBackend::tick(&mut s, 8);
                } else {
                    aero_engine::js::JsEngineBackend::tick(&mut s, 200);
                }
                let dom_title = aero_engine::js::JsEngineBackend::export_dom_tree(&s).title();
                let logs = s.console_output().to_vec();
                (dom_title, logs, Some(SharedJsSession::from_backend(Box::new(s))))
            } else {
                (None, Vec::new(), None)
            };
        let js_ms = t_js.elapsed().as_secs_f64() * 1000.0;
        if trace_enabled {
            let total_ms = t_total.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "[AERO_TRACE] url={} vp={}x{}@{}x fetch_html={:.1}ms fetch_css={:.1}ms js_init={:.1}ms total_to_first_paint={:.1}ms",
                effective_url, viewport_w, viewport_h, dpr, html_ms, css_ms, js_ms, total_ms
            );
        }

        let title = live_title
            .or_else(|| Self::extract_title_from_html(&body))
            .or_else(|| Self::extract_title_from_html(&raw_body))
            .unwrap_or_else(|| {
                Url::parse(&final_url)
                    .map(|u| u.host)
                    .unwrap_or_else(|| "Aero Web".to_owned())
            });
        Ok((title, body, js_logs, js_session))
    }

    #[cfg(feature = "std")]
    pub fn fetch_live_web(url: &str) -> Option<(String, String)> {
        Self::fetch_live_web_with_logs(url).map(|(title, body, _logs)| (title, body))
    }

    #[cfg(feature = "std")]
    fn extract_title_from_html(html: &str) -> Option<String> {
        let lower = html.to_lowercase();
        let start_tag = "<title>";
        let end_tag = "</title>";
        if let Some(start_idx) = lower.find(start_tag) {
            if let Some(end_idx) = lower[start_idx..].find(end_tag) {
                let raw_title = &html[start_idx + start_tag.len()..start_idx + end_idx];
                return Some(raw_title.trim().to_owned());
            }
        }
        None
    }

    pub fn is_live_web_url(url_str: &str) -> bool {
        let trimmed = url_str.trim();
        !trimmed.is_empty()
            && trimmed != "about:newtab"
            && trimmed != "about:blank"
            && !trimmed.starts_with("about:")
            && !trimmed.starts_with("brave://")
            && !trimmed.contains("google.com/search?q=")
            && !trimmed.contains("search.brave.com/search?q=")
            && !trimmed.contains("duckduckgo.com/?q=")
            && !trimmed.contains("bing.com/search?q=")
    }

    #[cfg(feature = "std")]
    fn load_page_with_session(
        url_str: &str,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
        viewport_w: usize,
        viewport_h: usize,
        dpr: f64,
    ) -> (String, String, Option<SharedJsSession>) {
        let trimmed = url_str.trim();
        if Self::is_live_web_url(trimmed) {
            match Self::fetch_live_web_session_with_viewport(
                trimmed,
                cookie_jar,
                cookies_path,
                viewport_w,
                viewport_h,
                dpr,
                true,
            ) {
                Ok((live_title, live_html, _logs, sess)) => (live_title, live_html, sess),
                Err(err_msg) => {
                    let title = if let Some(url) = Url::parse(trimmed) {
                        format!("{} - Aero Browser", url.host)
                    } else {
                        "Unable to Connect - Aero".to_owned()
                    };
                    (title, InternalPages::error_page(trimmed, &err_msg), None)
                }
            }
        } else {
            let (t, h) = Self::load_page(url_str, stats);
            (t, h, None)
        }
    }

    fn load_page(url_str: &str, stats: &ShieldStats) -> (String, String) {
        let trimmed = url_str.trim();

        if trimmed == "about:newtab" || trimmed.is_empty() || trimmed == "about:blank" {
            ("New Tab".to_owned(), InternalPages::new_tab(stats))
        } else if trimmed.starts_with("about:settings") || trimmed.starts_with("brave://settings") {
            let cat = if let Some(idx) = trimmed.find("category=") {
                &trimmed[idx + 9..]
            } else {
                "get-started"
            };
            (
                "Settings - Aero".to_owned(),
                InternalPages::settings_page(cat, stats),
            )
        } else if trimmed == "about:bookmarks" {
            (
                "Bookmarks - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Bookmarks Manager",
                    "Organize bookmarks and folders dynamically",
                    "<p>Loading live bookmarks...</p>",
                ),
            )
        } else if trimmed == "about:history" {
            (
                "History - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Browsing History",
                    "Live session history",
                    "<p>Loading live history...</p>",
                ),
            )
        } else if trimmed == "about:downloads" {
            (
                "Downloads - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Downloads",
                    "Active and completed downloads",
                    "<p>Loading downloads...</p>",
                ),
            )
        } else if trimmed == "about:passwords" {
            (
                "Passwords & Autofill - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Passwords and Autofill",
                    "Saved credentials & autofill profiles",
                    "<p>Loading vault...</p>",
                ),
            )
        } else if trimmed == "about:extensions" {
            (
                "Extensions - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Extensions",
                    "Installed browser extensions and scripts",
                    "<p>Loading extensions...</p>",
                ),
            )
        } else if trimmed == "about:wallet" {
            (
                "Aero Wallet".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Web3 Wallet",
                    "Local non-custodial multi-chain status",
                    "<p>Loading wallet...</p>",
                ),
            )
        } else if trimmed.starts_with("about:ai") {
            (
                "Leo AI - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Leo AI Assistant",
                    "Private AI answer & web summary",
                    "<p>Ask a question in the Omnibox or click a quick prompt.</p>",
                ),
            )
        } else if trimmed == "about:clear-data" {
            (
                "Delete Browsing Data - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Delete Browsing Data",
                    "Clear history, downloads, and cached data",
                    "<p>Loading...</p>",
                ),
            )
        } else if trimmed == "about:print" {
            (
                "Print Preview - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Print Preview",
                    "Printable snapshot & HTML export",
                    "<p>Preparing preview...</p>",
                ),
            )
        } else if trimmed == "about:apps" {
            (
                "Web Apps - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Installed Web Apps",
                    "Launch installed progressive web apps",
                    "<p>Loading apps...</p>",
                ),
            )
        } else if trimmed == "about:performance" {
            (
                "Performance - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Browser Performance",
                    "Real-time tab memory and playback diagnostics",
                    "<p>Loading metrics...</p>",
                ),
            )
        } else if trimmed == "about:task-manager" {
            (
                "Task Manager - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Task Manager",
                    "Live open tabs and background media tasks",
                    "<p>Loading tasks...</p>",
                ),
            )
        } else if trimmed == "about:sync" {
            (
                "Aero Sync".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Sync",
                    "Live local sync status across tabs & bookmarks",
                    "<p>Loading sync status...</p>",
                ),
            )
        } else if trimmed == "about:help" {
            (
                "Help & Shortcuts - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Browser Help",
                    "Keyboard shortcuts and runtime guide",
                    "<p>Loading help...</p>",
                ),
            )
        } else if trimmed == "about:shields" {
            (
                "Aero Shields".to_owned(),
                InternalPages::shields_page(stats),
            )
        } else if trimmed == "about:version" {
            (
                "About Aero".to_owned(),
                InternalPages::settings_page("about", stats),
            )
        } else if trimmed.contains("google.com/search?q=")
            || trimmed.contains("search.brave.com/search?q=")
            || trimmed.contains("duckduckgo.com/?q=")
            || trimmed.contains("bing.com/search?q=")
            || trimmed.starts_with("about:search?q=")
        {
            #[cfg(feature = "std")]
            {
                let engine_name = if trimmed.contains("google.com") {
                    "Google"
                } else if trimmed.contains("brave.com") {
                    "Brave Search"
                } else if trimmed.contains("duckduckgo.com") {
                    "DuckDuckGo"
                } else if trimmed.contains("bing.com") {
                    "Bing"
                } else {
                    "Aero Search"
                };
                let q = trimmed
                    .split("q=")
                    .nth(1)
                    .unwrap_or("")
                    .split('&')
                    .next()
                    .unwrap_or("")
                    .replace('+', " ");
                (
                    format!("{} - {} Search", q, engine_name),
                    Self::build_web_search_results_html(engine_name, &q),
                )
            }
            #[cfg(not(feature = "std"))]
            {
                ("Search".to_owned(), InternalPages::new_tab(stats))
            }
        } else {
            // Live network fetch via HTTP/HTTPS for all domains (GitHub, Wikipedia, Google, YouTube, etc.)
            #[cfg(feature = "std")]
            {
                match Self::fetch_live_web_with_cookies(trimmed, None) {
                    Ok((live_title, live_html, _logs)) => (live_title, live_html),
                    Err(err_msg) => {
                        let title = if let Some(url) = Url::parse(trimmed) {
                            format!("{} - Aero Browser", url.host)
                        } else {
                            "Unable to Connect - Aero".to_owned()
                        };
                        (title, InternalPages::error_page(trimmed, &err_msg))
                    }
                }
            }

            // Fallback for no_std builds
            #[cfg(not(feature = "std"))]
            {
                let title = if let Some(url) = Url::parse(trimmed) {
                    format!("{} - Aero Browser", url.host)
                } else {
                    "Unable to Connect - Aero".to_owned()
                };
                (
                    title,
                    InternalPages::error_page(
                        trimmed,
                        "Could not establish a connection to this server.",
                    ),
                )
            }
        }
    }
}

pub type HttpTextResponse = (u16, Vec<(String, String)>, String);

/// Manages multiple tabs in an Aero browser session.
#[derive(Debug, Clone)]
pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active_index: usize,
    next_id: usize,
}

impl TabManager {
    pub fn new(stats: &ShieldStats) -> Self {
        let initial_tab = Tab::new(1, "about:newtab", stats);
        TabManager {
            tabs: vec![initial_tab],
            active_index: 0,
            next_id: 2,
        }
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active_index]
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_index]
    }

    pub fn add_tab(&mut self, url: &str, stats: &ShieldStats) -> usize {
        let new_tab = Tab::new(self.next_id, url, stats);
        self.next_id += 1;
        self.tabs.push(new_tab);
        self.active_index = self.tabs.len() - 1;
        self.active_index
    }

    pub fn new_tab(&mut self, url: &str, stats: &ShieldStats) -> usize {
        self.add_tab(url, stats)
    }

    pub fn navigate_active(&mut self, url: &str, stats: &ShieldStats) {
        self.active_tab_mut().navigate(url, stats);
    }

    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() <= 1 {
            // Keep at least one tab open
            return;
        }
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active_index >= self.tabs.len() {
                self.active_index = self.tabs.len() - 1;
            }
        }
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_index = index;
        }
    }
}

impl Tab {
    /// Shared clean dark-mode shell HTML for dynamic `about:*` browser feature pages.
    pub fn build_aero_shell_page(title: &str, subtitle: &str, body_html: &str) -> String {
        format!(
            "<!DOCTYPE html><html><head><title>{}</title><style>\
             body {{ background-color: #0f172a; color: #f8fafc; font-family: sans-serif; margin: 0; padding: 28px 36px; }}\
             .hdr {{ border-bottom: 1px solid #334155; padding-bottom: 14px; margin-bottom: 20px; display: flex; justify-content: space-between; align-items: center; }}\
             .hdr-title {{ font-size: 22px; font-weight: bold; color: #ffffff; }}\
             .hdr-sub {{ font-size: 13px; color: #94a3b8; margin-top: 4px; }}\
             .card {{ background-color: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 14px 18px; margin-bottom: 12px; display: flex; justify-content: space-between; align-items: center; }}\
             .card-title {{ font-size: 14px; font-weight: bold; color: #f8fafc; }}\
             .card-meta {{ font-size: 12px; color: #94a3b8; margin-top: 3px; }}\
             .btn {{ display: inline-block; background-color: #3b82f6; color: #ffffff; border-radius: 8px; padding: 7px 14px; font-size: 12px; font-weight: bold; text-decoration: none; cursor: pointer; margin-left: 8px; }}\
             .btn-danger {{ background-color: #dc2626; }}\
             .btn-muted {{ background-color: #334155; }}\
             a {{ color: #38bdf8; text-decoration: none; }}\
             </style></head><body>\
             <div class=\"hdr\"><div><div class=\"hdr-title\">{}</div><div class=\"hdr-sub\">{}</div></div></div>\
             {}</body></html>",
            title, title, subtitle, body_html
        )
    }

    /// Builds a Chrome/Brave-style Web Search Results Page (SERP) with clickable links.
    #[cfg(feature = "std")]
    pub fn build_web_search_results_html(engine_name: &str, query: &str) -> String {
        let q = query.trim();
        let ql = q.to_lowercase();

        // Resolve top direct official website match (handles partial typos like "youtub", "githu")
        let mut results: Vec<(&str, String, String)> = Vec::new();
        let known_sites: &[(&[&str], &str, &str, &str)] = &[
            (
                &["youtub", "yt"],
                "YouTube",
                "https://www.youtube.com",
                "Watch, stream, and share videos on YouTube with Aero Shields ad-blocking.",
            ),
            (
                &["github", "githu"],
                "GitHub",
                "https://github.com",
                "Build and ship software on GitHub — repositories, code search, and actions.",
            ),
            (
                &["google", "googl"],
                "Google",
                "https://www.google.com",
                "Search the world's information, webpages, images, and videos.",
            ),
            (
                &["wikip", "wiki"],
                "Wikipedia",
                "https://en.wikipedia.org",
                "The free encyclopedia that anyone can edit.",
            ),
            (
                &["reddit", "reddi"],
                "Reddit",
                "https://www.reddit.com",
                "Dive into anything — communities, discussions, and news.",
            ),
            (
                &["duckduck", "ddg"],
                "DuckDuckGo",
                "https://duckduckgo.com",
                "Privacy-first web search without tracking.",
            ),
            (
                &["novaos", "nova"],
                "NovaOS",
                "https://novaos.org",
                "Pure-Rust operating system powered by Aero Browser.",
            ),
        ];
        for (keys, title, url, desc) in known_sites {
            if keys.iter().any(|k| ql.contains(k)) {
                results.push((*title, (*url).to_owned(), (*desc).to_owned()));
            }
        }
        if results.is_empty() && !ql.is_empty() && !ql.contains(' ') {
            let guess_url = format!("https://www.{}.com", ql);
            results.push((
                "Official Website",
                guess_url.clone(),
                format!("Open {} homepage directly in Aero Browser.", guess_url),
            ));
        }

        // Live DuckDuckGo Instant Answer API lookup (1.5s timeout)
        let api_url = format!(
            "https://api.duckduckgo.com/?q={}&format=json&no_html=1",
            q.replace(' ', "+")
        );
        if let Ok(resp) = Self::http2_client()
            .get(&api_url)
            .timeout(std::time::Duration::from_secs(2))
            .send()
        {
            if let Ok(body_str) = resp.text() {
                if let Some(aero_engine::json::JsonValue::Object(obj)) =
                    aero_engine::json::parse_json(&body_str)
                {
                    if let (
                        Some(aero_engine::json::JsonValue::String(abs_url)),
                        Some(aero_engine::json::JsonValue::String(abs_txt)),
                    ) = (obj.get("AbstractURL"), obj.get("AbstractText"))
                    {
                        if !abs_url.is_empty() && !abs_txt.is_empty() {
                            results.push((
                                "Encyclopedia / Summary",
                                abs_url.clone(),
                                abs_txt.clone(),
                            ));
                        }
                    }
                }
            }
        }

        // Additional helpful web links for the query
        results.push((
            "Wikipedia Search",
            format!(
                "https://en.wikipedia.org/wiki/Special:Search?search={}",
                q.replace(' ', "+")
            ),
            format!("Search Wikipedia articles for \"{}\".", q),
        ));
        results.push((
            "YouTube Video Search",
            format!(
                "https://www.youtube.com/results?search_query={}",
                q.replace(' ', "+")
            ),
            format!("Watch videos related to \"{}\" on YouTube.", q),
        ));

        let mut cards_html = String::new();
        for (title, url, desc) in &results {
            cards_html.push_str(&format!(
                "<div class=\"serp-card\">\
                    <div class=\"serp-url\">{}</div>\
                    <div class=\"serp-title\"><a href=\"{}\">{} — {}</a></div>\
                    <div class=\"serp-desc\">{}</div>\
                </div>\n",
                url, url, title, q, desc
            ));
        }

        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>{} - {}</title>
<style>
body {{ background-color: #0f172a; color: #f1f5f9; font-family: sans-serif; margin: 0; padding: 0; }}
.serp-header {{ background-color: #131722; border-bottom: 1px solid #334155; padding: 14px 32px; }}
.serp-brand {{ font-size: 18px; font-weight: bold; color: #ffffff; display: inline-block; margin-right: 18px; }}
.serp-query {{ display: inline-block; background-color: #1e293b; border: 1px solid #ff5500; border-radius: 18px; padding: 6px 18px; color: #f8fafc; font-size: 14px; width: 420px; }}
.serp-body {{ max-width: 760px; padding: 20px 32px; }}
.serp-card {{ background-color: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 14px 18px; margin-bottom: 14px; }}
.serp-url {{ font-size: 12px; color: #4ade80; margin-bottom: 4px; }}
.serp-title {{ font-size: 17px; font-weight: bold; margin-bottom: 6px; }}
.serp-title a {{ color: #38bdf8; text-decoration: none; }}
.serp-desc {{ font-size: 13px; color: #cbd5e1; line-height: 1.45; }}
</style>
</head>
<body>
<div class=\"serp-header\">
    <span class=\"serp-brand\">{}</span>
    <span class=\"serp-query\">{}</span>
</div>
<div class=\"serp-body\">
    {}
</div>
</body>
</html>",
            q, engine_name, engine_name, q, cards_html
        )
    }
}
