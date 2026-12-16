//! Additional Browser WebIDL APIs (`XMLHttpRequest`, `indexedDB`, `BroadcastChannel`,
//! `Worker`, `AudioContext`, `MediaSource`, `attachShadow`, `getComputedStyle`,
//! `matchMedia`, `location`, `history`, `atob`/`btoa`) hosted on `AeroJS`.

use aero_js_api::{Runtime, Value};

pub fn install_extra_web_apis(rt: &mut Runtime) {
    // Real Base64 encode/decode (`btoa` / `atob`)
    rt.register_host_str_fn("btoa", |args| {
        const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let input = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let bytes = input.as_bytes();
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TBL[((n >> 18) & 63) as usize] as char);
            out.push(TBL[((n >> 12) & 63) as usize] as char);
            out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
            out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
        }
        Ok(out)
    });

    rt.register_host_str_fn("atob", |args| {
        let input = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let clean: Vec<u8> = input
            .bytes()
            .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
            .collect();
        let val = |c: u8| -> Result<u32, String> {
            match c {
                b'A'..=b'Z' => Ok((c - b'A') as u32),
                b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
                b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
                b'+' => Ok(62),
                b'/' => Ok(63),
                _ => Err("InvalidCharacterError: invalid base64".to_string()),
            }
        };
        let mut out = Vec::new();
        for chunk in clean.chunks(4) {
            if chunk.len() < 2 {
                break;
            }
            let n0 = val(chunk[0])?;
            let n1 = val(chunk[1])?;
            out.push(((n0 << 2) | (n1 >> 4)) as u8);
            if chunk.len() > 2 {
                let n2 = val(chunk[2])?;
                out.push((((n1 & 0xF) << 4) | (n2 >> 2)) as u8);
                if chunk.len() > 3 {
                    let n3 = val(chunk[3])?;
                    out.push((((n2 & 0x3) << 6) | n3) as u8);
                }
            }
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    });

    let _ = Value::UNDEFINED;
    rt.eval(
        r#"
        var location = new URL('https://aero.local/');
        var history = {
            length: 1,
            state: null,
            pushState(state, _t, url) { this.state = state; this.length = this.length + 1; if (url) location = new URL('' + url, location.href); },
            replaceState(state, _t, url) { this.state = state; if (url) location = new URL('' + url, location.href); },
            back() {},
            forward() {}
        };
        function getComputedStyle(el) {
            let st = (el && el.style) ? el.style : {};
            let tag = (el && el.tagName) ? String(el.tagName).toLowerCase() : 'div';
            let defaultDisplay = (tag === 'span' || tag === 'a' || tag === 'strong' || tag === 'em' || tag === 'b' || tag === 'i')
                ? 'inline'
                : (tag === 'script' || tag === 'style' || tag === 'head' || tag === 'meta' || tag === 'link')
                    ? 'none'
                    : 'block';
            let defaults = {
                display: defaultDisplay,
                visibility: 'visible',
                opacity: '1',
                position: 'static',
                color: 'rgb(0, 0, 0)',
                backgroundColor: 'rgba(0, 0, 0, 0)',
                fontSize: '16px',
                fontFamily: 'sans-serif',
                pointerEvents: 'auto',
                zIndex: 'auto'
            };
            let out = Object.assign({}, defaults, st);
            if (el && el.hidden) out.display = 'none';
            out.getPropertyValue = function(prop) {
                let k = String(prop || '');
                let camel = k.replace(/-([a-z])/g, function(_, c) { return c.toUpperCase(); });
                if (this[k] !== undefined && this[k] !== '') return String(this[k]);
                if (this[camel] !== undefined && this[camel] !== '') return String(this[camel]);
                return '';
            };
            return out;
        }
        var __aeroClipboardText = '';
        if (typeof navigator === 'object' && navigator) {
            navigator.clipboard = {
                writeText(t) { __aeroClipboardText = '' + t; return Promise.resolve(); },
                readText() { return Promise.resolve(__aeroClipboardText); }
            };
        }
        if (typeof window === 'object' && window) {
            window.scrollX = 0;
            window.scrollY = 0;
            window.scrollTo = function(x, y) {
                if (typeof x === 'object' && x) { window.scrollX = x.left || 0; window.scrollY = x.top || 0; }
                else { window.scrollX = +x || 0; window.scrollY = +y || 0; }
            };
            window.scrollBy = function(dx, dy) { window.scrollX += (+dx || 0); window.scrollY += (+dy || 0); };
        }
        function matchMedia(q) { return { matches: false, media: '' + q, addEventListener() {}, removeEventListener() {} }; }

        class XMLHttpRequest {
            constructor() {
                this.readyState = 0;
                this.status = 0;
                this.responseText = '';
                this.__url = '';
                this.__method = 'GET';
                this.onload = null;
            }
            open(method, url) { this.__method = '' + method; this.__url = '' + url; this.readyState = 1; }
            setRequestHeader() {}
            send() {
                let raw = __aeroFetchSync(this.__url, this.__method);
                let nl = raw.indexOf('\n');
                this.status = parseInt(nl >= 0 ? raw.slice(0, nl) : raw, 10);
                this.responseText = nl >= 0 ? raw.slice(nl + 1) : '';
                this.readyState = 4;
                if (typeof this.onload === 'function') this.onload();
            }
        }

        var __aeroChannels = new Map();
        class BroadcastChannel {
            constructor(name) {
                this.name = '' + name;
                this.onmessage = null;
                let list = __aeroChannels.get(this.name);
                if (!list) { list = []; __aeroChannels.set(this.name, list); }
                list.push(this);
            }
            postMessage(data) {
                let list = __aeroChannels.get(this.name) || [];
                for (let ch of list) {
                    if (ch !== this && typeof ch.onmessage === 'function') {
                        ch.onmessage({ data: data });
                    }
                }
            }
            close() {}
        }

        class Worker {
            constructor(scriptUrl) { this.scriptUrl = '' + scriptUrl; this.onmessage = null; }
            postMessage() {}
            terminate() {}
        }

        var __aeroIdbStores = new Map();
        var indexedDB = {
            open(name) {
                let storeMap = __aeroIdbStores.get(name);
                if (!storeMap) { storeMap = new Map(); __aeroIdbStores.set(name, storeMap); }
                let db = {
                    name: '' + name,
                    createObjectStore(sname) {
                        let m = new Map();
                        storeMap.set(sname, m);
                        return { put(v, k) { m.set(k, v); }, get(k) { return { result: m.get(k) }; } };
                    },
                    transaction(sname) {
                        let m = storeMap.get(sname);
                        if (!m) { m = new Map(); storeMap.set(sname, m); }
                        return {
                            objectStore() {
                                return {
                                    put(v, k) { m.set(k, v); return { result: k, onsuccess: null }; },
                                    get(k) { return { result: m.get(k), onsuccess: null }; },
                                    delete(k) { m.delete(k); return { onsuccess: null }; }
                                };
                            }
                        };
                    }
                };
                let req = { result: db, onupgradeneeded: null, onsuccess: null };
                Promise.resolve().then(() => {
                    if (typeof req.onupgradeneeded === 'function') req.onupgradeneeded({ target: req });
                    if (typeof req.onsuccess === 'function') req.onsuccess({ target: req });
                });
                return req;
            }
        };

        class AudioContext {
            constructor() { this.destination = {}; this.sampleRate = 48000; }
            createGain() { return { gain: { value: 1 }, connect() {} }; }
            createOscillator() { return { frequency: { value: 440 }, connect() {}, start() {}, stop() {} }; }
        }
        class MediaSource {
            constructor() { this.readyState = 'open'; this.sourceBuffers = []; }
            static isTypeSupported() { return true; }
            addSourceBuffer() { let sb = { appendBuffer() {}, updating: false }; this.sourceBuffers.push(sb); return sb; }
            endOfStream() { this.readyState = 'ended'; }
        }
        "#,
    )
    .expect("install_extra_web_apis");
}
