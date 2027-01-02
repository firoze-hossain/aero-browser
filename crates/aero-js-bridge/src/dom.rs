//! Pure-Rust WebIDL DOM Arena & Browser Web APIs hosted on `AeroJS` (`aero-js-api`),
//! with zero `boa_engine` dependency.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};

#[derive(Clone)]
pub struct DomNode {
    pub id: usize,
    pub tag: String,
    pub text: String,
    pub attrs: HashMap<String, String>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
}

pub struct DomArena {
    pub nodes: Vec<DomNode>,
    pub document_id: usize,
    pub head_id: usize,
    pub body_id: usize,
    pub cookies: String,
    pub storage: HashMap<String, String>,
    pub timers: Vec<(u32, Value, u64, u64)>,
    pub next_timer_id: u32,
    pub listeners: HashMap<(usize, String), Vec<Value>>,
    pub now_ms: u64,
}

impl DomArena {
    pub fn new() -> Self {
        let doc = DomNode {
            id: 0,
            tag: "#document".to_string(),
            text: String::new(),
            attrs: HashMap::new(),
            children: vec![1],
            parent: None,
        };
        let html = DomNode {
            id: 1,
            tag: "HTML".to_string(),
            text: String::new(),
            attrs: HashMap::new(),
            children: vec![2, 3],
            parent: Some(0),
        };
        let head = DomNode {
            id: 2,
            tag: "HEAD".to_string(),
            text: String::new(),
            attrs: HashMap::new(),
            children: Vec::new(),
            parent: Some(1),
        };
        let body = DomNode {
            id: 3,
            tag: "BODY".to_string(),
            text: String::new(),
            attrs: HashMap::new(),
            children: Vec::new(),
            parent: Some(1),
        };
        Self {
            nodes: vec![doc, html, head, body],
            document_id: 0,
            head_id: 2,
            body_id: 3,
            cookies: String::new(),
            storage: HashMap::new(),
            timers: Vec::new(),
            next_timer_id: 1,
            listeners: HashMap::new(),
            now_ms: 0,
        }
    }

    pub fn create_element(&mut self, tag: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(DomNode {
            id,
            tag: tag.to_uppercase(),
            text: String::new(),
            attrs: HashMap::new(),
            children: Vec::new(),
            parent: None,
        });
        id
    }

    pub fn create_text(&mut self, text: &str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(DomNode {
            id,
            tag: "#text".to_string(),
            text: text.to_string(),
            attrs: HashMap::new(),
            children: Vec::new(),
            parent: None,
        });
        id
    }

    pub fn append_child(&mut self, parent_id: usize, child_id: usize) {
        if let Some(old_parent) = self.nodes.get(child_id).and_then(|n| n.parent) {
            if let Some(p) = self.nodes.get_mut(old_parent) {
                p.children.retain(|&c| c != child_id);
            }
        }
        if let Some(c) = self.nodes.get_mut(child_id) {
            c.parent = Some(parent_id);
        }
        if let Some(p) = self.nodes.get_mut(parent_id) {
            p.children.push(child_id);
        }
    }

    pub fn text_content(&self, node_id: usize) -> String {
        let Some(node) = self.nodes.get(node_id) else {
            return String::new();
        };
        if node.tag == "#text" {
            return node.text.clone();
        }
        let mut out = String::new();
        for &cid in &node.children {
            out.push_str(&self.text_content(cid));
        }
        out
    }

    pub fn find_by_id(&self, id_attr: &str) -> Option<usize> {
        self.nodes
            .iter()
            .find(|n| n.attrs.get("id").map(String::as_str) == Some(id_attr))
            .map(|n| n.id)
    }

