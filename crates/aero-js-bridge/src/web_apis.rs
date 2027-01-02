//! Browser Web APIs (`fetch`, `Response`, `Headers`, `AbortController`, `URL`,
//! `URLSearchParams`, `TextEncoder`, `TextDecoder`, `atob`/`btoa`,
//! `MutationObserver`, `ResizeObserver`, `IntersectionObserver`, `customElements`,
//! `Event`/`CustomEvent`) hosted on `AeroJS` (`aero-js-api`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{mpsc, Arc};

use aero_js_api::{Runtime, Value};

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub status_text: String,
    pub final_url: String,
    pub redirected: bool,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub type SharedHttpCallback = Arc<
    dyn Fn(&str, &str, Option<&[u8]>, &[(String, String)]) -> Result<HttpResponse, String>
        + Send
        + Sync,
>;

pub struct FetchCompletion {
    pub id: u64,
    pub result: Result<HttpResponse, String>,
}

pub struct AsyncFetchState {
    pub next_id: u64,
    pub in_flight: usize,
    pub tx: mpsc::Sender<FetchCompletion>,
    pub rx: mpsc::Receiver<FetchCompletion>,
}

impl Default for AsyncFetchState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            next_id: 1,
            in_flight: 0,
            tx,
            rx,
        }
    }
}

pub type SharedAsyncFetchState = Rc<RefCell<AsyncFetchState>>;

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 { TABLE[((b1 & 0x0f) << 2) | (b2 >> 6)] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[b2 & 0x3f] as char } else { '=' });
    }
    out
}

pub fn poll_async_fetches(
    rt: &mut Runtime,
    state: &SharedAsyncFetchState,
    wait_ms: u64,
) -> usize {
    let mut ready = Vec::new();
    {
        let mut st = state.borrow_mut();
        while let Ok(item) = st.rx.try_recv() {
            st.in_flight = st.in_flight.saturating_sub(1);
            ready.push(item);
        }
        if ready.is_empty() && st.in_flight > 0 && wait_ms > 0 {
            if let Ok(item) = st
                .rx
                .recv_timeout(std::time::Duration::from_millis(wait_ms))
            {
                st.in_flight = st.in_flight.saturating_sub(1);
                ready.push(item);
                while let Ok(more) = st.rx.try_recv() {
                    st.in_flight = st.in_flight.saturating_sub(1);
                    ready.push(more);
                }
            }
        }
    }
    let count = ready.len();
    for item in ready {
        let js = match item.result {
            Ok(resp) => {
                let b64 = encode_base64(&resp.body);
                let mut hdrs_json = String::from("[");
                for (idx, (k, v)) in resp.headers.iter().enumerate() {
                    if idx > 0 {
                        hdrs_json.push(',');
                    }
                    hdrs_json.push('[');
                    hdrs_json.push_str(&format!("{:?},{:?}", k, v));
                    hdrs_json.push(']');
                }
                hdrs_json.push(']');
                format!(
                    "if (typeof globalThis.__aeroResolveFetch === 'function') globalThis.__aeroResolveFetch({}, true, {}, {:?}, {:?}, {}, {:?}, {:?}, '');",
                    item.id,
                    resp.status,
                    resp.status_text,
                    resp.final_url,
                    resp.redirected,
                    hdrs_json,
                    b64
                )
            }
            Err(err) => format!(
                "if (typeof globalThis.__aeroResolveFetch === 'function') globalThis.__aeroResolveFetch({}, false, 0, '', '', false, '[]', '', {:?});",
                item.id, err
            ),
        };
        let _ = rt.eval(&js);
    }
    count
}

