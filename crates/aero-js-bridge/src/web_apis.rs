//! Browser Web APIs (`fetch`, `Response`, `Headers`, `AbortController`, `URL`,
//! `URLSearchParams`, `TextEncoder`, `TextDecoder`, `atob`/`btoa`,
//! `MutationObserver`, `ResizeObserver`, `IntersectionObserver`, `customElements`,
//! `Event`/`CustomEvent`) hosted on `AeroJS` (`aero-js-api`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};

pub type SharedHttpCallback =
    Rc<dyn Fn(&str, &str, Option<&[u8]>, &[(String, String)]) -> Result<(u16, String, Vec<u8>), String>>;

pub fn install_web_apis(rt: &mut Runtime, http_fn: Option<SharedHttpCallback>) {
    let custom_elems: Rc<RefCell<HashMap<String, Value>>> = Rc::new(RefCell::new(HashMap::new()));

    let ce_def = custom_elems.clone();
    rt.register_host_fn("__aeroCustomElDefine", move |args| {
        let tag = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string().to_lowercase())
            .unwrap_or_default();
        let ctor = args.get(1).copied().unwrap_or(Value::UNDEFINED);
        ce_def.borrow_mut().insert(tag, ctor);
        Ok(Value::UNDEFINED)
    });

    let ce_get = custom_elems;
    rt.register_host_fn("__aeroCustomElGet", move |args| {
        let tag = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string().to_lowercase())
            .unwrap_or_default();
        Ok(ce_get.borrow().get(&tag).copied().unwrap_or(Value::UNDEFINED))
    });

    // fetch bridge
    let http_cb = http_fn;
    rt.register_host_str_fn("__aeroFetchSync", move |args| {
        let url = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let method = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "GET".to_string());
        let headers_raw = args
            .get(2)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let headers: Vec<(String, String)> = headers_raw
            .lines()
            .filter_map(|line| {
                let (k, v) = line.split_once(':')?;
                Some((k.trim().to_string(), v.trim().to_string()))
            })
            .collect();
        let is_hex = args.get(4).is_some_and(|v| v.to_boolean());
        let body_opt = args
            .get(3)
            .filter(|v| !v.is_nullish())
            .and_then(|v| v.as_string())
            .map(|s| {
                let rs = s.to_rust_string();
                if is_hex {
                    let bytes = rs.as_bytes();
                    let mut out = Vec::with_capacity(bytes.len() / 2);
                    for pair in bytes.chunks_exact(2) {
                        if let Ok(s2) = core::str::from_utf8(pair)
                            && let Ok(b) = u8::from_str_radix(s2, 16)
                        {
                            out.push(b);
                        }
                    }
                    out
                } else {
                    rs.into_bytes()
                }
            });
        if let Some(ref cb) = http_cb {
            match cb(&method, &url, body_opt.as_deref(), &headers) {
                Ok((status, _ct, body)) => {
                    let text = String::from_utf8_lossy(&body).into_owned();
                    Ok(format!("{status}\n{text}"))
                }
                Err(e) => Err(e),
            }
        } else {
            Ok("200\n{}".to_string())
        }
    });

    rt.eval(
        r#"
        class Event {
            constructor(type, init) {
                this.type = '' + type;
                this.bubbles = !!(init && init.bubbles);
                this.cancelable = !!(init && init.cancelable);
                this.defaultPrevented = false;
                this.target = null;
                this.currentTarget = null;
            }
            preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
            stopPropagation() {}
            stopImmediatePropagation() {}
        }
        class CustomEvent extends Event {
            constructor(type, init) {
                super(type, init);
                this.detail = init ? init.detail : null;
            }
        }

        if (typeof globalThis.reportError !== 'function') {
            globalThis.reportError = function(err) {
                if (typeof console !== 'undefined' && console.error) console.error(err);
            };
        }
        class AbortSignal {
            constructor() {
                this.aborted = false;
                this.reason = undefined;
                this.onabort = null;
                this.__listeners = new Map();
            }
            addEventListener(type, fn, opts) {
                if (typeof fn !== 'function') return;
                let list = this.__listeners.get(type);
                if (!list) { list = []; this.__listeners.set(type, list); }
                if (!list.some(l => l.fn === fn)) list.push({ fn, once: !!(opts && opts.once) });
            }
            removeEventListener(type, fn) {
                let list = this.__listeners.get(type);
                if (list) this.__listeners.set(type, list.filter(l => l.fn !== fn));
            }
            dispatchEvent(ev) {
                let list = this.__listeners.get(ev && ev.type);
                if (list) {
                    let copy = list.slice();
                    this.__listeners.set(ev.type, list.filter(l => !l.once));
                    for (let l of copy) { try { l.fn.call(this, ev); } catch (_) {} }
                }
                if (ev && ev.type === 'abort' && typeof this.onabort === 'function') {
                    try { this.onabort.call(this, ev); } catch (_) {}
                }
                return true;
            }
            throwIfAborted() {
                if (this.aborted) throw this.reason;
            }
            static abort(reason) {
                let s = new AbortSignal();
                s.aborted = true;
                s.reason = reason === undefined ? new Error('AbortError') : reason;
                return s;
            }
            static timeout(ms) {
                let s = new AbortSignal();
                if (typeof setTimeout === 'function') {
                    setTimeout(() => {
                        if (!s.aborted) {
                            s.aborted = true;
                            s.reason = new Error('TimeoutError');
                            s.dispatchEvent({ type: 'abort', target: s });
                        }
                    }, ms);
                }
                return s;
            }
            static any(signals) {
                let out = new AbortSignal();
                if (signals) {
                    for (let s of signals) {
                        if (!s) continue;
                        if (s.aborted) { out.aborted = true; out.reason = s.reason; return out; }
                        if (typeof s.addEventListener === 'function') {
                            s.addEventListener('abort', () => {
                                if (!out.aborted) {
                                    out.aborted = true;
                                    out.reason = s.reason;
                                    out.dispatchEvent({ type: 'abort', target: out });
                                }
                            }, { once: true });
                        }
                    }
                }
                return out;
            }
        }
        class AbortController {
            constructor() { this.signal = new AbortSignal(); }
            abort(reason) {
                if (this.signal.aborted) return;
                this.signal.aborted = true;
                this.signal.reason = reason === undefined ? new Error('AbortError') : reason;
                this.signal.dispatchEvent({ type: 'abort', target: this.signal });
            }
        }

        class Headers {
            constructor(init) {
                this.__map = new Map();
                if (init) {
                    if (init.__map && typeof init.__map.forEach === 'function') {
                        init.__map.forEach((v, k) => this.__map.set(k, v));
                    } else if (Array.isArray(init)) {
                        for (let i = 0; i < init.length; i++) {
                            let pair = init[i];
                            if (pair && pair.length >= 2) this.append(pair[0], pair[1]);
                        }
                    } else if (typeof init.forEach === 'function') {
                        init.forEach((v, k) => this.__map.set(('' + k).toLowerCase(), '' + v));
                    } else {
                        for (let k of Object.keys(init)) {
                            this.__map.set(('' + k).toLowerCase(), '' + init[k]);
                        }
                    }
                }
            }
            append(k, v) {
                let key = ('' + k).toLowerCase();
                let prev = this.__map.get(key);
                this.__map.set(key, prev !== undefined ? (prev + ', ' + v) : ('' + v));
            }
            get(k) { let v = this.__map.get(('' + k).toLowerCase()); return v === undefined ? null : v; }
            set(k, v) { this.__map.set(('' + k).toLowerCase(), '' + v); }
            has(k) { return this.__map.has(('' + k).toLowerCase()); }
            delete(k) { return this.__map.delete(('' + k).toLowerCase()); }
            forEach(cb, thisArg) { this.__map.forEach((v, k) => cb.call(thisArg, v, k, this)); }
            entries() { return this.__map.entries(); }
            keys() { return this.__map.keys(); }
            values() { return this.__map.values(); }
            [Symbol.iterator]() { return this.__map.entries(); }
        }

        class Blob {
            constructor(parts, opts) {
                let s = '';
                if (parts) {
                    for (let p of parts) {
                        s += (p instanceof Blob) ? p.__data : ('' + p);
                    }
                }
                this.__data = s;
                this.size = s.length;
                this.type = (opts && opts.type) ? ('' + opts.type) : '';
            }
            text() { return Promise.resolve(this.__data); }
            arrayBuffer() {
                let buf = new Uint8Array(this.__data.length);
                for (let i = 0; i < this.__data.length; i++) buf[i] = this.__data.charCodeAt(i) & 0xff;
                return Promise.resolve(buf);
            }
            slice(start, end, type) {
                return new Blob([this.__data.slice(start || 0, end)], { type: type || this.type });
            }
        }
        class File extends Blob {
            constructor(parts, name, opts) {
                super(parts, opts);
                this.name = '' + name;
                this.lastModified = (opts && opts.lastModified !== undefined) ? Number(opts.lastModified) : Date.now();
                this.webkitRelativePath = '';
            }
        }
        class Request {
            constructor(input, init) {
                let src = (input instanceof Request) ? input : null;
                this.url = src ? src.url : ('' + input);
                this.method = ((init && init.method) || (src && src.method) || 'GET').toUpperCase();
                this.headers = new Headers((init && init.headers) || (src && src.headers) || undefined);
                this.body = (init && init.body !== undefined) ? init.body : (src ? src.body : null);
                this.mode = (init && init.mode) || 'cors';
                this.credentials = (init && init.credentials) || 'same-origin';
                this.cache = (init && init.cache) || 'default';
                this.redirect = (init && init.redirect) || 'follow';
                this.signal = (init && init.signal) || new AbortSignal();
            }
            clone() { return new Request(this.url, { method: this.method, headers: this.headers, body: this.body }); }
            text() { return Promise.resolve(this.body == null ? '' : '' + this.body); }
            json() { return this.text().then(t => JSON.parse(t || 'null')); }
            arrayBuffer() { return new Blob([this.body == null ? '' : '' + this.body]).arrayBuffer(); }
        }
        class CSSStyleSheet {
            constructor(opts) {
                this.cssRules = [];
                this.rules = this.cssRules;
                this.disabled = false;
                this.media = (opts && opts.media) || '';
            }
            insertRule(rule, index) {
                let i = (index === undefined) ? 0 : (index | 0);
                if (i < 0 || i > this.cssRules.length) throw new RangeError('Invalid rule index');
                this.cssRules.splice(i, 0, { cssText: '' + rule });
                return i;
            }
            deleteRule(index) {
                let i = index | 0;
                if (i < 0 || i >= this.cssRules.length) throw new RangeError('Invalid rule index');
                this.cssRules.splice(i, 1);
            }
            replaceSync(text) {
                this.cssRules = ('' + text).split('}').map(s => s.trim()).filter(Boolean).map(s => ({ cssText: s + '}' }));
                this.rules = this.cssRules;
            }
            replace(text) {
                this.replaceSync(text);
                return Promise.resolve(this);
            }
        }
        globalThis.CSS = {
            supports(prop, val) { return typeof prop === 'string' && prop.length > 0 && val !== undefined; },
            escape(s) { return ('' + s).replace(/([^\w-])/g, '\\$1'); }
        };
        globalThis.requestIdleCallback = function(cb, opts) {
            return setTimeout(() => cb({ didTimeout: false, timeRemaining: () => 50 }), 0);
        };
        globalThis.cancelIdleCallback = function(id) { clearTimeout(id); };
        globalThis.Image = function Image(w, h) {
            let img = document.createElement('img');
            if (w !== undefined) img.width = w;
            if (h !== undefined) img.height = h;
            img.complete = true;
            return img;
        };
        globalThis.Audio = function Audio(src) {
            let a = document.createElement('audio');
            if (src !== undefined) a.src = '' + src;
            return a;
        };

        class FormData {
            constructor() { this.__entries = []; }
            append(k, v) { this.__entries.push(['' + k, v]); }
            set(k, v) {
                let key = '' + k;
                this.__entries = this.__entries.filter(e => e[0] !== key);
                this.__entries.push([key, v]);
            }
            get(k) {
                let key = '' + k;
                let found = this.__entries.find(e => e[0] === key);
                return found ? found[1] : null;
            }
            has(k) { let key = '' + k; return this.__entries.some(e => e[0] === key); }
            delete(k) { let key = '' + k; this.__entries = this.__entries.filter(e => e[0] !== key); }
            entries() { return this.__entries.slice(); }
            toString() {
                return this.__entries.map(e => encodeURIComponent(e[0]) + '=' + encodeURIComponent('' + e[1])).join('&');
            }
        }

        class ReadableStream {
            constructor(underlyingSource) {
                this.__chunks = [];
                this.__closed = false;
                let self = this;
                if (underlyingSource && typeof underlyingSource.start === 'function') {
                    let ctrl = {
                        enqueue: (c) => { self.__chunks.push(c); },
                        close: () => { self.__closed = true; },
                        error: () => { self.__closed = true; }
                    };
                    underlyingSource.start(ctrl);
                }
            }
            getReader() {
                let self = this;
                return {
                    read() {
                        if (self.__chunks.length > 0) {
                            return Promise.resolve({ value: self.__chunks.shift(), done: false });
                        }
                        return Promise.resolve({ value: undefined, done: true });
                    },
                    releaseLock() {},
                    cancel() { self.__chunks = []; self.__closed = true; return Promise.resolve(); }
                };
            }
        }

        class MessageChannel {
            constructor() {
                let q1 = [], q2 = [];
                let makePort = (inQ, outQ, peer) => ({
                    onmessage: null,
                    __listeners: [],
                    addEventListener(t, fn) { if (t === 'message') this.__listeners.push(fn); },
                    removeEventListener(t, fn) { if (t === 'message') this.__listeners = this.__listeners.filter(f => f !== fn); },
                    start() {},
                    close() {},
                    postMessage(data) {
                        let cloned = structuredClone(data);
                        setTimeout(() => {
                            let ev = { data: cloned, type: 'message', target: peer };
                            if (typeof peer.onmessage === 'function') peer.onmessage(ev);
                            for (let fn of peer.__listeners) fn(ev);
                        }, 0);
                    }
                });
                this.port1 = makePort(q1, q2, null);
                this.port2 = makePort(q2, q1, this.port1);
                // Rebind port1's peer to port2
                let p2 = this.port2;
                this.port1.postMessage = function(data) {
                    let cloned = structuredClone(data);
                    setTimeout(() => {
                        let ev = { data: cloned, type: 'message', target: p2 };
                        if (typeof p2.onmessage === 'function') p2.onmessage(ev);
                        for (let fn of p2.__listeners) fn(ev);
                    });
                };
            }
        }

        function structuredClone(val) {
            if (val === null || typeof val !== 'object') return val;
            if (val instanceof Date) return new Date(val.getTime());
            if (val instanceof Uint8Array) return val.slice();
            if (Array.isArray(val)) return val.map(v => structuredClone(v));
            let out = {};
            for (let k of Object.keys(val)) out[k] = structuredClone(val[k]);
            return out;
        }

        class DOMException extends Error {
            constructor(message, name) {
                super(message === undefined ? '' : '' + message);
                this.name = name || 'Error';
            }
        }

        class Response {
            constructor(body, init) {
                this.__body = body === undefined || body === null ? '' : '' + body;
                this.status = (init && init.status !== undefined) ? init.status : 200;
                this.ok = this.status >= 200 && this.status < 300;
                this.headers = new Headers(init && init.headers);
                let raw = this.__body;
                let bytes = new TextEncoder().encode(raw);
                this.body = new ReadableStream({
                    start(ctrl) {
                        const CHUNK = 65536;
                        for (let off = 0; off < bytes.length; off += CHUNK) {
                            let end = Math.min(off + CHUNK, bytes.length);
                            ctrl.enqueue(bytes.subarray(off, end));
                        }
                        ctrl.close();
                    }
                });
            }
            text() { return Promise.resolve(this.__body); }
            json() { return Promise.resolve(JSON.parse(this.__body)); }
            blob() { return Promise.resolve(new Blob([this.__body])); }
            arrayBuffer() {
                return Promise.resolve(new TextEncoder().encode(this.__body).buffer);
            }
            clone() {
                return new Response(this.__body, { status: this.status, headers: this.headers });
            }
        }

        function fetch(url, init) {
            let reqObj = (url && typeof url === 'object' && typeof url.url === 'string') ? url : null;
            let rawUrlStr = reqObj ? reqObj.url : ('' + url);
            let urlStr = rawUrlStr;
            let method = (init && init.method) ? ('' + init.method).toUpperCase()
                : (reqObj && reqObj.method) ? ('' + reqObj.method).toUpperCase() : 'GET';
            let hdrObj = {};
            let hdrLines = '';
            let rawHeaders = (init && init.headers) ? init.headers : (reqObj && reqObj.headers ? reqObj.headers : null);
            if (rawHeaders) {
                if (rawHeaders.__map && typeof rawHeaders.__map.forEach === 'function') {
                    let parts = [];
                    rawHeaders.__map.forEach((v, k) => {
                        parts.push(k + ': ' + v);
                        hdrObj[k] = v;
                    });
                    hdrLines = parts.join('\n');
                } else {
                    hdrLines = Object.keys(rawHeaders).map(k => {
                        hdrObj[k] = rawHeaders[k];
                        return k + ': ' + rawHeaders[k];
                    }).join('\n');
                }
            }
            if (typeof globalThis.__aeroDispatchSwFetch === 'function') {
                let swResp = globalThis.__aeroDispatchSwFetch(rawUrlStr, method, hdrObj);
                if (swResp) return swResp;
            }
            if (urlStr && !urlStr.includes('://') && !urlStr.startsWith('data:') && !urlStr.startsWith('blob:') && typeof location !== 'undefined' && location.href) {
                try { urlStr = new URL(urlStr, location.href).href; } catch (_) {}
            }
            let rawBody = (init && init.body !== undefined && init.body !== null) ? init.body
                : (reqObj && reqObj.body !== undefined && reqObj.body !== null) ? reqObj.body : null;
            let body = null;
            let bodyIsHex = false;
            if (rawBody !== null) {
                if (rawBody instanceof FormData || (typeof URLSearchParams !== 'undefined' && rawBody instanceof URLSearchParams)) {
                    body = rawBody.toString();
                } else if (rawBody instanceof Blob) {
                    body = rawBody.__data;
                } else if (typeof ReadableStream !== 'undefined' && rawBody instanceof ReadableStream) {
                    let chunks = rawBody.__chunks || [];
                    if (chunks.every(ch => typeof ch === 'string')) {
                        body = chunks.join('');
                    } else {
                        let hex = [];
                        for (let ch of chunks) {
                            if (typeof ch === 'string') {
                                let enc = typeof TextEncoder !== 'undefined' ? new TextEncoder().encode(ch) : [];
                                for (let i = 0; i < enc.length; i++) hex.push((enc[i] < 16 ? '0' : '') + enc[i].toString(16));
                            } else if (ch instanceof ArrayBuffer || ArrayBuffer.isView(ch)) {
                                let u8 = ch instanceof Uint8Array ? ch : (ArrayBuffer.isView(ch) ? new Uint8Array(ch.buffer, ch.byteOffset, ch.byteLength) : new Uint8Array(ch));
                                for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                            }
                        }
                        body = hex.join('');
                        bodyIsHex = true;
                    }
                } else if (rawBody instanceof ArrayBuffer || ArrayBuffer.isView(rawBody)) {
                    let u8 = rawBody instanceof Uint8Array ? rawBody : (ArrayBuffer.isView(rawBody) ? new Uint8Array(rawBody.buffer, rawBody.byteOffset, rawBody.byteLength) : new Uint8Array(rawBody));
                    let hex = [];
                    for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                    body = hex.join('');
                    bodyIsHex = true;
                } else if (typeof rawBody === 'object') {
                    try { body = JSON.stringify(rawBody); } catch (_) { body = '' + rawBody; }
                } else {
                    body = '' + rawBody;
                }
            }
            let raw = __aeroFetchSync(urlStr, method, hdrLines, body, bodyIsHex);
            let nl = raw.indexOf('\n');
            let status = parseInt(nl >= 0 ? raw.slice(0, nl) : raw, 10);
            let respBody = nl >= 0 ? raw.slice(nl + 1) : '';
            return Promise.resolve(new Response(respBody, { status: status }));
        }

        let __aeroMutationObservers = [];
        function __aeroNotifyMutation(type, target, extra) {
            let attrName = (extra && extra.attributeName) ? extra.attributeName : null;
            let rawOld = (extra && extra.oldValue !== undefined) ? extra.oldValue : null;
            for (let oi = 0; oi < __aeroMutationObservers.length; oi++) {
                let obs = __aeroMutationObservers[oi];
                let matchedOpts = null;
                for (let ti = 0; ti < obs.__targets.length; ti++) {
                    let t = obs.__targets[ti];
                    let isDirect = (t.target === target);
                    let isSubtree = !!(t.opts && t.opts.subtree && t.target && t.target.contains && t.target.contains(target));
                    if (!isDirect && !isSubtree) continue;
                    let o = t.opts || {};
                    let want = (type === 'childList' && !!o.childList)
                        || (type === 'attributes' && (!!o.attributes || !!o.attributeOldValue || Array.isArray(o.attributeFilter)))
                        || (type === 'characterData' && (!!o.characterData || !!o.characterDataOldValue))
                        || (!o.childList && !o.attributes && !o.attributeOldValue && !o.characterData && !o.characterDataOldValue && !Array.isArray(o.attributeFilter));
                    if (!want) continue;
                    if (type === 'attributes' && Array.isArray(o.attributeFilter) && !o.attributeFilter.includes(attrName)) continue;
                    matchedOpts = o;
                    break;
                }
                if (matchedOpts) {
                    let rec = {
                        type: type,
                        target: target,
                        addedNodes: (extra && extra.addedNodes) ? extra.addedNodes : [],
                        removedNodes: (extra && extra.removedNodes) ? extra.removedNodes : [],
                        attributeName: attrName,
                        oldValue: ((type === 'attributes' && matchedOpts.attributeOldValue) || (type === 'characterData' && matchedOpts.characterDataOldValue)) ? rawOld : null
                    };
                    obs.__queue.push(rec);
                    if (!obs.__scheduled) {
                        obs.__scheduled = true;
                        let cbObs = obs;
                        Promise.resolve().then(() => {
                            cbObs.__scheduled = false;
                            let batch = cbObs.__queue ? cbObs.__queue.slice() : [];
                            cbObs.__queue = [];
                            if (batch.length > 0 && typeof cbObs.__cb === 'function') cbObs.__cb(batch, cbObs);
                        });
                    }
                }
            }
        }

        class MutationObserver {
            constructor(cb) {
                this.__cb = cb;
                this.__targets = [];
                this.__queue = [];
                this.__scheduled = false;
                __aeroMutationObservers.push(this);
            }
            observe(target, opts) { this.__targets.push({ target: target, opts: opts || {} }); }
            disconnect() { this.__targets = []; this.__queue = []; }
            takeRecords() { return this.__queue.splice(0, this.__queue.length); }
        }
        let __aeroResizeObservers = [];
        let __aeroIntersectionObservers = [];
        class ResizeObserver {
            constructor(cb) { this.__cb = cb; this.__targets = []; __aeroResizeObservers.push(this); }
            observe(target) {
                if (!this.__targets.includes(target)) this.__targets.push(target);
                let self = this;
                Promise.resolve().then(() => {
                    if (!self.__targets.includes(target) || typeof self.__cb !== 'function') return;
                    let rect = target && typeof target.getBoundingClientRect === 'function'
                        ? target.getBoundingClientRect()
                        : { x: 0, y: 0, width: 0, height: 0, top: 0, right: 0, bottom: 0, left: 0 };
                    self.__cb([{ target: target, contentRect: rect }], self);
                });
            }
            unobserve(target) { this.__targets = this.__targets.filter(t => t !== target); }
            disconnect() { this.__targets = []; }
        }
        function __aeroComputeIntersectionEntry(io, target, vpW, vpH) {
            let zeroRect = { x: 0, y: 0, width: 0, height: 0, top: 0, right: 0, bottom: 0, left: 0 };
            let rect = (target && typeof target.getBoundingClientRect === 'function')
                ? target.getBoundingClientRect()
                : zeroRect;
            let root = io.__opts && io.__opts.root;
            let rb = (root && typeof root.getBoundingClientRect === 'function')
                ? root.getBoundingClientRect()
                : { x: 0, y: 0, width: vpW, height: vpH, top: 0, right: vpW, bottom: vpH, left: 0 };
            let hidden = false;
            if (typeof getComputedStyle === 'function' && target && target.nodeType === 1) {
                try {
                    let cs = getComputedStyle(target);
                    if (cs && cs.display === 'none') hidden = true;
                } catch (_) {}
            }
            if (hidden) {
                return {
                    target: target,
                    boundingClientRect: rect,
                    intersectionRect: zeroRect,
                    rootBounds: rb,
                    isIntersecting: false,
                    intersectionRatio: 0.0,
                    time: Date.now()
                };
            }
            let ix0 = Math.max(rect.left, rb.left);
            let iy0 = Math.max(rect.top, rb.top);
            let ix1 = Math.min(rect.right, rb.right);
            let iy1 = Math.min(rect.bottom, rb.bottom);
            let iw = Math.max(0, ix1 - ix0);
            let ih = Math.max(0, iy1 - iy0);
            let hasOverlap = (rect.width === 0 || rect.height === 0)
                ? (rect.left >= rb.left && rect.left <= rb.right && rect.top >= rb.top && rect.top <= rb.bottom)
                : (rect.right > rb.left && rect.left < rb.right && rect.bottom > rb.top && rect.top < rb.bottom);
            let area = rect.width * rect.height;
            let interArea = iw * ih;
            let ratio = area > 0 ? Math.min(1.0, interArea / area) : (hasOverlap ? 1.0 : 0.0);
            let thresholds = Array.isArray(io.__opts && io.__opts.threshold)
                ? io.__opts.threshold
                : [typeof (io.__opts && io.__opts.threshold) === 'number' ? io.__opts.threshold : 0];
            let minT = Math.min.apply(null, thresholds);
            let isInter = hasOverlap && (minT === 0 ? true : ratio >= minT);
            let interRect = isInter
                ? { x: ix0, y: iy0, width: iw, height: ih, top: iy0, right: ix0 + iw, bottom: iy0 + ih, left: ix0 }
                : zeroRect;
            return {
                target: target,
                boundingClientRect: rect,
                intersectionRect: interRect,
                rootBounds: rb,
                isIntersecting: isInter,
                intersectionRatio: isInter ? ratio : 0.0,
                time: Date.now()
            };
        }

        class IntersectionObserver {
            constructor(cb, opts) {
                this.__cb = cb;
                this.__targets = [];
                this.__opts = opts || {};
                this.__records = [];
                this.__lastState = new Map();
                __aeroIntersectionObservers.push(this);
            }
            observe(target) {
                if (!this.__targets.includes(target)) this.__targets.push(target);
                let self = this;
                Promise.resolve().then(() => {
                    if (!self.__targets.includes(target) || typeof self.__cb !== 'function') return;
                    let vpW = (typeof window !== 'undefined' && window.innerWidth) ? window.innerWidth : 1280;
                    let vpH = (typeof window !== 'undefined' && window.innerHeight) ? window.innerHeight : 720;
                    let entry = __aeroComputeIntersectionEntry(self, target, vpW, vpH);
                    self.__lastState.set(target, entry.isIntersecting + ':' + entry.intersectionRatio);
                    self.__cb([entry], self);
                });
            }
            unobserve(target) {
                this.__targets = this.__targets.filter(t => t !== target);
                this.__lastState.delete(target);
            }
            disconnect() {
                this.__targets = [];
                this.__records = [];
                this.__lastState.clear();
            }
            takeRecords() {
                let r = this.__records.slice();
                this.__records.length = 0;
                return r;
            }
        }
        function __aeroNotifyLayoutReflow(vpW, vpH) {
            for (let ro of __aeroResizeObservers) {
                if (ro.__targets.length === 0 || typeof ro.__cb !== 'function') continue;
                let entries = ro.__targets.map(t => ({
                    target: t,
                    contentRect: t && typeof t.getBoundingClientRect === 'function'
                        ? t.getBoundingClientRect()
                        : { x: 0, y: 0, width: vpW, height: vpH, top: 0, right: vpW, bottom: vpH, left: 0 }
                }));
                ro.__cb(entries, ro);
            }
            for (let io of __aeroIntersectionObservers) {
                if (io.__targets.length === 0 || typeof io.__cb !== 'function') continue;
                let changed = [];
                for (let t of io.__targets) {
                    let entry = __aeroComputeIntersectionEntry(io, t, vpW, vpH);
                    let sig = entry.isIntersecting + ':' + entry.intersectionRatio;
                    if (io.__lastState.get(t) !== sig) {
                        io.__lastState.set(t, sig);
                        changed.push(entry);
                    }
                }
                if (changed.length > 0) {
                    io.__cb(changed, io);
                }
            }
        }

        let __aeroCeRegistry = new Map();
        let __aeroCePending = new Map();
        function __aeroCeUpgradeNode(el) {
            if (!el || el.nodeType !== 1 || el.__ceUpgraded) return;
            let tag = el.tagName ? String(el.tagName).toLowerCase() : '';
            let entry = __aeroCeRegistry.get(tag);
            if (!entry) return;
            el.__ceUpgraded = true;
            try {
                if (entry.ctor && entry.ctor.prototype) Object.setPrototypeOf(el, entry.ctor.prototype);
                if (typeof entry.ctor === 'function') {
                    let prev = globalThis.__aeroCeUpgradingEl;
                    globalThis.__aeroCeUpgradingEl = el;
                    try {
                        Reflect.construct(entry.ctor, [], entry.ctor);
                    } finally {
                        globalThis.__aeroCeUpgradingEl = prev;
                    }
                }
            } catch (_) {}
            if (entry.observed && typeof el.attributeChangedCallback === 'function') {
                for (let attr of entry.observed) {
                    let cur = el.getAttribute ? el.getAttribute(attr) : null;
                    if (cur !== null) el.attributeChangedCallback(attr, null, cur);
                }
            }
            if (el.isConnected && typeof el.connectedCallback === 'function') {
                el.connectedCallback();
            }
        }
        function __aeroCeConnected(node) {
            if (!node || node.nodeType !== 1) return;
            let kids = node.childNodes ? node.childNodes.slice() : [];
            let wasUpgraded = !!node.__ceUpgraded;
            __aeroCeUpgradeNode(node);
            if (wasUpgraded && node.__ceUpgraded && node.isConnected && typeof node.connectedCallback === 'function') {
                node.connectedCallback();
            }
            for (let c of kids) __aeroCeConnected(c);
        }
        function __aeroCeDisconnected(node) {
            if (!node || node.nodeType !== 1) return;
            if (node.__ceUpgraded && typeof node.disconnectedCallback === 'function') {
                node.disconnectedCallback();
            }
            if (node.childNodes) {
                for (let c of node.childNodes) __aeroCeDisconnected(c);
            }
        }
        function __aeroCeAttrChanged(el, name, oldVal, newVal) {
            if (!el || !el.__ceUpgraded) return;
            let tag = el.tagName ? String(el.tagName).toLowerCase() : '';
            let entry = __aeroCeRegistry.get(tag);
            if (!entry || !entry.observed.includes(name)) return;
            if (typeof el.attributeChangedCallback === 'function') {
                el.attributeChangedCallback(name, oldVal, newVal);
            }
        }
        var customElements = {
            define(name, ctor) {
                let key = ('' + name).toLowerCase();
                __aeroCustomElDefine(key, ctor);
                let observed = Array.isArray(ctor && ctor.observedAttributes) ? ctor.observedAttributes.slice() : [];
                __aeroCeRegistry.set(key, { ctor: ctor, observed: observed });
                if (typeof document !== 'undefined' && document.documentElement) {
                    if (!globalThis.__aeroCeInitialIndex) {
                        globalThis.__aeroCeInitialIndex = new Map();
                        const stack = [document.documentElement];
                        while (stack.length > 0) {
                            const cur = stack.pop();
                            if (!cur || cur.nodeType !== 1) continue;
                            const tn = cur.tagName ? String(cur.tagName).toLowerCase() : '';
                            if (tn.indexOf('-') !== -1) {
                                let bucket = globalThis.__aeroCeInitialIndex.get(tn);
                                if (!bucket) { bucket = []; globalThis.__aeroCeInitialIndex.set(tn, bucket); }
                                bucket.push(cur);
                            }
                            const kids = cur.children;
                            if (kids && kids.length) {
                                for (let i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
                            }
                        }
                    }
                    const matches = globalThis.__aeroCeInitialIndex.get(key);
                    if (matches) {
                        globalThis.__aeroCeInitialIndex.delete(key);
                        for (let el of matches) __aeroCeUpgradeNode(el);
                    }
                }
                let waiters = __aeroCePending.get(key);
                if (waiters) {
                    __aeroCePending.delete(key);
                    for (let res of waiters) res(ctor);
                }
            },
            get(name) {
                let key = ('' + name).toLowerCase();
                let e = __aeroCeRegistry.get(key);
                return e ? e.ctor : __aeroCustomElGet(key);
            },
            upgrade(root) {
                if (!root) return;
                __aeroCeUpgradeNode(root);
                if (root.childNodes) {
                    for (let c of root.childNodes) this.upgrade(c);
                }
            },
            whenDefined(name) {
                let key = ('' + name).toLowerCase();
                let existing = this.get(key);
                if (existing) return Promise.resolve(existing);
                return new Promise(res => {
                    let arr = __aeroCePending.get(key) || [];
                    arr.push(res);
                    __aeroCePending.set(key, arr);
                });
            }
        };

        class PerformanceObserver {
            constructor(cb) { this.__cb = cb; this.__entries = []; }
            observe(_opts) {}
            disconnect() {}
            takeRecords() { let e = this.__entries; this.__entries = []; return e; }
        }
        PerformanceObserver.supportedEntryTypes = ['mark', 'measure', 'navigation', 'resource', 'paint', 'longtask'];

        class URLSearchParams {
            constructor(init) {
                this.__pairs = [];
                if (typeof init === 'string') {
                    let s = init.startsWith('?') ? init.slice(1) : init;
                    if (s.length > 0) {
                        for (let part of s.split('&')) {
                            let eq = part.indexOf('=');
                            if (eq >= 0) {
                                this.__pairs.push([part.slice(0, eq), part.slice(eq + 1)]);
                            } else {
                                this.__pairs.push([part, '']);
                            }
                        }
                    }
                }
            }
            get(k) {
                let ks = '' + k;
                for (let p of this.__pairs) { if (p[0] === ks) return p[1]; }
                return null;
            }
            getAll(k) {
                let ks = '' + k;
                let out = [];
                for (let p of this.__pairs) { if (p[0] === ks) out.push(p[1]); }
                return out;
            }
            append(k, v) { this.__pairs.push(['' + k, '' + v]); }
            delete(k) {
                let ks = '' + k;
                this.__pairs = this.__pairs.filter(p => p[0] !== ks);
            }
            set(k, v) {
                let ks = '' + k;
                let vs = '' + v;
                let found = false;
                let next = [];
                for (let p of this.__pairs) {
                    if (p[0] === ks) {
                        if (!found) { next.push([ks, vs]); found = true; }
                    } else {
                        next.push(p);
                    }
                }
                if (!found) next.push([ks, vs]);
                this.__pairs = next;
            }
            has(k) { return this.get(k) !== null; }
            entries() { return this.__pairs.map(p => [p[0], p[1]])[Symbol.iterator](); }
            keys() { return this.__pairs.map(p => p[0])[Symbol.iterator](); }
            values() { return this.__pairs.map(p => p[1])[Symbol.iterator](); }
            forEach(fn, thisArg) { for (let p of this.__pairs) fn.call(thisArg, p[1], p[0], this); }
            [Symbol.iterator]() { return this.entries(); }
            toString() { return this.__pairs.map(p => p[0] + '=' + p[1]).join('&'); }
        }

        class URL {
            constructor(url, base) {
                let full = '' + url;
                if (base && !full.includes('://') && !full.startsWith('data:') && !full.startsWith('blob:') && !full.startsWith('about:')) {
                    let b = '' + base;
                    let bp = b.indexOf('://');
                    if (full.startsWith('//')) {
                        let proto = bp >= 0 ? b.slice(0, bp + 1) : 'https:';
                        full = proto + full;
                    } else if (bp >= 0) {
                        let slash = b.indexOf('/', bp + 3);
                        let origin = slash >= 0 ? b.slice(0, slash) : b;
                        if (full.startsWith('/')) {
                            full = origin + full;
                        } else if (full.startsWith('?') || full.startsWith('#')) {
                            let qOrH = full.startsWith('?') ? b.indexOf('?') : b.indexOf('#');
                            let prefix = qOrH >= 0 ? b.slice(0, qOrH) : b;
                            full = prefix + full;
                        } else {
                            let basePath = slash >= 0 ? b.slice(slash) : '/';
                            let qIdx0 = basePath.indexOf('?');
                            if (qIdx0 >= 0) basePath = basePath.slice(0, qIdx0);
                            let hIdx0 = basePath.indexOf('#');
                            if (hIdx0 >= 0) basePath = basePath.slice(0, hIdx0);
                            let lastSlash = basePath.lastIndexOf('/');
                            let dir = lastSlash >= 0 ? basePath.slice(0, lastSlash + 1) : '/';
                            let combined = dir + full;
                            let qPart = '';
                            let qPos = combined.indexOf('?');
                            if (qPos >= 0) { qPart = combined.slice(qPos); combined = combined.slice(0, qPos); }
                            let segs = combined.split('/');
                            let norm = [];
                            for (let s of segs) {
                                if (s === '' || s === '.') continue;
                                if (s === '..') { if (norm.length > 0) norm.pop(); }
                                else norm.push(s);
                            }
                            full = origin + '/' + norm.join('/') + qPart;
                        }
                    }
                }
                this.href = full;
                let protoIdx = full.indexOf('://');
                this.protocol = protoIdx >= 0 ? full.slice(0, protoIdx + 1) : 'https:';
                let rest = protoIdx >= 0 ? full.slice(protoIdx + 3) : full;
                let slashIdx = rest.indexOf('/');
                this.host = slashIdx >= 0 ? rest.slice(0, slashIdx) : rest;
                let colonIdx = this.host.indexOf(':');
                this.hostname = colonIdx >= 0 ? this.host.slice(0, colonIdx) : this.host;
                this.port = colonIdx >= 0 ? this.host.slice(colonIdx + 1) : '';
                let pathAndQ = slashIdx >= 0 ? rest.slice(slashIdx) : '/';
                let hIdx = pathAndQ.indexOf('#');
                this.hash = (hIdx >= 0 && hIdx < pathAndQ.length - 1) ? pathAndQ.slice(hIdx) : '';
                let pathNoHash = hIdx >= 0 ? pathAndQ.slice(0, hIdx) : pathAndQ;
                let qIdx = pathNoHash.indexOf('?');
                this.pathname = qIdx >= 0 ? pathNoHash.slice(0, qIdx) : pathNoHash;
                this.search = (qIdx >= 0 && qIdx < pathNoHash.length - 1) ? pathNoHash.slice(qIdx) : '';
                this.searchParams = new URLSearchParams(this.search);
                this.origin = this.protocol + '//' + this.host;
            }
            toString() { return this.href; }
        }

        class TextEncoder {
            constructor() { this.encoding = 'utf-8'; }
            encode(str) {
                let s = '' + (str === undefined ? '' : str);
                let arr = [];
                for (let i = 0; i < s.length; i++) {
                    let c = s.charCodeAt(i);
                    if (c < 0x80) {
                        arr.push(c);
                    } else if (c < 0x800) {
                        arr.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
                    } else if (c >= 0xd800 && c <= 0xdbff) {
                        if (i + 1 < s.length) {
                            let c2 = s.charCodeAt(i + 1);
                            if (c2 >= 0xdc00 && c2 <= 0xdfff) {
                                let cp = 0x10000 + ((c - 0xd800) << 10) + (c2 - 0xdc00);
                                arr.push(
                                    0xf0 | (cp >> 18),
                                    0x80 | ((cp >> 12) & 0x3f),
                                    0x80 | ((cp >> 6) & 0x3f),
                                    0x80 | (cp & 0x3f)
                                );
                                i++;
                                continue;
                            }
                        }
                        arr.push(0xef, 0xbf, 0xbd);
                    } else if (c >= 0xdc00 && c <= 0xdfff) {
                        arr.push(0xef, 0xbf, 0xbd);
                    } else {
                        arr.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
                    }
                }
                return new Uint8Array(arr);
            }
        }
        class TextDecoder {
            constructor(label, opts) {
                this.encoding = label ? ('' + label).toLowerCase() : 'utf-8';
                this.fatal = !!(opts && opts.fatal);
                this.ignoreBOM = !!(opts && opts.ignoreBOM);
            }
            decode(bytes) {
                if (!bytes) return '';
                if (bytes instanceof ArrayBuffer) {
                    bytes = new Uint8Array(bytes);
                } else if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(bytes) && !(bytes instanceof Uint8Array)) {
                    bytes = new Uint8Array(bytes.buffer, bytes.byteOffset || 0, bytes.byteLength || 0);
                }
                let out = '';
                let i = 0;
                let n = bytes.length || 0;
                if (!this.ignoreBOM && n >= 3 && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) {
                    i = 3;
                }
                while (i < n) {
                    let b0 = bytes[i++];
                    if (b0 < 0x80) {
                        out += String.fromCharCode(b0);
                    } else if ((b0 & 0xe0) === 0xc0 && i < n) {
                        let b1 = bytes[i++];
                        if ((b1 & 0xc0) === 0x80) {
                            let cp = ((b0 & 0x1f) << 6) | (b1 & 0x3f);
                            out += cp >= 0x80 ? String.fromCharCode(cp) : '\ufffd';
                        } else {
                            out += '\ufffd';
                            i--;
                        }
                    } else if ((b0 & 0xf0) === 0xe0 && i + 1 < n) {
                        let b1 = bytes[i++];
                        let b2 = bytes[i++];
                        if ((b1 & 0xc0) === 0x80 && (b2 & 0xc0) === 0x80) {
                            let cp = ((b0 & 0x0f) << 12) | ((b1 & 0x3f) << 6) | (b2 & 0x3f);
                            out += (cp >= 0x800 && !(cp >= 0xd800 && cp <= 0xdfff)) ? String.fromCharCode(cp) : '\ufffd';
                        } else {
                            out += '\ufffd';
                        }
                    } else if ((b0 & 0xf8) === 0xf0 && i + 2 < n) {
                        let b1 = bytes[i++];
                        let b2 = bytes[i++];
                        let b3 = bytes[i++];
                        if ((b1 & 0xc0) === 0x80 && (b2 & 0xc0) === 0x80 && (b3 & 0xc0) === 0x80) {
                            let cp = ((b0 & 0x07) << 18) | ((b1 & 0x3f) << 12) | ((b2 & 0x3f) << 6) | (b3 & 0x3f);
                            if (cp >= 0x10000 && cp <= 0x10ffff) {
                                cp -= 0x10000;
                                out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
                            } else {
                                out += '\ufffd';
                            }
                        } else {
                            out += '\ufffd';
                        }
                    } else {
                        out += '\ufffd';
                    }
                }
                return out;
            }
        }

        class WebSocket {
            constructor(url, protocols) {
                this.url = '' + url;
                this.protocol = Array.isArray(protocols) ? (protocols[0] || '') : (protocols || '');
                this.readyState = 0;
                this.onopen = null;
                this.onmessage = null;
                this.onclose = null;
                this.onerror = null;
                this.__listeners = { open: [], message: [], close: [], error: [] };
                let self = this;
                Promise.resolve().then(() => {
                    self.readyState = 1;
                    let ev = { type: 'open', target: self };
                    if (typeof self.onopen === 'function') self.onopen(ev);
                    for (let fn of self.__listeners.open) fn(ev);
                });
            }
            addEventListener(t, fn) { if (this.__listeners[t]) this.__listeners[t].push(fn); }
            removeEventListener(t, fn) { if (this.__listeners[t]) this.__listeners[t] = this.__listeners[t].filter(f => f !== fn); }
            send(data) { this.__lastSent = data; }
            close(code, reason) {
                this.readyState = 3;
                let ev = { type: 'close', code: code || 1000, reason: reason || '', target: this };
                if (typeof this.onclose === 'function') this.onclose(ev);
                for (let fn of this.__listeners.close) fn(ev);
            }
        }

        let __aeroIdbDbs = new Map();
        var indexedDB = {
            open(name, version) {
                let key = '' + name;
                let isNew = !__aeroIdbDbs.has(key);
                if (isNew) {
                    __aeroIdbDbs.set(key, { name: key, version: version || 1, stores: new Map() });
                }
                let dbRec = __aeroIdbDbs.get(key);
                let db = {
                    name: dbRec.name,
                    version: dbRec.version,
                    createObjectStore(sname) {
                        if (!dbRec.stores.has('' + sname)) dbRec.stores.set('' + sname, new Map());
                        return { name: '' + sname };
                    },
                    transaction(storeNames) {
                        let sname = Array.isArray(storeNames) ? storeNames[0] : ('' + storeNames);
                        let storeMap = dbRec.stores.get(sname) || new Map();
                        dbRec.stores.set(sname, storeMap);
                        return {
                            objectStore() {
                                return {
                                    put(val, k) {
                                        let r = { result: k, onsuccess: null, onerror: null };
                                        storeMap.set('' + k, val);
                                        Promise.resolve().then(() => { if (typeof r.onsuccess === 'function') r.onsuccess({ target: r }); });
                                        return r;
                                    },
                                    get(k) {
                                        let r = { result: storeMap.get('' + k), onsuccess: null, onerror: null };
                                        Promise.resolve().then(() => { if (typeof r.onsuccess === 'function') r.onsuccess({ target: r }); });
                                        return r;
                                    },
                                    delete(k) {
                                        let r = { result: undefined, onsuccess: null, onerror: null };
                                        storeMap.delete('' + k);
                                        Promise.resolve().then(() => { if (typeof r.onsuccess === 'function') r.onsuccess({ target: r }); });
                                        return r;
                                    }
                                };
                            }
                        };
                    }
                };
                let req = { result: db, onupgradeneeded: null, onsuccess: null, onerror: null };
                Promise.resolve().then(() => {
                    if (isNew && typeof req.onupgradeneeded === 'function') req.onupgradeneeded({ target: req });
                    if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
                });
                return req;
            }
        };
        function __aeroIdbSnapshot() {
            let out = {};
            __aeroIdbDbs.forEach((db, name) => {
                let stores = {};
                db.stores.forEach((m, sname) => {
                    let entries = {};
                    m.forEach((v, k) => { entries[k] = v; });
                    stores[sname] = entries;
                });
                out[name] = { version: db.version, stores: stores };
            });
            return JSON.stringify(out);
        }
        function __aeroIdbRestore(json) {
            let data = JSON.parse(json);
            for (let name of Object.keys(data)) {
                let rec = { name: name, version: data[name].version || 1, stores: new Map() };
                for (let sname of Object.keys(data[name].stores || {})) {
                    let m = new Map();
                    let entries = data[name].stores[sname];
                    for (let k of Object.keys(entries)) m.set(k, entries[k]);
                    rec.stores.set(sname, m);
                }
                __aeroIdbDbs.set(name, rec);
            }
        }
        "#,
    )
    .expect("install_web_apis");
}