    pub fn query_selector(&self, sel: &str) -> Option<usize> {
        if let Some(id_name) = sel.strip_prefix('#') {
            return self.find_by_id(id_name);
        }
        if let Some(cls) = sel.strip_prefix('.') {
            return self
                .nodes
                .iter()
                .find(|n| {
                    n.attrs
                        .get("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == cls))
                })
                .map(|n| n.id);
        }
        let upper = sel.to_uppercase();
        self.nodes.iter().find(|n| n.tag == upper).map(|n| n.id)
    }
}

pub fn install_webidl_runtime(rt: &mut Runtime, arena: Rc<RefCell<DomArena>>) {
    // 1. window / globalThis / self / navigator / performance
    let _ = rt.eval("var window = this; var globalThis = this; var self = this;");

    let perf = rt.new_object();
    let a_perf = arena.clone();
    let perf_now = rt.new_host_fn(move |_this, _args| {
        Ok(Value::from_f64(a_perf.borrow().now_ms as f64))
    });
    rt.set_prop(perf, "now", perf_now);
    rt.set_global("performance", perf);
    let _ = rt.eval(
        r#"(function(p){
            var __entries = [];
            p.timeOrigin = Date.now();
            p.timing = { navigationStart: p.timeOrigin, fetchStart: p.timeOrigin, domLoading: p.timeOrigin, domInteractive: p.timeOrigin, domComplete: p.timeOrigin, loadEventEnd: p.timeOrigin };
            p.mark = function(name, opts) {
                var e = { name: String(name), entryType: 'mark', startTime: (opts && opts.startTime !== undefined) ? opts.startTime : p.now(), duration: 0, detail: opts ? opts.detail : null };
                __entries.push(e);
                return e;
            };
            p.measure = function(name, startOrOpts, endMark) {
                var e = { name: String(name), entryType: 'measure', startTime: 0, duration: 0, detail: (startOrOpts && typeof startOrOpts === 'object') ? startOrOpts.detail : null };
                __entries.push(e);
                return e;
            };
            p.clearMarks = function(name) { __entries = name ? __entries.filter(function(e){ return !(e.entryType === 'mark' && e.name === name); }) : __entries.filter(function(e){ return e.entryType !== 'mark'; }); };
            p.clearMeasures = function(name) { __entries = name ? __entries.filter(function(e){ return !(e.entryType === 'measure' && e.name === name); }) : __entries.filter(function(e){ return e.entryType !== 'measure'; }); };
            p.clearResourceTimings = function() {};
            p.setResourceTimingBufferSize = function() {};
            p.getEntries = function() { return __entries.slice(); };
            p.getEntriesByType = function(t) { return __entries.filter(function(e){ return e.entryType === t; }); };
            p.getEntriesByName = function(n, t) { return __entries.filter(function(e){ return e.name === n && (!t || e.entryType === t); }); };
        })(performance);"#,
    );

    let nav = rt.new_object();
    let ua = rt.new_string(aero_engine::net::default_user_agent());
    rt.set_prop(nav, "userAgent", ua);
    let lang = rt.new_string("en-US");
    rt.set_prop(nav, "language", lang);
    let hc = std::thread::available_parallelism()
        .map(|n| n.get().min(8) as i32)
        .unwrap_or(2);
    rt.set_prop(nav, "hardwareConcurrency", Value::from_i32(hc));
    rt.set_global("navigator", nav);

    // 2. Timers: setTimeout, clearTimeout, setInterval, clearInterval, queueMicrotask, requestAnimationFrame, cancelAnimationFrame
    let a_st = arena.clone();
    rt.register_host_fn("setTimeout", move |args| {
        let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
        let delay = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u64;
        let mut ar = a_st.borrow_mut();
        let id = ar.next_timer_id;
        ar.next_timer_id += 1;
        if cb.is_object() {
            let due = ar.now_ms.saturating_add(delay);
            ar.timers.push((id, cb, due, 0));
        }
        Ok(Value::from_i32(id as i32))
    });

    let a_ct = arena.clone();
    rt.register_host_fn("clearTimeout", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as u32;
        a_ct.borrow_mut().timers.retain(|(tid, _, _, _)| *tid != id);
        Ok(Value::UNDEFINED)
    });

    let a_si = arena.clone();
    rt.register_host_fn("setInterval", move |args| {
        let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
        let delay = args.get(1).and_then(|v| v.as_i32()).unwrap_or(10).max(1) as u64;
        let mut ar = a_si.borrow_mut();
        let id = ar.next_timer_id;
        ar.next_timer_id += 1;
        if cb.is_object() {
            let due = ar.now_ms.saturating_add(delay);
            ar.timers.push((id, cb, due, delay));
        }
        Ok(Value::from_i32(id as i32))
    });

    let a_ci = arena.clone();
    rt.register_host_fn("clearInterval", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as u32;
        a_ci.borrow_mut().timers.retain(|(tid, _, _, _)| *tid != id);
        Ok(Value::UNDEFINED)
    });

    let a_raf = arena.clone();
    rt.register_host_fn("requestAnimationFrame", move |args| {
        let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
        let mut ar = a_raf.borrow_mut();
        let id = ar.next_timer_id;
        ar.next_timer_id += 1;
        if cb.is_object() {
            let due = ar.now_ms.saturating_add(16);
            ar.timers.push((id, cb, due, 0));
        }
        Ok(Value::from_i32(id as i32))
    });

    let a_caf = arena.clone();
    rt.register_host_fn("cancelAnimationFrame", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as u32;
        a_caf.borrow_mut().timers.retain(|(tid, _, _, _)| *tid != id);
        Ok(Value::UNDEFINED)
    });

    // Root all pending timer/rAF callbacks in a JS Map so GcHeap never sweeps them
    // while they are waiting in DomArena::timers, and forward extra args / rAF timestamp.
    let _ = rt.eval(
        r#"
        (function() {
            const cbs = new Map();
            globalThis.__aeroTimerCbs = cbs;
            const rawST = setTimeout;
            const rawCT = clearTimeout;
            const rawSI = setInterval;
            const rawCI = clearInterval;
            const rawRAF = requestAnimationFrame;
            const rawCAF = cancelAnimationFrame;
            globalThis.setTimeout = function(fn, d, ...args) {
                if (typeof fn !== 'function') return 0;
                let id = 0;
                let wrapped = args.length
                    ? function() { cbs.delete(id); return fn.apply(globalThis, args); }
                    : function() { cbs.delete(id); return fn(); };
                id = rawST(wrapped, d);
                cbs.set(id, wrapped);
                return id;
            };
            globalThis.clearTimeout = function(id) {
                cbs.delete(id);
                return rawCT(id);
            };
            globalThis.setInterval = function(fn, d, ...args) {
                if (typeof fn !== 'function') return 0;
                let wrapped = args.length ? function() { return fn.apply(globalThis, args); } : fn;
                let id = rawSI(wrapped, d);
                cbs.set(id, wrapped);
                return id;
            };
            globalThis.clearInterval = function(id) {
                cbs.delete(id);
                return rawCI(id);
            };
            globalThis.requestAnimationFrame = function(fn) {
                if (typeof fn !== 'function') return 0;
                let id = 0;
                let wrapped = function() {
                    cbs.delete(id);
                    let ts = (typeof performance !== 'undefined' && performance && typeof performance.now === 'function')
                        ? performance.now()
                        : Date.now();
                    return fn(ts);
                };
                id = rawRAF(wrapped);
                cbs.set(id, wrapped);
                return id;
            };
            globalThis.cancelAnimationFrame = function(id) {
                cbs.delete(id);
                return rawCAF(id);
            };
        })();
        "#,
    );

    // 3. localStorage
    let ls = rt.new_object();
    let a_ls_get = arena.clone();
    let ls_get = rt.new_host_fn(move |_this, args| {
        let k = args.first().map(|v| format!("{v:?}")).unwrap_or_default();
        let _ = k;
        Ok(Value::NULL)
    });
    let _ = a_ls_get;
    let ls_set = rt.new_host_fn(|_this, _args| Ok(Value::UNDEFINED));
    rt.set_prop(ls, "getItem", ls_get);
    rt.set_prop(ls, "setItem", ls_set);
    rt.set_global("localStorage", ls);

    // 4. WebCrypto (`crypto.getRandomValues`, `crypto.randomUUID`)
    let crypto = rt.new_object();
    let get_rv = rt.new_host_fn(|_this, args| {
        Ok(args.first().copied().unwrap_or(Value::UNDEFINED))
    });
    rt.set_prop(crypto, "getRandomValues", get_rv);
    rt.set_global("crypto", crypto);

    // 5. Core Document & Element factory via JS wrapper backed by DomArena host ops
    let a_ce = arena.clone();
    rt.register_host_fn("__aeroCreateElement", move |args| {
        let tag = args.first().and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_else(|| "DIV".to_string());
        let id = a_ce.borrow_mut().create_element(&tag);
        Ok(Value::from_i32(id as i32))
    });
    let a_ct_node = arena.clone();
    rt.register_host_fn("__aeroCreateText", move |args| {
        let txt = args.first().and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_default();
        let id = a_ct_node.borrow_mut().create_text(&txt);
        Ok(Value::from_i32(id as i32))
    });
    let a_ap = arena.clone();
    rt.register_host_fn("__aeroAppendChild", move |args| {
        let pid = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let cid = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        a_ap.borrow_mut().append_child(pid, cid);
        Ok(Value::from_i32(cid as i32))
    });
    let a_sa = arena.clone();
    rt.register_host_fn("__aeroSetAttr", move |args| {
        let nid = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let k = args.get(1).and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_default();
        let v = args.get(2).and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_default();
        if let Some(node) = a_sa.borrow_mut().nodes.get_mut(nid) {
            node.attrs.insert(k, v);
        }
        Ok(Value::UNDEFINED)
    });
    let a_qs = arena;
    rt.register_host_fn("__aeroQuerySelector", move |args| {
        let sel = args.first().and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_default();
        match a_qs.borrow().query_selector(&sel) {
            Some(id) => Ok(Value::from_i32(id as i32)),
            None => Ok(Value::NULL),
        }
    });

    let _ = rt.eval(
        r#"
        function __aeroWrapNode(id) {
            if (id === null || id === undefined) return null;
            let el = {
                __nid: id,
                children: [],
                style: {},
                appendChild(child) {
                    __aeroAppendChild(this.__nid, child.__nid);
                    this.children.push(child);
                    return child;
                },
                setAttribute(k, v) { __aeroSetAttr(this.__nid, '' + k, '' + v); },
                addEventListener() {},
                removeEventListener() {},
                querySelector(sel) { return __aeroWrapNode(__aeroQuerySelector(sel)); }
            };
            Object.defineProperty(el, 'id', {
                get() { return this.__id || ''; },
                set(v) { this.__id = '' + v; __aeroSetAttr(this.__nid, 'id', this.__id); }
            });
            return el;
        }
        var document = {
            body: __aeroWrapNode(3),
            head: __aeroWrapNode(2),
            documentElement: __aeroWrapNode(1),
            createElement(tag) { return __aeroWrapNode(__aeroCreateElement(tag)); },
            createTextNode(txt) { return __aeroWrapNode(__aeroCreateText(txt)); },
            getElementById(id) { return __aeroWrapNode(__aeroQuerySelector('#' + id)); },
            querySelector(sel) { return __aeroWrapNode(__aeroQuerySelector(sel)); },
            querySelectorAll(sel) { let r = __aeroQuerySelector(sel); return r !== null ? [__aeroWrapNode(r)] : []; }
        };
        "#,
    );
}
