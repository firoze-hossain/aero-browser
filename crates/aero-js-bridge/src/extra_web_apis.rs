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
        let mut bytes = Vec::with_capacity(input.len());
        for ch in input.chars() {
            if (ch as u32) > 0xFF {
                return Err("InvalidCharacterError: The string to be encoded contains characters outside of the Latin1 range.".to_string());
            }
            bytes.push(ch as u8);
        }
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
        Ok(out.into_iter().map(char::from).collect())
    });

    // Host-backed persistent IndexedDB storage is registered by storage::install_storage_apis.
    // Real isolated AeroJS Worker evaluation host hook
    rt.register_host_str_fn("__aeroWorkerEval", |args| {
        let script = args.first().and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_default();
        let msg_json = args.get(1).and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_else(|| "null".to_owned());
        let mut wrt = Runtime::new();
        let wrapper = format!(
            "var __out = []; var self = globalThis;\n\
             self.postMessage = function(d) {{ __out.push(JSON.stringify(d)); }};\n\
             var postMessage = self.postMessage;\n\
             if (typeof self.performance === 'undefined') {{ self.performance = {{ now: function() {{ return Date.now(); }} }}; }}\n\
             if (typeof self.trustedTypes === 'undefined') {{\n\
               self.TrustedHTML = function(v) {{ this.__v = '' + v; }};\n\
               self.TrustedScript = function(v) {{ this.__v = '' + v; }};\n\
               self.TrustedScriptURL = function(v) {{ this.__v = '' + v; }};\n\
               self.trustedTypes = {{\n\
                 defaultPolicy: null,\n\
                 createPolicy: function(n, r) {{ return {{ name: '' + n, createHTML: function(x) {{ return new self.TrustedHTML(r && r.createHTML ? r.createHTML(x) : x); }}, createScript: function(x) {{ return new self.TrustedScript(r && r.createScript ? r.createScript(x) : x); }}, createScriptURL: function(x) {{ return new self.TrustedScriptURL(r && r.createScriptURL ? r.createScriptURL(x) : x); }} }}; }},\n\
                 isHTML: function(v) {{ return v instanceof self.TrustedHTML; }},\n\
                 isScript: function(v) {{ return v instanceof self.TrustedScript; }},\n\
                 isScriptURL: function(v) {{ return v instanceof self.TrustedScriptURL; }},\n\
                 isCspTrustedType: function(v) {{ return self.isCspTrustedType(v); }},\n\
                 getPropertyType: function() {{ return null; }},\n\
                 getAttributeType: function() {{ return null; }}\n\
               }};\n\
               self.isCspTrustedType = function(v) {{ return v instanceof self.TrustedHTML || v instanceof self.TrustedScript || v instanceof self.TrustedScriptURL; }};\n\
             }}\n\
             {script}\n\
             if (typeof self.onmessage === 'function') {{ self.onmessage({{ data: JSON.parse({msg_json:?}) }}); }}\n\
             JSON.stringify(__out);"
        );
        wrt.eval_formatted(&wrapper)
    });

    let _ = Value::UNDEFINED;
    rt.eval(
        r#"
        var location = new URL('https://aero.local/');
        globalThis.__aeroSpaEvents = globalThis.__aeroSpaEvents || [];
        globalThis.__aeroRecordSpaEvent = function(kind, url) {
            let t = (typeof document !== 'undefined' && typeof document.title === 'string') ? document.title : '';
            globalThis.__aeroSpaEvents.push({ kind: kind, url: '' + url, title: t });
        };
        var history = {
            __entries: [{ state: null, href: 'https://aero.local/' }],
            __idx: 0,
            get length() { return this.__entries.length; },
            get state() { return this.__entries[this.__idx] ? this.__entries[this.__idx].state : null; },
            __applyUrl(url) {
                if (url === undefined || url === null) return location.href;
                let u = new URL('' + url, location.href);
                globalThis.__aeroSuppressNav = true;
                try {
                    location.href = u.href;
                    if (location.pathname !== u.pathname) {
                        location.pathname = u.pathname;
                        location.search = u.search;
                        location.hash = u.hash;
                    }
                } finally {
                    globalThis.__aeroSuppressNav = false;
                }
                return u.href;
            },
            pushState(state, title, url) {
                let targetHref = (url !== undefined && url !== null)
                    ? new URL('' + url, location.href).href
                    : location.href;
                if (new URL(targetHref).origin !== location.origin) {
                    throw new DOMException("Failed to execute 'pushState' on 'History': cross-origin URL", 'SecurityError');
                }
                this.__applyUrl(targetHref);
                if (typeof title === 'string' && title.length > 0 && typeof document !== 'undefined') {
                    try { document.title = title; } catch (_) {}
                }
                this.__entries = this.__entries.slice(0, this.__idx + 1);
                this.__entries.push({ state: state === undefined ? null : state, href: location.href });
                this.__idx = this.__entries.length - 1;
                globalThis.__aeroRecordSpaEvent('push', location.href);
            },
            replaceState(state, title, url) {
                let targetHref = (url !== undefined && url !== null)
                    ? new URL('' + url, location.href).href
                    : location.href;
                if (new URL(targetHref).origin !== location.origin) {
                    throw new DOMException("Failed to execute 'replaceState' on 'History': cross-origin URL", 'SecurityError');
                }
                this.__applyUrl(targetHref);
                if (typeof title === 'string' && title.length > 0 && typeof document !== 'undefined') {
                    try { document.title = title; } catch (_) {}
                }
                this.__entries[this.__idx] = { state: state === undefined ? null : state, href: location.href };
                globalThis.__aeroRecordSpaEvent('replace', location.href);
            },
            __traverseTo(nextIdx, emitToHost) {
                if (nextIdx < 0 || nextIdx >= this.__entries.length) return false;
                let prevHref = location.href;
                this.__idx = nextIdx;
                let entry = this.__entries[nextIdx];
                this.__applyUrl(entry.href);
                if (typeof globalThis.dispatchEvent === 'function' && typeof CustomEvent === 'function') {
                    let ev = new CustomEvent('popstate', { detail: entry.state });
                    ev.state = entry.state;
                    globalThis.dispatchEvent(ev);
                    let pNoHash = prevHref.split('#')[0];
                    let nNoHash = entry.href.split('#')[0];
                    if (pNoHash === nNoHash && prevHref !== entry.href) {
                        let hev = new CustomEvent('hashchange', { detail: { oldURL: prevHref, newURL: entry.href } });
                        hev.oldURL = prevHref;
                        hev.newURL = entry.href;
                        globalThis.dispatchEvent(hev);
                    }
                }
                if (emitToHost) {
                    globalThis.__aeroRecordSpaEvent('sync', entry.href);
                }
                return true;
            },
            go(delta) {
                let d = delta | 0;
                if (d === 0) {
                    location.reload();
                    return;
                }
                let next = this.__idx + d;
                this.__traverseTo(next, true);
            },
            back() { this.go(-1); },
            forward() { this.go(1); }
        };
        const __aeroCamelCache = new Map();
        function __aeroCamelCase(k) {
            let cached = __aeroCamelCache.get(k);
            if (cached !== undefined) return cached;
            if (k.indexOf('-') === -1) {
                __aeroCamelCache.set(k, k);
                return k;
            }
            let res = '';
            let up = false;
            for (let i = 0; i < k.length; i++) {
                let ch = k[i];
                if (ch === '-') {
                    up = true;
                } else if (up) {
                    res += ch.toUpperCase();
                    up = false;
                } else {
                    res += ch;
                }
            }
            __aeroCamelCache.set(k, res);
            return res;
        }
        let __aeroCsCache = new Map();
        let __aeroCsCacheKey = '';
        let __aeroCsDefaults = {
            visibility: 'visible',
            opacity: '1',
            position: 'static',
            color: 'rgb(0, 0, 0)',
            backgroundColor: 'rgba(0, 0, 0, 0)',
            fontSize: '16px',
            fontFamily: 'sans-serif',
            pointerEvents: 'auto',
            zIndex: 'auto',
            direction: 'ltr',
            boxSizing: 'content-box',
            overflow: 'visible',
            overflowX: 'visible',
            overflowY: 'visible',
            transform: 'none',
            transition: 'all 0s ease 0s',
            transitionDuration: '0s',
            transitionDelay: '0s',
            transitionProperty: 'all',
            transitionTimingFunction: 'ease',
            animation: 'none 0s ease 0s 1 normal none running',
            animationDuration: '0s',
            animationDelay: '0s',
            animationName: 'none',
            width: 'auto',
            height: 'auto',
            minWidth: '0px',
            minHeight: '0px',
            maxWidth: 'none',
            maxHeight: 'none',
            top: 'auto',
            right: 'auto',
            bottom: 'auto',
            left: 'auto',
            marginTop: '0px',
            marginRight: '0px',
            marginBottom: '0px',
            marginLeft: '0px',
            paddingTop: '0px',
            paddingRight: '0px',
            paddingBottom: '0px',
            paddingLeft: '0px',
            borderTopWidth: '0px',
            borderRightWidth: '0px',
            borderBottomWidth: '0px',
            borderLeftWidth: '0px',
            lineHeight: 'normal',
            whiteSpace: 'normal',
            flexDirection: 'row',
            flexWrap: 'nowrap'
        };
        function getComputedStyle(el) {
            let st = (el && el.style) ? el.style : {};
            let tag = (el && el.tagName) ? String(el.tagName).toLowerCase() : 'div';
            let defaultDisplay = (tag === 'span' || tag === 'a' || tag === 'strong' || tag === 'em' || tag === 'b' || tag === 'i')
                ? 'inline'
                : (tag === 'script' || tag === 'style' || tag === 'head' || tag === 'meta' || tag === 'link')
                    ? 'none'
                    : 'block';
            let vpW = (typeof window !== 'undefined' && window.innerWidth) ? window.innerWidth : 1280;
            let vpH = (typeof window !== 'undefined' && window.innerHeight) ? window.innerHeight : 720;
            let rev = (typeof __aeroLiveLayoutRev === 'function') ? __aeroLiveLayoutRev() : 0;
            let cacheKey = rev + ':' + vpW + ':' + vpH;
            if (__aeroCsCacheKey !== cacheKey) {
                __aeroCsCache.clear();
                __aeroCsCacheKey = cacheKey;
            }
            let baseObj = null;
            if (el && el.__nid !== undefined && typeof __aeroLiveGetComputedStyle === 'function') {
                baseObj = __aeroCsCache.get(el.__nid);
                if (!baseObj) {
                    baseObj = Object.assign({ display: defaultDisplay }, __aeroCsDefaults);
                    try {
                        let rawCs = __aeroLiveGetComputedStyle(el.__nid, vpW, vpH);
                        if (rawCs) {
                            let parsedCs = JSON.parse(rawCs);
                            for (let k in parsedCs) {
                                let v = parsedCs[k];
                                if ((k === 'width' || k === 'height' || k === 'left' || k === 'top') && typeof v === 'string' && v.endsWith('px')) {
                                    let num = parseFloat(v);
                                    if (!isNaN(num)) v = (Math.round(num * 1000) / 1000) + 'px';
                                }
                                baseObj[k] = v;
                                baseObj[__aeroCamelCase(k)] = v;
                            }
                        }
                    } catch (_) {}
                    __aeroCsCache.set(el.__nid, baseObj);
                }
            }
            if (st && typeof st._ensureInit === 'function') st._ensureInit();
            let hasInline = !!(st && st.__props && st.__props.length > 0);
            let out;
            if (baseObj && !hasInline && !(el && el.hidden)) {
                out = baseObj;
            } else {
                out = baseObj ? Object.assign({}, baseObj) : Object.assign({ display: defaultDisplay }, __aeroCsDefaults);
                if (hasInline) {
                    for (let kv of st.__props) {
                        let k = kv[0], v = kv[1];
                        if ((k === 'width' || k === 'height' || k === 'left' || k === 'top') && out[k] && out[k] !== 'auto') {
                            continue;
                        }
                        out[k] = v;
                        out[__aeroCamelCase(k)] = v;
                    }
                }
                if (el && el.hidden) out.display = 'none';
            }
            if (!out.getPropertyValue) {
                out.getPropertyValue = function(prop) {
                    let k = String(prop || '');
                    let camel = __aeroCamelCase(k);
                    if (this[k] !== undefined && this[k] !== '') return String(this[k]);
                    if (this[camel] !== undefined && this[camel] !== '') return String(this[camel]);
                    if (st && typeof st.getPropertyValue === 'function') {
                        let sv = st.getPropertyValue(k);
                        if (sv !== undefined && sv !== null && sv !== '') return String(sv);
                    }
                    return '';
                };
            }
            if (out === baseObj && out.__aeroProxy) {
                return out.__aeroProxy;
            }
            if (typeof Proxy === 'function') {
                let px = new Proxy(out, {
                    get(target, prop) {
                        if (prop in target) return target[prop];
                        if (typeof prop === 'string') return '';
                        return undefined;
                    }
                });
                if (out === baseObj) {
                    Object.defineProperty(out, '__aeroProxy', { value: px, enumerable: false });
                }
                return px;
            }
            return out;
        }
        var __aeroClipboardText = '';
        if (typeof navigator === 'object' && navigator) {
            if (!navigator.languages) navigator.languages = ['en-US', 'en'];
            if (!navigator.appVersion) navigator.appVersion = '5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36';
            if (!navigator.platform) navigator.platform = 'Linux x86_64';
            if (!navigator.vendor) navigator.vendor = 'Google Inc.';
            if (navigator.onLine === undefined) navigator.onLine = true;
            if (navigator.cookieEnabled === undefined) navigator.cookieEnabled = true;
            if (navigator.maxTouchPoints === undefined) navigator.maxTouchPoints = 0;
            if (!navigator.mimeTypes) {
                let __mt = [];
                __mt.item = function(i) { return this[i] || null; };
                __mt.namedItem = function() { return null; };
                navigator.mimeTypes = __mt;
            }
            if (!navigator.plugins) {
                let __pl = [];
                __pl.item = function(i) { return this[i] || null; };
                __pl.namedItem = function() { return null; };
                __pl.refresh = function() {};
                navigator.plugins = __pl;
            }
            if (!navigator.userAgentData) {
                navigator.userAgentData = {
                    brands: [
                        { brand: 'Chromium', version: '134' },
                        { brand: 'Not:A-Brand', version: '24' }
                    ],
                    mobile: false,
                    platform: 'Linux',
                    getHighEntropyValues(hints) {
                        return Promise.resolve({
                            brands: this.brands,
                            mobile: false,
                            platform: 'Linux',
                            platformVersion: '6.8.0',
                            architecture: 'x86',
                            bitness: '64',
                            model: '',
                            uaFullVersion: '134.0.0.0',
                            fullVersionList: this.brands
                        });
                    },
                    toJSON() {
                        return { brands: this.brands, mobile: this.mobile, platform: this.platform };
                    }
                };
            }
            navigator.clipboard = {
                writeText(t) { __aeroClipboardText = '' + t; return Promise.resolve(); },
                readText() { return Promise.resolve(__aeroClipboardText); }
            };
            if (typeof navigator.sendBeacon !== 'function') {
                navigator.sendBeacon = function(url, data) {
                    try {
                        let u = '' + url;
                        if (u && !u.includes('://') && !u.startsWith('data:') && !u.startsWith('blob:') && typeof location !== 'undefined' && location.href) {
                            u = new URL(u, location.href).href;
                        }
                        let body = null;
                        let bodyIsHex = false;
                        let hdrs = '';
                        if (data !== undefined && data !== null) {
                            if (typeof __aeroToUint8Array === 'function' && (data instanceof ArrayBuffer || ArrayBuffer.isView(data) || (typeof Blob !== 'undefined' && data instanceof Blob))) {
                                if (typeof Blob !== 'undefined' && data instanceof Blob && data.type) {
                                    hdrs = 'content-type: ' + data.type;
                                }
                                let u8 = __aeroToUint8Array(data);
                                let hex = [];
                                for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                                body = hex.join('');
                                bodyIsHex = true;
                            } else {
                                if (typeof data === 'string') hdrs = 'content-type: text/plain;charset=UTF-8';
                                body = typeof data === 'string' ? data : (typeof data.toString === 'function' ? data.toString() : '' + data);
                            }
                        }
                        if (typeof __aeroFetchStart === 'function') __aeroFetchStart(u, 'POST', hdrs, body, bodyIsHex);
                        else if (typeof __aeroFetchSync === 'function') __aeroFetchSync(u, 'POST', hdrs, body, bodyIsHex);
                        return true;
                    } catch (_) {
                        return false;
                    }
                };
            }
        }
        if (typeof window === 'object' && window) {
            window.scrollX = 0;
            window.scrollY = 0;
            globalThis.__aeroSyncScroll = function(sx, sy) {
                let nextX = Math.max(0, +sx || 0);
                let nextY = Math.max(0, +sy || 0);
                let maxH = (typeof document !== 'undefined' && document.documentElement)
                    ? Math.max(0, (document.documentElement.scrollHeight || 0) - (window.innerHeight || 720))
                    : nextY;
                if (maxH > 0) nextY = Math.min(nextY, maxH);
                let changed = (nextX !== window.scrollX) || (nextY !== window.scrollY);
                window.scrollX = nextX;
                window.scrollY = nextY;
                if (typeof document !== 'undefined' && document.documentElement) {
                    document.documentElement.__scrollTop = nextY;
                    document.documentElement.__scrollLeft = nextX;
                }
                if (changed) {
                    try {
                        let ev = new Event('scroll', { bubbles: false });
                        window.dispatchEvent(ev);
                        if (typeof document !== 'undefined') document.dispatchEvent(new Event('scroll', { bubbles: false }));
                    } catch (_) {}
                    if (typeof globalThis.__aeroNotifyLayoutReflow === 'function') {
                        globalThis.__aeroNotifyLayoutReflow(window.innerWidth || 1280, window.innerHeight || 720);
                    }
                }
            };
            window.scrollTo = function(x, y) {
                let tx = (typeof x === 'object' && x) ? (x.left !== undefined ? x.left : window.scrollX) : x;
                let ty = (typeof x === 'object' && x) ? (x.top !== undefined ? x.top : window.scrollY) : y;
                globalThis.__aeroSyncScroll(tx, ty);
            };
            window.scroll = window.scrollTo;
            window.scrollBy = function(dx, dy) {
                let ox = (typeof dx === 'object' && dx) ? (dx.left || 0) : (+dx || 0);
                let oy = (typeof dx === 'object' && dx) ? (dx.top || 0) : (+dy || 0);
                globalThis.__aeroSyncScroll((window.scrollX || 0) + ox, (window.scrollY || 0) + oy);
            };
        }
        function __aeroEvalMediaFeature(expr, w, h, dpr) {
            let s = expr.trim().toLowerCase();
            if (!s) return true;
            if (s.startsWith('(') && s.endsWith(')')) s = s.slice(1, -1).trim();
            let colon = s.indexOf(':');
            if (colon < 0) {
                if (s === 'all' || s === 'screen' || s === 'color' || s === 'hover') return true;
                if (s === 'print' || s === 'speech' || s === 'monochrome') return false;
                return false;
            }
            let feat = s.slice(0, colon).trim();
            let val = s.slice(colon + 1).trim();
            const toPx = (v) => {
                let n = parseFloat(v);
                if (isNaN(n)) return NaN;
                if (v.endsWith('rem') || v.endsWith('em')) return n * 16;
                return n;
            };
            if (feat === 'min-width') return w >= toPx(val);
            if (feat === 'max-width') return w <= toPx(val);
            if (feat === 'width') return Math.abs(w - toPx(val)) < 0.5;
            if (feat === 'min-height') return h >= toPx(val);
            if (feat === 'max-height') return h <= toPx(val);
            if (feat === 'height') return Math.abs(h - toPx(val)) < 0.5;
            if (feat === 'orientation') return val === (w >= h ? 'landscape' : 'portrait');
            if (feat === 'prefers-color-scheme') return val === (globalThis.__aeroPrefersDark ? 'dark' : 'light');
            if (feat === 'prefers-reduced-motion') return val === 'no-preference';
            if (feat === 'pointer' || feat === 'any-pointer') return val === 'fine';
            if (feat === 'hover' || feat === 'any-hover') return val === 'hover';
            if (feat === 'min-resolution' || feat === 'min-device-pixel-ratio' || feat === '-webkit-min-device-pixel-ratio') {
                return (dpr || 1) >= (parseFloat(val) || 1);
            }
            if (feat === 'max-resolution' || feat === 'max-device-pixel-ratio') {
                return (dpr || 1) <= (parseFloat(val) || 1);
            }
            return false;
        }
        function __aeroEvalMediaQuery(q) {
            let w = (typeof window !== 'undefined' && window.innerWidth) ? window.innerWidth : 1280;
            let h = (typeof window !== 'undefined' && window.innerHeight) ? window.innerHeight : 720;
            let dpr = (typeof window !== 'undefined' && window.devicePixelRatio) ? window.devicePixelRatio : 1;
            let raw = ('' + (q || '')).trim();
            if (!raw) return false;
            return raw.split(',').some((branch) => {
                let b = branch.trim();
                let neg = false;
                if (/^not\s+/i.test(b)) { neg = true; b = b.replace(/^not\s+/i, '').trim(); }
                else if (/^only\s+/i.test(b)) { b = b.replace(/^only\s+/i, '').trim(); }
                let parts = b.split(/\s+and\s+/i);
                let ok = parts.every((p) => __aeroEvalMediaFeature(p, w, h, dpr));
                return neg ? !ok : ok;
            });
        }
        const __aeroMqlList = [];
        globalThis.__aeroNotifyMediaChange = function() {
            for (let i = 0; i < __aeroMqlList.length; i++) {
                let mql = __aeroMqlList[i];
                let next = __aeroEvalMediaQuery(mql.media);
                if (next !== mql.matches) {
                    mql.matches = next;
                    let ev = { matches: next, media: mql.media, type: 'change', target: mql, currentTarget: mql };
                    if (typeof mql.onchange === 'function') { try { mql.onchange.call(mql, ev); } catch (_) {} }
                    for (let j = 0; j < mql.__listeners.length; j++) {
                        try { mql.__listeners[j].call(mql, ev); } catch (_) {}
                    }
                }
            }
        };
        function matchMedia(q) {
            let media = '' + q;
            let mql = {
                matches: __aeroEvalMediaQuery(media),
                media,
                onchange: null,
                __listeners: [],
                addListener(fn) { if (typeof fn === 'function' && this.__listeners.indexOf(fn) < 0) this.__listeners.push(fn); },
                removeListener(fn) { let idx = this.__listeners.indexOf(fn); if (idx >= 0) this.__listeners.splice(idx, 1); },
                addEventListener(type, fn) { if (type === 'change' && typeof fn === 'function' && this.__listeners.indexOf(fn) < 0) this.__listeners.push(fn); },
                removeEventListener(type, fn) { if (type === 'change') { let idx = this.__listeners.indexOf(fn); if (idx >= 0) this.__listeners.splice(idx, 1); } },
                dispatchEvent() { return true; }
            };
            __aeroMqlList.push(mql);
            return mql;
        }

        class XMLHttpRequest {
            constructor() {
                this.readyState = 0;
                this.status = 0;
                this.statusText = '';
                this.responseText = '';
                this.response = '';
                this.responseType = '';
                this.responseURL = '';
                this.__url = '';
                this.__method = 'GET';
                this.__headers = {};
                this.onload = null;
                this.onerror = null;
                this.onreadystatechange = null;
                this.upload = { addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; }, onprogress: null, onload: null, onerror: null, onabort: null };
            }
            __emit(type, ev) {
                let h = this['on' + type];
                if (typeof h === 'function') h.call(this, ev);
                if (typeof this.dispatchEvent === 'function') {
                    let eObj = (typeof Event === 'function') ? new Event(type) : ev;
                    try { Object.defineProperty(eObj, 'target', { value: this, configurable: true }); } catch (_) {}
                    this.dispatchEvent(eObj);
                }
            }
            open(method, url, async) {
                this.__method = ('' + method).toUpperCase();
                let u = '' + url;
                if (u && !u.includes('://') && !u.startsWith('data:') && !u.startsWith('blob:') && typeof location !== 'undefined' && location.href) {
                    try { u = new URL(u, location.href).href; } catch (_) {}
                }
                this.__url = u;
                this.responseURL = u;
                this.__async = async === undefined ? true : !!async;
                this.readyState = 1;
                this.__emit('readystatechange', { type: 'readystatechange', target: this });
            }
            setRequestHeader(k, v) { this.__headers['' + k] = '' + v; }
            getResponseHeader() { return null; }
            getAllResponseHeaders() { return ''; }
            abort() { this.readyState = 0; }
            send(body) {
                let hdrLines = Object.keys(this.__headers).map(k => k + ': ' + this.__headers[k]).join('\n');
                let sendBody = null;
                let bodyIsHex = false;
                if (body !== undefined && body !== null) {
                    if (typeof __aeroToUint8Array === 'function' && (body instanceof ArrayBuffer || ArrayBuffer.isView(body) || (typeof Blob !== 'undefined' && body instanceof Blob))) {
                        let u8 = __aeroToUint8Array(body);
                        let hex = [];
                        for (let i = 0; i < u8.length; i++) hex.push((u8[i] < 16 ? '0' : '') + u8[i].toString(16));
                        sendBody = hex.join('');
                        bodyIsHex = true;
                    } else if ((typeof FormData !== 'undefined' && body instanceof FormData) || (typeof URLSearchParams !== 'undefined' && body instanceof URLSearchParams)) {
                        sendBody = body.toString();
                    } else {
                        sendBody = '' + body;
                    }
                }
                let raw = __aeroFetchSync(this.__url, this.__method, hdrLines, sendBody, bodyIsHex);
                let nl = raw.indexOf('\n');
                this.status = parseInt(nl >= 0 ? raw.slice(0, nl) : raw, 10) || 0;
                this.statusText = (this.status >= 200 && this.status < 300) ? 'OK' : '';
                this.responseText = nl >= 0 ? raw.slice(nl + 1) : '';
                if (this.responseType === 'json') {
                    try { this.response = JSON.parse(this.responseText); } catch (_) { this.response = null; }
                } else if (this.responseType === 'arraybuffer' && typeof TextEncoder !== 'undefined') {
                    this.response = new TextEncoder().encode(this.responseText).buffer;
                } else {
                    this.response = this.responseText;
                }
                this.readyState = 1;
                const finish = () => {
                    this.readyState = 4;
                    this.__emit('readystatechange', { type: 'readystatechange', target: this });
                    this.__emit('load', { type: 'load', target: this });
                    this.__emit('loadend', { type: 'loadend', target: this });
                };
                if (this.__async && typeof setTimeout === 'function') {
                    setTimeout(finish, 0);
                } else {
                    finish();
                }
            }
        }
        XMLHttpRequest.UNSENT = XMLHttpRequest.prototype.UNSENT = 0;
        XMLHttpRequest.OPENED = XMLHttpRequest.prototype.OPENED = 1;
        XMLHttpRequest.HEADERS_RECEIVED = XMLHttpRequest.prototype.HEADERS_RECEIVED = 2;
        XMLHttpRequest.LOADING = XMLHttpRequest.prototype.LOADING = 3;
        XMLHttpRequest.DONE = XMLHttpRequest.prototype.DONE = 4;

        var __aeroChannels = new Map();
        class BroadcastChannel {
            constructor(name) {
                this.name = '' + name;
                this.onmessage = null;
                this.__listeners = {};
                let list = __aeroChannels.get(this.name);
                if (!list) { list = []; __aeroChannels.set(this.name, list); }
                list.push(this);
            }
            addEventListener(type, fn) {
                if (typeof fn !== 'function') return;
                let t = '' + type;
                if (!this.__listeners[t]) this.__listeners[t] = [];
                if (!this.__listeners[t].includes(fn)) this.__listeners[t].push(fn);
            }
            removeEventListener(type, fn) {
                let t = '' + type;
                if (this.__listeners[t]) this.__listeners[t] = this.__listeners[t].filter(f => f !== fn);
            }
            dispatchEvent(ev) {
                let ls = (this.__listeners[ev.type] || []).slice();
                for (let fn of ls) fn(ev);
                return true;
            }
            postMessage(data) {
                let list = __aeroChannels.get(this.name) || [];
                for (let ch of list) {
                    if (ch !== this) {
                        let ev = { type: 'message', data: data };
                        if (typeof ch.onmessage === 'function') ch.onmessage(ev);
                        ch.dispatchEvent(ev);
                    }
                }
            }
            close() {}
        }

        class Worker {
            constructor(scriptUrl) {
                let rawUrl = '' + scriptUrl;
                if (!rawUrl.startsWith('data:') && !rawUrl.startsWith('blob:') && typeof URL === 'function' && typeof location !== 'undefined' && location.href) {
                    try { rawUrl = new URL(rawUrl, location.href).href; } catch (_) {}
                }
                this.scriptUrl = rawUrl;
                this.onmessage = null;
                this.onerror = null;
                this.__listeners = {};
                this.__terminated = false;
                this.__didInitPost = false;
                this.__code = '';
                if (this.scriptUrl.startsWith('data:')) {
                    let comma = this.scriptUrl.indexOf(',');
                    if (comma >= 0) this.__code = decodeURIComponent(this.scriptUrl.slice(comma + 1));
                } else if (this.scriptUrl.startsWith('blob:')) {
                    let obj = (typeof __aeroObjectUrls !== 'undefined' && __aeroObjectUrls.get(this.scriptUrl)) || null;
                    if (obj) {
                        this.__code = obj.__bytes ? new TextDecoder().decode(obj.__bytes) : (obj.__data || '');
                    }
                } else if (typeof __aeroFetchSync === 'function') {
                    let raw = __aeroFetchSync(this.scriptUrl, 'GET');
                    let nl = raw.indexOf('\n');
                    if (nl >= 0) this.__code = raw.slice(nl + 1);
                }
                if (this.__code && typeof setTimeout === 'function') {
                    setTimeout(() => {
                        if (this.__terminated || this.__didInitPost) return;
                        this.__didInitPost = true;
                        try {
                            let outJson = __aeroWorkerEval(this.__code, 'null');
                            let msgs = JSON.parse(outJson || '[]');
                            for (let m of msgs) {
                                let ev = { type: 'message', data: JSON.parse(m), target: this };
                                if (typeof this.onmessage === 'function') this.onmessage(ev);
                                this.dispatchEvent(ev);
                            }
                        } catch (e) {
                            let ev = { type: 'error', message: '' + e, error: e, target: this };
                            if (typeof this.onerror === 'function') this.onerror(ev);
                            this.dispatchEvent(ev);
                        }
                    }, 0);
                }
            }
            addEventListener(type, fn) {
                if (typeof fn !== 'function') return;
                let t = '' + type;
                if (!this.__listeners[t]) this.__listeners[t] = [];
                if (!this.__listeners[t].includes(fn)) this.__listeners[t].push(fn);
            }
            removeEventListener(type, fn) {
                let t = '' + type;
                if (this.__listeners[t]) this.__listeners[t] = this.__listeners[t].filter(f => f !== fn);
            }
            dispatchEvent(ev) {
                let ls = (this.__listeners[ev.type] || []).slice();
                for (let fn of ls) fn(ev);
                return true;
            }
            postMessage(data) {
                if (this.__terminated) return;
                this.__didInitPost = true;
                try {
                    let outJson = __aeroWorkerEval(this.__code, JSON.stringify(data === undefined ? null : data));
                    let msgs = JSON.parse(outJson || '[]');
                    if (typeof this.onmessage === 'function') {
                        for (let m of msgs) { this.onmessage({ data: JSON.parse(m) }); }
                    }
                } catch (e) {
                    if (typeof this.onerror === 'function') this.onerror(e);
                }
            }
            terminate() { this.__terminated = true; }
        }

        // ServiceWorker API (navigator.serviceWorker) with real fetch interception
        var __aeroSwRegs = [];
        var __aeroSwFetchHandlers = [];
        function __aeroScopeMatches(scope, url) {
            let s = '' + (scope || '/');
            let u = '' + (url || '');
            if (u.startsWith(s)) return true;
            try {
                let p = new URL(u, typeof location === 'object' && location ? location.href : 'http://localhost/').pathname;
                let sp = new URL(s, typeof location === 'object' && location ? location.href : 'http://localhost/').pathname;
                return p.startsWith(sp);
            } catch (_) {
                return u.indexOf(s) >= 0;
            }
        }
        globalThis.__aeroDispatchSwFetch = function(url, method, headersObj) {
            for (let i = __aeroSwFetchHandlers.length - 1; i >= 0; i--) {
                let h = __aeroSwFetchHandlers[i];
                if (!h || typeof h.fn !== 'function') continue;
                if (!__aeroScopeMatches(h.scope, url)) continue;
                let responded = false;
                let respPromise = null;
                let ev = {
                    type: 'fetch',
                    request: { url: '' + url, method: '' + (method || 'GET'), headers: headersObj || {} },
                    respondWith(p) {
                        responded = true;
                        respPromise = Promise.resolve(p);
                    },
                    waitUntil() {}
                };
                try { h.fn(ev); } catch (_) {}
                if (responded) return respPromise;
            }
            return null;
        };
        if (typeof navigator === 'object' && navigator) {
            function __aeroEvalSwScript(scope, scriptUrl, reg) {
                let code = '';
                if (scriptUrl.startsWith('data:')) {
                    let comma = scriptUrl.indexOf(',');
                    if (comma >= 0) code = decodeURIComponent(scriptUrl.slice(comma + 1));
                } else if (typeof __aeroFetchSync === 'function' && (scriptUrl.startsWith('http://') || scriptUrl.startsWith('https://') || scriptUrl.startsWith('/'))) {
                    try {
                        let abs = (typeof location === 'object' && location && location.href)
                            ? new URL(scriptUrl, location.href).href
                            : scriptUrl;
                        let raw = __aeroFetchSync(abs, 'GET', '', null, false);
                        let nl = raw ? raw.indexOf('\n') : -1;
                        let st = nl >= 0 ? parseInt(raw.slice(0, nl), 10) : 0;
                        if (st >= 200 && st < 400) code = raw.slice(nl + 1);
                    } catch (_) {}
                }
                if (!code) return;
                let swSelf = {
                    addEventListener(type, fn) {
                        if (type === 'fetch' && typeof fn === 'function') {
                            __aeroSwFetchHandlers.push({ scope, fn, reg });
                        } else if ((type === 'install' || type === 'activate') && typeof fn === 'function') {
                            try { fn({ type, waitUntil() {} }); } catch (_) {}
                        }
                    },
                    skipWaiting() { return Promise.resolve(); },
                    clients: { claim() { return Promise.resolve(); } },
                    caches: globalThis.caches
                };
                try {
                    let runner = new Function('self', 'caches', code);
                    runner(swSelf, globalThis.caches);
                } catch (_) {}
            }
            function __aeroPersistSwRegs() {
                if (typeof __aeroSwWrite === 'function') {
                    try {
                        let data = __aeroSwRegs.map(r => ({ scope: r.scope, scriptURL: r.active ? r.active.scriptURL : '' }));
                        __aeroSwWrite(JSON.stringify(data));
                    } catch (_) {}
                }
            }
            function __aeroRestoreSwRegs() {
                if (__aeroSwRegs.length === 0 && typeof __aeroSwRead === 'function') {
                    try {
                        let saved = JSON.parse(__aeroSwRead() || '[]');
                        if (Array.isArray(saved)) {
                            for (let entry of saved) {
                                if (!entry || !entry.scriptURL) continue;
                                let sw = { scriptURL: entry.scriptURL, state: 'activated', postMessage() {} };
                                let reg = {
                                    scope: entry.scope || '/',
                                    active: sw,
                                    installing: null,
                                    waiting: null,
                                    update() { return Promise.resolve(reg); },
                                    unregister() {
                                        __aeroSwRegs = __aeroSwRegs.filter(r => r !== reg);
                                        __aeroSwFetchHandlers = __aeroSwFetchHandlers.filter(h => h.reg !== reg);
                                        __aeroPersistSwRegs();
                                        return Promise.resolve(true);
                                    }
                                };
                                __aeroSwRegs.push(reg);
                                navigator.serviceWorker.controller = sw;
                                navigator.serviceWorker.ready = Promise.resolve(reg);
                                if (entry.scriptURL.startsWith('data:')) {
                                    __aeroEvalSwScript(reg.scope, entry.scriptURL, reg);
                                }
                            }
                        }
                    } catch (_) {}
                }
            }
            navigator.serviceWorker = {
                controller: null,
                ready: Promise.resolve({ scope: '/', active: { state: 'activated', scriptURL: '' }, update() { return Promise.resolve(); }, unregister() { return Promise.resolve(true); } }),
                __registerFetchHandler(scope, fn) {
                    if (typeof fn === 'function') {
                        __aeroSwFetchHandlers.push({ scope: '' + (scope || '/'), fn });
                    }
                },
                register(url, opts) {
                    let scope = (opts && opts.scope) || '/';
                    let scriptUrl = '' + url;
                    let sw = { scriptURL: scriptUrl, state: 'activated', postMessage() {} };
                    let reg = {
                        scope,
                        active: sw,
                        installing: null,
                        waiting: null,
                        update() { return Promise.resolve(reg); },
                        unregister() {
                            __aeroSwRegs = __aeroSwRegs.filter(r => r !== reg);
                            __aeroSwFetchHandlers = __aeroSwFetchHandlers.filter(h => h.reg !== reg);
                            __aeroPersistSwRegs();
                            return Promise.resolve(true);
                        }
                    };
                    __aeroSwRegs = __aeroSwRegs.filter(r => r.scope !== scope);
                    __aeroSwRegs.push(reg);
                    this.controller = sw;
                    this.ready = Promise.resolve(reg);
                    __aeroEvalSwScript(scope, scriptUrl, reg);
                    __aeroPersistSwRegs();
                    return Promise.resolve(reg);
                },
                getRegistrations() {
                    __aeroRestoreSwRegs();
                    return Promise.resolve(__aeroSwRegs.slice());
                },
                addEventListener() {},
                removeEventListener() {}
            };
            __aeroRestoreSwRegs();
        }

        // WebRTC (RTCPeerConnection, RTCSessionDescription, RTCIceCandidate)
        class RTCSessionDescription {
            constructor(init) { this.type = (init && init.type) || 'offer'; this.sdp = (init && init.sdp) || 'v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\ns=AeroRTC\r\nt=0 0\r\n'; }
        }
        class RTCIceCandidate {
            constructor(init) { this.candidate = (init && init.candidate) || ''; this.sdpMid = (init && init.sdpMid) || '0'; this.sdpMLineIndex = (init && init.sdpMLineIndex) || 0; }
        }
        class RTCPeerConnection {
            constructor(cfg) {
                this.configuration = cfg || {};
                this.localDescription = null;
                this.remoteDescription = null;
                this.iceConnectionState = 'new';
                this.connectionState = 'new';
                this.signalingState = 'stable';
                this.onicecandidate = null;
                this.ondatachannel = null;
                this.__channels = [];
            }
            createOffer() { return Promise.resolve(new RTCSessionDescription({ type: 'offer' })); }
            createAnswer() { return Promise.resolve(new RTCSessionDescription({ type: 'answer' })); }
            setLocalDescription(d) { this.localDescription = d; this.signalingState = 'have-local-offer'; return Promise.resolve(); }
            setRemoteDescription(d) { this.remoteDescription = d; this.iceConnectionState = 'connected'; this.connectionState = 'connected'; this.signalingState = 'stable'; return Promise.resolve(); }
            addIceCandidate() { return Promise.resolve(); }
            createDataChannel(label) {
                let dc = { label: '' + label, readyState: 'open', onmessage: null, onopen: null, send(msg) { if (typeof this.onmessage === 'function') this.onmessage({ data: msg }); }, close() { this.readyState = 'closed'; } };
                this.__channels.push(dc);
                return dc;
            }
            close() { this.connectionState = 'closed'; this.iceConnectionState = 'closed'; }
        }
        globalThis.RTCPeerConnection = RTCPeerConnection;
        globalThis.RTCSessionDescription = RTCSessionDescription;
        globalThis.RTCIceCandidate = RTCIceCandidate;

        // WebGPU (navigator.gpu)
        if (typeof navigator === 'object' && navigator) {
            navigator.gpu = {
                getPreferredCanvasFormat() { return 'bgra8unorm'; },
                requestAdapter() {
                    return Promise.resolve({
                        features: new Set(),
                        limits: { maxTextureDimension2D: 8192, maxBufferSize: 268435456 },
                        requestDevice() {
                            return Promise.resolve({
                                label: 'AeroGPUDevice',
                                createBuffer(desc) { return { size: (desc && desc.size) || 0, usage: (desc && desc.usage) || 0, destroy() {} }; },
                                createTexture(desc) { return { width: (desc && desc.width) || 1, height: (desc && desc.height) || 1, createView() { return {}; }, destroy() {} }; },
                                createShaderModule(desc) { return { code: (desc && desc.code) || '' }; },
                                createComputePipeline(desc) { return { layout: (desc && desc.layout) || 'auto' }; },
                                createRenderPipeline(desc) { return { layout: (desc && desc.layout) || 'auto' }; },
                                createCommandEncoder() { return { beginRenderPass() { return { setPipeline() {}, draw() {}, end() {} }; }, finish() { return {}; } }; },
                                queue: { writeBuffer() {}, submit() {} },
                                destroy() {}
                            });
                        }
                    });
                }
            };
        }

        // COOP/COEP crossOriginIsolated + SharedArrayBuffer readiness
        if (typeof globalThis.crossOriginIsolated === 'undefined') {
            globalThis.crossOriginIsolated = false;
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

        var __aeroIdbStores = new Map();
        var indexedDB = {
            open(name) {
                let dbName = '' + name;
                let storeMap = __aeroIdbStores.get(dbName);
                if (!storeMap) {
                    storeMap = new Map();
                    try {
                        let persisted = JSON.parse(__aeroIdbRead(dbName) || '{}');
                        for (let sn of Object.keys(persisted)) {
                            let m = new Map();
                            for (let k of Object.keys(persisted[sn])) m.set(k, persisted[sn][k]);
                            storeMap.set(sn, m);
                        }
                    } catch (_) {}
                    __aeroIdbStores.set(dbName, storeMap);
                }
                let flush = () => {
                    let obj = {};
                    for (let [sn, m] of storeMap.entries()) {
                        let sub = {};
                        for (let [k, v] of m.entries()) sub[k] = v;
                        obj[sn] = sub;
                    }
                    __aeroIdbWrite(dbName, JSON.stringify(obj));
                };
                let db = {
                    name: '' + name,
                    get objectStoreNames() {
                        let names = Array.from(storeMap.keys());
                        names.contains = function(s) { return names.indexOf('' + s) >= 0; };
                        names.item = function(i) { return names[i] || null; };
                        return names;
                    },
                    createObjectStore(sname) {
                        let m = storeMap.get(sname) || new Map();
                        storeMap.set(sname, m);
                        flush();
                        return {
                            name: '' + sname,
                            indexNames: [],
                            createIndex(inm) { return { name: '' + inm }; },
                            deleteIndex() {},
                            index(inm) { return { name: '' + inm, get() { return { result: undefined, onsuccess: null }; } }; },
                            put(v, k) { m.set(k, v); flush(); },
                            get(k) { return { result: m.get(k) }; }
                        };
                    },
                    transaction(sname) {
                        let m = storeMap.get(sname);
                        if (!m) { m = new Map(); storeMap.set(sname, m); }
                        return {
                            objectStore(osName) {
                                return {
                                    name: '' + (osName || sname),
                                    indexNames: [],
                                    createIndex(inm) { return { name: '' + inm }; },
                                    deleteIndex() {},
                                    index(inm) { return { name: '' + inm, get() { return { result: undefined, onsuccess: null }; } }; },
                                    put(v, k) { m.set(k, v); flush(); return { result: k, onsuccess: null }; },
                                    add(v, k) { m.set(k, v); flush(); return { result: k, onsuccess: null }; },
                                    get(k) { return { result: m.get(k), onsuccess: null }; },
                                    getAll() { return { result: Array.from(m.values()), onsuccess: null }; },
                                    count() { return { result: m.size, onsuccess: null }; },
                                    delete(k) { m.delete(k); flush(); return { onsuccess: null }; },
                                    clear() { m.clear(); flush(); return { onsuccess: null }; }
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

        class DOMMatrixReadOnly {
            constructor(init) {
                let arr = Array.isArray(init) ? init : [1, 0, 0, 1, 0, 0];
                if (arr.length === 6) {
                    this.a = arr[0]; this.b = arr[1]; this.c = arr[2];
                    this.d = arr[3]; this.e = arr[4]; this.f = arr[5];
                } else if (arr.length === 16) {
                    this.a = arr[0]; this.b = arr[1]; this.c = arr[4];
                    this.d = arr[5]; this.e = arr[12]; this.f = arr[13];
                } else {
                    this.a = 1; this.b = 0; this.c = 0; this.d = 1; this.e = 0; this.f = 0;
                }
                this.is2D = true;
                this.isIdentity = (this.a === 1 && this.b === 0 && this.c === 0 && this.d === 1 && this.e === 0 && this.f === 0);
            }
            translate(tx = 0, ty = 0) {
                return new DOMMatrix([this.a, this.b, this.c, this.d, this.e + this.a * tx + this.c * ty, this.f + this.b * tx + this.d * ty]);
            }
            scale(sx = 1, sy = sx) {
                return new DOMMatrix([this.a * sx, this.b * sx, this.c * sy, this.d * sy, this.e, this.f]);
            }
            multiply(o) {
                return new DOMMatrix([
                    this.a * o.a + this.c * o.b,
                    this.b * o.a + this.d * o.b,
                    this.a * o.c + this.c * o.d,
                    this.b * o.c + this.d * o.d,
                    this.a * o.e + this.c * o.f + this.e,
                    this.b * o.e + this.d * o.f + this.f
                ]);
            }
            transformPoint(p = { x: 0, y: 0 }) {
                let x = p.x || 0, y = p.y || 0;
                return { x: this.a * x + this.c * y + this.e, y: this.b * x + this.d * y + this.f, z: 0, w: 1 };
            }
        }
        class DOMMatrix extends DOMMatrixReadOnly {}
        "#,
    )
    .expect("install_extra_web_apis");
}
