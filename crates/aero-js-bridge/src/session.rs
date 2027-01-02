//! Phase 2: Page Lifecycle, Script Scheduler & `JsTabSession`-Compatible API
//! for `AeroJsBridge` (`new_deferred`, `step_scripts`, `DOMContentLoaded`/`load`,
//! `dom_snapshot`, `document_title`, `take_pending_navigation`, `drain_issues`).

use std::collections::VecDeque;

use aero_engine::diagnostics::{BrowserIssue, IssueCategory, IssueSeverity, ScriptTimingEntry};
use aero_engine::dom::ArenaDom;
use aero_engine::js::SharedHttpFn;

use crate::AeroJsBridge;

#[derive(Clone, Debug)]
pub struct ScriptEntry {
    pub script_type: String,
    pub src: Option<String>,
    pub inline_code: String,
    pub is_defer: bool,
}

pub fn collect_scripts_from_arena(dom: &ArenaDom) -> Vec<ScriptEntry> {
    let mut out = Vec::new();
    for nid in dom.get_elements_by_tag_name("script") {
        let Some(el) = dom.element_data(nid) else {
            continue;
        };
        let script_type = el
            .get_attr("type")
            .unwrap_or("text/javascript")
            .to_ascii_lowercase();
        let src = el.get_attr("src").map(String::from);
        let is_defer = el.has_attr("defer") || script_type == "module";
        let inline_code = dom.text_content(nid);
        out.push(ScriptEntry {
            script_type,
            src,
            inline_code,
            is_defer,
        });
    }
    out
}

pub struct ScriptScheduler {
    pub page_url: String,
    pub http_fn: Option<SharedHttpFn>,
    pub pending_scripts: VecDeque<ScriptEntry>,
    pub import_map: std::collections::HashMap<String, String>,
    pub prefetched_scripts: std::collections::HashMap<String, Option<String>>,
    pub lifecycle_done: bool,
    pub issues: Vec<BrowserIssue>,
    pub script_timings: Vec<ScriptTimingEntry>,
    pub pending_navigation: Option<String>,
}

impl ScriptScheduler {
    pub fn new(page_url: &str, html_dom: &ArenaDom, http_fn: Option<SharedHttpFn>) -> Self {
        let mut immediate = Vec::new();
        let mut deferred = Vec::new();
        for s in collect_scripts_from_arena(html_dom) {
            if s.is_defer {
                deferred.push(s);
            } else {
                immediate.push(s);
            }
        }
        let mut queue = VecDeque::with_capacity(immediate.len() + deferred.len());
        queue.extend(immediate);
        queue.extend(deferred);
        Self {
            page_url: page_url.to_string(),
            http_fn,
            pending_scripts: queue,
            import_map: std::collections::HashMap::new(),
            prefetched_scripts: std::collections::HashMap::new(),
            lifecycle_done: false,
            issues: Vec::new(),
            script_timings: Vec::new(),
            pending_navigation: None,
        }
    }
}

