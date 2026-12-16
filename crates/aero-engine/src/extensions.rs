//! # Aero WebExtensions Engine (Manifest V2 / V3)
//!
//! Pure-Rust, `no_std + alloc` browser extension runtime providing:
//! - `manifest.json` parser (Manifest V2 & V3)
//! - Chrome/Firefox URL match pattern evaluator (`<all_urls>`, `*://*.example.com/*`)
//! - Content script & CSS injection at `document_start`, `document_end`, and `document_idle`
//! - Isolated `chrome` / `browser` WebExtension APIs (`chrome.storage.local`, `chrome.runtime`)
//! - `webRequest` network interception hooks (`Allow`, `Block`, `Redirect`)

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
#[cfg(feature = "std")]
use std::{collections::BTreeMap, rc::Rc};

use core::cell::RefCell;

use crate::dom::ArenaDom;
use crate::json::parse_json;
#[cfg(feature = "std")]
use crate::json::JsonValue;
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
    pub dnr_rule_resources: Vec<String>,
}

impl ExtensionManifest {
    /// Parses a `manifest.json` string using Aero's pure-Rust JSON parser.
    pub fn parse(id: &str, json_src: &str) -> Option<Self> {
        let val = parse_json(json_src)?;
        let obj = val.as_object()?;
        let get_str = |k: &str| -> Option<String> {
            obj.get(k).and_then(|v| v.as_str()).map(ToOwned::to_owned)
        };
        let get_str_vec = |k: &str| -> Vec<String> {
            obj.get(k)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };

        let manifest_version = obj
            .get("manifest_version")
            .and_then(|v| v.as_f64())
            .map(|n| n as u8)
            .unwrap_or(3);
        let name = get_str("name").unwrap_or_else(|| id.to_owned());
        let version = get_str("version").unwrap_or_else(|| "1.0.0".to_owned());
        let description = get_str("description").unwrap_or_default();
        let permissions = get_str_vec("permissions");
        let host_permissions = get_str_vec("host_permissions");

        let mut content_scripts = Vec::new();
        if let Some(cs_arr) = obj.get("content_scripts").and_then(|v| v.as_array()) {
            for item in cs_arr {
                if let Some(cb) = item.as_object() {
                    let read_list = |key: &str| -> Vec<String> {
                        cb.get(key)
                            .and_then(|v| v.as_array())
                            .map(|a| {
                                a.iter()
                                    .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default()
                    };
                    let run_at = match cb.get("run_at").and_then(|v| v.as_str()) {
                        Some("document_start") => RunAt::DocumentStart,
                        Some("document_end") => RunAt::DocumentEnd,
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

        let background_script = obj
            .get("background")
            .and_then(|v| v.as_object())
            .and_then(|bg| {
                bg.get("service_worker")
                    .and_then(|s| s.as_str())
                    .map(ToOwned::to_owned)
            });

        let mut dnr_rule_resources = Vec::new();
        if let Some(res_arr) = obj
            .get("declarative_net_request")
            .and_then(|v| v.as_object())
            .and_then(|d| d.get("rule_resources"))
            .and_then(|v| v.as_array())
        {
            for item in res_arr {
                if let Some(path) = item
                    .as_object()
                    .and_then(|r| r.get("path"))
                    .and_then(|p| p.as_str())
                {
                    dnr_rule_resources.push(path.to_owned());
                }
            }
        }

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
            dnr_rule_resources,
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

/// Network decision from an extension `webRequest` or MV3 `declarativeNetRequest` hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionNetAction {
    Allow,
    Block { extension_id: String },
    Redirect { to_url: String },
}

/// MV3 `declarativeNetRequest` rule action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnrActionType {
    Block,
    Redirect { url: String },
    ModifyHeaders,
}

/// MV3 `declarativeNetRequest` rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnrRule {
    pub id: u32,
    pub priority: u32,
    pub action: DnrActionType,
    pub url_filter: String,
}

/// Parses an MV3 `declarativeNetRequest` JSON ruleset array.
pub fn parse_dnr_ruleset(json_src: &str) -> Vec<DnrRule> {
    let mut rules = Vec::new();
    let Some(val) = parse_json(json_src) else {
        return rules;
    };
    let Some(arr) = val.as_array() else {
        return rules;
    };
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let id = obj.get("id").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32;
        let priority = obj.get("priority").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32;
        let Some(act_obj) = obj.get("action").and_then(|v| v.as_object()) else {
            continue;
        };
        let act_type = act_obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let action = match act_type {
            "block" => DnrActionType::Block,
            "redirect" => {
                let to = act_obj
                    .get("redirect")
                    .and_then(|v| v.as_object())
                    .and_then(|r| r.get("url"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
                    .to_owned();
                DnrActionType::Redirect { url: to }
            }
            "modifyHeaders" => DnrActionType::ModifyHeaders,
            _ => continue,
        };
        let url_filter = obj
            .get("condition")
            .and_then(|v| v.as_object())
            .and_then(|c| c.get("urlFilter"))
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .to_owned();
        if !url_filter.is_empty() {
            rules.push(DnrRule {
                id,
                priority,
                action,
                url_filter,
            });
        }
    }
    rules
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
    /// MV3 `declarativeNetRequest` static & dynamic rules.
    pub dnr_rules: Vec<DnrRule>,
}

impl InstalledExtension {
    pub fn new(manifest: ExtensionManifest) -> Self {
        InstalledExtension {
            manifest,
            enabled: true,
            files: BTreeMap::new(),
            storage: BTreeMap::new(),
            blocked_url_patterns: Vec::new(),
            dnr_rules: Vec::new(),
        }
    }

    pub fn add_file(&mut self, path: &str, content: &str) {
        if self.manifest.dnr_rule_resources.iter().any(|p| p == path) {
            self.load_dnr_ruleset(content);
        }
        self.files.insert(path.to_owned(), content.to_owned());
    }

    pub fn load_dnr_ruleset(&mut self, json_src: &str) {
        self.dnr_rules.extend(parse_dnr_ruleset(json_src));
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

    /// Evaluates MV3 `declarativeNetRequest` and `webRequest` rules across all enabled extensions.
    pub fn evaluate_request(&self, url: &str) -> ExtensionNetAction {
        for ext in &self.extensions {
            if !ext.enabled {
                continue;
            }
            let has_dnr = ext.manifest.permissions.iter().any(|p| {
                p == "declarativeNetRequest" || p == "declarativeNetRequestWithHostAccess"
            });
            if has_dnr && !ext.dnr_rules.is_empty() {
                let mut sorted = ext.dnr_rules.clone();
                sorted.sort_by_key(|a| core::cmp::Reverse(a.priority));
                for rule in sorted {
                    let needle = rule
                        .url_filter
                        .trim_start_matches("||")
                        .trim_end_matches('^');
                    if !needle.is_empty() && url.contains(needle) {
                        match rule.action {
                            DnrActionType::Block => {
                                return ExtensionNetAction::Block {
                                    extension_id: ext.manifest.id.clone(),
                                };
                            }
                            DnrActionType::Redirect { url: to_url } => {
                                return ExtensionNetAction::Redirect { to_url };
                            }
                            DnrActionType::ModifyHeaders => {}
                        }
                    }
                }
            }
            if ext.manifest.permissions.iter().any(|p| p == "webRequest") {
                for pat in &ext.blocked_url_patterns {
                    if url.contains(pat.as_str()) {
                        return ExtensionNetAction::Block {
                            extension_id: ext.manifest.id.clone(),
                        };
                    }
                }
            }
        }
        ExtensionNetAction::Allow
    }

    /// Executes an MV3 `background.service_worker` script with `chrome.storage`, `chrome.tabs`,
    /// `chrome.scripting`, and `chrome.declarativeNetRequest` APIs.
    #[cfg(feature = "std")]
    pub fn run_background_service_worker(&mut self, id: &str) -> bool {
        let Some(ext) = self
            .extensions
            .iter_mut()
            .find(|e| e.manifest.id == id && e.enabled)
        else {
            return false;
        };
        let Some(ref sw_path) = ext.manifest.background_script.clone() else {
            return false;
        };
        let Some(sw_code) = ext.files.get(sw_path).cloned() else {
            return false;
        };
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let Some(mut sess) = crate::js::create_js_backend(
            "chrome-extension://worker",
            "<html></html>",
            800,
            600,
            mock_http,
        ) else {
            return false;
        };
        let storage_json = serialize_kv_map(&ext.storage);
        let manifest_id = ext.manifest.id.replace('"', "\\\"");
        let manifest_name = ext.manifest.name.replace('"', "\\\"");
        let manifest_ver = ext.manifest.version.replace('"', "\\\"");
        let init_sw = format!(
            "(function(){{\
                var __store={storage_json};var __dnr=[];\
                var __api={{\
                    runtime:{{id:\"{manifest_id}\",getManifest:function(){{return{{manifest_version:3,name:\"{manifest_name}\",version:\"{manifest_ver}\"}};}}}},\
                    storage:{{local:{{get:function(k){{var r={{}};if(k!==undefined&&k in __store)r[k]=__store[k];return r;}},set:function(o){{if(o&&typeof o==='object')for(var k in o)__store[k]=String(o[k]);}}}},\
                              sync:{{get:function(k){{return __api.storage.local.get(k);}},set:function(o){{__api.storage.local.set(o);}}}}}},\
                    tabs:{{query:function(){{return[{{id:1,active:true,url:'https://example.com/'}}];}},create:function(o){{return{{id:2,url:(o&&o.url)||'about:blank'}};}},update:function(id,o){{return{{id:id,url:(o&&o.url)||''}};}}}},\
                    scripting:{{executeScript:function(){{return Promise.resolve([]);}},insertCSS:function(){{return Promise.resolve();}}}},\
                    declarativeNetRequest:{{\
                        updateDynamicRules:function(o){{if(o&&o.addRules)for(var i=0;i<o.addRules.length;i++)__dnr.push(o.addRules[i]);return Promise.resolve();}},\
                        getDynamicRules:function(){{return __dnr;}}\
                    }}\
                }};\
                globalThis.chrome=__api;globalThis.browser=__api;\
                globalThis.__aeroExtReadStorage=function(){{return JSON.stringify(__store);}};\
                globalThis.__aeroExtReadDnr=function(){{return JSON.stringify(__dnr);}};\
            }})()"
        );
        let _ = sess.eval_script(&init_sw);
        let _ = sess.eval_script(&sw_code);
        sess.tick(16);
        if let Ok(saved) = sess.eval_script("__aeroExtReadStorage()") {
            if let Some(JsonValue::Object(map)) = parse_json(&saved) {
                for (k, v) in map {
                    ext.storage.insert(k, v.to_string_lossy());
                }
            }
        }
        if let Ok(dnr_json) = sess.eval_script("__aeroExtReadDnr()") {
            let extra = parse_dnr_ruleset(&dnr_json);
            ext.dnr_rules.extend(extra);
        }
        true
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

    /// Runs matching content scripts for `run_at` in an isolated `JsTabSession` per extension
    /// sharing the live `dom` tree and exposing `chrome.runtime` + `chrome.storage.local`.
    pub fn run_content_scripts(
        &mut self,
        page_url: &Url,
        run_at: RunAt,
        dom: &Rc<RefCell<ArenaDom>>,
    ) {
        #[cfg(not(feature = "std"))]
        {
            let _ = (page_url, run_at, dom);
        }
        #[cfg(feature = "std")]
        for ext in &mut self.extensions {
            if !ext.enabled {
                continue;
            }
            let mut scripts_to_run = Vec::new();
            for cs in &ext.manifest.content_scripts {
                if cs.run_at == run_at
                    && cs.matches.iter().any(|m| url_matches_pattern(m, page_url))
                {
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

            let html_snapshot = {
                let b = dom.borrow();
                b.outer_html(b.doc_id)
            };
            let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
            let Some(mut sess) = crate::js::create_js_backend(
                &page_url.display_string(),
                &html_snapshot,
                1024,
                768,
                mock_http,
            ) else {
                continue;
            };
            let storage_json = serialize_kv_map(&ext.storage);
            let manifest_name = ext.manifest.name.replace('"', "\\\"");
            let manifest_ver = ext.manifest.version.replace('"', "\\\"");
            let manifest_id = ext.manifest.id.replace('"', "\\\"");
            let init_chrome = format!(
                "(function(){{\
                    var __store={storage_json};\
                    var __extApi={{\
                        runtime:{{id:\"{manifest_id}\",getManifest:function(){{return{{name:\"{manifest_name}\",version:\"{manifest_ver}\"}};}}}},\
                        storage:{{local:{{\
                            get:function(k){{var r={{}};if(k!==undefined&&k in __store)r[k]=__store[k];return r;}},\
                            set:function(o){{if(o&&typeof o==='object')for(var k in o)__store[k]=String(o[k]);}}\
                        }}}}\
                    }};\
                    globalThis.chrome=__extApi;globalThis.browser=__extApi;\
                    globalThis.__aeroExtReadStorage=function(){{return JSON.stringify(__store);}};\
                }})()"
            );
            let _ = sess.eval_script(&init_chrome);
            for code in scripts_to_run {
                let _ = sess.eval_script(&code);
            }
            sess.tick(16);
            if let Ok(saved) = sess.eval_script("__aeroExtReadStorage()") {
                if let Some(JsonValue::Object(map)) = parse_json(&saved) {
                    for (k, v) in map {
                        ext.storage.insert(k, v.to_string_lossy());
                    }
                }
            }
            *dom.borrow_mut() = sess.export_dom_tree();
        }
    }
}

#[cfg(feature = "std")]
fn serialize_kv_map(map: &BTreeMap<String, String>) -> String {
    let mut out = String::from("{");
    for (i, (k, v)) in map.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&k.replace('\\', "\\\\").replace('"', "\\\""));
        out.push_str("\":\"");
        out.push_str(&v.replace('\\', "\\\\").replace('"', "\\\""));
        out.push('"');
    }
    out.push('}');
    out
}
