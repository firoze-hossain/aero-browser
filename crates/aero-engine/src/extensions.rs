//! # Aero WebExtensions Engine (Manifest V2 / V3)
//!
//! Pure-Rust, `no_std + alloc` browser extension runtime providing:
//! - `manifest.json` parser (Manifest V2 & V3)
//! - Chrome/Firefox URL match pattern evaluator (`<all_urls>`, `*://*.example.com/*`)
//! - Content script & CSS injection at `document_start`, `document_end`, and `document_idle`
//! - Isolated `chrome` / `browser` WebExtension APIs (`chrome.storage.local`, `chrome.runtime`)
//! - `webRequest` network interception hooks (`Allow`, `Block`, `Redirect`)

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    collections::BTreeMap,
    format,
    rc::Rc,
    string::String,
    vec,
    vec::Vec,
};
#[cfg(feature = "std")]
use std::{collections::BTreeMap, rc::Rc};

use core::cell::RefCell;

use crate::dom::Node;
use crate::js::vm::{parse_json_str, JsObject, JsRuntime, JsValue};
use crate::net::Url;

/// Timing for content script injection per WebExtensions spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAt {
    DocumentStart,
    DocumentEnd,
    DocumentIdle,
}

/// A content script rule declared in `manifest.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentScriptRule {
    pub matches: Vec<String>,
    pub js: Vec<String>,
    pub css: Vec<String>,
    pub run_at: RunAt,
}

/// Parsed `manifest.json` for a browser extension.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionManifest {
    pub id: String,
    pub manifest_version: u8,
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
    pub content_scripts: Vec<ContentScriptRule>,
    pub background_script: Option<String>,
}