impl AeroJsBridge {
    pub fn step_scripts(&mut self, max_steps: usize) -> usize {
        let mut ran = 0usize;
        while ran < max_steps {
            {
                let mut st = self.live_arena.borrow_mut();
                if !st.pending_dynamic_scripts.is_empty() {
                    for (script_type, src, inline_code) in st.pending_dynamic_scripts.drain(..) {
                        self.scheduler.pending_scripts.push_back(ScriptEntry {
                            script_type,
                            src,
                            inline_code,
                            is_defer: false,
                        });
                    }
                }
            }
            let Some(entry) = self.scheduler.pending_scripts.pop_front() else {
                break;
            };
            ran += 1;
            if entry.script_type == "importmap" {
                if let Some(imp_pos) = entry.inline_code.find("\"imports\"")
                    && let Some(brace_start) = entry.inline_code[imp_pos..].find('{')
                {
                    let body = &entry.inline_code[imp_pos + brace_start + 1..];
                    let end = body.find('}').unwrap_or(body.len());
                    for pair in body[..end].split(',') {
                        if let Some((k_raw, v_raw)) = pair.split_once(':') {
                            let k = k_raw.trim().trim_matches('"');
                            let target = v_raw.trim().trim_matches('"');
                            if !k.is_empty() && !target.is_empty() {
                                let resolved = aero_engine::net::Url::parse(&self.scheduler.page_url)
                                    .and_then(|b| b.resolve(target))
                                    .map(|u| u.raw)
                                    .unwrap_or_else(|| target.to_string());
                                self.scheduler.import_map.insert(k.to_string(), resolved);
                            }
                        }
                    }
                }
                continue;
            }
            let st_lower = entry.script_type.trim().to_ascii_lowercase();
            let is_js_type = st_lower.is_empty()
                || st_lower == "module"
                || matches!(
                    st_lower.split(';').next().unwrap_or("").trim(),
                    "text/javascript"
                        | "application/javascript"
                        | "application/ecmascript"
                        | "text/ecmascript"
                        | "application/x-javascript"
                        | "text/jscript"
                        | "text/livescript"
                        | "text/x-javascript"
                        | "text/x-ecmascript"
                        | "application/x-ecmascript"
                );
            if !is_js_type {
                continue;
            }
            let resolved_src: Option<String> = entry.src.as_deref().map(|raw| {
                if let Some(base) = aero_engine::net::Url::parse(&self.scheduler.page_url) {
                    base.resolve(raw).map(|u| u.raw).unwrap_or_else(|| raw.to_string())
                } else {
                    raw.to_string()
                }
            });
            let code = if let Some(ref src_url) = resolved_src {
                if let Some(decoded) = decode_data_url(src_url) {
                    decoded
                } else if let Some(cached) = self.scheduler.prefetched_scripts.remove(src_url) {
                    match cached {
                        Some(body) => body,
                        None => {
                            self.scheduler.issues.push(BrowserIssue {
                                severity: IssueSeverity::Warning,
                                category: IssueCategory::NetworkError,
                                message: format!("Failed to load script: {src_url}"),
                                url: src_url.clone(),
                                line: 0,
                            });
                            continue;
                        }
                    }
                } else if let Some(ref http) = self.scheduler.http_fn {
                    let mut to_fetch = vec![src_url.clone()];
                    let base_parsed = aero_engine::net::Url::parse(&self.scheduler.page_url);
                    for pe in &self.scheduler.pending_scripts {
                        if to_fetch.len() >= 16 {
                            break;
                        }
                        if let Some(ref raw_s) = pe.src {
                            let res_s = base_parsed
                                .as_ref()
                                .and_then(|b| b.resolve(raw_s))
                                .map(|u| u.raw)
                                .unwrap_or_else(|| raw_s.clone());
                            if !res_s.starts_with("data:")
                                && !self.scheduler.prefetched_scripts.contains_key(&res_s)
                                && !to_fetch.contains(&res_s)
                            {
                                to_fetch.push(res_s);
                            }
                        }
                    }
                    if to_fetch.len() > 1 {
                        let results: Vec<(String, Option<String>)> = std::thread::scope(|scope| {
                            let handles: Vec<_> = to_fetch
                                .iter()
                                .map(|u| {
                                    let http_c = http.clone();
                                    let u_c = u.clone();
                                    scope.spawn(move || {
                                        let body = match http_c("GET", &u_c, None, &[]) {
                                            Some(resp) if resp.status < 400 => {
                                                Some(String::from_utf8_lossy(&resp.body).into_owned())
                                            }
                                            _ => None,
                                        };
                                        (u_c, body)
                                    })
                                })
                                .collect();
                            handles.into_iter().filter_map(|h| h.join().ok()).collect()
                        });
                        for (u, body) in results {
                            self.scheduler.prefetched_scripts.insert(u, body);
                        }
                        match self.scheduler.prefetched_scripts.remove(src_url).flatten() {
                            Some(body) => body,
                            None => {
                                self.scheduler.issues.push(BrowserIssue {
                                    severity: IssueSeverity::Warning,
                                    category: IssueCategory::NetworkError,
                                    message: format!("Failed to load script: {src_url}"),
                                    url: src_url.clone(),
                                    line: 0,
                                });
                                continue;
                            }
                        }
                    } else {
                        match http("GET", src_url, None, &[]) {
                            Some(resp) if resp.status < 400 => {
                                String::from_utf8_lossy(&resp.body).into_owned()
                            }
                            _ => {
                                self.scheduler.issues.push(BrowserIssue {
                                    severity: IssueSeverity::Warning,
                                    category: IssueCategory::NetworkError,
                                    message: format!("Failed to load script: {src_url}"),
                                    url: src_url.clone(),
                                    line: 0,
                                });
                                continue;
                            }
                        }
                    }
                } else {
                    continue;
                }
            } else {
                entry.inline_code
            };

            if code.trim().is_empty() {
                continue;
            }

            if let Some(ref src_u) = resolved_src {
                *self.module_base.borrow_mut() = src_u.clone();
            }
            let cur_src_js = resolved_src
                .as_deref()
                .unwrap_or("")
                .replace('\\', "\\\\")
                .replace('\'', "\\'");
            let _ = self.runtime.eval_formatted(&format!(
                "globalThis.__aero_import_meta_url = '{}'; if (typeof document !== 'undefined') {{ var __cs = (typeof __aeroScriptsBySrc !== 'undefined' && __aeroScriptsBySrc.get('{}')) || document.querySelector(\"script[src='{}']\"); if (__cs) {{ try {{ Object.defineProperty(__cs, 'src', {{ value: '{}', writable: true, configurable: true }}); }} catch(_e) {{ __cs.src = '{}'; }} document.currentScript = __cs; }} else {{ var __fb = document.createElement('script'); if ('{}') __fb.setAttribute('src', '{}'); __fb.async = false; __fb.defer = {}; document.currentScript = __fb; }} }}",
                if cur_src_js.is_empty() { self.scheduler.page_url.replace('\'', "\\'") } else { cur_src_js.clone() },
                cur_src_js, cur_src_js, cur_src_js, cur_src_js, cur_src_js, cur_src_js, entry.is_defer
            ));

            let is_module = entry.script_type == "module";
            let t_script = std::time::Instant::now();
            let res = if is_module {
                let spec = normalize_esm_url(
                    &resolved_src
                        .clone()
                        .unwrap_or_else(|| format!("{}#inline-{ran}", self.scheduler.page_url)),
                );
                for (alias, target) in &self.scheduler.import_map {
                    let resolved_target = normalize_esm_url(
                        &aero_engine::net::Url::parse(&self.scheduler.page_url)
                            .and_then(|u| u.resolve(target))
                            .map(|u| u.raw)
                            .unwrap_or_else(|| target.clone()),
                    );
                    self.runtime.register_module_alias(alias, &resolved_target);
                    if let Some(ref http) = self.scheduler.http_fn
                        && let Some(resp) = http("GET", &resolved_target, None, &[])
                        && resp.status < 400
                    {
                        let mod_src = String::from_utf8_lossy(&resp.body);
                        self.runtime.register_module(&resolved_target, &mod_src);
                    }
                }
                self.runtime.register_module(&spec, &code);
                let mut visited = std::collections::HashSet::new();
                visited.insert(spec.clone());
                if let Some(ref http) = self.scheduler.http_fn {
                    let http_dyn = http.clone();
                    let mod_base = self.module_base.clone();
                    self.runtime.set_module_fetcher(Box::new(move |target| {
                        let resolved = if target.contains("://") || target.starts_with("data:") {
                            target.to_owned()
                        } else if target.starts_with("./") || target.starts_with("../") || target.starts_with('/') {
                            let base_str = mod_base.borrow().clone();
                            aero_engine::net::Url::parse(&base_str)
                                .and_then(|u| u.resolve(target))
                                .map(|u| u.raw)
                                .unwrap_or_else(|| target.to_owned())
                        } else {
                            return None;
                        };
                        let norm = normalize_esm_url(&resolved);
                        if let Some(resp) = http_dyn("GET", &norm, None, &[])
                            && resp.status < 400
                        {
                            return Some((norm, String::from_utf8_lossy(&resp.body).into_owned()));
                        }
                        None
                    }));
                    preload_esm_deps(&mut self.runtime, http, &spec, &code, &mut visited, 0);
                }
                self.runtime.eval_module(&spec).map(|_| String::new())
            } else {
                if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                    eprintln!("[DEBUG_TRACE] eval_script ran={ran} len={} src={:?}", code.len(), resolved_src);
                }
                let r = if code.len() >= 16_384 {
                    let cache_dir = self.storage.borrow().bytecode_cache_dir();
                    let url_key = match resolved_src.as_deref() {
                        Some(u) if !u.starts_with("blob:") && !u.starts_with("data:") => u,
                        _ => "",
                    };
                    self.runtime
                        .eval_cached_disk(&cache_dir, url_key, &code)
                        .map(|(v, _hit)| self.runtime.format(v))
                } else {
                    self.runtime.eval_formatted(&code)
                };
                if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                    eprintln!("[DEBUG_TRACE] eval_script_done ran={ran} ok={} err={:?}", r.is_ok(), r.as_ref().err());
                }
                r
            };
            self.scheduler.script_timings.push(ScriptTimingEntry {
                url: resolved_src
                    .clone()
                    .unwrap_or_else(|| self.scheduler.page_url.clone()),
                kind: if is_module {
                    "module".to_owned()
                } else if resolved_src.is_some() {
                    "external".to_owned()
                } else {
                    "inline".to_owned()
                },
                bytes: code.len(),
                exec_ms: t_script.elapsed().as_secs_f64() * 1000.0,
                ok: res.is_ok(),
                error: res.as_ref().err().cloned(),
            });
            let _ = self
                .runtime
                .eval_formatted(&format!(
                    "if (typeof document !== 'undefined') {{ var __doneCs = document.currentScript; document.currentScript = null; if (__doneCs && {}) {{ __doneCs.readyState = 'complete'; var __ev = new Event('load'); if (typeof __doneCs.onload === 'function') try {{ __doneCs.onload(__ev); }} catch(_e) {{}} if (typeof __doneCs.onreadystatechange === 'function') try {{ __doneCs.onreadystatechange(new Event('readystatechange')); }} catch(_e) {{}} if (typeof __doneCs.dispatchEvent === 'function') try {{ __doneCs.dispatchEvent(__ev); }} catch(_e) {{}} }} }}",
                    if res.is_ok() { "true" } else { "false" }
                ));

