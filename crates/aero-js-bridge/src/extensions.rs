//! Phase 4 / Day 7: Isolated MV3 Extension Content-Script & Background Runner on `AeroJS` (`aero-js-api`).
//! Supports `chrome.runtime`, persistent `chrome.storage.local`, `chrome.tabs`,
//! `chrome.scripting`, and `chrome.declarativeNetRequest`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use aero_engine::extensions::ExtensionManager;
use aero_engine::net::Url;
use aero_js_api::Runtime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnrRule {
    pub id: u32,
    pub url_filter: String,
    pub action: String,
}

#[derive(Clone, Debug)]
pub struct ExtensionTabInfo {
    pub id: u32,
    pub url: String,
    pub title: String,
    pub active: bool,
}

pub struct IsolatedExtensionRunner {
    storage: Rc<RefCell<HashMap<String, String>>>,
    pub dispatched_messages: Rc<RefCell<Vec<(String, String)>>>,
    pub tabs: Rc<RefCell<Vec<ExtensionTabInfo>>>,
    pub injected_scripts: Rc<RefCell<Vec<String>>>,
    pub injected_css: Rc<RefCell<Vec<String>>>,
    pub dnr_rules: Rc<RefCell<Vec<DnrRule>>>,
}

impl Default for IsolatedExtensionRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl IsolatedExtensionRunner {
    pub fn new() -> Self {
        Self {
            storage: Rc::new(RefCell::new(HashMap::new())),
            dispatched_messages: Rc::new(RefCell::new(Vec::new())),
            tabs: Rc::new(RefCell::new(vec![ExtensionTabInfo {
                id: 1,
                url: "https://example.com/".to_string(),
                title: "Example".to_string(),
                active: true,
            }])),
            injected_scripts: Rc::new(RefCell::new(Vec::new())),
            injected_css: Rc::new(RefCell::new(Vec::new())),
            dnr_rules: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub fn should_block_url(&self, url: &str) -> bool {
        let lower = url.to_ascii_lowercase();
        self.dnr_rules
            .borrow()
            .iter()
            .any(|r| r.action == "block" && !r.url_filter.is_empty() && lower.contains(&r.url_filter.to_ascii_lowercase()))
    }

    /// Execute a script in a fresh isolated `aero_js_api::Runtime` world
    /// (separate from page scripts) with MV3 `chrome.*` APIs.
    pub fn run_isolated_script(&mut self, ext_id: &str, script: &str) -> Result<String, String> {
        let mut rt = Runtime::new();
        let ext_id_owned = ext_id.to_string();
        rt.register_host_str_fn("__chromeRuntimeId", move |_args| Ok(ext_id_owned.clone()));

        let msg_ext = ext_id.to_string();
        let msgs = self.dispatched_messages.clone();
        rt.register_host_str_fn("__chromeSendMsg", move |args| {
            let msg = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            msgs.borrow_mut().push((msg_ext.clone(), msg));
            Ok("ack".to_string())
        });

        let st_get = self.storage.clone();
        rt.register_host_str_fn("__chromeStorageGet", move |args| {
            let k = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            Ok(st_get
                .borrow()
                .get(&k)
                .cloned()
                .unwrap_or_else(|| "null".to_string()))
        });

        let st_set = self.storage.clone();
        rt.register_host_str_fn("__chromeStorageSet", move |args| {
            let k = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            let v = args
                .get(1)
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_else(|| "null".to_string());
            st_set.borrow_mut().insert(k, v);
            Ok("ok".to_string())
        });

        let tabs_q = self.tabs.clone();
        rt.register_host_str_fn("__chromeTabsQuery", move |_args| {
            let items: Vec<String> = tabs_q
                .borrow()
                .iter()
                .map(|t| {
                    format!(
                        "{{\"id\":{},\"url\":\"{}\",\"title\":\"{}\",\"active\":{}}}",
                        t.id,
                        t.url.replace('"', "\\\""),
                        t.title.replace('"', "\\\""),
                        t.active
                    )
                })
                .collect();
            Ok(format!("[{}]", items.join(",")))
        });

        let tabs_c = self.tabs.clone();
        rt.register_host_str_fn("__chromeTabsCreate", move |args| {
            let url = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_else(|| "about:blank".to_string());
            let mut g = tabs_c.borrow_mut();
            let id = g.iter().map(|t| t.id).max().unwrap_or(0) + 1;
            g.push(ExtensionTabInfo {
                id,
                url: url.clone(),
                title: url.clone(),
                active: true,
            });
            Ok(format!(
                "{{\"id\":{id},\"url\":\"{}\",\"active\":true}}",
                url.replace('"', "\\\"")
            ))
        });

        let inj_js = self.injected_scripts.clone();
        rt.register_host_str_fn("__chromeExecuteScript", move |args| {
            let code = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            inj_js.borrow_mut().push(code);
            Ok("ok".to_string())
        });

        let inj_css = self.injected_css.clone();
        rt.register_host_str_fn("__chromeInsertCss", move |args| {
            let css = args
                .first()
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            inj_css.borrow_mut().push(css);
            Ok("ok".to_string())
        });

        let dnr_add = self.dnr_rules.clone();
        rt.register_host_str_fn("__chromeDnrAddRule", move |args| {
            let id = args.first().and_then(|v| v.as_i32()).unwrap_or(1) as u32;
            let url_filter = args
                .get(1)
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_default();
            let action = args
                .get(2)
                .and_then(|v| v.as_string())
                .map(|s| s.to_rust_string())
                .unwrap_or_else(|| "block".to_string());
            let mut g = dnr_add.borrow_mut();
            g.retain(|r| r.id != id);
            g.push(DnrRule {
                id,
                url_filter,
                action,
            });
            Ok("ok".to_string())
        });

        let dnr_get = self.dnr_rules.clone();
        rt.register_host_str_fn("__chromeDnrGetRules", move |_args| {
            let items: Vec<String> = dnr_get
                .borrow()
                .iter()
                .map(|r| {
                    format!(
                        "{{\"id\":{},\"condition\":{{\"urlFilter\":\"{}\"}},\"action\":{{\"type\":\"{}\"}}}}",
                        r.id,
                        r.url_filter.replace('"', "\\\""),
                        r.action.replace('"', "\\\"")
                    )
                })
                .collect();
            Ok(format!("[{}]", items.join(",")))
        });

        rt.eval(
            r#"
            var chrome = {
                runtime: {
                    id: __chromeRuntimeId(),
                    __sent: [],
                    sendMessage(msg) {
                        let s = '' + msg;
                        this.__sent.push(s);
                        return Promise.resolve(__chromeSendMsg(s));
                    }
                },
                storage: {
                    local: {
                        set(obj) {
                            for (let k of Object.keys(obj || {})) {
                                __chromeStorageSet(k, JSON.stringify(obj[k]));
                            }
                            return Promise.resolve();
                        },
                        get(keys) {
                            let out = {};
                            let list = Array.isArray(keys) ? keys : (typeof keys === 'string' ? [keys] : Object.keys(keys || {}));
                            for (let k of list) {
                                let raw = __chromeStorageGet('' + k);
                                if (raw !== 'null') out[k] = JSON.parse(raw);
                            }
                            return Promise.resolve(out);
                        }
                    }
                },
                tabs: {
                    query() { return Promise.resolve(JSON.parse(__chromeTabsQuery())); },
                    create(opts) { return Promise.resolve(JSON.parse(__chromeTabsCreate((opts && opts.url) || 'about:blank'))); },
                    sendMessage(tabId, msg) { return Promise.resolve(__chromeSendMsg('tab:' + tabId + ':' + msg)); }
                },
                scripting: {
                    executeScript(details) {
                        let code = (details && details.func) ? ('(' + details.func.toString() + ')()') : ((details && details.files) ? details.files.join(',') : '');
                        __chromeExecuteScript(code);
                        return Promise.resolve([{ result: true }]);
                    },
                    insertCSS(details) {
                        __chromeInsertCss((details && details.css) || '');
                        return Promise.resolve();
                    }
                },
                declarativeNetRequest: {
                    updateDynamicRules(opts) {
                        for (let r of ((opts && opts.addRules) || [])) {
                            let uf = (r.condition && r.condition.urlFilter) || '';
                            let act = (r.action && r.action.type) || 'block';
                            __chromeDnrAddRule(r.id | 0, uf, act);
                        }
                        return Promise.resolve();
                    },
                    getDynamicRules() {
                        return Promise.resolve(JSON.parse(__chromeDnrGetRules()));
                    }
                }
            };
            "#,
        )?;
        let out = rt.eval_formatted(script)?;
        Ok(out)
    }

    pub fn matching_css_count(&self, mgr: &ExtensionManager, url: &Url) -> usize {
        mgr.matching_css(url).len()
    }
}