impl ExtensionManifest {
    /// Parses a `manifest.json` string using AeroJS's pure-Rust JSON parser.
    pub fn parse(id: &str, json_src: &str) -> Option<Self> {
        let val = parse_json_str(json_src)?;
        let obj = match val {
            JsValue::Object(o) => o,
            _ => return None,
        };
        let b = obj.borrow();
        let get_str = |k: &str| -> Option<String> {
            match b.props.get(k) {
                Some(JsValue::String(s)) => Some(s.clone()),
                _ => None,
            }
        };
        let get_str_vec = |k: &str| -> Vec<String> {
            match b.props.get(k) {
                Some(JsValue::Array(arr)) => arr
                    .borrow()
                    .iter()
                    .filter_map(|v| match v {
                        JsValue::String(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };

        let manifest_version = match b.props.get("manifest_version") {
            Some(JsValue::Number(n)) => *n as u8,
            _ => 3,
        };
        let name = get_str("name").unwrap_or_else(|| id.to_owned());
        let version = get_str("version").unwrap_or_else(|| "1.0.0".to_owned());
        let description = get_str("description").unwrap_or_default();
        let permissions = get_str_vec("permissions");
        let host_permissions = get_str_vec("host_permissions");

        let mut content_scripts = Vec::new();
        if let Some(JsValue::Array(cs_arr)) = b.props.get("content_scripts") {
            for item in cs_arr.borrow().iter() {
                if let JsValue::Object(cs_obj) = item {
                    let cb = cs_obj.borrow();
                    let read_list = |key: &str| -> Vec<String> {
                        match cb.props.get(key) {
                            Some(JsValue::Array(a)) => a
                                .borrow()
                                .iter()
                                .filter_map(|v| match v {
                                    JsValue::String(s) => Some(s.clone()),
                                    _ => None,
                                })
                                .collect(),
                            _ => Vec::new(),
                        }
                    };
                    let run_at = match cb.props.get("run_at") {
                        Some(JsValue::String(s)) if s == "document_start" => RunAt::DocumentStart,
                        Some(JsValue::String(s)) if s == "document_end" => RunAt::DocumentEnd,
                        _ => RunAt::DocumentIdle,
                    };
                    content_scripts.push(ContentScriptRule {
                        matches: read_list("matches"),
                        js: read_list("js"),
                        css: read_list("css"),
                        run_at,
                    });
                }
            }
        }

        let background_script = match b.props.get("background") {
            Some(JsValue::Object(bg)) => match bg.borrow().props.get("service_worker") {
                Some(JsValue::String(s)) => Some(s.clone()),
                _ => None,
            },
            _ => None,
        };

        Some(ExtensionManifest {
            id: id.to_owned(),
            manifest_version,
            name,
            version,
            description,
            permissions,
            host_permissions,
            content_scripts,
            background_script,
        })
    }
}

/// Evaluates a WebExtension match pattern (e.g. `*://*.youtube.com/*`, `<all_urls>`) against `url`.
pub fn url_matches_pattern(pattern: &str, url: &Url) -> bool {
    let p = pattern.trim();
    if p == "<all_urls>" {
        return matches!(url.scheme.as_str(), "http" | "https" | "file");
    }
    let (scheme_pat, rest) = match p.split_once("://") {
        Some(parts) => parts,
        None => return false,
    };
    if scheme_pat != "*" && scheme_pat != url.scheme {
        return false;
    }
    let (host_pat, path_pat) = match rest.split_once('/') {
        Some((h, pa)) => (h, pa),
        None => (rest, "*"),
    };
    let host_ok = if host_pat == "*" {
        true
    } else if let Some(sub) = host_pat.strip_prefix("*.") {
        url.host == sub || url.host.ends_with(&format!(".{}", sub))
    } else {
        url.host == host_pat
    };
    if !host_ok {
        return false;
    }
    if path_pat == "*" || path_pat.is_empty() {
        return true;
    }
    let url_path = url.path.trim_start_matches('/');
    glob_match(path_pat, url_path)
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Network decision from an extension `webRequest` hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionNetAction {
    Allow,
    Block { extension_id: String },
    Redirect { to_url: String },
}

/// An installed browser extension with its manifest, virtual file bundle, and isolated storage.
#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub manifest: ExtensionManifest,
    pub enabled: bool,
    /// Virtual files bundled inside the extension (e.g. `"content.js" -> "..."`, `"style.css" -> "..."`).
    pub files: BTreeMap<String, String>,
    /// Isolated `chrome.storage.local` key-value store.
    pub storage: BTreeMap<String, String>,
    /// URL substrings to block if the extension has `webRequest` permission.
    pub blocked_url_patterns: Vec<String>,
}

impl InstalledExtension {
    pub fn new(manifest: ExtensionManifest) -> Self {
        InstalledExtension {
            manifest,
            enabled: true,
            files: BTreeMap::new(),
            storage: BTreeMap::new(),
            blocked_url_patterns: Vec::new(),
        }
    }

    pub fn add_file(&mut self, path: &str, content: &str) {
        self.files.insert(path.to_owned(), content.to_owned());
    }
}

/// Manages all installed extensions and executes their engine hooks.
#[derive(Debug, Clone, Default)]
pub struct ExtensionManager {
    pub extensions: Vec<InstalledExtension>,
}

impl ExtensionManager {
    pub fn new() -> Self {
        ExtensionManager {
            extensions: Vec::new(),
        }
    }

    pub fn install(&mut self, ext: InstalledExtension) {
        if let Some(existing) = self
            .extensions
            .iter_mut()
            .find(|e| e.manifest.id == ext.manifest.id)
        {
            *existing = ext;
        } else {
            self.extensions.push(ext);
        }
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(ext) = self.extensions.iter_mut().find(|e| e.manifest.id == id) {
            ext.enabled = enabled;
        }
    }

    /// Evaluates `webRequest` blocking rules across all enabled extensions.
    pub fn evaluate_request(&self, url: &str) -> ExtensionNetAction {
        for ext in &self.extensions {
            if !ext.enabled {
                continue;
            }
            if !ext.manifest.permissions.iter().any(|p| p == "webRequest") {
                continue;
            }
            for pat in &ext.blocked_url_patterns {
                if url.contains(pat.as_str()) {
                    return ExtensionNetAction::Block {
                        extension_id: ext.manifest.id.clone(),
                    };
                }
            }
        }
        ExtensionNetAction::Allow
    }

    /// Collects all CSS stylesheets from enabled extensions matching `page_url`.
    pub fn matching_css(&self, page_url: &Url) -> Vec<String> {
        let mut out = Vec::new();
        for ext in &self.extensions {
            if !ext.enabled {
                continue;
            }
            for cs in &ext.manifest.content_scripts {
                if cs.matches.iter().any(|m| url_matches_pattern(m, page_url)) {
                    for css_path in &cs.css {
                        if let Some(css_src) = ext.files.get(css_path) {
                            out.push(css_src.clone());
                        }
                    }
                }
            }
        }
        out
    }

    /// Runs matching content scripts for `run_at` in an isolated `JsRuntime` per extension
    /// sharing the live `dom` tree and exposing `chrome.runtime` + `chrome.storage.local`.
    pub fn run_content_scripts(
        &mut self,
        page_url: &Url,
        run_at: RunAt,
        dom: &Rc<RefCell<Node>>,
    ) {
        for ext in &mut self.extensions {
            if !ext.enabled {
                continue;
            }
            let mut scripts_to_run = Vec::new();
            for cs in &ext.manifest.content_scripts {
                if cs.run_at == run_at && cs.matches.iter().any(|m| url_matches_pattern(m, page_url)) {
                    for js_path in &cs.js {
                        if let Some(js_src) = ext.files.get(js_path) {
                            scripts_to_run.push(js_src.clone());
                        }
                    }
                }
            }
            if scripts_to_run.is_empty() {
                continue;
            }

            // Isolated World JsRuntime with live DOM + extension's own `chrome` API
            let mut rt = JsRuntime::new(dom.clone());
            rt.storage = ext.storage.clone();
            install_webextension_api(&mut rt, &ext.manifest);
            for code in scripts_to_run {
                let _ = rt.eval(&code);
            }
            rt.flush_timers();
            ext.storage = rt.storage;
        }
    }
}

fn install_webextension_api(rt: &mut JsRuntime, manifest: &ExtensionManifest) {
    let mut runtime_obj = JsObject::default();
    runtime_obj
        .props
        .insert("id".to_owned(), JsValue::String(manifest.id.clone()));
    let manifest_name = manifest.name.clone();
    let manifest_ver = manifest.version.clone();
    runtime_obj.props.insert(
        "getManifest".to_owned(),
        JsValue::NativeFunc(Rc::new(move |_, _, _| {
            let mut m = JsObject::default();
            m.props
                .insert("name".to_owned(), JsValue::String(manifest_name.clone()));
            m.props
                .insert("version".to_owned(), JsValue::String(manifest_ver.clone()));
            Ok(JsValue::Object(Rc::new(RefCell::new(m))))
        })),
    );

    let mut storage_local = JsObject::default();
    storage_local.props.insert(
        "get".to_owned(),
        JsValue::NativeFunc(Rc::new(|rt, _, args| {
            let mut res = JsObject::default();
            if let Some(JsValue::String(k)) = args.first() {
                if let Some(v) = rt.storage.get(k) {
                    res.props.insert(k.clone(), JsValue::String(v.clone()));
                }
            }
            Ok(JsValue::Object(Rc::new(RefCell::new(res))))
        })),
    );
    storage_local.props.insert(
        "set".to_owned(),
        JsValue::NativeFunc(Rc::new(|rt, _, args| {
            if let Some(JsValue::Object(o)) = args.first() {
                for (k, v) in &o.borrow().props {
                    rt.storage.insert(k.clone(), v.to_js_string());
                }
            }
            Ok(JsValue::Undefined)
        })),
    );

    let mut storage_obj = JsObject::default();
    storage_obj.props.insert(
        "local".to_owned(),
        JsValue::Object(Rc::new(RefCell::new(storage_local))),
    );

    let mut chrome_obj = JsObject::default();
    chrome_obj.props.insert(
        "runtime".to_owned(),
        JsValue::Object(Rc::new(RefCell::new(runtime_obj))),
    );
    chrome_obj.props.insert(
        "storage".to_owned(),
        JsValue::Object(Rc::new(RefCell::new(storage_obj))),
    );

    let chrome_val = JsValue::Object(Rc::new(RefCell::new(chrome_obj)));
    rt.global.borrow_mut().define("chrome", chrome_val.clone());
    rt.global.borrow_mut().define("browser", chrome_val);
}