            if let Err(err) = res {
                if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                    eprintln!("[DEBUG_TRACE] script_err src={:?} err={:?}", resolved_src, err);
                }
                let err_url = resolved_src.unwrap_or_else(|| self.scheduler.page_url.clone());
                let err_line = err
                    .split(|c: char| c == ':' || c == '(')
                    .filter_map(|tok| tok.trim().parse::<u32>().ok())
                    .find(|&n| n > 0)
                    .unwrap_or(1);
                let msg = if err.contains(&err_url) {
                    err
                } else {
                    format!("{err_url}:{err_line}: {err}")
                };
                self.scheduler.issues.push(BrowserIssue {
                    severity: IssueSeverity::Error,
                    category: IssueCategory::JsException,
                    message: msg,
                    url: err_url,
                    line: err_line,
                });
            }
            self.runtime.run_microtasks();
            for rej in self.runtime.drain_unhandled_rejections() {
                let err_url = self.scheduler.page_url.clone();
                self.scheduler.issues.push(BrowserIssue {
                    severity: IssueSeverity::Error,
                    category: IssueCategory::JsException,
                    message: format!("{err_url}:1: UnhandledPromiseRejection: {rej}"),
                    url: err_url,
                    line: 1,
                });
            }
        }

        if self.scheduler.pending_scripts.is_empty() && !self.scheduler.lifecycle_done {
            self.scheduler.lifecycle_done = true;
            let _ = self.runtime.eval(
                "document.readyState = 'interactive';
                 if (typeof document.dispatchEvent === 'function') {
                     document.dispatchEvent(new Event('readystatechange'));
                     document.dispatchEvent(new Event('DOMContentLoaded'));
                 }
                 document.readyState = 'complete';
                 if (typeof document.dispatchEvent === 'function') {
                     document.dispatchEvent(new Event('readystatechange'));
                 }
                 if (typeof window.dispatchEvent === 'function') {
                     window.dispatchEvent(new Event('load'));
                 }",
            );
            self.runtime.run_microtasks();
            for rej in self.runtime.drain_unhandled_rejections() {
                let err_url = self.scheduler.page_url.clone();
                self.scheduler.issues.push(BrowserIssue {
                    severity: IssueSeverity::Error,
                    category: IssueCategory::JsException,
                    message: format!("{err_url}:1: UnhandledPromiseRejection: {rej}"),
                    url: err_url,
                    line: 1,
                });
            }
        }

        ran
    }

    /// Run pending scripts cooperatively within `budget_ms` (always executing at
    /// least one pending script if any exist, and never discarding remaining scripts).
    pub fn step_scripts_sliced(&mut self, budget_ms: u64) -> usize {
        let t0 = std::time::Instant::now();
        let mut ran = 0usize;
        loop {
            let n = self.step_scripts(1);
            if n == 0 {
                break;
            }
            ran += n;
            if t0.elapsed().as_millis() as u64 >= budget_ms {
                break;
            }
        }
        ran
    }

    pub fn pending_script_count(&self) -> usize {
        self.scheduler.pending_scripts.len()
            + self.live_arena.borrow().pending_dynamic_scripts.len()
    }

    pub fn has_pending_scripts(&self) -> bool {
        !self.scheduler.pending_scripts.is_empty()
            || !self.live_arena.borrow().pending_dynamic_scripts.is_empty()
    }

    pub fn drain_script_timings(&mut self) -> Vec<ScriptTimingEntry> {
        std::mem::take(&mut self.scheduler.script_timings)
    }

    pub fn take_dom_dirty(&mut self) -> bool {
        let mut st = self.live_arena.borrow_mut();
        let d = st.dirty;
        st.dirty = false;
        d
    }

    pub fn dom_snapshot(&self) -> ArenaDom {
        self.live_arena.borrow().dom.clone()
    }

    pub fn document_title(&self) -> Option<String> {
        dom_title(&self.live_arena.borrow().dom)
    }

    pub fn document_favicon(&self) -> Option<String> {
        dom_favicon(&self.live_arena.borrow().dom, &self.scheduler.page_url)
    }

    pub fn take_spa_nav_events(&mut self) -> Vec<(String, String, String)> {
        runtime_take_spa_nav_events(&mut self.runtime)
    }

    pub fn traverse_spa_history(&mut self, delta: i32, target_url: &str) -> bool {
        runtime_traverse_spa_history(&mut self.runtime, delta, target_url)
    }

    pub fn take_pending_navigation(&mut self) -> Option<String> {
        self.take_pending_navigation_with_initiator()
            .map(|(url, _initiator)| url)
    }

    pub fn take_pending_navigation_with_initiator(&mut self) -> Option<(String, String)> {
        if let Some(nav) = self.scheduler.pending_navigation.take() {
            eprintln!("[NAV] initiator=scheduler from={} to={}", self.scheduler.page_url, nav);
            return Some((nav, "scheduler".to_owned()));
        }
        if let Ok(v) = self.runtime.eval(
            "(() => {
                let n = globalThis.__aeroPendingNav || '';
                let init = globalThis.__aeroNavInitiator || 'js';
                globalThis.__aeroPendingNav = '';
                globalThis.__aeroNavInitiator = '';
                if (!n && typeof document !== 'undefined' && document.head && document.head.querySelectorAll) {
                    let metas = document.head.querySelectorAll('meta');
                    for (let i = 0; i < metas.length; i++) {
                        let m = metas[i];
                        let inInert = false;
                        let p = m.parentNode;
                        while (p) {
                            let tn = (p.tagName || '').toUpperCase();
                            if (tn === 'NOSCRIPT' || tn === 'TEMPLATE') { inInert = true; break; }
                            p = p.parentNode;
                        }
                        if (inInert) continue;
                        let eq = (m.getAttribute && m.getAttribute('http-equiv')) || '';
                        if (eq.toLowerCase() !== 'refresh') continue;
                        let c = m.getAttribute('content') || '';
                        let idx = c.toLowerCase().indexOf('url=');
                        if (idx >= 0) {
                            let target = c.slice(idx + 4).trim().replace(/^['\"]|['\"]$/g, '');
                            if (target && !m.__aeroRefreshed) {
                                m.__aeroRefreshed = true;
                                init = 'meta-refresh';
                                try { n = new URL(target, (typeof location !== 'undefined' && location.href) || 'about:blank').href; } catch (_) { n = target; }
                                break;
                            }
                        }
                    }
                }
                return n ? (init + '\\n' + n) : '';
            })()",
        ) {
            if let Some(s) = v.as_string() {
                let rs = s.to_rust_string();
                if let Some((init, url)) = rs.split_once('\n')
                    && !url.is_empty()
                {
                    eprintln!("[NAV] initiator={init} from={} to={url}", self.scheduler.page_url);
                    return Some((url.to_owned(), init.to_owned()));
                }
            }
        }
        None
    }

    pub fn drain_issues(&mut self) -> Vec<BrowserIssue> {
        core::mem::take(&mut self.scheduler.issues)
    }

    pub fn drain_console_logs(&self) -> Vec<String> {
        self.runtime.console_output().to_vec()
    }

    pub fn dump_native_prof(&self) -> (u64, u64, Vec<(String, u64, u64)>) {
        self.runtime.dump_native_prof()
    }

    pub fn eval(&mut self, code: &str) -> Result<String, String> {
        let out = self.runtime.eval_formatted(code)?;
        self.runtime.run_microtasks();
        Ok(out)
    }

    pub fn dom_mutations(&self) -> usize {
        self.live_arena.borrow().mutations
    }

    pub fn issues(&self) -> Vec<BrowserIssue> {
        self.scheduler.issues.clone()
    }

    pub fn export_dom_tree(&self) -> ArenaDom {
        self.live_arena.borrow().dom.clone()
    }
}

