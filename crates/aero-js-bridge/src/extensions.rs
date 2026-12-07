//! Phase 4: Isolated MV3 Extension Content-Script Runner on `AeroJS` (`aero-js-api`).

use std::collections::HashMap;

use aero_engine::extensions::ExtensionManager;
use aero_engine::net::Url;
use aero_js_api::Runtime;

pub struct IsolatedExtensionRunner {
    storage: HashMap<String, String>,
    pub dispatched_messages: Vec<(String, String)>,
}

impl Default for IsolatedExtensionRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl IsolatedExtensionRunner {
    pub fn new() -> Self {
        Self {
            storage: HashMap::new(),
            dispatched_messages: Vec::new(),
        }
    }

    /// Execute a content script in a fresh isolated `aero_js_api::Runtime` world
    /// (separate from page scripts) with `chrome.runtime` & `chrome.storage.local`.
    pub fn run_isolated_script(&mut self, ext_id: &str, script: &str) -> Result<String, String> {
        let mut rt = Runtime::new();
        let ext_id_owned = ext_id.to_string();
        rt.register_host_str_fn("__chromeRuntimeId", move |_args| Ok(ext_id_owned.clone()));

        let mut msgs = Vec::new();
        rt.eval(
            r#"
            var chrome = {
                runtime: {
                    id: __chromeRuntimeId(),
                    __sent: [],
                    sendMessage(msg) { this.__sent.push('' + msg); return Promise.resolve('ack'); }
                },
                storage: {
                    local: {
                        __data: {},
                        set(obj) { for (let k of Object.keys(obj)) this.__data[k] = obj[k]; return Promise.resolve(); },
                        get(k) { return Promise.resolve(this.__data[k]); }
                    }
                }
            };
            "#,
        )?;
        let out = rt.eval_formatted(script)?;
        let _ = self.storage.len();
        self.dispatched_messages.append(&mut msgs);
        Ok(out)
    }

    pub fn matching_css_count(&self, mgr: &ExtensionManager, url: &Url) -> usize {
        mgr.matching_css(url).len()
    }
}
