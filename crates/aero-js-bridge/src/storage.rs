//! Durable per-profile / per-origin disk persistence for `localStorage`,
//! `sessionStorage`, `IndexedDB`, and `CacheStorage` (`window.caches`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use aero_js_api::{Runtime, Value};

#[derive(Clone, Debug)]
pub struct StorageState {
    pub root: PathBuf,
    pub origin_key: String,
    pub local: BTreeMap<String, String>,
    pub session: BTreeMap<String, String>,
}

pub fn default_storage_root() -> PathBuf {
    if let Ok(dir) = std::env::var("AERO_STORAGE_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    std::env::temp_dir().join("aero_browser_storage")
}

pub fn sanitize_key(raw: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        s = "default".to_string();
    }
    s
}

pub fn origin_key_from_url(page_url: &str) -> String {
    if let Some(u) = aero_engine::net::Url::parse(page_url) {
        if !u.host.is_empty() {
            return if u.port == 0 {
                sanitize_key(&format!("{}_{}", u.scheme, u.host))
            } else {
                sanitize_key(&format!("{}_{}_{}", u.scheme, u.host, u.port))
            };
        }
    }
    "default".to_string()
}

fn escape_val(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for ch in v.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_val(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

impl StorageState {
    pub fn new(root: PathBuf, origin_key: String) -> Self {
        let mut st = Self {
            root,
            origin_key: sanitize_key(&origin_key),
            local: BTreeMap::new(),
            session: BTreeMap::new(),
        };
        st.reload_local();
        st
    }

    pub fn origin_dir(&self) -> PathBuf {
        self.root.join(&self.origin_key)
    }

    pub fn local_storage_path(&self) -> PathBuf {
        self.origin_dir().join("local_storage.tsv")
    }

    pub fn idb_dir(&self) -> PathBuf {
        self.origin_dir().join("idb")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.origin_dir().join("cache_storage")
    }

    pub fn bytecode_cache_dir(&self) -> PathBuf {
        self.root.join("bytecode_cache")
    }

    pub fn set_root_and_origin(&mut self, root: PathBuf, origin_key: String) {
        self.root = root;
        self.origin_key = sanitize_key(&origin_key);
        self.reload_local();
    }

    pub fn reload_local(&mut self) {
        self.local.clear();
        let path = self.local_storage_path();
        if let Ok(raw) = std::fs::read_to_string(path) {
            for line in raw.lines() {
                if let Some((k, v)) = line.split_once('\t') {
                    self.local.insert(unescape_val(k), unescape_val(v));
                }
            }
        }
    }

    pub fn flush_local(&self) {
        let dir = self.origin_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut buf = String::new();
        for (k, v) in &self.local {
            buf.push_str(&escape_val(k));
            buf.push('\t');
            buf.push_str(&escape_val(v));
            buf.push('\n');
        }
        let _ = std::fs::write(self.local_storage_path(), buf);
    }

    pub fn idb_read(&self, db_name: &str) -> String {
        let safe = sanitize_key(db_name);
        let path = self.idb_dir().join(format!("{safe}.json"));
        std::fs::read_to_string(path).unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn idb_write(&self, db_name: &str, json: &str) {
        let safe = sanitize_key(db_name);
        let dir = self.idb_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{safe}.json")), json);
    }

    pub fn cache_read(&self, cache_name: &str) -> String {
        let safe = sanitize_key(cache_name);
        let path = self.cache_dir().join(format!("{safe}.json"));
        std::fs::read_to_string(path).unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn cache_write(&self, cache_name: &str, json: &str) {
        let safe = sanitize_key(cache_name);
        let dir = self.cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{safe}.json")), json);
    }

    pub fn cache_delete(&self, cache_name: &str) -> bool {
        let safe = sanitize_key(cache_name);
        let path = self.cache_dir().join(format!("{safe}.json"));
        std::fs::remove_file(path).is_ok()
    }

    pub fn cache_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.cache_dir()) {
            for e in entries.flatten() {
                if let Some(name) = e.path().file_stem().and_then(|s| s.to_str()) {
                    out.push(name.to_string());
                }
            }
        }
        out.sort();
        out
    }
}

pub type SharedStorageState = Rc<RefCell<StorageState>>;

fn arg_str(args: &[Value], idx: usize) -> String {
    args.get(idx)
        .and_then(|v| v.as_string())
        .map(|s| s.to_rust_string())
        .unwrap_or_default()
}

fn json_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn install_storage_apis(rt: &mut Runtime, storage: SharedStorageState) {
    // localStorage host ops (disk-persisted per profile/origin)
    let st = storage.clone();
    rt.register_host_str_fn("__aeroLsGet", move |args| {
        let k = arg_str(args, 0);
        match st.borrow().local.get(&k) {
            Some(v) => Ok(json_escape_str(v)),
            None => Ok("null".to_string()),
        }
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroLsSet", move |args| {
        let k = arg_str(args, 0);
        let v = arg_str(args, 1);
        let mut g = st.borrow_mut();
        g.local.insert(k, v);
        g.flush_local();
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroLsRemove", move |args| {
        let k = arg_str(args, 0);
        let mut g = st.borrow_mut();
        g.local.remove(&k);
        g.flush_local();
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroLsClear", move |_args| {
        let mut g = st.borrow_mut();
        g.local.clear();
        g.flush_local();
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroLsKey", move |args| {
        let idx = args.first().and_then(|v| v.as_i32()).unwrap_or(-1);
        if idx < 0 {
            return Ok("null".to_string());
        }
        match st.borrow().local.keys().nth(idx as usize) {
            Some(k) => Ok(json_escape_str(k)),
            None => Ok("null".to_string()),
        }
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroLsLen", move |_args| {
        Ok(Value::from_i32(st.borrow().local.len() as i32))
    });

    // sessionStorage host ops (in-memory per tab)
    let st = storage.clone();
    rt.register_host_str_fn("__aeroSsGet", move |args| {
        let k = arg_str(args, 0);
        match st.borrow().session.get(&k) {
            Some(v) => Ok(json_escape_str(v)),
            None => Ok("null".to_string()),
        }
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroSsSet", move |args| {
        let k = arg_str(args, 0);
        let v = arg_str(args, 1);
        st.borrow_mut().session.insert(k, v);
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroSsRemove", move |args| {
        let k = arg_str(args, 0);
        st.borrow_mut().session.remove(&k);
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroSsClear", move |_args| {
        st.borrow_mut().session.clear();
        Ok(Value::UNDEFINED)
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroSsKey", move |args| {
        let idx = args.first().and_then(|v| v.as_i32()).unwrap_or(-1);
        if idx < 0 {
            return Ok("null".to_string());
        }
        match st.borrow().session.keys().nth(idx as usize) {
            Some(k) => Ok(json_escape_str(k)),
            None => Ok("null".to_string()),
        }
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroSsLen", move |_args| {
        Ok(Value::from_i32(st.borrow().session.len() as i32))
    });

    // IndexedDB host ops (per-profile/per-origin)
    let st = storage.clone();
    rt.register_host_str_fn("__aeroIdbRead", move |args| {
        let name = arg_str(args, 0);
        Ok(st.borrow().idb_read(&name))
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroIdbWrite", move |args| {
        let name = arg_str(args, 0);
        let json = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "{}".to_owned());
        st.borrow().idb_write(&name, &json);
        Ok(String::from("ok"))
    });

    // CacheStorage host ops (per-profile/per-origin)
    let st = storage.clone();
    rt.register_host_str_fn("__aeroCacheRead", move |args| {
        let name = arg_str(args, 0);
        Ok(st.borrow().cache_read(&name))
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroSwRead", move |_args| {
        Ok(st.borrow().idb_read("__aero_sw_registrations"))
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroSwWrite", move |args| {
        let json = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "[]".to_owned());
        st.borrow().idb_write("__aero_sw_registrations", &json);
        Ok(String::from("ok"))
    });

    let st = storage.clone();
    rt.register_host_str_fn("__aeroCacheWrite", move |args| {
        let name = arg_str(args, 0);
        let json = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "{}".to_owned());
        st.borrow().cache_write(&name, &json);
        Ok(String::from("ok"))
    });

    let st = storage.clone();
    rt.register_host_fn("__aeroCacheDelete", move |args| {
        let name = arg_str(args, 0);
        Ok(Value::from_bool(st.borrow().cache_delete(&name)))
    });

    let st = storage;
    rt.register_host_str_fn("__aeroCacheKeys", move |_args| {
        let keys = st.borrow().cache_keys();
        let escaped: Vec<String> = keys
            .into_iter()
            .map(|k| format!("\"{}\"", k.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        Ok(format!("[{}]", escaped.join(",")))
    });

    let _ = Path::new("");

    let _ = rt.eval(
        r#"
        // Real disk-backed localStorage + tab-scoped sessionStorage
        globalThis.localStorage = {
            get length() { return __aeroLsLen(); },
            getItem(k) { return JSON.parse(__aeroLsGet('' + k)); },
            setItem(k, v) { __aeroLsSet('' + k, '' + v); },
            removeItem(k) { __aeroLsRemove('' + k); },
            clear() { __aeroLsClear(); },
            key(i) { return JSON.parse(__aeroLsKey(i | 0)); }
        };
        globalThis.sessionStorage = {
            get length() { return __aeroSsLen(); },
            getItem(k) { return JSON.parse(__aeroSsGet('' + k)); },
            setItem(k, v) { __aeroSsSet('' + k, '' + v); },
            removeItem(k) { __aeroSsRemove('' + k); },
            clear() { __aeroSsClear(); },
            key(i) { return JSON.parse(__aeroSsKey(i | 0)); }
        };

        // Real disk-backed CacheStorage (`window.caches` + `Cache`)
        function __aeroCacheUrl(req) {
            if (typeof req === 'string') return req;
            if (req && typeof req.url === 'string') return req.url;
            return '' + req;
        }
        class Cache {
            constructor(name) {
                this.__name = '' + name;
            }
            __load() {
                try { return JSON.parse(__aeroCacheRead(this.__name) || '{}'); }
                catch (_) { return {}; }
            }
            __save(map) {
                __aeroCacheWrite(this.__name, JSON.stringify(map));
            }
            put(request, response) {
                let url = __aeroCacheUrl(request);
                let map = this.__load();
                let status = (response && typeof response.status === 'number') ? response.status : 200;
                let body = (response && typeof response.__body === 'string')
                    ? response.__body
                    : (response && typeof response.body === 'string' ? response.body : '');
                let headers = {};
                if (response && response.headers && typeof response.headers.forEach === 'function') {
                    response.headers.forEach((v, k) => { headers[k] = v; });
                } else if (response && response.headers && typeof response.headers === 'object') {
                    for (let k of Object.keys(response.headers)) headers[k] = response.headers[k];
                }
                map[url] = { status, body, headers };
                this.__save(map);
                return Promise.resolve();
            }
            match(request) {
                let url = __aeroCacheUrl(request);
                let map = this.__load();
                let entry = map[url];
                if (!entry) return Promise.resolve(undefined);
                if (typeof Response === 'function') {
                    return Promise.resolve(new Response(entry.body || '', {
                        status: entry.status || 200,
                        headers: entry.headers || {}
                    }));
                }
                return Promise.resolve({
                    ok: (entry.status || 200) >= 200 && (entry.status || 200) < 300,
                    status: entry.status || 200,
                    text() { return Promise.resolve(entry.body || ''); },
                    json() { return Promise.resolve(JSON.parse(entry.body || 'null')); }
                });
            }
            add(request) {
                let self = this;
                return fetch(request).then(res => self.put(request, res));
            }
            addAll(requests) {
                let self = this;
                return Promise.all((requests || []).map(r => self.add(r)));
            }
            delete(request) {
                let url = __aeroCacheUrl(request);
                let map = this.__load();
                let existed = Object.prototype.hasOwnProperty.call(map, url);
                if (existed) {
                    delete map[url];
                    this.__save(map);
                }
                return Promise.resolve(existed);
            }
            keys() {
                let map = this.__load();
                return Promise.resolve(Object.keys(map).map(u => ({ url: u, method: 'GET' })));
            }
        }
        globalThis.Cache = Cache;
        globalThis.caches = {
            open(cacheName) {
                let name = '' + cacheName;
                let existing = __aeroCacheRead(name);
                if (!existing || existing === '{}') {
                    __aeroCacheWrite(name, existing || '{}');
                }
                return Promise.resolve(new Cache(name));
            },
            has(cacheName) {
                let keys = JSON.parse(__aeroCacheKeys() || '[]');
                return Promise.resolve(keys.indexOf('' + cacheName) >= 0);
            },
            delete(cacheName) {
                return Promise.resolve(!!__aeroCacheDelete('' + cacheName));
            },
            keys() {
                return Promise.resolve(JSON.parse(__aeroCacheKeys() || '[]'));
            },
            match(request) {
                let keys = JSON.parse(__aeroCacheKeys() || '[]');
                let chain = Promise.resolve(undefined);
                for (let k of keys) {
                    chain = chain.then(found => found !== undefined ? found : new Cache(k).match(request));
                }
                return chain;
            }
        };
        "#,
    );
}