/// Pure-Rust `AeroJS` replacement for `aero_engine::js::hydrate_html_with_js`.
fn extract_esm_specifiers(src: &str) -> Vec<String> {
    let mut specs = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let is_from = bytes[i..].starts_with(b"from")
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && bytes.get(i + 4).is_some_and(|b| b.is_ascii_whitespace() || *b == b'"' || *b == b'\'');
        let is_import = !is_from
            && bytes[i..].starts_with(b"import")
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && bytes.get(i + 6).is_some_and(|b| b.is_ascii_whitespace() || *b == b'"' || *b == b'\'');
        if is_from || is_import {
            let mut j = i + if is_from { 4 } else { 6 };
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let quote = bytes[j];
                let start = j + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != quote && bytes[end] != b'\n' {
                    end += 1;
                }
                if end < bytes.len() && bytes[end] == quote {
                    if let Ok(s) = std::str::from_utf8(&bytes[start..end]) {
                        if s.starts_with("./") || s.starts_with("../") || s.starts_with('/') || s.starts_with("http://") || s.starts_with("https://") {
                            specs.push(s.to_owned());
                        }
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    specs
}

fn normalize_esm_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://") {
        if let Some(slash) = rest.find('/') {
            let host = &rest[..slash];
            if let Some(h) = host.strip_suffix(":443") {
                return format!("https://{h}{}", &rest[slash..]);
            }
        }
    } else if let Some(rest) = url.strip_prefix("http://") {
        if let Some(slash) = rest.find('/') {
            let host = &rest[..slash];
            if let Some(h) = host.strip_suffix(":80") {
                return format!("http://{h}{}", &rest[slash..]);
            }
        }
    }
    url.to_owned()
}

pub(crate) fn decode_data_url_pub(url: &str) -> Option<String> {
    decode_data_url(url)
}

fn preload_esm_deps(
    runtime: &mut aero_js_api::Runtime,
    http: &SharedHttpFn,
    base_url: &str,
    code: &str,
    visited: &mut std::collections::HashSet<String>,
    depth: usize,
) {
    let mut frontier: Vec<(String, String)> = vec![(base_url.to_string(), code.to_string())];
    for _lvl in depth..12 {
        if frontier.is_empty() || visited.len() >= 256 {
            break;
        }
        let mut to_fetch: Vec<String> = Vec::new();
        let mut next_frontier: Vec<(String, String)> = Vec::new();
        for (b_url, src) in frontier {
            let parsed_base = aero_engine::net::Url::parse(&b_url);
            for raw_spec in extract_esm_specifiers(&src) {
                if visited.len() >= 256 {
                    break;
                }
                let resolved_raw = parsed_base
                    .as_ref()
                    .and_then(|u| u.resolve(&raw_spec))
                    .map(|u| u.raw)
                    .unwrap_or_else(|| raw_spec.clone());
                let resolved = normalize_esm_url(&resolved_raw);
                if !visited.insert(resolved.clone()) {
                    continue;
                }
                if let Some(mod_src) = decode_data_url(&resolved) {
                    runtime.register_module(&resolved, &mod_src);
                    next_frontier.push((resolved, mod_src));
                } else {
                    to_fetch.push(resolved);
                }
            }
        }
        for chunk in to_fetch.chunks(8) {
            let fetched: Vec<(String, Option<String>)> = std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|u| {
                        let http_c = http.clone();
                        let u_c = u.clone();
                        scope.spawn(move || {
                            let body = match http_c("GET", &u_c, None, &[]) {
                                Some(resp) if resp.status < 400 => {
                                    Some(String::from_utf8_lossy(&resp.body).into_owned())
                                }
                                _ => None,
                            };
                            (u_c, body)
                        })
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (u, body_opt) in fetched {
                if let Some(mod_src) = body_opt {
                    runtime.register_module(&u, &mod_src);
                    next_frontier.push((u, mod_src));
                }
            }
        }
        frontier = next_frontier;
    }
}

pub fn hydrate_html_with_js(page_url: &str, html: &str, http_fn: SharedHttpFn) -> ArenaDom {
    let mut bridge = AeroJsBridge::new_deferred(page_url, html, 1280, 720, 1.0, http_fn, None);
    let _ = bridge.step_scripts(512);
    bridge.export_dom_tree()
}

/// Pure-Rust `AeroJS` replacement for `aero_engine::js::eval_test262_case`.
pub fn eval_test262_case(source: &str) -> Result<String, String> {
    let mut rt = aero_js_api::Runtime::new();
    let out = rt.eval_formatted(source)?;
    rt.run_microtasks();
    Ok(out)
}

fn decode_data_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let is_base64 = meta
        .split(';')
        .any(|p| p.trim().eq_ignore_ascii_case("base64"));
    if is_base64 {
        let mut bytes = Vec::with_capacity(payload.len() * 3 / 4);
        let mut buf: u32 = 0;
        let mut bits: u8 = 0;
        for b in payload.bytes() {
            let val = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => break,
                b' ' | b'\t' | b'\r' | b'\n' => continue,
                b'%' => continue,
                _ => continue,
            };
            buf = (buf << 6) | (val as u32);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                bytes.push((buf >> bits) as u8);
            }
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        let mut bytes = Vec::with_capacity(payload.len());
        let raw = payload.as_bytes();
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'%'
                && i + 2 < raw.len()
                && let (Some(hi), Some(lo)) = (hex_val(raw[i + 1]), hex_val(raw[i + 2]))
            {
                bytes.push((hi << 4) | lo);
                i += 3;
                continue;
            }
            bytes.push(raw[i]);
            i += 1;
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn dom_title(dom: &ArenaDom) -> Option<String> {
    dom.get_elements_by_tag_name("title")
        .first()
        .map(|&id| dom.text_content(id))
        .filter(|t| !t.trim().is_empty())
}

pub(crate) fn dom_favicon(dom: &ArenaDom, base: &str) -> Option<String> {
    for id in dom.get_elements_by_tag_name("link") {
        let Some(el) = dom.get(id).and_then(|n| n.element_data()) else {
            continue;
        };
        let rel = el.get_attr("rel").unwrap_or("").to_ascii_lowercase();
        if rel.split_whitespace().any(|r| r == "icon" || r == "shortcut") {
            if let Some(href) = el.get_attr("href").map(str::trim).filter(|s| !s.is_empty()) {
                if let Some(base_url) = aero_engine::net::Url::parse(base) {
                    if let Some(resolved) = base_url.resolve(href) {
                        return Some(resolved.raw);
                    }
                }
                return Some(href.to_owned());
            }
        }
    }
    None
}

pub(crate) fn runtime_take_spa_nav_events(rt: &mut aero_js_api::Runtime) -> Vec<(String, String, String)> {
    let Ok(v) = rt.eval(
        "(() => {
            let evs = globalThis.__aeroSpaEvents;
            if (!Array.isArray(evs) || evs.length === 0) return '';
            globalThis.__aeroSpaEvents = [];
            return evs.map(e => (e.kind || 'push') + '\\t' + (e.url || '') + '\\t' + (e.title || '')).join('\\n');
        })()",
    ) else {
        return Vec::new();
    };
    let Some(s) = v.as_string() else {
        return Vec::new();
    };
    s.to_rust_string()
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let kind = parts.next()?.to_owned();
            let url = parts.next()?.to_owned();
            let title = parts.next().unwrap_or("").to_owned();
            (!url.is_empty()).then_some((kind, url, title))
        })
        .collect()
}

