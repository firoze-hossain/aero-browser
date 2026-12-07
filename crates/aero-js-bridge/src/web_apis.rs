//! Browser Web APIs (`fetch`, `Response`, `Headers`, `AbortController`, `URL`,
//! `URLSearchParams`, `TextEncoder`, `TextDecoder`, `atob`/`btoa`,
//! `MutationObserver`, `ResizeObserver`, `IntersectionObserver`, `customElements`,
//! `Event`/`CustomEvent`) hosted on `AeroJS` (`aero-js-api`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};

pub type SharedHttpCallback = Rc<dyn Fn(&str, &str) -> Result<(u16, String, Vec<u8>), String>>;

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
        if let Some(ref cb) = http_cb {
            match cb(&method, &url) {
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

    let _ = rt.eval(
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

        class AbortSignal {
            constructor() { this.aborted = false; this.reason = undefined; }
        }
        class AbortController {
            constructor() { this.signal = new AbortSignal(); }
            abort(reason) {
                this.signal.aborted = true;
                this.signal.reason = reason === undefined ? new Error('AbortError') : reason;
            }
        }

        class Headers {
            constructor(init) {
                this.__map = new Map();
                if (init) {
                    for (let k of Object.keys(init)) {
                        this.__map.set(('' + k).toLowerCase(), '' + init[k]);
                    }
                }
            }
            get(k) { let v = this.__map.get(('' + k).toLowerCase()); return v === undefined ? null : v; }
            set(k, v) { this.__map.set(('' + k).toLowerCase(), '' + v); }
            has(k) { return this.__map.has(('' + k).toLowerCase()); }
            delete(k) { return this.__map.delete(('' + k).toLowerCase()); }
        }

        class Response {
            constructor(body, init) {
                this.__body = body === undefined || body === null ? '' : '' + body;
                this.status = (init && init.status) ? init.status : 200;
                this.ok = this.status >= 200 && this.status < 300;
                this.headers = new Headers(init && init.headers);
            }
            text() { return Promise.resolve(this.__body); }
            json() { return Promise.resolve(JSON.parse(this.__body)); }
            arrayBuffer() {
                let buf = new Uint8Array(this.__body.length);
                for (let i = 0; i < this.__body.length; i++) {
                    buf[i] = this.__body.charCodeAt(i) & 0xff;
                }
                return Promise.resolve(buf);
            }
        }

        function fetch(url, init) {
            let method = (init && init.method) ? ('' + init.method).toUpperCase() : 'GET';
            let raw = __aeroFetchSync('' + url, method);
            let nl = raw.indexOf('\n');
            let status = parseInt(nl >= 0 ? raw.slice(0, nl) : raw, 10);
            let body = nl >= 0 ? raw.slice(nl + 1) : '';
            return Promise.resolve(new Response(body, { status: status }));
        }

        class MutationObserver {
            constructor(cb) { this.__cb = cb; this.__targets = []; }
            observe(target, opts) { this.__targets.push({ target: target, opts: opts }); }
            disconnect() { this.__targets = []; }
            takeRecords() { return []; }
        }
        class ResizeObserver {
            constructor(cb) { this.__cb = cb; this.__targets = []; }
            observe(target) { this.__targets.push(target); }
            unobserve(target) { this.__targets = this.__targets.filter(t => t !== target); }
            disconnect() { this.__targets = []; }
        }
        class IntersectionObserver {
            constructor(cb) { this.__cb = cb; this.__targets = []; }
            observe(target) { this.__targets.push(target); }
            unobserve(target) { this.__targets = this.__targets.filter(t => t !== target); }
            disconnect() { this.__targets = []; }
            takeRecords() { return []; }
        }

        var customElements = {
            define(name, ctor) { __aeroCustomElDefine('' + name, ctor); },
            get(name) { return __aeroCustomElGet('' + name); },
            whenDefined(name) { return Promise.resolve(__aeroCustomElGet('' + name)); }
        };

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
                for (let p of this.__pairs) { if (p[0] === k) return p[1]; }
                return null;
            }
            set(k, v) {
                for (let p of this.__pairs) { if (p[0] === k) { p[1] = '' + v; return; } }
                this.__pairs.push(['' + k, '' + v]);
            }
            has(k) { return this.get(k) !== null; }
            toString() { return this.__pairs.map(p => p[0] + '=' + p[1]).join('&'); }
        }

        class URL {
            constructor(url, base) {
                let full = '' + url;
                if (base && !full.includes('://')) {
                    let b = '' + base;
                    full = (b.endsWith('/') ? b.slice(0, b.length - 1) : b) + (full.startsWith('/') ? full : '/' + full);
                }
                this.href = full;
                let protoIdx = full.indexOf('://');
                this.protocol = protoIdx >= 0 ? full.slice(0, protoIdx + 1) : 'https:';
                let rest = protoIdx >= 0 ? full.slice(protoIdx + 3) : full;
                let slashIdx = rest.indexOf('/');
                this.host = slashIdx >= 0 ? rest.slice(0, slashIdx) : rest;
                this.hostname = this.host;
                let pathAndQ = slashIdx >= 0 ? rest.slice(slashIdx) : '/';
                let qIdx = pathAndQ.indexOf('?');
                this.pathname = qIdx >= 0 ? pathAndQ.slice(0, qIdx) : pathAndQ;
                this.search = qIdx >= 0 ? pathAndQ.slice(qIdx) : '';
                this.searchParams = new URLSearchParams(this.search);
                this.origin = this.protocol + '//' + this.host;
            }
            toString() { return this.href; }
        }

        class TextEncoder {
            encode(str) {
                let s = '' + (str === undefined ? '' : str);
                let out = new Uint8Array(s.length);
                for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i) & 0xff;
                return out;
            }
        }
        class TextDecoder {
            decode(bytes) {
                if (!bytes) return '';
                let s = '';
                for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
                return s;
            }
        }
        "#,
    );
}