pub fn install_web_apis(rt: &mut Runtime, http_fn: Option<SharedHttpCallback>) -> SharedAsyncFetchState {
    let async_state: SharedAsyncFetchState = Rc::new(RefCell::new(AsyncFetchState::default()));
    let custom_elems: Rc<RefCell<HashMap<String, Value>>> = Rc::new(RefCell::new(HashMap::new()));

    rt.register_host_bytes_to_str_fn("__aeroTextDecode", |flags, bytes| {
        let ignore_bom = (flags & 1) != 0;
        let fatal = (flags & 2) != 0;
        let slice = if !ignore_bom && bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            &bytes[3..]
        } else {
            bytes
        };
        if fatal {
            core::str::from_utf8(slice)
                .map(|s| s.to_owned())
                .map_err(|_| String::from("TypeError: The encoded data was not valid."))
        } else {
            Ok(String::from_utf8_lossy(slice).into_owned())
        }
    });

    rt.register_host_bytes_to_str_fn("__aeroCompressBytes", |flags, bytes| {
        use std::io::Write;
        let mut out = Vec::new();
        let res = match flags {
            1 => {
                let mut enc = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::default());
                enc.write_all(bytes).and_then(|_| enc.finish().map(|_| ()))
            }
            2 => {
                let mut enc = flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::default());
                enc.write_all(bytes).and_then(|_| enc.finish().map(|_| ()))
            }
            _ => {
                let mut enc = flate2::write::GzEncoder::new(&mut out, flate2::Compression::default());
                enc.write_all(bytes).and_then(|_| enc.finish().map(|_| ()))
            }
        };
        res.map(|_| encode_base64(&out))
            .map_err(|e| format!("TypeError: compression failed: {e}"))
    });

    rt.register_host_bytes_to_str_fn("__aeroDecompressBytes", |flags, bytes| {
        use std::io::Read;
        let mut out = Vec::new();
        let res = match flags {
            1 => {
                let mut dec = flate2::read::ZlibDecoder::new(bytes);
                dec.read_to_end(&mut out)
            }
            2 => {
                let mut dec = flate2::read::DeflateDecoder::new(bytes);
                dec.read_to_end(&mut out)
            }
            _ => {
                let mut dec = flate2::read::GzDecoder::new(bytes);
                dec.read_to_end(&mut out)
            }
        };
        res.map(|_| encode_base64(&out))
            .map_err(|e| format!("TypeError: decompression failed: {e}"))
    });

    let ce_def = custom_elems.clone();
    rt.register_host_fn("__aeroCustomElDefine", move |args| {
        let tag = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string().to_lowercase())
            .unwrap_or_default();
        let ctor = args.get(1).copied().unwrap_or(Value::UNDEFINED);
        if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
            eprintln!("[CE_DEF] {tag}");
        }
        ce_def.borrow_mut().insert(tag, ctor);
        Ok(Value::UNDEFINED)
    });

    rt.register_host_fn("__aeroDbgLog", |args| {
        if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
            let msg: Vec<String> = args
                .iter()
                .map(|v| {
                    if let Some(s) = v.as_string() {
                        s.to_rust_string()
                    } else if let Some(i) = v.as_i32() {
                        i.to_string()
                    } else if let Some(b) = v.as_bool() {
                        b.to_string()
                    } else {
                        format!("{:?}", v)
                    }
                })
                .collect();
            eprintln!("[JS_DBG] {}", msg.join(" "));
        }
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

    // fetch bridge (sync for legacy/XHR-sync + async non-blocking worker for fetch())
    let http_cb = http_fn.clone();
    let http_cb_async = http_fn;
    let async_start = async_state.clone();
    rt.register_host_fn("__aeroFetchStart", move |args| {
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

        let (id, tx) = {
            let mut st = async_start.borrow_mut();
            let id = st.next_id;
            st.next_id += 1;
            st.in_flight += 1;
            (id, st.tx.clone())
        };

        if let Some(cb) = http_cb_async.clone() {
            std::thread::spawn(move || {
                let result = cb(&method, &url, body_opt.as_deref(), &headers);
                let _ = tx.send(FetchCompletion { id, result });
            });
        } else {
            let _ = tx.send(FetchCompletion {
                id,
                result: Err(format!("NetworkError: failed to fetch {url}")),
            });
        }
        Ok(Value::from_i32(id as i32))
    });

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
                Ok(resp) => {
                    let text = String::from_utf8_lossy(&resp.body).into_owned();
                    Ok(format!("{}\n{}", resp.status, text))
                }
                Err(e) => Err(e),
            }
        } else {
            Err(format!("NetworkError: failed to fetch {url}"))
        }
    });

    rt.register_host_fn("__aeroWsProbe", |args| {
        let url_str = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let Some(parsed) = aero_engine::net::Url::parse(&url_str) else {
            return Ok(Value::from_bool(false));
        };
        let default_port = if parsed.scheme.eq_ignore_ascii_case("wss") { 443 } else { 80 };
        let port = if parsed.port == 0 { default_port } else { parsed.port };
        let addr_str = format!("{}:{}", parsed.host, port);
        use std::net::{TcpStream, ToSocketAddrs};
        let ok = addr_str
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.next())
            .is_some_and(|sa| {
                TcpStream::connect_timeout(&sa, std::time::Duration::from_millis(150)).is_ok()
            });
        Ok(Value::from_bool(ok))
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
                this.signal.reason = reason === undefined ? new DOMException('The operation was aborted.', 'AbortError') : reason;
                this.signal.dispatchEvent({ type: 'abort', target: this.signal });
            }
        }

        class Headers {
            constructor(init) {
                this.__map = new Map();
                this.__setCookies = [];
                if (init) {
                    if (init instanceof Headers || (init.__map && typeof init.__map.forEach === 'function')) {
                        init.__map.forEach((v, k) => this.append(k, v));
                        if (Array.isArray(init.__setCookies)) this.__setCookies = init.__setCookies.slice();
                    } else if (Array.isArray(init)) {
                        for (let i = 0; i < init.length; i++) {
                            let pair = init[i];
                            if (pair && pair.length >= 2) this.append(pair[0], pair[1]);
                        }
                    } else if (typeof Symbol !== 'undefined' && typeof init[Symbol.iterator] === 'function') {
                        for (let pair of init) {
                            if (pair && pair.length >= 2) this.append(pair[0], pair[1]);
                        }
                    } else if (typeof init.forEach === 'function') {
                        init.forEach((v, k) => this.append(k, v));
                    } else {
                        for (let k of Object.keys(init)) {
                            this.append(k, init[k]);
                        }
                    }
                }
            }
            append(k, v) {
                let key = ('' + k).trim().toLowerCase();
                let val = ('' + v).trim();
                if (key === 'set-cookie') this.__setCookies.push(val);
                let prev = this.__map.get(key);
                this.__map.set(key, prev !== undefined ? (prev + ', ' + val) : val);
            }
            get(k) { let v = this.__map.get(('' + k).trim().toLowerCase()); return v === undefined ? null : v; }
            getSetCookie() { return this.__setCookies.slice(); }
            set(k, v) {
                let key = ('' + k).trim().toLowerCase();
                let val = ('' + v).trim();
                if (key === 'set-cookie') this.__setCookies = [val];
                this.__map.set(key, val);
            }
            has(k) { return this.__map.has(('' + k).trim().toLowerCase()); }
            delete(k) {
                let key = ('' + k).trim().toLowerCase();
                if (key === 'set-cookie') this.__setCookies = [];
                return this.__map.delete(key);
            }
            forEach(cb, thisArg) {
                for (let k of Array.from(this.__map.keys()).sort()) {
                    cb.call(thisArg, this.__map.get(k), k, this);
                }
            }
            entries() {
                let pairs = Array.from(this.__map.keys()).sort().map(k => [k, this.__map.get(k)]);
                return pairs[Symbol.iterator]();
            }
            keys() { return Array.from(this.__map.keys()).sort()[Symbol.iterator](); }
            values() {
                let vals = Array.from(this.__map.keys()).sort().map(k => this.__map.get(k));
                return vals[Symbol.iterator]();
            }
            [Symbol.iterator]() { return this.entries(); }
        }

        function __aeroToUint8Array(val) {
            if (val === null || val === undefined) return new Uint8Array(0);
            if (val instanceof Uint8Array) return val.slice();
            if (val instanceof ArrayBuffer) return new Uint8Array(val.slice(0));
            if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(val)) {
                return new Uint8Array(val.buffer, val.byteOffset || 0, val.byteLength || 0).slice();
            }
            if (typeof Blob !== 'undefined' && val instanceof Blob) return val.__bytes ? val.__bytes.slice() : new TextEncoder().encode(val.__data || '');
            if (typeof FormData !== 'undefined' && val instanceof FormData) return val.__toMultipart().bytes;
            if (typeof URLSearchParams !== 'undefined' && val instanceof URLSearchParams) return new TextEncoder().encode(val.toString());
            if (typeof ReadableStream !== 'undefined' && val instanceof ReadableStream) {
                let chunks = val.__chunks || [];
                let parts = [];
                let total = 0;
                for (let ch of chunks) {
                    let u = __aeroToUint8Array(ch);
                    parts.push(u);
                    total += u.length;
                }
                let out = new Uint8Array(total);
                let off = 0;
                for (let p of parts) { out.set(p, off); off += p.length; }
                return out;
            }
            return new TextEncoder().encode('' + val);
        }

        class Blob {
            constructor(parts, opts) {
                let bufs = [];
                let total = 0;
                if (parts) {
                    for (let p of parts) {
                        let u = __aeroToUint8Array(p);
                        bufs.push(u);
                        total += u.length;
                    }
                }
                let merged = new Uint8Array(total);
                let off = 0;
                for (let b of bufs) { merged.set(b, off); off += b.length; }
                this.__bytes = merged;
                this.__data = new TextDecoder().decode(merged);
                this.size = merged.length;
                this.type = (opts && opts.type) ? ('' + opts.type).toLowerCase() : '';
            }
            stream() {
                let bytes = this.__bytes ? this.__bytes.slice() : new TextEncoder().encode(this.__data || '');
                return new ReadableStream({
                    start(c) {
                        if (bytes.length > 0) c.enqueue(bytes);
                        c.close();
                    }
                });
            }
            text() { return Promise.resolve(new TextDecoder().decode(this.__bytes)); }
            bytes() { return Promise.resolve(this.__bytes.slice()); }
            arrayBuffer() { return Promise.resolve(this.__bytes.slice().buffer); }
            stream() {
                let u = this.__bytes;
                return new ReadableStream({ start(c) { if (u.length) c.enqueue(u.slice()); c.close(); } });
            }
            slice(start, end, type) {
                return new Blob([this.__bytes.slice(start || 0, end)], { type: type || this.type });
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
                if (src && src.bodyUsed && !(init && init.body !== undefined)) {
                    throw new TypeError('Cannot construct a Request from a Request whose body has already been used');
                }
                this.url = src ? src.url : ('' + input);
                if (this.url && !this.url.includes('://') && !this.url.startsWith('data:') && !this.url.startsWith('blob:') && typeof location !== 'undefined' && location.href) {
                    try { this.url = new URL(this.url, location.href).href; } catch (_) {}
                }
                this.method = ((init && init.method) || (src && src.method) || 'GET').toUpperCase();
                this.headers = new Headers((init && init.headers) || (src && src.headers) || undefined);
                if (init && init.body !== undefined) {
                    this.__rawBody = init.body;
                    this.__bodyBytes = init.body === null ? null : __aeroToUint8Array(init.body);
                    if (init.body !== null && !this.headers.has('content-type')) {
                        if (typeof init.body === 'string') {
                            this.headers.set('content-type', 'text/plain;charset=UTF-8');
                        } else if (typeof Blob !== 'undefined' && init.body instanceof Blob && init.body.type) {
                            this.headers.set('content-type', init.body.type);
                        } else if (typeof URLSearchParams !== 'undefined' && init.body instanceof URLSearchParams) {
                            this.headers.set('content-type', 'application/x-www-form-urlencoded;charset=UTF-8');
                        } else if (typeof FormData !== 'undefined' && init.body instanceof FormData) {
                            let mp = init.body.__toMultipart();
                            this.__bodyBytes = mp.bytes;
                            this.headers.set('content-type', 'multipart/form-data; boundary=' + mp.boundary);
                        }
                    }
                } else if (src) {
                    this.__rawBody = src.__rawBody;
                    this.__bodyBytes = src.__bodyBytes ? src.__bodyBytes.slice() : null;
                } else {
                    this.__rawBody = null;
                    this.__bodyBytes = null;
                }
                this.body = this.__bodyBytes
                    ? new ReadableStream({ start: c => { if (this.__bodyBytes.length) c.enqueue(this.__bodyBytes.slice()); c.close(); } })
                    : null;
                this.bodyUsed = false;
                this.mode = (init && init.mode) || (src && src.mode) || 'cors';
                this.credentials = (init && init.credentials) || (src && src.credentials) || 'same-origin';
                this.cache = (init && init.cache) || (src && src.cache) || 'default';
                this.redirect = (init && init.redirect) || (src && src.redirect) || 'follow';
                this.referrer = (init && init.referrer) || (src && src.referrer) || 'about:client';
                this.referrerPolicy = (init && init.referrerPolicy) || (src && src.referrerPolicy) || '';
                this.keepalive = !!(init && init.keepalive !== undefined ? init.keepalive : (src && src.keepalive));
                this.signal = (init && init.signal) || (src && src.signal) || new AbortSignal();
            }
            clone() {
                if (this.bodyUsed) throw new TypeError('Cannot clone a Request whose body is already used');
                return new Request(this);
            }
            __consumeBytes() {
                if (this.bodyUsed) return Promise.reject(new TypeError('Body already used'));
                this.bodyUsed = true;
                return Promise.resolve(this.__bodyBytes ? this.__bodyBytes.slice() : new Uint8Array(0));
            }
            bytes() { return this.__consumeBytes(); }
            arrayBuffer() { return this.__consumeBytes().then(u => u.buffer); }
            text() { return this.__consumeBytes().then(u => new TextDecoder().decode(u)); }
            json() { return this.text().then(t => JSON.parse(t || 'null')); }
            blob() { return this.__consumeBytes().then(u => new Blob([u], { type: this.headers.get('content-type') || '' })); }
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
            supports(prop, val) {
                if (typeof prop !== 'string' || !prop.trim()) return false;
                if (val === undefined) {
                    let s = prop.trim();
                    if (s.startsWith('(') && s.endsWith(')')) s = s.slice(1, -1).trim();
                    if (s.startsWith('selector(') && s.endsWith(')')) {
                        let sel = s.slice(9, -1).trim();
                        return sel.length > 0 && !sel.includes('::invalid');
                    }
                    let colon = s.indexOf(':');
                    if (colon > 0) {
                        let p = s.slice(0, colon).trim();
                        let v = s.slice(colon + 1).trim();
                        if (p.startsWith('--')) return v.length > 0;
                        return p.length > 0 && v.length > 0;
                    }
                    return false;
                }
                let p = prop.trim();
                let v = ('' + val).trim();
                if (!p || !v) return false;
                if (p.startsWith('--')) return true;
                return true;
            },
            escape(s) { return ('' + s).replace(/([^\w-])/g, '\\$1'); }
        };
        if (typeof globalThis.CompressionStream === 'undefined') {
            function __aeroMakeCodecStream(format, isDecompress) {
                let fmt = String(format || 'gzip').toLowerCase();
                let flag = fmt === 'deflate' ? 1 : (fmt === 'deflate-raw' ? 2 : 0);
                let chunks = [];
                let ctrl = null;
                let closed = false;
                let readable = new ReadableStream({
                    start(c) { ctrl = c; }
                });
                let toU8 = (c) => {
                    if (c instanceof Uint8Array) return c;
                    if (ArrayBuffer.isView(c)) return new Uint8Array(c.buffer, c.byteOffset, c.byteLength);
                    if (c instanceof ArrayBuffer) return new Uint8Array(c);
                    return new TextEncoder().encode(String(c));
                };
                let writable = {
                    getWriter() {
                        return {
                            ready: Promise.resolve(),
                            closed: Promise.resolve(),
                            write(chunk) {
                                if (chunk != null) chunks.push(toU8(chunk));
                                return Promise.resolve();
                            },
                            close() {
                                if (closed) return Promise.resolve();
                                closed = true;
                                try {
                                    let total = 0;
                                    for (let i = 0; i < chunks.length; i++) total += chunks[i].byteLength;
                                    let merged = new Uint8Array(total);
                                    let off = 0;
                                    for (let i = 0; i < chunks.length; i++) {
                                        merged.set(chunks[i], off);
                                        off += chunks[i].byteLength;
                                    }
                                    let b64 = isDecompress
                                        ? __aeroDecompressBytes(flag, merged)
                                        : __aeroCompressBytes(flag, merged);
                                    let bin = atob(b64);
                                    let out = new Uint8Array(bin.length);
                                    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
                                    if (ctrl) {
                                        if (out.byteLength > 0) ctrl.enqueue(out);
                                        ctrl.close();
                                    }
                                    return Promise.resolve();
                                } catch (e) {
                                    if (ctrl) ctrl.error(e);
                                    return Promise.reject(e);
                                }
                            },
                            abort(reason) {
                                if (ctrl) ctrl.error(reason);
                                return Promise.resolve();
                            },
                            releaseLock() {}
                        };
                    },
                    close() { return this.getWriter().close(); },
                    abort(r) { return this.getWriter().abort(r); }
                };
                return { readable, writable };
            }
            globalThis.CompressionStream = class CompressionStream {
                constructor(format) {
                    let s = __aeroMakeCodecStream(format, false);
                    this.format = String(format || 'gzip');
                    this.readable = s.readable;
                    this.writable = s.writable;
                }
            };
            globalThis.DecompressionStream = class DecompressionStream {
                constructor(format) {
                    let s = __aeroMakeCodecStream(format, true);
                    this.format = String(format || 'gzip');
                    this.readable = s.readable;
                    this.writable = s.writable;
                }
            };
        }
        if (typeof globalThis.OffscreenCanvas === 'undefined') {
            globalThis.OffscreenCanvas = class OffscreenCanvas {
                constructor(w, h) {
                    this.width = (w | 0) || 0;
                    this.height = (h | 0) || 0;
                }
                getContext(kind) {
                    if (kind === '2d' && typeof document !== 'undefined') {
                        let c = document.createElement('canvas');
                        c.width = this.width;
                        c.height = this.height;
                        return c.getContext ? c.getContext('2d') : null;
                    }
                    return null;
                }
                transferToImageBitmap() { return { width: this.width, height: this.height, close() {} }; }
                convertToBlob() { return Promise.resolve(new Blob([], { type: 'image/png' })); }
            };
        }
        if (typeof globalThis.createImageBitmap === 'undefined') {
            globalThis.createImageBitmap = function(img) {
                let w = (img && (img.width || img.naturalWidth)) || 1;
                let h = (img && (img.height || img.naturalHeight)) || 1;
                return Promise.resolve({ width: w, height: h, close() {} });
            };
        }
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
            entries() { return this.__entries.slice()[Symbol.iterator](); }
            keys() { return this.__entries.map(e => e[0])[Symbol.iterator](); }
            values() { return this.__entries.map(e => e[1])[Symbol.iterator](); }
            [Symbol.iterator]() { return this.entries(); }
            forEach(fn, thisArg) { for (let e of this.__entries) fn.call(thisArg, e[1], e[0], this); }
            __toMultipart() {
                if (this.__cachedMultipart) return this.__cachedMultipart;
                let boundary = '----AeroFormBoundary7MA4YWxkTrZu0gW';
                let enc = new TextEncoder();
                let parts = [];
                let total = 0;
                let pushBytes = (u) => { parts.push(u); total += u.length; };
                for (let [k, v] of this.__entries) {
                    let safeName = ('' + k).replace(/"/g, '%22');
                    if (typeof Blob !== 'undefined' && v instanceof Blob) {
                        let fname = (v.name !== undefined ? '' + v.name : 'blob').replace(/"/g, '%22');
                        let ctype = v.type || 'application/octet-stream';
                        pushBytes(enc.encode('--' + boundary + '\r\nContent-Disposition: form-data; name="' + safeName + '"; filename="' + fname + '"\r\nContent-Type: ' + ctype + '\r\n\r\n'));
                        pushBytes(v.__bytes ? v.__bytes.slice() : new Uint8Array(0));
                        pushBytes(enc.encode('\r\n'));
                    } else {
                        pushBytes(enc.encode('--' + boundary + '\r\nContent-Disposition: form-data; name="' + safeName + '"\r\n\r\n' + ('' + v) + '\r\n'));
                    }
                }
                pushBytes(enc.encode('--' + boundary + '--\r\n'));
                let out = new Uint8Array(total);
                let off = 0;
                for (let p of parts) { out.set(p, off); off += p.length; }
                this.__cachedMultipart = { boundary, bytes: out };
                return this.__cachedMultipart;
            }
            toString() {
                return this.__entries.map(e => encodeURIComponent(e[0]) + '=' + encodeURIComponent('' + e[1])).join('&');
            }
        }

        class ReadableStream {
            constructor(underlyingSource) {
                this.__chunks = [];
                this.__pendingReads = [];
                this.__closed = false;
                this.__errored = false;
                this.__error = undefined;
                this.__pull = underlyingSource && typeof underlyingSource.pull === 'function' ? underlyingSource.pull : null;
                this.__cancel = underlyingSource && typeof underlyingSource.cancel === 'function' ? underlyingSource.cancel : null;
                this.locked = false;
                let self = this;
                this.__ctrl = {
                    get desiredSize() { return self.__errored ? null : (self.__closed ? 0 : 1); },
                    enqueue: (c) => {
                        if (self.__closed || self.__errored) return;
                        if (self.__pendingReads.length > 0) {
                            let p = self.__pendingReads.shift();
                            p.resolve({ value: c, done: false });
                        } else {
                            self.__chunks.push(c);
                        }
                    },
                    close: () => {
                        if (self.__closed || self.__errored) return;
                        self.__closed = true;
                        while (self.__pendingReads.length > 0) {
                            let p = self.__pendingReads.shift();
                            p.resolve({ value: undefined, done: true });
                        }
                    },
                    error: (e) => {
                        if (self.__closed || self.__errored) return;
                        self.__errored = true;
                        self.__error = e;
                        while (self.__pendingReads.length > 0) {
                            let p = self.__pendingReads.shift();
                            p.reject(e);
                        }
                    }
                };
                if (underlyingSource && typeof underlyingSource.start === 'function') {
                    underlyingSource.start(this.__ctrl);
                }
            }
            getReader() {
                if (this.locked) throw new TypeError('ReadableStream is locked');
                this.locked = true;
                let self = this;
                return {
                    closed: Promise.resolve(),
                    read() {
                        if (self.__errored) return Promise.reject(self.__error);
                        if (self.__chunks.length > 0) {
                            return Promise.resolve({ value: self.__chunks.shift(), done: false });
                        }
                        if (self.__closed) {
                            return Promise.resolve({ value: undefined, done: true });
                        }
                        if (self.__pull) {
                            try { self.__pull(self.__ctrl); } catch (e) { self.__ctrl.error(e); }
                            if (self.__errored) return Promise.reject(self.__error);
                            if (self.__chunks.length > 0) {
                                return Promise.resolve({ value: self.__chunks.shift(), done: false });
                            }
                            if (self.__closed) {
                                return Promise.resolve({ value: undefined, done: true });
                            }
                        }
                        return new Promise((resolve, reject) => {
                            self.__pendingReads.push({ resolve, reject });
                        });
                    },
                    releaseLock() { self.locked = false; },
                    cancel(reason) {
                        self.__chunks = [];
                        self.__closed = true;
                        self.locked = false;
                        while (self.__pendingReads.length > 0) {
                            let p = self.__pendingReads.shift();
                            p.resolve({ value: undefined, done: true });
                        }
                        if (self.__cancel) try { self.__cancel(reason); } catch (_) {}
                        return Promise.resolve();
                    }
                };
            }
            tee() {
                let b1 = this.__chunks.slice();
                let b2 = this.__chunks.slice();
                return [
                    new ReadableStream({ start(c) { for (let x of b1) c.enqueue(x); c.close(); } }),
                    new ReadableStream({ start(c) { for (let x of b2) c.enqueue(x); c.close(); } })
                ];
            }
            pipeTo(dest) {
                let reader = this.getReader();
                let writer = dest && typeof dest.getWriter === 'function' ? dest.getWriter() : null;
                const pump = () => reader.read().then(res => {
                    if (res.done) {
                        reader.releaseLock();
                        return writer && writer.close ? writer.close() : undefined;
                    }
                    return (writer && writer.write ? Promise.resolve(writer.write(res.value)) : Promise.resolve()).then(pump);
                });
                return pump();
            }
            pipeThrough(transform) {
                if (transform && transform.writable && transform.readable) {
                    this.pipeTo(transform.writable);
                    return transform.readable;
                }
                return this;
            }
            [Symbol.asyncIterator]() {
                let reader = this.getReader();
                return {
                    next() { return reader.read(); },
                    return() { reader.releaseLock(); return Promise.resolve({ done: true }); }
                };
            }
        }

        class WritableStream {
            constructor(underlyingSink) {
                this.__sink = underlyingSink || {};
                this.locked = false;
                this.__closed = false;
                let self = this;
                this.__ctrl = { error(e) { self.__closed = true; } };
                if (typeof this.__sink.start === 'function') {
                    this.__sink.start(this.__ctrl);
                }
            }
            getWriter() {
                if (this.locked) throw new TypeError('WritableStream is locked');
                this.locked = true;
                let self = this;
                return {
                    ready: Promise.resolve(),
                    closed: Promise.resolve(),
                    desiredSize: 1,
                    write(chunk) {
                        if (typeof self.__sink.write === 'function') {
                            return Promise.resolve(self.__sink.write(chunk, self.__ctrl));
                        }
                        return Promise.resolve();
                    },
                    close() {
                        self.__closed = true;
                        self.locked = false;
                        if (typeof self.__sink.close === 'function') {
                            return Promise.resolve(self.__sink.close());
                        }
                        return Promise.resolve();
                    },
                    abort(reason) {
                        self.__closed = true;
                        self.locked = false;
                        if (typeof self.__sink.abort === 'function') {
                            return Promise.resolve(self.__sink.abort(reason));
                        }
                        return Promise.resolve();
                    },
                    releaseLock() { self.locked = false; }
                };
            }
            close() { return this.getWriter().close(); }
            abort(r) { return this.getWriter().abort(r); }
        }

        class TransformStream {
            constructor(transformer) {
                let t = transformer || {};
                let outCtrl = null;
                this.readable = new ReadableStream({ start(c) { outCtrl = c; } });
                let txCtrl = {
                    enqueue(c) { if (outCtrl) outCtrl.enqueue(c); },
                    terminate() { if (outCtrl) outCtrl.close(); },
                    error(e) { if (outCtrl) outCtrl.error(e); }
                };
                if (typeof t.start === 'function') t.start(txCtrl);
                this.writable = new WritableStream({
                    write(chunk) {
                        if (typeof t.transform === 'function') return t.transform(chunk, txCtrl);
                        txCtrl.enqueue(chunk);
                    },
                    close() {
                        if (typeof t.flush === 'function') {
                            return Promise.resolve(t.flush(txCtrl)).then(() => txCtrl.terminate());
                        }
                        txCtrl.terminate();
                    }
                });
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

        const __AERO_STATUS_TEXT = {
            200: 'OK', 201: 'Created', 202: 'Accepted', 204: 'No Content',
            206: 'Partial Content', 301: 'Moved Permanently', 302: 'Found',
            304: 'Not Modified', 307: 'Temporary Redirect', 308: 'Permanent Redirect',
            400: 'Bad Request', 401: 'Unauthorized', 403: 'Forbidden', 404: 'Not Found',
            405: 'Method Not Allowed', 408: 'Request Timeout', 429: 'Too Many Requests',
            500: 'Internal Server Error', 502: 'Bad Gateway', 503: 'Service Unavailable', 504: 'Gateway Timeout'
        };

        class Response {
            constructor(body, init) {
                this.__bytes = (body === undefined || body === null)
                    ? new Uint8Array(0)
                    : __aeroToUint8Array(body);
                this.__body = new TextDecoder().decode(this.__bytes);
                this.status = (init && init.status !== undefined) ? init.status : 200;
                this.statusText = (init && init.statusText !== undefined)
                    ? ('' + init.statusText)
                    : '';
                this.ok = this.status >= 200 && this.status < 300;
                this.headers = new Headers(init && init.headers);
                    if (body !== undefined && body !== null && !this.headers.has('content-type')) {
                        if (typeof body === 'string') {
                            this.headers.set('content-type', 'text/plain;charset=UTF-8');
                        } else if (typeof Blob !== 'undefined' && body instanceof Blob && body.type) {
                            this.headers.set('content-type', body.type);
                        } else if (typeof URLSearchParams !== 'undefined' && body instanceof URLSearchParams) {
                            this.headers.set('content-type', 'application/x-www-form-urlencoded;charset=UTF-8');
                        } else if (typeof FormData !== 'undefined' && body instanceof FormData) {
                            let mp = body.__toMultipart();
                            this.__bytes = mp.bytes;
                            this.__body = new TextDecoder().decode(mp.bytes);
                            this.headers.set('content-type', 'multipart/form-data; boundary=' + mp.boundary);
                        }
                    }
                this.url = (init && init.url) ? ('' + init.url) : '';
                this.redirected = !!(init && init.redirected);
                this.type = (init && init.type) || 'basic';
                this.bodyUsed = false;
                let self = this;
                let bytes = this.__bytes;
                let offset = 0;
                const CHUNK = 65536;
                this.body = new ReadableStream({
                    pull(ctrl) {
                        if (offset < bytes.length) {
                            let end = Math.min(offset + CHUNK, bytes.length);
                            ctrl.enqueue(bytes.subarray(offset, end));
                            offset = end;
                        }
                        if (offset >= bytes.length) ctrl.close();
                    }
                });
            }
            __consume() {
                if (this.bodyUsed) return Promise.reject(new TypeError('Body already used'));
                this.bodyUsed = true;
                return Promise.resolve(this.__bytes);
            }
            bytes() { return this.__consume().then(b => b.slice()); }
            arrayBuffer() { return this.__consume().then(b => b.slice().buffer); }
            text() { return this.__consume().then(b => new TextDecoder().decode(b)); }
            json() { return this.text().then(t => JSON.parse(t)); }
            blob() { return this.__consume().then(b => new Blob([b], { type: this.headers.get('content-type') || '' })); }
            formData() {
                return this.text().then(t => {
                    let fd = new FormData();
                    for (let [k, v] of new URLSearchParams(t)) fd.append(k, v);
                    return fd;
                });
            }
            clone() {
                if (this.bodyUsed) throw new TypeError('Cannot clone a Response whose body is already used');
                return new Response(this.__bytes.slice(), {
                    status: this.status,
                    statusText: this.statusText,
                    headers: this.headers,
                    url: this.url,
                    redirected: this.redirected,
                    type: this.type
                });
            }
            static json(data, init) {
                let body = JSON.stringify(data);
                let hdrs = new Headers(init && init.headers);
                if (!hdrs.has('content-type')) hdrs.set('content-type', 'application/json');
                let opts = Object.assign({}, init || {}, { headers: hdrs });
                return new Response(body, opts);
            }
            static error() {
                return new Response(null, { status: 0, statusText: '', type: 'error' });
            }
            static redirect(url, status) {
                let st = status === undefined ? 302 : status;
                return new Response(null, { status: st, headers: { location: '' + url } });
            }
        }

        function __aeroB64ToU8(b64) {
            if (!b64) return new Uint8Array(0);
            let bin = atob(b64);
            let u8 = new Uint8Array(bin.length);
            for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
            return u8;
        }

        globalThis.__aeroPendingFetches = new Map();
        globalThis.__aeroResolveFetch = function(id, ok, status, statusText, finalUrl, redirected, headersJson, bodyB64, errMsg) {
            let entry = globalThis.__aeroPendingFetches.get(id);
            if (!entry) return;
            globalThis.__aeroPendingFetches.delete(id);
            if (entry.aborted) return;
            if (!ok) {
                entry.reject(new TypeError(errMsg || ('Failed to fetch ' + entry.url)));
                return;
            }
            let bytes = __aeroB64ToU8(bodyB64);
            let parsedHdrs = [];
            try {
                let raw = JSON.parse(headersJson || '[]');
                if (Array.isArray(raw)) parsedHdrs = raw;
            } catch (_) {}
            let hdrs = new Headers(parsedHdrs);
            let rType = entry.crossOrigin ? (entry.mode === 'no-cors' ? 'opaque' : 'cors') : 'basic';
            if (entry.redirectMode === 'error' && status >= 300 && status < 400) {
                entry.reject(new TypeError('Unexpected redirect for ' + entry.url));
                return;
            }
            if (entry.redirectMode === 'manual' && status >= 300 && status < 400) {
                rType = 'opaqueredirect';
            }
            let stText = statusText || __AERO_STATUS_TEXT[status] || '';
            entry.resolve(new Response(bytes, {
                status: status,
                statusText: stText,
                headers: hdrs,
                url: finalUrl || entry.url,
                redirected: !!redirected,
                type: rType
            }));
        };

        function fetch(url, init) {
            let reqObj = (url instanceof Request) ? url : ((url && typeof url === 'object' && typeof url.url === 'string') ? url : null);
            if (reqObj && reqObj.bodyUsed && !(init && init.body !== undefined)) {
                return Promise.reject(new TypeError('Cannot fetch a Request whose body has already been used'));
            }
            let rawUrlStr = reqObj ? reqObj.url : ('' + url);
            let urlStr = rawUrlStr;
            if (urlStr && !urlStr.includes('://') && !urlStr.startsWith('data:') && !urlStr.startsWith('blob:') && typeof location !== 'undefined' && location.href) {
                try { urlStr = new URL(urlStr, location.href).href; } catch (_) {}
            }
            let method = ((init && init.method) || (reqObj && reqObj.method) || 'GET').toUpperCase();
            let mode = (init && init.mode) || (reqObj && reqObj.mode) || 'cors';
            let credentials = (init && init.credentials) || (reqObj && reqObj.credentials) || 'same-origin';
            let cacheMode = (init && init.cache) || (reqObj && reqObj.cache) || 'default';
            let redirectMode = (init && init.redirect) || (reqObj && reqObj.redirect) || 'follow';
            let referrerPolicy = (init && init.referrerPolicy) || (reqObj && reqObj.referrerPolicy) || '';
            let signal = (init && init.signal) || (reqObj && reqObj.signal) || null;
            if (cacheMode === 'only-if-cached' && mode !== 'same-origin') {
                return Promise.reject(new TypeError("Request with cache='only-if-cached' requires mode='same-origin'"));
            }
            if (signal && signal.aborted) {
                return Promise.reject(signal.reason !== undefined ? signal.reason : new DOMException('The operation was aborted.', 'AbortError'));
            }

            let hdrs = new Headers((init && init.headers) ? init.headers : (reqObj && reqObj.headers ? reqObj.headers : undefined));
            let sameOrigin = true;
            let sameSite = true;
            let pageOrigin = '';
            try {
                if (typeof location !== 'undefined' && location.href && urlStr.startsWith('http')) {
                    let pu = new URL(location.href);
                    let tu = new URL(urlStr);
                    pageOrigin = pu.origin;
                    sameOrigin = (pu.origin === tu.origin);
                    sameSite = sameOrigin || tu.hostname.endsWith('.' + pu.hostname) || pu.hostname.endsWith('.' + tu.hostname);
                }
            } catch (_) {}
            if (mode === 'same-origin' && !sameOrigin) {
                return Promise.reject(new TypeError('Fetch API cannot load ' + urlStr + ' with mode=same-origin'));
            }
            if (mode === 'no-cors') {
                const safelist = new Set(['accept', 'accept-language', 'content-language', 'content-type']);
                for (let k of Array.from(hdrs.keys())) {
                    if (!safelist.has(k)) hdrs.delete(k);
                }
            }
            if (pageOrigin && (!sameOrigin || (method !== 'GET' && method !== 'HEAD')) && !hdrs.has('origin')) {
                hdrs.set('origin', pageOrigin);
            }
            if (!hdrs.has('sec-fetch-dest')) hdrs.set('sec-fetch-dest', 'empty');
            if (!hdrs.has('sec-fetch-mode')) hdrs.set('sec-fetch-mode', mode);
            if (!hdrs.has('sec-fetch-site')) hdrs.set('sec-fetch-site', sameOrigin ? 'same-origin' : (sameSite ? 'same-site' : 'cross-site'));
            if (!hdrs.has('sec-ch-ua')) hdrs.set('sec-ch-ua', '"Chromium";v="131", "Aero";v="1", "Not_A Brand";v="24"');
            if (!hdrs.has('sec-ch-ua-mobile')) hdrs.set('sec-ch-ua-mobile', '?0');
            if (!hdrs.has('sec-ch-ua-platform')) hdrs.set('sec-ch-ua-platform', '"Linux"');
            if (referrerPolicy !== 'no-referrer' && !hdrs.has('referer') && typeof location !== 'undefined' && location.href && location.href.startsWith('http')) {
                hdrs.set('referer', referrerPolicy === 'origin' ? pageOrigin + '/' : location.href);
            }
            if (credentials === 'omit') {
                hdrs.delete('cookie');
            }
            if ((cacheMode === 'no-store' || cacheMode === 'no-cache' || cacheMode === 'reload') && !hdrs.has('cache-control')) {
                hdrs.set('cache-control', cacheMode === 'no-store' ? 'no-store' : 'no-cache');
            }

            let rawBody = (init && init.body !== undefined) ? init.body
                : (reqObj && reqObj.__bodyBytes !== undefined && reqObj.__bodyBytes !== null) ? reqObj.__bodyBytes
                : (reqObj && reqObj.body !== undefined && reqObj.body !== null) ? reqObj.body : null;
            if (rawBody !== null && rawBody !== undefined) {
                if (rawBody instanceof FormData) {
                    let mp = rawBody.__toMultipart();
                    if (!hdrs.has('content-type')) {
                        hdrs.set('content-type', 'multipart/form-data; boundary=' + mp.boundary);
                    }
                } else if (!hdrs.has('content-type')) {
                    if (typeof rawBody === 'string') {
                        hdrs.set('content-type', 'text/plain;charset=UTF-8');
                    } else if (typeof Blob !== 'undefined' && rawBody instanceof Blob && rawBody.type) {
                        hdrs.set('content-type', rawBody.type);
                    } else if (typeof URLSearchParams !== 'undefined' && rawBody instanceof URLSearchParams) {
                        hdrs.set('content-type', 'application/x-www-form-urlencoded;charset=UTF-8');
                    }
                }
            }
            let hdrObj = {};
            let hdrParts = [];
            hdrs.forEach((v, k) => {
                hdrObj[k] = v;
                hdrParts.push(k + ': ' + v);
            });
            let hdrLines = hdrParts.join('\n');

            if (typeof globalThis.__aeroDispatchSwFetch === 'function') {
                let swResp = globalThis.__aeroDispatchSwFetch(rawUrlStr, method, hdrObj);
                if (swResp) return swResp;
            }
            let body = null;
            let bodyIsHex = false;
            if (rawBody !== null && rawBody !== undefined) {
                if (typeof FormData !== 'undefined' && rawBody instanceof FormData) {
                    let u8 = rawBody.__toMultipart().bytes;
                    let hex = [];
                    for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                    body = hex.join('');
                    bodyIsHex = true;
                } else if (rawBody instanceof ArrayBuffer || ArrayBuffer.isView(rawBody) || rawBody instanceof Blob || (typeof ReadableStream !== 'undefined' && rawBody instanceof ReadableStream)) {
                    let u8 = __aeroToUint8Array(rawBody);
                    let hex = [];
                    for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                    body = hex.join('');
                    bodyIsHex = true;
                } else if (typeof URLSearchParams !== 'undefined' && rawBody instanceof URLSearchParams) {
                    body = rawBody.toString();
                } else if (typeof rawBody === 'object') {
                    try { body = JSON.stringify(rawBody); } catch (_) { body = '' + rawBody; }
                } else {
                    body = '' + rawBody;
                }
            }

            return new Promise((resolve, reject) => {
                let id = __aeroFetchStart(urlStr, method, hdrLines, body, bodyIsHex);
                let entry = { resolve, reject, url: urlStr, mode, redirectMode, crossOrigin: !sameOrigin, aborted: false };
                globalThis.__aeroPendingFetches.set(id, entry);
                if (signal && typeof signal.addEventListener === 'function') {
                    signal.addEventListener('abort', () => {
                        entry.aborted = true;
                        globalThis.__aeroPendingFetches.delete(id);
                        reject(signal.reason !== undefined ? signal.reason : new DOMException('The operation was aborted.', 'AbortError'));
                    }, { once: true });
                }
            });
        }

        let __aeroMutationObservers = [];
        function __aeroHasMutationObservers() {
            return __aeroMutationObservers.length > 0;
        }
        function __aeroNotifyMutation(type, target, extra) {
            if (__aeroMutationObservers.length === 0) return;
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
                    let sz = [{ inlineSize: rect.width, blockSize: rect.height }];
                    self.__cb([{ target: target, contentRect: rect, borderBoxSize: sz, contentBoxSize: sz, devicePixelContentBoxSize: sz }], self);
                });
            }
            unobserve(target) { this.__targets = this.__targets.filter(t => t !== target); }
            disconnect() { this.__targets = []; }
        }
        function __aeroComputeIntersectionEntry(io, target, vpW, vpH, rectFn) {
            let zeroRect = { x: 0, y: 0, width: 0, height: 0, top: 0, right: 0, bottom: 0, left: 0 };
            let getR = rectFn || (n => (n && typeof n.getBoundingClientRect === 'function') ? n.getBoundingClientRect() : zeroRect);
            let rect = target ? getR(target) : zeroRect;
            let root = io.__opts && io.__opts.root;
            let rb = root
                ? getR(root)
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
            let curAnc = target ? target.parentElement : null;
            while (curAnc && curAnc !== root && curAnc !== (typeof document !== 'undefined' ? document.documentElement : null)) {
                if (typeof getComputedStyle === 'function' && typeof curAnc.getBoundingClientRect === 'function') {
                    try {
                        let acs = getComputedStyle(curAnc);
                        let ov = (acs && (acs.overflow || acs.overflowY || acs.overflowX)) || '';
                        if (ov === 'hidden' || ov === 'clip' || ov === 'scroll' || ov === 'auto') {
                            let ar = getR(curAnc);
                            ix0 = Math.max(ix0, ar.left);
                            iy0 = Math.max(iy0, ar.top);
                            ix1 = Math.min(ix1, ar.right);
                            iy1 = Math.min(iy1, ar.bottom);
                        }
                    } catch (_) {}
                }
                curAnc = curAnc.parentElement;
            }
            let iw = Math.max(0, ix1 - ix0);
            let ih = Math.max(0, iy1 - iy0);
            let hasOverlap = (rect.width === 0 || rect.height === 0)
                ? (rect.left >= rb.left && rect.left <= rb.right && rect.top >= rb.top && rect.top <= rb.bottom)
                : (ix1 > ix0 && iy1 > iy0);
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
        for (let [proto, keys] of [
            [MutationObserver.prototype, ['observe', 'disconnect', 'takeRecords']],
            [ResizeObserver.prototype, ['observe', 'unobserve', 'disconnect']],
            [IntersectionObserver.prototype, ['observe', 'unobserve', 'disconnect', 'takeRecords']],
        ]) {
            for (let k of keys) {
                try { Object.defineProperty(proto, k, { enumerable: true }); } catch (_) {}
            }
        }
        let __aeroLastReflowSig = '';
        function __aeroNotifyLayoutReflow(vpW, vpH) {
            let __hasRo = false;
            let __targetCount = 0;
            for (let ro of __aeroResizeObservers) {
                __targetCount += ro.__targets.length;
                if (ro.__targets.length > 0 && typeof ro.__cb === 'function') { __hasRo = true; }
            }
            let __hasIo = false;
            for (let io of __aeroIntersectionObservers) {
                __targetCount += io.__targets.length;
                if (io.__targets.length > 0 && typeof io.__cb === 'function') { __hasIo = true; }
            }
            if (!__hasRo && !__hasIo) return;
            let __rev = (typeof __aeroLiveLayoutRev === 'function') ? __aeroLiveLayoutRev() : 0;
            let __sx = (typeof window !== 'undefined' && window.scrollX) ? window.scrollX : 0;
            let __sy = (typeof window !== 'undefined' && window.scrollY) ? window.scrollY : 0;
            let __sig = __rev + ':' + vpW + ':' + vpH + ':' + __sx + ':' + __sy + ':' + __targetCount;
            if (__aeroLastReflowSig === __sig) return;
            __aeroLastReflowSig = __sig;
            let __rectCache = new Map();
            let __getRect = (node) => {
                let c = __rectCache.get(node);
                if (c) return c;
                let r = (node && typeof node.getBoundingClientRect === 'function')
                    ? node.getBoundingClientRect()
                    : { x: 0, y: 0, width: vpW, height: vpH, top: 0, right: vpW, bottom: vpH, left: 0 };
                __rectCache.set(node, r);
                return r;
            };
            for (let ro of __aeroResizeObservers) {
                if (ro.__targets.length === 0 || typeof ro.__cb !== 'function') continue;
                if (!ro.__lastSize) ro.__lastSize = new WeakMap();
                let changed = [];
                for (let t of ro.__targets) {
                    let rect = __getRect(t);
                    let sig = Math.round(rect.width) + 'x' + Math.round(rect.height);
                    if (ro.__lastSize.get(t) !== sig) {
                        ro.__lastSize.set(t, sig);
                        let sz = [{ inlineSize: rect.width, blockSize: rect.height }];
                        changed.push({ target: t, contentRect: rect, borderBoxSize: sz, contentBoxSize: sz, devicePixelContentBoxSize: sz });
                    }
                }
                if (changed.length > 0) {
                    ro.__cb(changed, ro);
                }
            }
            for (let io of __aeroIntersectionObservers) {
                if (io.__targets.length === 0 || typeof io.__cb !== 'function') continue;
                let changed = [];
                for (let t of io.__targets) {
                    let entry = __aeroComputeIntersectionEntry(io, t, vpW, vpH, __getRect);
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

        class ElementInternals {
            constructor(el) {
                this.__target = el;
                this.__formValue = null;
                this.__validity = {
                    badInput: false, customError: false, patternMismatch: false,
                    rangeOverflow: false, rangeUnderflow: false, stepMismatch: false,
                    tooLong: false, tooShort: false, typeMismatch: false,
                    valueMissing: false, valid: true
                };
                this.__validationMessage = '';
                this.states = new Set();
                this.role = null;
                this.ariaLabel = null;
            }
            get shadowRoot() { return this.__target && this.__target.shadowRoot ? this.__target.shadowRoot : null; }
            get form() { return this.__target && this.__target.closest ? this.__target.closest('form') : null; }
            get validity() { return this.__validity; }
            get validationMessage() { return this.__validationMessage; }
            get willValidate() { return true; }
            setFormValue(val, _state) { this.__formValue = val; }
            setValidity(flags, msg, _anchor) {
                let f = flags || {};
                let keys = ['badInput', 'customError', 'patternMismatch', 'rangeOverflow', 'rangeUnderflow', 'stepMismatch', 'tooLong', 'tooShort', 'typeMismatch', 'valueMissing'];
                let anyBad = false;
                for (let k of keys) {
                    let b = !!f[k];
                    this.__validity[k] = b;
                    if (b) anyBad = true;
                }
                this.__validity.valid = !anyBad;
                this.__validationMessage = anyBad ? (msg === undefined ? 'Invalid' : '' + msg) : '';
            }
            checkValidity() { return this.__validity.valid; }
            reportValidity() { return this.__validity.valid; }
        }
        globalThis.ElementInternals = ElementInternals;

        let __aeroCeRegistry = new Map();
        let __aeroCePending = new Map();
        function __aeroCeLookup(el) {
            if (!el || el.nodeType !== 1) return null;
            let tag = el.tagName ? String(el.tagName).toLowerCase() : '';
            let isAttr = el.getAttribute ? el.getAttribute('is') : null;
            if (isAttr) {
                let e = __aeroCeRegistry.get(String(isAttr).toLowerCase());
                if (e && e.extendsTag === tag) return e;
            }
            let e = __aeroCeRegistry.get(tag);
            if (e && !e.extendsTag) return e;
            return null;
        }
        function __aeroCeUpgradeNodeOnly(el, pendingConnected) {
            if (!el || el.nodeType !== 1) return;
            if (el.__ceUpgraded) {
                if (el.isConnected && typeof el.connectedCallback === 'function') {
                    pendingConnected.push(el);
                }
                return;
            }
            let entry = __aeroCeLookup(el);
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
                pendingConnected.push(el);
            }
        }
        function __aeroCeUpgradeNode(el) {
            let pending = [];
            __aeroCeUpgradeNodeOnly(el, pending);
            for (let n of pending) {
                if (n.isConnected && typeof n.connectedCallback === 'function') {
                    n.connectedCallback();
                }
            }
        }
        function __aeroCeUpgradeSubtree(node) {
            if (!node) return;
            if (node.nodeType === 1) {
                let dummy = [];
                __aeroCeUpgradeNodeOnly(node, dummy);
                if (node.shadowRoot) __aeroCeUpgradeSubtree(node.shadowRoot);
            }
            if (node.nodeType === 1 || node.nodeType === 11) {
                let kids = node.childNodes ? node.childNodes.slice() : [];
                for (let c of kids) __aeroCeUpgradeSubtree(c);
            }
        }
        function __aeroCeCollectConnected(node, pending) {
            if (!node) return;
            if (node.nodeType === 11) {
                let kids = node.childNodes ? node.childNodes.slice() : [];
                for (let c of kids) __aeroCeCollectConnected(c, pending);
                return;
            }
            if (node.nodeType !== 1) return;
            let kids = node.childNodes ? node.childNodes.slice() : [];
            __aeroCeUpgradeNodeOnly(node, pending);
            if (!node.__ceUpgraded && globalThis.__aeroCeInitialIndex) {
                const tn = node.tagName ? String(node.tagName).toLowerCase() : '';
                const isAttr = node.getAttribute ? node.getAttribute('is') : null;
                const key = isAttr ? String(isAttr).toLowerCase() : tn;
                if ((isAttr || tn.indexOf('-') !== -1) && !__aeroCeRegistry.has(key)) {
                    let bucket = globalThis.__aeroCeInitialIndex.get(key);
                    if (!bucket) { bucket = []; globalThis.__aeroCeInitialIndex.set(key, bucket); }
                    if (!bucket.includes(node)) bucket.push(node);
                }
            }
            if (node.shadowRoot) __aeroCeCollectConnected(node.shadowRoot, pending);
            for (let c of kids) __aeroCeCollectConnected(c, pending);
        }
        function __aeroCeConnected(node) {
            let pending = [];
            __aeroCeCollectConnected(node, pending);
            for (let n of pending) {
                if (n.isConnected && typeof n.connectedCallback === 'function') {
                    n.connectedCallback();
                }
            }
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
            let entry = __aeroCeLookup(el);
            if (!entry || !entry.observed.includes(name)) return;
            if (typeof el.attributeChangedCallback === 'function') {
                el.attributeChangedCallback(name, oldVal, newVal);
            }
        }
        var customElements = {
            define(name, ctor, options) {
                let key = ('' + name).toLowerCase();
                let extendsTag = (options && options.extends) ? String(options.extends).toLowerCase() : null;
                __aeroCustomElDefine(key, ctor);
                let observed = Array.isArray(ctor && ctor.observedAttributes) ? ctor.observedAttributes.slice() : [];
                __aeroCeRegistry.set(key, { ctor: ctor, observed: observed, extendsTag: extendsTag });
                if (typeof document !== 'undefined' && document.documentElement) {
                    if (!globalThis.__aeroCeInitialIndex) {
                        globalThis.__aeroCeInitialIndex = new Map();
                        const stack = [document.documentElement];
                        while (stack.length > 0) {
                            const cur = stack.pop();
                            if (!cur || cur.nodeType !== 1) continue;
                            const tn = cur.tagName ? String(cur.tagName).toLowerCase() : '';
                            const isAttr = cur.getAttribute ? cur.getAttribute('is') : null;
                            if (isAttr) {
                                const ik = String(isAttr).toLowerCase();
                                let bucket = globalThis.__aeroCeInitialIndex.get(ik);
                                if (!bucket) { bucket = []; globalThis.__aeroCeInitialIndex.set(ik, bucket); }
                                bucket.push(cur);
                            } else if (tn.indexOf('-') !== -1) {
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
                if (root.shadowRoot) this.upgrade(root.shadowRoot);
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

        class ReportingObserver {
            constructor(cb, opts) { this.__cb = cb; this.__opts = opts || {}; }
            observe() {}
            disconnect() {}
            takeRecords() { return []; }
        }

        class URLSearchParams {
            constructor(init) {
                this.__pairs = [];
                if (typeof init === 'string') {
                    let s = init.startsWith('?') ? init.slice(1) : init;
                    if (s.length > 0) {
                        for (let part of s.split('&')) {
                            let eq = part.indexOf('=');
                            if (eq >= 0) {
                                let k = part.slice(0, eq).replace(/\+/g, ' ');
                                let v = part.slice(eq + 1).replace(/\+/g, ' ');
                                try { k = decodeURIComponent(k); } catch (_) {}
                                try { v = decodeURIComponent(v); } catch (_) {}
                                this.__pairs.push([k, v]);
                            } else {
                                let k = part.replace(/\+/g, ' ');
                                try { k = decodeURIComponent(k); } catch (_) {}
                                this.__pairs.push([k, '']);
                            }
                        }
                    }
                } else if (init instanceof URLSearchParams || Array.isArray(init)) {
                    for (let p of init) {
                        if (p && p.length >= 2) this.__pairs.push(['' + p[0], '' + p[1]]);
                    }
                } else if (init && typeof Symbol !== 'undefined' && typeof init[Symbol.iterator] === 'function') {
                    for (let p of init) {
                        if (p && p.length >= 2) this.__pairs.push(['' + p[0], '' + p[1]]);
                    }
                } else if (init && typeof init === 'object') {
                    for (let k of Object.keys(init)) {
                        this.__pairs.push(['' + k, '' + init[k]]);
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
            toString() {
                return this.__pairs
                    .map(p => encodeURIComponent(p[0]) + '=' + encodeURIComponent(p[1]))
                    .join('&');
            }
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
                let hasScheme = /^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(full);
                if (!full.includes('://') && !hasScheme) {
                    throw new TypeError('Invalid URL: ' + full);
                }
                this.href = full;
                let protoIdx = full.indexOf('://');
                let pathNoHash = '';
                let qIdx = -1;
                if (protoIdx >= 0) {
                    this.protocol = full.slice(0, protoIdx + 1);
                    let rest = full.slice(protoIdx + 3);
                    let slashIdx = rest.indexOf('/');
                    this.host = slashIdx >= 0 ? rest.slice(0, slashIdx) : rest;
                    let colonIdx = this.host.indexOf(':');
                    this.hostname = colonIdx >= 0 ? this.host.slice(0, colonIdx) : this.host;
                    this.port = colonIdx >= 0 ? this.host.slice(colonIdx + 1) : '';
                    let pathAndQ = slashIdx >= 0 ? rest.slice(slashIdx) : '/';
                    let hIdx = pathAndQ.indexOf('#');
                    this.hash = (hIdx >= 0 && hIdx < pathAndQ.length - 1) ? pathAndQ.slice(hIdx) : '';
                    pathNoHash = hIdx >= 0 ? pathAndQ.slice(0, hIdx) : pathAndQ;
                    qIdx = pathNoHash.indexOf('?');
                    this.pathname = qIdx >= 0 ? pathNoHash.slice(0, qIdx) : pathNoHash;
                } else {
                    let schemeColon = full.indexOf(':');
                    this.protocol = full.slice(0, schemeColon + 1).toLowerCase();
                    this.host = '';
                    this.hostname = '';
                    this.port = '';
                    let afterColon = full.slice(schemeColon + 1);
                    let hIdx = afterColon.indexOf('#');
                    this.hash = (hIdx >= 0 && hIdx < afterColon.length - 1) ? afterColon.slice(hIdx) : '';
                    pathNoHash = hIdx >= 0 ? afterColon.slice(0, hIdx) : afterColon;
                    qIdx = pathNoHash.indexOf('?');
                    this.pathname = qIdx >= 0 ? pathNoHash.slice(0, qIdx) : pathNoHash;
                }
                this.search = (qIdx >= 0 && qIdx < pathNoHash.length - 1) ? pathNoHash.slice(qIdx) : '';
                this.searchParams = new URLSearchParams(this.search);
                this.origin = protoIdx >= 0 ? (this.protocol + '//' + this.host) : 'null';
            }
            toString() { return this.href; }
            static canParse(url, base) {
                try {
                    new URL(url, base);
                    return true;
                } catch (_) {
                    return false;
                }
            }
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
                if (typeof __aeroTextDecode === 'function' && (this.encoding === 'utf-8' || this.encoding === 'utf8' || this.encoding === 'unicode-1-1-utf-8')) {
                    let flags = (this.ignoreBOM ? 1 : 0) | (this.fatal ? 2 : 0);
                    return __aeroTextDecode(flags, bytes);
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

        class TextEncoderStream {
            constructor() {
                let enc = new TextEncoder();
                let ts = new TransformStream({
                    transform(chunk, controller) {
                        controller.enqueue(enc.encode(chunk == null ? '' : '' + chunk));
                    }
                });
                this.encoding = 'utf-8';
                this.readable = ts.readable;
                this.writable = ts.writable;
            }
        }

        class TextDecoderStream {
            constructor(label, opts) {
                let dec = new TextDecoder(label, opts);
                let ts = new TransformStream({
                    transform(chunk, controller) {
                        let s = dec.decode(chunk);
                        if (s.length > 0) controller.enqueue(s);
                    }
                });
                this.encoding = dec.encoding;
                this.fatal = dec.fatal;
                this.ignoreBOM = dec.ignoreBOM;
                this.readable = ts.readable;
                this.writable = ts.writable;
            }
        }

        class TrustedHTML {
            constructor(v) { this.__v = '' + v; }
            toString() { return this.__v; }
            toJSON() { return this.__v; }
        }
        class TrustedScript {
            constructor(v) { this.__v = '' + v; }
            toString() { return this.__v; }
            toJSON() { return this.__v; }
        }
        class TrustedScriptURL {
            constructor(v) { this.__v = '' + v; }
            toString() { return this.__v; }
            toJSON() { return this.__v; }
        }
        class TrustedTypePolicy {
            constructor(name, rules) {
                this.name = '' + name;
                this.__rules = rules || {};
            }
            createHTML(input, ...args) {
                let v = typeof this.__rules.createHTML === 'function' ? this.__rules.createHTML(input, ...args) : input;
                return new TrustedHTML(v);
            }
            createScript(input, ...args) {
                let v = typeof this.__rules.createScript === 'function' ? this.__rules.createScript(input, ...args) : input;
                return new TrustedScript(v);
            }
            createScriptURL(input, ...args) {
                let v = typeof this.__rules.createScriptURL === 'function' ? this.__rules.createScriptURL(input, ...args) : input;
                return new TrustedScriptURL(v);
            }
        }
        let __aeroTtPolicies = new Map();
        var trustedTypes = {
            defaultPolicy: null,
            emptyHTML: new TrustedHTML(''),
            emptyScript: new TrustedScript(''),
            createPolicy(name, rules) {
                let n = '' + name;
                let p = new TrustedTypePolicy(n, rules);
                __aeroTtPolicies.set(n, p);
                if (n === 'default') this.defaultPolicy = p;
                return p;
            },
            isHTML(v) { return v instanceof TrustedHTML; },
            isScript(v) { return v instanceof TrustedScript; },
            isScriptURL(v) { return v instanceof TrustedScriptURL; },
            isCspTrustedType(v) { return isCspTrustedType(v); },
            getPropertyType() { return null; },
            getAttributeType() { return null; }
        };
        function isCspTrustedType(v) {
            return v instanceof TrustedHTML || v instanceof TrustedScript || v instanceof TrustedScriptURL;
        }
        globalThis.TextEncoderStream = TextEncoderStream;
        globalThis.TextDecoderStream = TextDecoderStream;
        globalThis.TrustedHTML = TrustedHTML;
        globalThis.TrustedScript = TrustedScript;
        globalThis.TrustedScriptURL = TrustedScriptURL;
        globalThis.TrustedTypePolicy = TrustedTypePolicy;
        globalThis.trustedTypes = trustedTypes;
        globalThis.isCspTrustedType = isCspTrustedType;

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
                let schedule = typeof setTimeout === 'function' ? setTimeout : (fn => Promise.resolve().then(fn));
                schedule(() => {
                    let ok = typeof __aeroWsProbe === 'function' ? __aeroWsProbe(self.url) : true;
                    if (ok) {
                        self.readyState = 1;
                        let ev = { type: 'open', target: self };
                        if (typeof self.onopen === 'function') self.onopen(ev);
                        for (let fn of self.__listeners.open) fn(ev);
                    } else {
                        self.readyState = 3;
                        let eev = { type: 'error', target: self };
                        if (typeof self.onerror === 'function') self.onerror(eev);
                        for (let fn of self.__listeners.error) fn(eev);
                        let cev = { type: 'close', code: 1006, reason: 'Connection failed', wasClean: false, target: self };
                        if (typeof self.onclose === 'function') self.onclose(cev);
                        for (let fn of self.__listeners.close) fn(cev);
                    }
                }, 0);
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

        class IDBKeyRange {
            constructor(lower, upper, lowerOpen, upperOpen) {
                this.lower = lower; this.upper = upper;
                this.lowerOpen = !!lowerOpen; this.upperOpen = !!upperOpen;
            }
            static only(v) { return new IDBKeyRange(v, v, false, false); }
            static lowerBound(l, o) { return new IDBKeyRange(l, undefined, o, true); }
            static upperBound(u, o) { return new IDBKeyRange(undefined, u, true, o); }
            static bound(l, u, lo, uo) { return new IDBKeyRange(l, u, lo, uo); }
            includes() { return true; }
        }
        if (typeof globalThis.IDBKeyRange === 'undefined') globalThis.IDBKeyRange = IDBKeyRange;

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
                    get objectStoreNames() {
                        let names = Array.from(dbRec.stores.keys());
                        names.contains = function(s) { return names.indexOf('' + s) >= 0; };
                        names.item = function(i) { return names[i] || null; };
                        return names;
                    },
                    createObjectStore(sname) {
                        if (!dbRec.stores.has('' + sname)) dbRec.stores.set('' + sname, new Map());
                        return {
                            name: '' + sname,
                            indexNames: [],
                            createIndex(inm) { return { name: '' + inm }; },
                            deleteIndex() {},
                            index(inm) { return { name: '' + inm, get() { return { result: undefined, onsuccess: null }; } }; }
                        };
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
    async_state
}