pub(crate) fn runtime_traverse_spa_history(rt: &mut aero_js_api::Runtime, delta: i32, target_url: &str) -> bool {
    let url_json = format!("{:?}", target_url);
    let script = format!(
        "(() => {{
            if (typeof history !== 'undefined' && typeof history.__traverseTo === 'function') {{
                let nextIdx = history.__idx + ({delta});
                if (nextIdx >= 0 && nextIdx < history.__entries.length) {{
                    return history.__traverseTo(nextIdx, false) ? '1' : '0';
                }}
                let target = {url_json};
                let idx = history.__entries.findIndex(e => e && e.href === target);
                if (idx >= 0) {{
                    return history.__traverseTo(idx, false) ? '1' : '0';
                }}
                if (typeof history.__applyUrl === 'function') {{
                    history.__applyUrl(target);
                    if (typeof globalThis.dispatchEvent === 'function' && typeof CustomEvent === 'function') {{
                        let ev = new CustomEvent('popstate', {{ detail: null }});
                        ev.state = null;
                        globalThis.dispatchEvent(ev);
                    }}
                    return '1';
                }}
            }}
            return '0';
        }})()"
    );
    matches!(rt.eval(&script), Ok(v) if v.as_string().is_some_and(|s| s.to_rust_string() == "1"))
}
