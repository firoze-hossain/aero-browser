//! Phase 3: Full WebIDL DOM, ShadowDOM, EventTarget (Capture/Bubble),
//! classList (`DOMTokenList`), `CSSStyleDeclaration`, `DocumentFragment`,
//! `innerHTML`/`textContent`, and `Range` on `AeroJsBridge`.

use aero_js_api::Runtime;

pub fn install_full_dom_webidl(rt: &mut Runtime) {
    rt.eval(
        r#"
        class DOMTokenList {
            constructor(el) { this.__el = el; }
            _tokens() {
                let c = this.__el.getAttribute('class') || '';
                return c.trim() ? c.trim().split(/\s+/).filter(x => x.length > 0) : [];
            }
            _save(arr) { this.__el.setAttribute('class', arr.join(' ')); }
            add(...tokens) {
                let a = this._tokens();
                let changed = false;
                for (let tok of tokens) {
                    let s = '' + tok;
                    if (s && !a.includes(s)) { a.push(s); changed = true; }
                }
                if (changed) this._save(a);
            }
            remove(...tokens) {
                let set = new Set(tokens.map(t => '' + t));
                let a = this._tokens().filter(x => !set.has(x));
                this._save(a);
            }
            contains(tok) { return this._tokens().includes('' + tok); }
            toggle(tok, force) {
                let s = '' + tok;
                let has = this.contains(s);
                if (force !== undefined) {
                    if (force) { if (!has) this.add(s); return true; }
                    if (has) this.remove(s); return false;
                }
                if (has) { this.remove(s); return false; }
                this.add(s); return true;
            }
            replace(oldTok, newTok) {
                let a = this._tokens();
                let idx = a.indexOf('' + oldTok);
                if (idx < 0) return false;
                a[idx] = '' + newTok;
                this._save(a);
                return true;
            }
            item(i) { let a = this._tokens(); return i >= 0 && i < a.length ? a[i] : null; }
            forEach(fn, thisArg) { this._tokens().forEach((v, i) => fn.call(thisArg, v, i, this)); }
            entries() { return this._tokens().entries(); }
            keys() { return this._tokens().keys(); }
            values() { return this._tokens().values(); }
            [Symbol.iterator]() { return this._tokens()[Symbol.iterator](); }
            toString() { return this._tokens().join(' '); }
            get value() { return this.toString(); }
            set value(v) { this.__el.setAttribute('class', '' + v); }
            get length() { return this._tokens().length; }
        }

        class CSSStyleDeclaration {
            constructor(el) {
                this.__el = el;
                this.__props = null;
                this.__inited = false;
            }
            _ensureInit() {
                if (this.__inited) return;
                this.__inited = true;
                this.__props = new Map();
                if (this.__el && this.__el.getAttribute) {
                    let raw = this.__el.getAttribute('style');
                    if (raw) {
                        for (let part of ('' + raw).split(';')) {
                            let idx = part.indexOf(':');
                            if (idx > 0) {
                                let k = part.slice(0, idx).trim().toLowerCase();
                                let val = part.slice(idx + 1).trim();
                                if (k) this.__props.set(k, val);
                            }
                        }
                    }
                }
            }
            setProperty(k, v) { this._ensureInit(); this.__props.set(('' + k).toLowerCase(), '' + v); this._sync(); }
            getPropertyValue(k) { this._ensureInit(); let ks = ('' + k).toLowerCase(); return this.__props.get(ks) || ''; }
            removeProperty(k) { this._ensureInit(); let ks = ('' + k).toLowerCase(); let old = this.__props.get(ks) || ''; this.__props.delete(ks); this._sync(); return old; }
            _sync() {
                if (!this.__props) return;
                let parts = [];
                for (let kv of this.__props) parts.push(kv[0] + ':' + kv[1]);
                if (this.__el && this.__el.setAttribute) {
                    this.__el.setAttribute('style', parts.join(';'));
                }
            }
            get cssText() {
                this._ensureInit();
                let parts = [];
                for (let kv of this.__props) parts.push(kv[0] + ':' + kv[1]);
                return parts.join(';');
            }
            set cssText(v) {
                this.__inited = true;
                this.__props = new Map();
                let s = (v === null || v === undefined) ? '' : ('' + v);
                for (let part of s.split(';')) {
                    let idx = part.indexOf(':');
                    if (idx > 0) {
                        let k = part.slice(0, idx).trim().toLowerCase();
                        let val = part.slice(idx + 1).trim();
                        if (k) this.__props.set(k, val);
                    }
                }
                this._sync();
            }
        }
        [
            ['visibility', 'visibility'], ['display', 'display'], ['opacity', 'opacity'],
            ['color', 'color'], ['backgroundColor', 'background-color'], ['background', 'background'],
            ['width', 'width'], ['height', 'height'], ['minWidth', 'min-width'], ['minHeight', 'min-height'],
            ['maxWidth', 'max-width'], ['maxHeight', 'max-height'],
            ['top', 'top'], ['left', 'left'], ['right', 'right'], ['bottom', 'bottom'],
            ['margin', 'margin'], ['marginTop', 'margin-top'], ['marginLeft', 'margin-left'],
            ['padding', 'padding'], ['paddingTop', 'padding-top'], ['paddingLeft', 'padding-left'],
            ['position', 'position'], ['zIndex', 'z-index'], ['overflow', 'overflow'],
            ['transform', 'transform'], ['pointerEvents', 'pointer-events'], ['cursor', 'cursor'],
            ['fontSize', 'font-size'], ['cssFloat', 'float']
        ].forEach(function(pair) {
            let __cp = pair[0], __ck = pair[1];
            Object.defineProperty(CSSStyleDeclaration.prototype, __cp, {
                configurable: true,
                get() { return this.getPropertyValue(__ck); },
                set(v) {
                    if (v === '' || v === null || v === undefined) this.removeProperty(__ck);
                    else this.setProperty(__ck, v);
                }
            });
        });

        var __aeroNodeCache = new Map();
        class EventTarget {
            constructor() {
                if (typeof globalThis.__aeroCeUpgradingEl !== 'undefined' && globalThis.__aeroCeUpgradingEl) {
                    let u = globalThis.__aeroCeUpgradingEl;
                    globalThis.__aeroCeUpgradingEl = null;
                    if (!u.__etListeners) u.__etListeners = {};
                    if (new.target && new.target.prototype) {
                        try { Object.setPrototypeOf(u, new.target.prototype); } catch (_) {}
                    }
                    return u;
                }
                this.__etListeners = {};
            }
            addEventListener(type, fn) {
                if (typeof fn !== 'function') return;
                let t = '' + type;
                if (!this.__etListeners[t]) this.__etListeners[t] = [];
                if (!this.__etListeners[t].includes(fn)) this.__etListeners[t].push(fn);
            }
            removeEventListener(type, fn) {
                let t = '' + type;
                if (!this.__etListeners[t]) return;
                this.__etListeners[t] = this.__etListeners[t].filter(f => f !== fn);
            }
            dispatchEvent(ev) {
                if (!ev) return true;
                let t = '' + ev.type;
                if (!ev.target) ev.target = this;
                ev.currentTarget = this;
                let list = this.__etListeners && this.__etListeners[t];
                if (list) {
                    for (let fn of list.slice()) fn.call(this, ev);
                }
                return !ev.defaultPrevented;
            }
        }
        class Node extends EventTarget {
            static ELEMENT_NODE = 1;
            static TEXT_NODE = 3;
            static COMMENT_NODE = 8;
            static DOCUMENT_NODE = 9;
            static DOCUMENT_FRAGMENT_NODE = 11;
        }
        class Element extends Node {
            constructor() {
                super();
                if (typeof globalThis !== 'undefined' && globalThis.__aeroCeUpgradingEl) {
                    let up = globalThis.__aeroCeUpgradingEl;
                    globalThis.__aeroCeUpgradingEl = null;
                    return up;
                }
                if (typeof __aeroEnhanceNode === 'function' && !this.__attrs) {
                    __aeroEnhanceNode(this);
                }
            }
        }
        class HTMLElement extends Element {}
        class SVGElement extends Element {}
        class MathMLElement extends Element {}
        class HTMLTemplateElement extends HTMLElement {}
        class HTMLSlotElement extends HTMLElement {
            get name() { return this.getAttribute ? (this.getAttribute('name') || '') : ''; }
            set name(v) { if (this.setAttribute) this.setAttribute('name', '' + v); }
            assignedNodes(opts) {
                let root = this.getRootNode ? this.getRootNode() : null;
                let host = root && root.host;
                if (!host) return [];
                let slotName = this.getAttribute ? (this.getAttribute('name') || '') : '';
                let out = [];
                for (let c of host.childNodes) {
                    let cSlot = (c.nodeType === 1 && c.getAttribute) ? (c.getAttribute('slot') || '') : '';
                    if (cSlot === slotName) out.push(c);
                }
                if (out.length === 0 && opts && opts.flatten) {
                    return Array.from(this.childNodes);
                }
                return out;
            }
            assignedElements(opts) {
                return this.assignedNodes(opts).filter(n => n.nodeType === 1);
            }
        }
        class HTMLDivElement extends HTMLElement {}
        class HTMLSpanElement extends HTMLElement {}
        class HTMLAnchorElement extends HTMLElement {}
        class HTMLImageElement extends HTMLElement {}
        class HTMLScriptElement extends HTMLElement {
            get src() {
                let raw = this.getAttribute ? (this.getAttribute('src') || '') : '';
                if (!raw) return '';
                try { return (typeof location !== 'undefined' && location.href) ? new URL(raw, location.href).href : raw; } catch (_) { return raw; }
            }
            set src(v) {
                if (this.setAttribute) this.setAttribute('src', '' + v);
            }
        }
        class HTMLStyleElement extends HTMLElement {}
        class HTMLLinkElement extends HTMLElement {}
        class CSSStyleSheet {
            constructor(owner) {
                this.ownerNode = owner || null;
                this.cssRules = [];
                this.rules = this.cssRules;
                this.disabled = false;
            }
            _makeRule(rule) {
                let s = '' + rule;
                let t = s.trimStart();
                let tp = t.startsWith('@media') ? 4 : t.startsWith('@import') ? 3 : 1;
                let nested = [];
                if (tp === 4) {
                    let fb = s.indexOf('{');
                    let lb = s.lastIndexOf('}');
                    if (fb !== -1 && lb > fb) {
                        let inner = s.slice(fb + 1, lb).trim();
                        let pos = 0, depth = 0, start = 0;
                        while (pos < inner.length) {
                            let o = inner.indexOf('{', pos);
                            let c = inner.indexOf('}', pos);
                            if (c === -1) break;
                            if (o !== -1 && o < c) {
                                depth++;
                                pos = o + 1;
                            } else {
                                if (depth > 0) depth--;
                                if (depth === 0) {
                                    let sub = inner.slice(start, c + 1).trim();
                                    if (sub) nested.push({ type: 1, cssText: sub, style: {}, cssRules: [], rules: [] });
                                    start = c + 1;
                                }
                                pos = c + 1;
                            }
                        }
                    }
                }
                return {
                    type: tp,
                    cssText: s,
                    style: {},
                    cssRules: nested,
                    rules: nested,
                    insertRule(r, idx) {
                        let i = (idx === undefined || idx < 0 || idx > nested.length) ? nested.length : idx;
                        nested.splice(i, 0, { type: 1, cssText: '' + r, style: {}, cssRules: [], rules: [] });
                        return i;
                    },
                    deleteRule(idx) {
                        if (idx >= 0 && idx < nested.length) nested.splice(idx, 1);
                    }
                };
            }
            insertRule(rule, idx) {
                let i = (idx === undefined || idx < 0 || idx > this.cssRules.length) ? this.cssRules.length : idx;
                this.cssRules.splice(i, 0, this._makeRule(rule));
                return i;
            }
            deleteRule(idx) {
                if (idx >= 0 && idx < this.cssRules.length) this.cssRules.splice(idx, 1);
            }
            replaceSync(text) {
                this.cssRules = [];
                this.rules = this.cssRules;
                let s = '' + (text || '');
                let n = s.length;
                if (n > 65536) {
                    this.cssRules.push(this._makeRule(s.slice(0, 256)));
                    return;
                }
                let pos = 0, depth = 0, start = 0;
                while (pos < n) {
                    let o = s.indexOf('{', pos);
                    let c = s.indexOf('}', pos);
                    if (c === -1) break;
                    if (o !== -1 && o < c) {
                        depth++;
                        pos = o + 1;
                    } else {
                        if (depth > 0) depth--;
                        if (depth === 0) {
                            let rule = s.slice(start, c + 1).trim();
                            if (rule) this.cssRules.push(this._makeRule(rule));
                            start = c + 1;
                        }
                        pos = c + 1;
                    }
                }
            }
            replace(text) { this.replaceSync(text); return Promise.resolve(this); }
        }
        Object.defineProperty(HTMLStyleElement.prototype, 'sheet', {
            configurable: true,
            get() {
                if (!this.__sheet) {
                    this.__sheet = new CSSStyleSheet(this);
                    let txt = this.textContent;
                    if (txt) this.__sheet.replaceSync(txt);
                }
                return this.__sheet;
            }
        });
        Object.defineProperty(HTMLLinkElement.prototype, 'sheet', {
            configurable: true,
            get() {
                let rel = (this.getAttribute && this.getAttribute('rel') || '').toLowerCase();
                if (rel !== 'stylesheet') return null;
                if (!this.__sheet) this.__sheet = new CSSStyleSheet(this);
                return this.__sheet;
            }
        });
        Object.defineProperty(HTMLLinkElement.prototype, 'relList', {
            configurable: true,
            get() {
                return {
                    supports(tok) {
                        let t = ('' + tok).toLowerCase();
                        return t === 'prefetch' || t === 'preload' || t === 'stylesheet' || t === 'preconnect' || t === 'dns-prefetch';
                    },
                    contains(tok) {
                        let rel = (this.getAttribute && this.getAttribute('rel') || '').toLowerCase().split(/\s+/);
                        return rel.includes(('' + tok).toLowerCase());
                    }
                };
            }
        });
        if (typeof globalThis.CSSStyleSheet === 'undefined') globalThis.CSSStyleSheet = CSSStyleSheet;
        class CSSRule {}
        CSSRule.STYLE_RULE = 1; CSSRule.IMPORT_RULE = 3; CSSRule.MEDIA_RULE = 4; CSSRule.KEYFRAMES_RULE = 7; CSSRule.KEYFRAME_RULE = 8;
        class CSSStyleRule extends CSSRule {}
        class CSSMediaRule extends CSSRule {}
        class CSSKeyframesRule extends CSSRule {}
        class CSSKeyframeRule extends CSSRule {}
        class CSSImportRule extends CSSRule {}
        for (const [k, v] of [['CSSRule', CSSRule], ['CSSStyleRule', CSSStyleRule], ['CSSMediaRule', CSSMediaRule], ['CSSKeyframesRule', CSSKeyframesRule], ['CSSKeyframeRule', CSSKeyframeRule], ['CSSImportRule', CSSImportRule]]) {
            if (typeof globalThis[k] === 'undefined') globalThis[k] = v;
        }
        class HTMLFormElement extends HTMLElement {}
        class HTMLInputElement extends HTMLElement {}
        class HTMLButtonElement extends HTMLElement {}
        class HTMLSelectElement extends HTMLElement {}
        class HTMLTextAreaElement extends HTMLElement {}
        function __aeroEnsureIframeFrame(iframe) {
            if (!iframe || !iframe.isConnected) return null;
            let rawSrc = iframe.getAttribute ? (iframe.getAttribute('src') || '') : '';
            let isCrossOrigin = false;
            if (rawSrc && rawSrc !== 'about:blank' && !rawSrc.startsWith('javascript:') && !rawSrc.startsWith('data:') && !rawSrc.startsWith('blob:')) {
                try {
                    if (typeof location !== 'undefined' && location.origin) {
                        let u = new URL(rawSrc, location.href);
                        isCrossOrigin = (u.origin !== location.origin);
                    }
                } catch (_) {}
            }
            if (!iframe.__contentWin) {
                if (isCrossOrigin) {
                    let xwin = {
                        closed: false,
                        parent: globalThis,
                        top: globalThis.top || globalThis,
                        frames: null,
                        length: 0,
                        postMessage(msg, targetOrigin, transfer) {
                            if (typeof globalThis.postMessage === 'function') {
                                globalThis.postMessage(msg, targetOrigin, transfer);
                            }
                        },
                        focus() {},
                        blur() {},
                        close() {}
                    };
                    xwin.window = xwin;
                    xwin.self = xwin;
                    xwin.frames = xwin;
                    iframe.__contentWin = xwin;
                    iframe.__contentDoc = null;
                } else {
                    let doc = (typeof document !== 'undefined' && document.implementation && document.implementation.createHTMLDocument)
                        ? document.implementation.createHTMLDocument('')
                        : null;
                    if (doc) {
                        doc.open = function() { return doc; };
                        doc.close = function() {};
                        doc.write = function(html) {
                            if (doc.body && typeof html === 'string') {
                                doc.body.innerHTML += html;
                            }
                        };
                        doc.writeln = function(html) { doc.write((html || '') + '\n'); };
                    }
                    let localScope = {
                        document: doc,
                        parent: globalThis,
                        top: globalThis.top || globalThis,
                        frameElement: iframe,
                        closed: false,
                        length: 0,
                        name: (iframe.getAttribute && iframe.getAttribute('name')) || ''
                    };
                    let winProxy = new Proxy(localScope, {
                        get(target, prop) {
                            if (prop === 'window' || prop === 'self' || prop === 'frames' || prop === 'globalThis') return winProxy;
                            if (prop in target) return target[prop];
                            let v = globalThis[prop];
                            if (typeof v === 'function' && prop !== 'Function' && prop !== 'Object' && prop !== 'Array' && prop !== 'String' && prop !== 'Number' && prop !== 'Boolean' && prop !== 'RegExp' && prop !== 'Date' && prop !== 'Error' && prop !== 'TypeError' && prop !== 'Promise' && prop !== 'Map' && prop !== 'Set' && prop !== 'Uint8Array' && prop !== 'Int8Array' && prop !== 'Uint16Array' && prop !== 'Int16Array' && prop !== 'Uint32Array' && prop !== 'Int32Array' && prop !== 'Float32Array' && prop !== 'Float64Array' && prop !== 'ArrayBuffer' && prop !== 'DataView' && prop !== 'Proxy' && prop !== 'URL' && prop !== 'Blob' && prop !== 'Headers' && prop !== 'Request' && prop !== 'Response' && prop !== 'TextEncoder' && prop !== 'TextDecoder' && prop !== 'AbortController' && prop !== 'MessageChannel' && prop !== 'Worker' && prop !== 'Event' && prop !== 'CustomEvent' && prop !== 'MutationObserver' && prop !== 'ResizeObserver' && prop !== 'IntersectionObserver') {
                                return v.bind(globalThis);
                            }
                            return v;
                        },
                        set(target, prop, val) {
                            target[prop] = val;
                            return true;
                        },
                        has(target, prop) {
                            return (prop in target) || (prop in globalThis);
                        }
                    });
                    if (doc) doc.defaultView = winProxy;
                    iframe.__contentDoc = doc;
                    iframe.__contentWin = winProxy;
                }
            }
            return { win: iframe.__contentWin, doc: isCrossOrigin ? null : iframe.__contentDoc };
        }
        class HTMLIFrameElement extends HTMLElement {
            get src() { return this.getAttribute ? (this.getAttribute('src') || '') : ''; }
            set src(v) {
                if (this.setAttribute) this.setAttribute('src', '' + v);
                if (this.isConnected && typeof setTimeout === 'function') {
                    let self = this;
                    setTimeout(() => {
                        __aeroEnsureIframeFrame(self);
                        if (typeof self.dispatchEvent === 'function') {
                            self.dispatchEvent(new Event('load'));
                        }
                    }, 0);
                }
            }
            get srcdoc() { return this.getAttribute ? (this.getAttribute('srcdoc') || '') : ''; }
            set srcdoc(v) { if (this.setAttribute) this.setAttribute('srcdoc', '' + v); }
            get name() { return this.getAttribute ? (this.getAttribute('name') || '') : ''; }
            set name(v) { if (this.setAttribute) this.setAttribute('name', '' + v); }
            get contentWindow() {
                let f = __aeroEnsureIframeFrame(this);
                return f ? f.win : null;
            }
            get contentDocument() {
                let f = __aeroEnsureIframeFrame(this);
                return f ? f.doc : null;
            }
        }
        class Document extends Node {}
        class XMLDocument extends Document {}
        class CustomElementRegistry {
            constructor() { this.__defs = new Map(); }
        }
        if (typeof XMLHttpRequest === 'function') {
            Object.setPrototypeOf(XMLHttpRequest.prototype, EventTarget.prototype);
        }
        if (typeof window !== 'undefined') {
            window.EventTarget = EventTarget;
            window.Node = Node;
            window.Element = Element;
            window.HTMLElement = HTMLElement;
            window.SVGElement = SVGElement;
            window.HTMLTemplateElement = HTMLTemplateElement;
            window.HTMLSlotElement = HTMLSlotElement;
            window.Document = Document;
            window.XMLDocument = XMLDocument;
            window.CustomElementRegistry = CustomElementRegistry;
        }
        class HTMLMediaElement extends HTMLElement {
            constructor() {
                super();
                this.__src = '';
                this.__srcObject = null;
                this.__paused = true;
                this.__currentTime = 0;
                this.__duration = NaN;
                this.__volume = 1.0;
                this.__muted = false;
                this.__playbackRate = 1.0;
                this.__readyState = 0;
                this.__networkState = 0;
            }
            get src() { return this.__src !== undefined ? this.__src : (this.getAttribute('src') || ''); }
            set src(v) {
                this.__src = '' + v;
                if (this.setAttribute) this.setAttribute('src', this.__src);
                let ms = (typeof __aeroObjectUrls !== 'undefined') ? __aeroObjectUrls.get(this.__src) : null;
                if (ms && typeof MediaSource === 'function' && ms instanceof MediaSource) {
                    this.__srcObject = ms;
                    this.__readyState = 4;
                    this.__networkState = 1;
                    let self = this;
                    Promise.resolve().then(() => {
                        ms.dispatchEvent({ type: 'sourceopen', target: ms });
                        self.dispatchEvent({ type: 'loadedmetadata', target: self });
                        self.dispatchEvent({ type: 'canplay', target: self });
                    });
                } else if (this.__src) {
                    this.__readyState = 4;
                    this.__networkState = 1;
                }
            }
            get srcObject() { return this.__srcObject || null; }
            set srcObject(v) {
                this.__srcObject = v || null;
                if (v && typeof MediaSource === 'function' && v instanceof MediaSource) {
                    this.__readyState = 4;
                    let self = this;
                    Promise.resolve().then(() => {
                        v.dispatchEvent({ type: 'sourceopen', target: v });
                        self.dispatchEvent({ type: 'loadedmetadata', target: self });
                        self.dispatchEvent({ type: 'canplay', target: self });
                    });
                }
            }
            get paused() { return this.__paused !== false; }
            get ended() { return false; }
            get currentTime() { return this.__currentTime || 0; }
            set currentTime(t) {
                this.__currentTime = +t || 0;
                if (typeof __aeroMediaSeek === 'function') __aeroMediaSeek(this.__currentTime);
                this.dispatchEvent({ type: 'seeking', target: this });
                this.dispatchEvent({ type: 'seeked', target: this });
                this.dispatchEvent({ type: 'timeupdate', target: this });
            }
            get duration() {
                if (this.__srcObject && typeof this.__srcObject.duration === 'number' && !isNaN(this.__srcObject.duration)) {
                    return this.__srcObject.duration;
                }
                return isNaN(this.__duration) ? 0 : this.__duration;
            }
            get readyState() { return this.__readyState || 0; }
            get networkState() { return this.__networkState || 0; }
            get volume() { return this.__volume !== undefined ? this.__volume : 1.0; }
            set volume(v) {
                this.__volume = Math.max(0, Math.min(1, +v || 0));
                if (typeof __aeroMediaSetVolume === 'function') __aeroMediaSetVolume(this.__volume, !!this.__muted);
                this.dispatchEvent({ type: 'volumechange', target: this });
            }
            get muted() { return !!this.__muted; }
            set muted(v) {
                this.__muted = !!v;
                if (typeof __aeroMediaSetVolume === 'function') __aeroMediaSetVolume(this.volume, this.__muted);
                this.dispatchEvent({ type: 'volumechange', target: this });
            }
            get playbackRate() { return this.__playbackRate || 1.0; }
            set playbackRate(v) {
                this.__playbackRate = +v || 1.0;
                if (typeof __aeroMediaSetPlaybackRate === 'function') __aeroMediaSetPlaybackRate(this.__playbackRate);
                this.dispatchEvent({ type: 'ratechange', target: this });
            }
            get textTracks() {
                if (!this.__textTracks) this.__textTracks = [];
                return this.__textTracks;
            }
            addTextTrack(kind, label, language) {
                let cues = [];
                let tt = {
                    kind: '' + (kind || 'subtitles'),
                    label: '' + (label || ''),
                    language: '' + (language || ''),
                    mode: 'showing',
                    cues,
                    activeCues: [],
                    addCue(c) { if (c) cues.push(c); },
                    removeCue(c) { let i = cues.indexOf(c); if (i >= 0) cues.splice(i, 1); },
                    addEventListener() {},
                    removeEventListener() {}
                };
                this.textTracks.push(tt);
                return tt;
            }
            get buffered() {
                if (this.__srcObject && this.__srcObject.sourceBuffers && this.__srcObject.sourceBuffers.length > 0) {
                    return this.__srcObject.sourceBuffers[0].buffered;
                }
                return typeof TimeRanges === 'function' ? new TimeRanges([]) : { length: 0 };
            }
            get seekable() { return this.buffered; }
            play() {
                this.__paused = false;
                if (typeof __aeroMediaPlay === 'function') __aeroMediaPlay();
                this.dispatchEvent({ type: 'play', target: this });
                this.dispatchEvent({ type: 'playing', target: this });
                return Promise.resolve();
            }
            pause() {
                this.__paused = true;
                if (typeof __aeroMediaPause === 'function') __aeroMediaPause();
                this.dispatchEvent({ type: 'pause', target: this });
            }
            load() { this.__readyState = 1; }
            canPlayType(mime) {
                let m = ('' + (mime || '')).toLowerCase();
                if (m.includes('mp4') || m.includes('webm') || m.includes('avc1') || m.includes('vp9') || m.includes('av01') || m.includes('opus')) return 'probably';
                if (m.includes('video/') || m.includes('audio/')) return 'maybe';
                return '';
            }
        }
        class HTMLVideoElement extends HTMLMediaElement {
            get videoWidth() { return typeof __aeroMseVideoWidth === 'function' ? __aeroMseVideoWidth() : 0; }
            get videoHeight() { return typeof __aeroMseVideoHeight === 'function' ? __aeroMseVideoHeight() : 0; }
            getVideoPlaybackQuality() {
                return {
                    creationTime: (typeof performance !== 'undefined' && performance.now) ? performance.now() : 0,
                    totalVideoFrames: this.__presentedFrames || 0,
                    droppedVideoFrames: 0,
                    corruptedVideoFrames: 0
                };
            }
            requestVideoFrameCallback(cb) {
                if (typeof cb !== 'function') return 0;
                if (!this.__rvfcTimers) this.__rvfcTimers = new Map();
                let id = (globalThis.__aeroRvfcSeq = (globalThis.__aeroRvfcSeq || 0) + 1);
                let self = this;
                let tid = setTimeout(() => {
                    self.__rvfcTimers.delete(id);
                    let now = (typeof performance !== 'undefined' && performance.now) ? performance.now() : Date.now();
                    self.__presentedFrames = (self.__presentedFrames || 0) + 1;
                    cb(now, {
                        presentationTime: now,
                        expectedDisplayTime: now + 16.67,
                        width: self.videoWidth,
                        height: self.videoHeight,
                        mediaTime: self.currentTime,
                        presentedFrames: self.__presentedFrames,
                        processingDuration: 1.0
                    });
                }, 16);
                this.__rvfcTimers.set(id, tid);
                return id;
            }
            cancelVideoFrameCallback(id) {
                if (this.__rvfcTimers && this.__rvfcTimers.has(id)) {
                    clearTimeout(this.__rvfcTimers.get(id));
                    this.__rvfcTimers.delete(id);
                }
            }
            requestPictureInPicture() {
                if (typeof document !== 'undefined') document.pictureInPictureElement = this;
                return Promise.resolve({ width: this.videoWidth || 320, height: this.videoHeight || 180 });
            }
        }
        if (typeof globalThis.VTTCue === 'undefined') {
            globalThis.VTTCue = class VTTCue {
                constructor(startTime, endTime, text) {
                    this.startTime = +startTime || 0;
                    this.endTime = +endTime || 0;
                    this.text = '' + (text || '');
                }
            };
        }
        class HTMLAudioElement extends HTMLMediaElement {}
        class HTMLDivElement extends HTMLElement {}
        class HTMLSpanElement extends HTMLElement {}
        class HTMLInputElement extends HTMLElement {}
        class HTMLTextAreaElement extends HTMLElement {}
        class HTMLSelectElement extends HTMLElement {}
        class HTMLButtonElement extends HTMLElement {}
        class HTMLFormElement extends HTMLElement {}
        class HTMLAnchorElement extends HTMLElement {}
        class HTMLImageElement extends HTMLElement {}
        class HTMLScriptElement extends HTMLElement {
            get src() {
                let raw = this.getAttribute ? (this.getAttribute('src') || '') : '';
                if (!raw) return '';
                try { return (typeof location !== 'undefined' && location.href) ? new URL(raw, location.href).href : raw; } catch (_) { return raw; }
            }
            set src(v) {
                if (this.setAttribute) this.setAttribute('src', '' + v);
            }
        }
        class HTMLStyleElement extends HTMLElement {}
        class HTMLLinkElement extends HTMLElement {}
        class CSSStyleSheet {
            constructor(owner) {
                this.ownerNode = owner || null;
                this.cssRules = [];
                this.rules = this.cssRules;
                this.disabled = false;
            }
            _makeRule(rule) {
                let s = '' + rule;
                let t = s.trimStart();
                let tp = t.startsWith('@media') ? 4 : t.startsWith('@import') ? 3 : 1;
                let nested = [];
                if (tp === 4) {
                    let fb = s.indexOf('{');
                    let lb = s.lastIndexOf('}');
                    if (fb !== -1 && lb > fb) {
                        let inner = s.slice(fb + 1, lb).trim();
                        let pos = 0, depth = 0, start = 0;
                        while (pos < inner.length) {
                            let o = inner.indexOf('{', pos);
                            let c = inner.indexOf('}', pos);
                            if (c === -1) break;
                            if (o !== -1 && o < c) {
                                depth++;
                                pos = o + 1;
                            } else {
                                if (depth > 0) depth--;
                                if (depth === 0) {
                                    let sub = inner.slice(start, c + 1).trim();
                                    if (sub) nested.push({ type: 1, cssText: sub, style: {}, cssRules: [], rules: [] });
                                    start = c + 1;
                                }
                                pos = c + 1;
                            }
                        }
                    }
                }
                return {
                    type: tp,
                    cssText: s,
                    style: {},
                    cssRules: nested,
                    rules: nested,
                    insertRule(r, idx) {
                        let i = (idx === undefined || idx < 0 || idx > nested.length) ? nested.length : idx;
                        nested.splice(i, 0, { type: 1, cssText: '' + r, style: {}, cssRules: [], rules: [] });
                        return i;
                    },
                    deleteRule(idx) {
                        if (idx >= 0 && idx < nested.length) nested.splice(idx, 1);
                    }
                };
            }
            insertRule(rule, idx) {
                let i = (idx === undefined || idx < 0 || idx > this.cssRules.length) ? this.cssRules.length : idx;
                this.cssRules.splice(i, 0, this._makeRule(rule));
                return i;
            }
            deleteRule(idx) {
                if (idx >= 0 && idx < this.cssRules.length) this.cssRules.splice(idx, 1);
            }
            replaceSync(text) {
                this.cssRules = [];
                this.rules = this.cssRules;
                let s = '' + (text || '');
                let n = s.length;
                if (n > 65536) {
                    this.cssRules.push(this._makeRule(s.slice(0, 256)));
                    return;
                }
                let pos = 0, depth = 0, start = 0;
                while (pos < n) {
                    let o = s.indexOf('{', pos);
                    let c = s.indexOf('}', pos);
                    if (c === -1) break;
                    if (o !== -1 && o < c) {
                        depth++;
                        pos = o + 1;
                    } else {
                        if (depth > 0) depth--;
                        if (depth === 0) {
                            let rule = s.slice(start, c + 1).trim();
                            if (rule) this.cssRules.push(this._makeRule(rule));
                            start = c + 1;
                        }
                        pos = c + 1;
                    }
                }
            }
            replace(text) { this.replaceSync(text); return Promise.resolve(this); }
        }
        Object.defineProperty(HTMLStyleElement.prototype, 'sheet', {
            configurable: true,
            get() {
                if (!this.__sheet) {
                    this.__sheet = new CSSStyleSheet(this);
                    let txt = this.textContent;
                    if (txt) this.__sheet.replaceSync(txt);
                }
                return this.__sheet;
            }
        });
        Object.defineProperty(HTMLLinkElement.prototype, 'sheet', {
            configurable: true,
            get() {
                let rel = (this.getAttribute && this.getAttribute('rel') || '').toLowerCase();
                if (rel !== 'stylesheet') return null;
                if (!this.__sheet) this.__sheet = new CSSStyleSheet(this);
                return this.__sheet;
            }
        });
        Object.defineProperty(HTMLLinkElement.prototype, 'relList', {
            configurable: true,
            get() {
                return {
                    supports(tok) {
                        let t = ('' + tok).toLowerCase();
                        return t === 'prefetch' || t === 'preload' || t === 'stylesheet' || t === 'preconnect' || t === 'dns-prefetch';
                    },
                    contains(tok) {
                        let rel = (this.getAttribute && this.getAttribute('rel') || '').toLowerCase().split(/\s+/);
                        return rel.includes(('' + tok).toLowerCase());
                    }
                };
            }
        });
        if (typeof globalThis.CSSStyleSheet === 'undefined') globalThis.CSSStyleSheet = CSSStyleSheet;
        class CSSRule {}
        CSSRule.STYLE_RULE = 1; CSSRule.IMPORT_RULE = 3; CSSRule.MEDIA_RULE = 4; CSSRule.KEYFRAMES_RULE = 7; CSSRule.KEYFRAME_RULE = 8;
        class CSSStyleRule extends CSSRule {}
        class CSSMediaRule extends CSSRule {}
        class CSSKeyframesRule extends CSSRule {}
        class CSSKeyframeRule extends CSSRule {}
        class CSSImportRule extends CSSRule {}
        for (const [k, v] of [['CSSRule', CSSRule], ['CSSStyleRule', CSSStyleRule], ['CSSMediaRule', CSSMediaRule], ['CSSKeyframesRule', CSSKeyframesRule], ['CSSKeyframeRule', CSSKeyframeRule], ['CSSImportRule', CSSImportRule]]) {
            if (typeof globalThis[k] === 'undefined') globalThis[k] = v;
        }
        class HTMLCanvasElement extends HTMLElement {}
        class Document extends Node {}
        class DocumentFragment extends Node {}
        class ShadowRoot extends DocumentFragment {}
        if (typeof window !== 'undefined') {
            window.DocumentFragment = DocumentFragment;
            window.ShadowRoot = ShadowRoot;
        }
        Node.prototype.appendChild = function(child) {
            if (!child) return child;
            if (child.nodeType === 11) {
                let kids = child.childNodes.slice();
                for (let k of kids) this.appendChild(k);
                return child;
            }
            if (this.__nid !== undefined && child.__nid !== undefined && typeof __aeroLiveAppendChild === 'function') {
                __aeroLiveAppendChild(this.__nid, child.__nid);
            } else {
                child.__parent = this;
                let c = this.__children || (this.__children = new NodeList());
                if (!c.includes(child)) c.push(child);
            }
            if (child.tagName === 'SCRIPT' && typeof __aeroLiveQueueScript === 'function') {
                let sSrc = child.getAttribute('src') || child.src || '';
                if (sSrc) {
                    let m = window.__aeroScriptsBySrc || (window.__aeroScriptsBySrc = new Map());
                    m.set(sSrc, child);
                    try {
                        let abs = (typeof location !== 'undefined' && location.href) ? new URL(sSrc, location.href).href : sSrc;
                        m.set(abs, child);
                    } catch (_) {}
                }
                __aeroLiveQueueScript(child.getAttribute('type') || 'text/javascript', sSrc, child.textContent || '');
            }
            if (child.tagName === 'IFRAME' && this.isConnected && typeof setTimeout === 'function' && !child.__aeroLoadScheduled) {
                child.__aeroLoadScheduled = true;
                setTimeout(() => {
                    __aeroEnsureIframeFrame(child);
                    if (typeof child.dispatchEvent === 'function') {
                        child.dispatchEvent(new Event('load'));
                    }
                }, 0);
            }
            if (typeof __aeroCeConnected === 'function' && this.isConnected) __aeroCeConnected(child);
            if (this.shadowRoot && typeof this.shadowRoot.__notifySlotChange === 'function') this.shadowRoot.__notifySlotChange();
            if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { addedNodes: [child] });
            return child;
        };
        Node.prototype.removeChild = function(child) {
            if (!child) return child;
            let wasConnected = !!child.isConnected;
            if (this.__nid !== undefined && child.__nid !== undefined && typeof __aeroLiveRemoveChild === 'function') {
                __aeroLiveRemoveChild(this.__nid, child.__nid);
            } else {
                if (this.__children) this.__children = this.__children.filter(c => c !== child);
                child.__parent = null;
            }
            if (wasConnected && typeof __aeroCeDisconnected === 'function') __aeroCeDisconnected(child);
            if (this.shadowRoot && typeof this.shadowRoot.__notifySlotChange === 'function') this.shadowRoot.__notifySlotChange();
            if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { removedNodes: [child] });
            return child;
        };
        Node.prototype.insertBefore = function(newNode, refNode) {
            if (!newNode) return newNode;
            if (newNode.nodeType === 11) {
                let kids = newNode.childNodes.slice();
                for (let k of kids) this.insertBefore(k, refNode);
                return newNode;
            }
            if (!refNode) return this.appendChild(newNode);
            if (this.__nid !== undefined && newNode.__nid !== undefined && typeof __aeroLiveInsertBefore === 'function') {
                __aeroLiveInsertBefore(this.__nid, newNode.__nid, refNode.__nid !== undefined ? refNode.__nid : -1);
            } else {
                newNode.__parent = this;
                let c = this.__children || (this.__children = new NodeList());
                let idx = c.indexOf(refNode);
                if (idx >= 0) c.splice(idx, 0, newNode);
                else c.push(newNode);
            }
            if (newNode.tagName === 'SCRIPT' && typeof __aeroLiveQueueScript === 'function') {
                let sSrc = newNode.getAttribute('src') || newNode.src || '';
                if (sSrc) {
                    let m = window.__aeroScriptsBySrc || (window.__aeroScriptsBySrc = new Map());
                    m.set(sSrc, newNode);
                    try {
                        let abs = (typeof location !== 'undefined' && location.href) ? new URL(sSrc, location.href).href : sSrc;
                        m.set(abs, newNode);
                    } catch (_) {}
                }
                __aeroLiveQueueScript(newNode.getAttribute('type') || 'text/javascript', sSrc, newNode.textContent || '');
            }
            if (typeof __aeroCeConnected === 'function' && this.isConnected) __aeroCeConnected(newNode);
            if (this.shadowRoot && typeof this.shadowRoot.__notifySlotChange === 'function') this.shadowRoot.__notifySlotChange();
            if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { addedNodes: [newNode] });
            return newNode;
        };
        Node.prototype.replaceChild = function(newNode, oldNode) {
            this.insertBefore(newNode, oldNode);
            return this.removeChild(oldNode);
        };
        Node.prototype.hasChildNodes = function() {
            return (this.childNodes && this.childNodes.length > 0);
        };
        Node.prototype.cloneNode = function(deep) {
            if (this.__nid !== undefined && typeof __aeroLiveCloneNode === 'function') {
                let nid = __aeroLiveCloneNode(this.__nid, !!deep);
                let cloned = __aeroWrapNid(nid);
                if (deep) {
                    if (this.tagName === 'TEMPLATE' && this.__tplContent && cloned.__tplContent && cloned.__tplContent.childNodes.length === 0) {
                        for (let c of this.__tplContent.childNodes) cloned.__tplContent.appendChild(c.cloneNode(true));
                    } else if (typeof this.querySelectorAll === 'function' && typeof cloned.querySelectorAll === 'function') {
                        let origTpls = this.querySelectorAll('template');
                        let clonedTpls = cloned.querySelectorAll('template');
                        let n = Math.min(origTpls.length, clonedTpls.length);
                        for (let i = 0; i < n; i++) {
                            let ot = origTpls[i], ct = clonedTpls[i];
                            if (ot.__tplContent && ot.__tplContent.childNodes.length > 0 && ct.__tplContent && ct.__tplContent.childNodes.length === 0) {
                                for (let c of ot.__tplContent.childNodes) ct.__tplContent.appendChild(c.cloneNode(true));
                            }
                        }
                    }
                }
                if (typeof __aeroCeUpgradeSubtree === 'function') __aeroCeUpgradeSubtree(cloned);
                return cloned;
            }
            let copy;
            if (this.nodeType === 11) {
                copy = document.createDocumentFragment();
            } else if (this.nodeType === 3) {
                return document.createTextNode(this.textContent || '');
            } else if (this.nodeType === 8) {
                return document.createComment(this.textContent || '');
            } else {
                copy = document.createElement(this.tagName || 'div');
                if (this.__attrs) {
                    for (let [k, v] of this.__attrs.entries()) copy.setAttribute(k, v);
                }
            }
            if (deep) {
                if (this.tagName === 'TEMPLATE' && this.__tplContent) {
                    if (!copy.__tplContent) {
                        copy.__tplContent = document.createDocumentFragment();
                        copy.content = copy.__tplContent;
                    }
                    if (copy.__tplContent.childNodes.length === 0) {
                        for (let c of this.__tplContent.childNodes) copy.__tplContent.appendChild(c.cloneNode(true));
                    }
                }
                for (let c of this.childNodes) copy.appendChild(c.cloneNode(true));
            }
            return copy;
        };
        Node.prototype.getRootNode = function(opts) {
            let cur = this;
            while (cur) {
                if (cur.parentNode) { cur = cur.parentNode; continue; }
                if (opts && opts.composed && cur.host) { cur = cur.host; continue; }
                break;
            }
            return cur;
        };
        Node.prototype.contains = function(other) {
            if (!other || typeof other !== 'object') return false;
            if (this === other) return true;
            if (this.__nid !== undefined && other.__nid !== undefined && typeof __aeroLiveContains === 'function') {
                return __aeroLiveContains(this.__nid, other.__nid);
            }
            let cur = other;
            while (cur) {
                if (cur === this) return true;
                cur = cur.parentNode;
            }
            return false;
        };
        Node.prototype.compareDocumentPosition = function(other) {
            if (this === other) return 0;
            if (!other) return 1;
            if (this.contains(other)) return 20; // CONTAINED_BY (16) | FOLLOWING (4)
            if (other.contains && other.contains(this)) return 10; // CONTAINS (8) | PRECEDING (2)
            let root = document.documentElement || this.getRootNode();
            let all = [];
            (function walk(n) {
                if (!n) return;
                all.push(n);
                for (let c of (n.childNodes || [])) walk(c);
            })(root);
            let ia = all.indexOf(this), ib = all.indexOf(other);
            if (ia < 0 || ib < 0) return 35; // DISCONNECTED (1) | IMPLEMENTATION_SPECIFIC (32) | PRECEDING (2)
            return ia < ib ? 4 : 2;
        };
        Node.prototype.isSameNode = function(other) {
            return this === other;
        };
        Node.prototype.isEqualNode = function(other) {
            if (!other || typeof other !== 'object') return false;
            if (this === other) return true;
            if (this.nodeType !== other.nodeType) return false;
            if (this.nodeName !== other.nodeName) return false;
            if (this.nodeType === 3 || this.nodeType === 8) {
                if ((this.nodeValue || this.textContent || '') !== (other.nodeValue || other.textContent || '')) return false;
            } else if (this.nodeType === 1) {
                let a1 = this.attributes, a2 = other.attributes;
                let l1 = a1 ? a1.length : 0, l2 = a2 ? a2.length : 0;
                if (l1 !== l2) return false;
                for (let i = 0; i < l1; i++) {
                    let attr = a1[i];
                    if (!other.hasAttribute || !other.hasAttribute(attr.name) || other.getAttribute(attr.name) !== attr.value) {
                        return false;
                    }
                }
            }
            let c1 = this.childNodes || [], c2 = other.childNodes || [];
            if (c1.length !== c2.length) return false;
            for (let i = 0; i < c1.length; i++) {
                if (!c1[i].isEqualNode || !c1[i].isEqualNode(c2[i])) return false;
            }
            return true;
        };
        EventTarget.prototype.addEventListener = function(type, fn, opts) {
            let t = '' + type;
            let map = this.__listeners || (this.__listeners = new Map());
            let list = map.get(t);
            if (!list) { list = []; map.set(t, list); }
            list.push({ fn: fn, capture: !!(opts && opts.capture) });
        };
        EventTarget.prototype.removeEventListener = function(type, fn) {
            let t = '' + type;
            let list = this.__listeners ? this.__listeners.get(t) : null;
            if (list) this.__listeners.set(t, list.filter(x => x.fn !== fn));
        };
        if (typeof globalThis !== 'undefined') {
            if (globalThis.innerWidth === undefined) {
                globalThis.innerWidth = 1280;
                globalThis.innerHeight = 720;
            }
            if (globalThis.devicePixelRatio === undefined) globalThis.devicePixelRatio = 1;
            if (globalThis.outerWidth === undefined) globalThis.outerWidth = 0;
            if (globalThis.outerHeight === undefined) globalThis.outerHeight = 0;
            if (globalThis.screenX === undefined) globalThis.screenX = 0;
            if (globalThis.screenY === undefined) globalThis.screenY = 0;
            if (globalThis.screenLeft === undefined) globalThis.screenLeft = 0;
            if (globalThis.screenTop === undefined) globalThis.screenTop = 0;
        }
        if (typeof document !== 'undefined') {
            if (document.readyState === undefined) document.readyState = 'loading';
            try { delete document.addEventListener; delete document.removeEventListener; delete document.dispatchEvent; } catch (_) {}
        }
        EventTarget.prototype.dispatchEvent = function(ev) {
            if (!ev) return true;
            ev.target = this;
            let stopped = false;
            ev.stopPropagation = function() { stopped = true; };
            let path = [];
            let cur = this;
            while (cur) {
                path.push(cur);
                cur = cur.parentNode || (ev.composed && cur.host ? cur.host : null);
            }
            if (path.length > 0 && path[path.length - 1] === document && typeof window !== 'undefined') {
                path.push(window);
            }
            for (let i = path.length - 1; i >= 1 && !stopped; i--) {
                let node = path[i];
                let list = node.__listeners ? node.__listeners.get(ev.type) : null;
                if (list) {
                    for (let l of list.slice()) {
                        if (stopped) break;
                        if (l.capture && typeof l.fn === 'function') {
                            ev.currentTarget = node;
                            try { l.fn.call(node, ev); } catch (e) { console.error('[dispatchEvent]', ev.type, e); }
                        }
                    }
                }
            }
            for (let i = 0; i < path.length && !stopped; i++) {
                if (i > 0 && !ev.bubbles) break;
                let node = path[i];
                let list = node.__listeners ? node.__listeners.get(ev.type) : null;
                if (list) {
                    for (let l of list.slice()) {
                        if (stopped) break;
                        if (!l.capture && typeof l.fn === 'function') {
                            ev.currentTarget = node;
                            try { l.fn.call(node, ev); } catch (e) { console.error('[dispatchEvent]', ev.type, e); }
                        }
                    }
                }
            }
            return !ev.defaultPrevented;
        };
        Element.prototype.setAttribute = function(k, v) {
            let ks = '' + k, vs = '' + v;
            let oldVal = typeof this.getAttribute === 'function' ? this.getAttribute(ks) : null;
            let attrs = this.__attrs || (this.__attrs = new Map());
            attrs.set(ks, vs);
            if (typeof __aeroLiveSetAttr === 'function' && this.__nid !== undefined) {
                __aeroLiveSetAttr(this.__nid, ks, vs);
            }
            if (typeof __aeroCeAttrChanged === 'function') __aeroCeAttrChanged(this, ks, oldVal, vs);
            if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: ks, oldValue: oldVal });
        };
        Element.prototype.getAttribute = function(k) {
            let ks = '' + k;
            if (this.__nid !== undefined && typeof __aeroLiveGetAttr === 'function') {
                let v = __aeroLiveGetAttr(this.__nid, ks);
                if (v !== '\x00NULL') return v;
            }
            let v = this.__attrs ? this.__attrs.get(ks) : undefined;
            return v === undefined ? null : v;
        };
        Element.prototype.hasAttribute = function(k) { return typeof this.getAttribute === 'function' && this.getAttribute(k) !== null; };
        Element.prototype.hasAttributes = function() { return !!(this.attributes && this.attributes.length > 0); };
        Element.prototype.getAttributeNames = function() {
            let names = [];
            let attrs = this.attributes;
            if (attrs) {
                for (let i = 0; i < attrs.length; i++) names.push(attrs[i].name);
            }
            return names;
        };
        Element.prototype.removeAttribute = function(k) {
            let ks = '' + k;
            let oldVal = typeof this.getAttribute === 'function' ? this.getAttribute(ks) : null;
            if (this.__attrs) this.__attrs.delete(ks);
            if (typeof __aeroLiveRemoveAttr === 'function' && this.__nid !== undefined) {
                __aeroLiveRemoveAttr(this.__nid, ks);
            }
            if (typeof __aeroCeAttrChanged === 'function') __aeroCeAttrChanged(this, ks, oldVal, null);
            if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: ks, oldValue: oldVal });
        };
        Element.prototype.setAttributeNS = function(_ns, qn, v) {
            let ks = '' + qn;
            this.setAttribute(ks, v);
        };
        Element.prototype.getAttributeNS = function(_ns, ln) {
            let ks = '' + ln;
            let v = this.getAttribute(ks);
            if (v !== null) return v;
            if (this.__attrs) {
                let suffix = ':' + ks;
                for (let [ak, av] of this.__attrs.entries()) {
                    if (ak.endsWith(suffix)) return av;
                }
            }
            return null;
        };
        Element.prototype.hasAttributeNS = function(ns, ln) { return this.getAttributeNS(ns, ln) !== null; };
        Element.prototype.removeAttributeNS = function(_ns, ln) {
            let ks = '' + ln;
            this.removeAttribute(ks);
        };
        Element.prototype.toggleAttribute = function(k, force) {
            let ks = '' + k;
            let has = this.hasAttribute(ks);
            if (force === undefined) {
                if (has) { this.removeAttribute(ks); return false; }
                this.setAttribute(ks, '');
                return true;
            }
            if (force) {
                if (!has) this.setAttribute(ks, '');
                return true;
            }
            if (has) this.removeAttribute(ks);
            return false;
        };
        function __aeroProtoQuerySelectorAll(self, sel) {
            let out = new NodeList();
            if (self.__nid !== undefined && typeof __aeroLiveQuerySelectorAll === 'function') {
                let isEl = self.nodeType === 1;
                let raw = __aeroLiveQuerySelectorAll('' + sel, self.__nid);
                if (raw) {
                    for (let id of raw.split(',')) {
                        if (id) {
                            let n = __aeroWrapNid(parseInt(id, 10));
                            if (n && (!isEl || n !== self)) {
                                out.push(n);
                            }
                        }
                    }
                }
                return out;
            }
            (function walk(n) {
                for (let c of (n.childNodes || [])) {
                    if (c.nodeType === 1 && c.matches && c.matches(sel)) out.push(c);
                    walk(c);
                }
            })(self);
            return out;
        }
        Element.prototype.querySelectorAll = function(sel) { return __aeroProtoQuerySelectorAll(this, sel); };
        Element.prototype.querySelector = function(sel) { let l = this.querySelectorAll ? this.querySelectorAll(sel) : __aeroProtoQuerySelectorAll(this, sel); return l.length ? l[0] : null; };
        Element.prototype.requestFullscreen = function() {
            if (typeof document !== 'undefined') {
                document.fullscreenElement = this;
                document.dispatchEvent(new Event('fullscreenchange', { bubbles: true }));
            }
            return Promise.resolve();
        };
        if (typeof document !== 'undefined') {
            if (document.fullscreenEnabled === undefined) document.fullscreenEnabled = true;
            if (document.fullscreenElement === undefined) document.fullscreenElement = null;
            if (!document.exitFullscreen) {
                document.exitFullscreen = function() {
                    document.fullscreenElement = null;
                    document.dispatchEvent(new Event('fullscreenchange', { bubbles: true }));
                    return Promise.resolve();
                };
            }
            if (document.pictureInPictureEnabled === undefined) document.pictureInPictureEnabled = true;
            if (document.pictureInPictureElement === undefined) document.pictureInPictureElement = null;
            if (!document.exitPictureInPicture) {
                document.exitPictureInPicture = function() {
                    document.pictureInPictureElement = null;
                    return Promise.resolve();
                };
            }
        }
        Element.prototype.animate = function(keyframes, options) {
            let listeners = { finish: [], cancel: [] };
            let anim = {
                id: (options && options.id) || '',
                playState: 'running',
                pending: false,
                currentTime: 0,
                playbackRate: 1,
                onfinish: null,
                oncancel: null,
                finished: null,
                ready: null,
                play() { this.playState = 'running'; },
                pause() { this.playState = 'paused'; },
                finish() {
                    if (this.playState === 'finished') return;
                    this.playState = 'finished';
                    let ev = { type: 'finish', target: this };
                    if (typeof this.onfinish === 'function') this.onfinish(ev);
                    for (let fn of listeners.finish.slice()) { try { fn.call(this, ev); } catch (_) {} }
                },
                cancel() {
                    this.playState = 'idle';
                    let ev = { type: 'cancel', target: this };
                    if (typeof this.oncancel === 'function') this.oncancel(ev);
                    for (let fn of listeners.cancel.slice()) { try { fn.call(this, ev); } catch (_) {} }
                },
                reverse() {},
                persist() {},
                commitStyles() {},
                addEventListener(type, fn) {
                    if (typeof fn === 'function' && listeners[type]) listeners[type].push(fn);
                },
                removeEventListener(type, fn) {
                    if (listeners[type]) listeners[type] = listeners[type].filter(f => f !== fn);
                },
                dispatchEvent(ev) {
                    if (ev && listeners[ev.type]) {
                        for (let fn of listeners[ev.type].slice()) { try { fn.call(this, ev); } catch (_) {} }
                    }
                    return true;
                }
            };
            anim.ready = Promise.resolve(anim);
            anim.finished = Promise.resolve().then(() => { anim.finish(); return anim; });
            return anim;
        };
        Element.prototype.getAnimations = function() { return []; };
        DocumentFragment.prototype.querySelectorAll = function(sel) { return __aeroProtoQuerySelectorAll(this, sel); };
        DocumentFragment.prototype.querySelector = function(sel) { let l = this.querySelectorAll ? this.querySelectorAll(sel) : __aeroProtoQuerySelectorAll(this, sel); return l.length ? l[0] : null; };
        Document.prototype.querySelectorAll = function(sel) { return __aeroProtoQuerySelectorAll(this, sel); };
        Document.prototype.querySelector = function(sel) { let l = this.querySelectorAll ? this.querySelectorAll(sel) : __aeroProtoQuerySelectorAll(this, sel); return l.length ? l[0] : null; };
        Element.prototype.getElementsByTagName = function(tag) {
            let out = new HTMLCollection();
            if (this.__nid !== undefined && typeof __aeroLiveGetByTag === 'function') {
                let raw = __aeroLiveGetByTag(this.__nid, '' + tag);
                if (raw) {
                    for (let id of raw.split(',')) {
                        if (id) out.push(__aeroWrapNid(parseInt(id, 10)));
                    }
                }
            }
            return out;
        };
        Element.prototype.getElementsByTagNameNS = function(_ns, tag) {
            return this.getElementsByTagName(tag);
        };
        Element.prototype.getElementsByClassName = function(names) {
            let tokens = ('' + names).trim().split(/\s+/).filter(Boolean);
            let out = new HTMLCollection();
            if (!tokens.length) return out;
            let sel = tokens.map(t => '.' + t).join('');
            let matches = this.querySelectorAll ? this.querySelectorAll(sel) : [];
            for (let el of matches) out.push(el);
            return out;
        };
        Document.prototype.getElementsByTagName = Element.prototype.getElementsByTagName;
        Document.prototype.getElementsByTagNameNS = Element.prototype.getElementsByTagNameNS;
        Document.prototype.getElementsByClassName = Element.prototype.getElementsByClassName;
        ShadowRoot.prototype.getElementById = function(id) {
            let target = '' + id;
            let found = null;
            (function walk(n) {
                if (!n || found) return;
                for (let c of (n.childNodes || [])) {
                    if (c.nodeType === 1 && c.id === target) { found = c; return; }
                    walk(c);
                    if (found) return;
                }
            })(this);
            return found;
        };
        Object.defineProperty(Node.prototype, 'ownerDocument', {
            configurable: true,
            get() { return typeof document !== 'undefined' ? (this === document ? null : document) : null; }
        });
        Object.defineProperty(Node.prototype, 'parentNode', {
            configurable: true,
            get() {
                if (this.nodeType === 11 && this.host) return null;
                if (this.__nid !== undefined && __aeroHasLive()) {
                    let pid = __aeroLiveGetParent(this.__nid);
                    if (pid !== null && pid !== undefined) return __aeroWrapNid(pid);
                }
                return this.__parent || null;
            },
            set(v) { this.__parent = v; }
        });
        Object.defineProperty(Node.prototype, 'parentElement', {
            configurable: true,
            get() {
                let p = this.parentNode;
                return p && p.nodeType === 1 ? p : null;
            }
        });
        Object.defineProperty(Node.prototype, 'isConnected', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveIsConnected === 'function' && __aeroLiveIsConnected(this.__nid)) {
                    return true;
                }
                let cur = this;
                let docEl = typeof document !== 'undefined' ? document.documentElement : null;
                while (cur) {
                    if (cur === docEl || cur === document) return true;
                    cur = cur.parentNode || cur.host || null;
                }
                return false;
            }
        });
        Object.defineProperty(Node.prototype, 'childNodes', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && __aeroHasLive()) return __aeroLiveChildrenList(this.__nid);
                return this.__children || (this.__children = new NodeList());
            }
        });
        Object.defineProperty(Element.prototype, 'children', {
            configurable: true,
            get() {
                let kids = this.childNodes;
                let out = new HTMLCollection();
                for (let i = 0; i < kids.length; i++) {
                    if (kids[i] && kids[i].nodeType === 1) out.push(kids[i]);
                }
                return out;
            }
        });
        Object.defineProperty(DocumentFragment.prototype, 'children', {
            configurable: true,
            get() {
                let kids = this.childNodes;
                let out = new HTMLCollection();
                for (let i = 0; i < kids.length; i++) {
                    if (kids[i] && kids[i].nodeType === 1) out.push(kids[i]);
                }
                return out;
            }
        });
        Object.defineProperty(Node.prototype, 'firstChild', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetFirstChild === 'function' && __aeroHasLive()) {
                    let id = __aeroLiveGetFirstChild(this.__nid);
                    return id >= 0 ? __aeroWrapNid(id) : null;
                }
                let c = this.childNodes;
                return c.length ? c[0] : null;
            }
        });
        Object.defineProperty(Node.prototype, 'lastChild', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetLastChild === 'function' && __aeroHasLive()) {
                    let id = __aeroLiveGetLastChild(this.__nid);
                    return id >= 0 ? __aeroWrapNid(id) : null;
                }
                let c = this.childNodes;
                return c.length ? c[c.length - 1] : null;
            }
        });
        Object.defineProperty(Element.prototype, 'firstElementChild', {
            configurable: true,
            get() {
                let s = this.firstChild;
                while (s && s.nodeType !== 1) s = s.nextSibling;
                return s || null;
            }
        });
        Object.defineProperty(Element.prototype, 'lastElementChild', {
            configurable: true,
            get() {
                let s = this.lastChild;
                while (s && s.nodeType !== 1) s = s.previousSibling;
                return s || null;
            }
        });
        Object.defineProperty(Node.prototype, 'nextSibling', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetNextSibling === 'function' && __aeroHasLive()) {
                    let id = __aeroLiveGetNextSibling(this.__nid);
                    return id >= 0 ? __aeroWrapNid(id) : null;
                }
                let p = this.parentNode;
                if (!p) return null;
                let c = p.childNodes;
                let idx = c.indexOf(this);
                return idx >= 0 && idx + 1 < c.length ? c[idx + 1] : null;
            }
        });
        Object.defineProperty(Node.prototype, 'previousSibling', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetPrevSibling === 'function' && __aeroHasLive()) {
                    let id = __aeroLiveGetPrevSibling(this.__nid);
                    return id >= 0 ? __aeroWrapNid(id) : null;
                }
                let p = this.parentNode;
                if (!p) return null;
                let c = p.childNodes;
                let idx = c.indexOf(this);
                return idx > 0 ? c[idx - 1] : null;
            }
        });
        Object.defineProperty(Node.prototype, 'textContent', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetText === 'function') {
                    return __aeroLiveGetText(this.__nid);
                }
                if (this.__text !== undefined) return this.__text;
                let s = '';
                for (let c of this.childNodes) s += c.textContent || '';
                return s;
            },
            set(v) {
                let oldVal = (this.nodeType === 3 || this.nodeType === 8) ? this.textContent : null;
                let txt = v === null || v === undefined ? '' : '' + v;
                this.__text = txt;
                if (typeof __aeroLiveSetText === 'function' && this.__nid !== undefined) {
                    __aeroLiveSetText(this.__nid, txt);
                }
                if ((this.nodeType === 3 || this.nodeType === 8) && typeof __aeroNotifyMutation === 'function') {
                    __aeroNotifyMutation('characterData', this, { oldValue: oldVal });
                }
            }
        });
        Object.defineProperty(Node.prototype, 'nodeValue', {
            configurable: true,
            get() { return (this.nodeType === 3 || this.nodeType === 8) ? this.textContent : null; },
            set(v) { if (this.nodeType === 3 || this.nodeType === 8) this.textContent = v; }
        });
        Object.defineProperty(Element.prototype, 'nextElementSibling', {
            configurable: true,
            get() {
                let s = this.nextSibling;
                while (s && s.nodeType !== 1) s = s.nextSibling;
                return s || null;
            }
        });
        Object.defineProperty(Element.prototype, 'previousElementSibling', {
            configurable: true,
            get() {
                let s = this.previousSibling;
                while (s && s.nodeType !== 1) s = s.previousSibling;
                return s || null;
            }
        });
        Object.defineProperty(Element.prototype, 'shadowRoot', {
            configurable: true,
            get() { return this.__shadowRoot || null; },
            set(v) { this.__shadowRoot = v; }
        });
        Element.prototype.closest = function(sel) {
            let cur = this;
            while (cur && cur.nodeType === 1) {
                if (typeof cur.matches === 'function' && cur.matches(sel)) return cur;
                cur = cur.parentNode;
            }
            return null;
        };
        Element.prototype.insertAdjacentElement = function(position, element) {
            if (!element) return null;
            let pos = ('' + position).toLowerCase();
            if (pos === 'beforebegin') {
                if (!this.parentNode) return null;
                this.parentNode.insertBefore(element, this);
                return element;
            } else if (pos === 'afterbegin') {
                this.insertBefore(element, this.firstChild || null);
                return element;
            } else if (pos === 'beforeend') {
                this.appendChild(element);
                return element;
            } else if (pos === 'afterend') {
                if (!this.parentNode) return null;
                this.parentNode.insertBefore(element, this.nextSibling || null);
                return element;
            }
            throw new DOMException("The value provided ('" + position + "') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'.", 'SyntaxError');
        };
        Element.prototype.insertAdjacentText = function(position, data) {
            let textNode = document.createTextNode('' + data);
            let pos = ('' + position).toLowerCase();
            if (pos === 'beforebegin') {
                if (this.parentNode) this.parentNode.insertBefore(textNode, this);
            } else if (pos === 'afterbegin') {
                this.insertBefore(textNode, this.firstChild || null);
            } else if (pos === 'beforeend') {
                this.appendChild(textNode);
            } else if (pos === 'afterend') {
                if (this.parentNode) this.parentNode.insertBefore(textNode, this.nextSibling || null);
            } else {
                throw new DOMException("The value provided ('" + position + "') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'.", 'SyntaxError');
            }
        };
        Element.prototype.insertAdjacentHTML = function(position, text) {
            let pos = ('' + position).toLowerCase();
            if (pos !== 'beforebegin' && pos !== 'afterbegin' && pos !== 'beforeend' && pos !== 'afterend') {
                throw new DOMException("The value provided ('" + position + "') is not one of 'beforebegin', 'afterbegin', 'beforeend', or 'afterend'.", 'SyntaxError');
            }
            let tmp = document.createElement('div');
            tmp.innerHTML = '' + text;
            let frag = document.createDocumentFragment();
            while (tmp.firstChild) frag.appendChild(tmp.firstChild);
            if (pos === 'beforebegin') {
                if (this.parentNode) this.parentNode.insertBefore(frag, this);
            } else if (pos === 'afterbegin') {
                this.insertBefore(frag, this.firstChild || null);
            } else if (pos === 'beforeend') {
                this.appendChild(frag);
            } else if (pos === 'afterend') {
                if (this.parentNode) this.parentNode.insertBefore(frag, this.nextSibling || null);
            }
        };
        Object.defineProperty(Element.prototype, 'localName', {
            configurable: true,
            get() { return this.tagName ? String(this.tagName).toLowerCase() : ''; }
        });
        Object.defineProperty(Element.prototype, 'id', {
            configurable: true,
            get() { return this.getAttribute('id') || ''; },
            set(v) { this.setAttribute('id', '' + v); }
        });
        Object.defineProperty(Element.prototype, 'className', {
            configurable: true,
            get() { return this.getAttribute('class') || ''; },
            set(v) { this.setAttribute('class', '' + v); }
        });
        class DOMStringMap {}
        if (typeof globalThis.DOMStringMap === 'undefined') globalThis.DOMStringMap = DOMStringMap;
        if (typeof window !== 'undefined' && window.DOMStringMap === undefined) window.DOMStringMap = DOMStringMap;
        Object.defineProperty(Element.prototype, 'dataset', {
            configurable: true,
            get() {
                const el = this;
                if (el.__datasetProxy) return el.__datasetProxy;
                const toAttr = (p) => 'data-' + String(p).replace(/[A-Z]/g, m => '-' + m.toLowerCase());
                const toProp = (a) => a.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
                el.__datasetProxy = new Proxy(Object.create(DOMStringMap.prototype), {
                    get(_t, p) {
                        if (typeof p === 'symbol') return undefined;
                        let v = el.getAttribute ? el.getAttribute(toAttr(p)) : null;
                        return v === null ? undefined : v;
                    },
                    set(_t, p, v) {
                        if (typeof p !== 'symbol' && el.setAttribute) el.setAttribute(toAttr(p), '' + v);
                        return true;
                    },
                    has(_t, p) {
                        return typeof p !== 'symbol' && el.hasAttribute ? el.hasAttribute(toAttr(p)) : false;
                    },
                    deleteProperty(_t, p) {
                        if (typeof p !== 'symbol' && el.removeAttribute) el.removeAttribute(toAttr(p));
                        return true;
                    },
                    ownKeys() {
                        let out = [];
                        for (let a of (el.attributes || [])) {
                            if (a && a.name && a.name.startsWith('data-')) out.push(toProp(a.name));
                        }
                        return out;
                    },
                    getOwnPropertyDescriptor(_t, p) {
                        if (typeof p === 'symbol') return undefined;
                        let v = el.getAttribute ? el.getAttribute(toAttr(p)) : null;
                        return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true };
                    }
                });
                return el.__datasetProxy;
            }
        });
        for (const __attrProp of ['name', 'title', 'rel', 'target', 'alt', 'type']) {
            if (!(__attrProp in Element.prototype)) {
                Object.defineProperty(Element.prototype, __attrProp, {
                    configurable: true,
                    get() { return this.getAttribute ? (this.getAttribute(__attrProp) || '') : ''; },
                    set(v) { if (this.setAttribute) this.setAttribute(__attrProp, '' + v); }
                });
            }
        }
        if (!('content' in Element.prototype)) {
            Object.defineProperty(Element.prototype, 'content', {
                configurable: true,
                get() {
                    if (this.__tplContent) return this.__tplContent;
                    return this.getAttribute ? (this.getAttribute('content') || '') : '';
                },
                set(v) {
                    if (this.tagName === 'TEMPLATE') { this.__tplContent = v; return; }
                    if (this.setAttribute) this.setAttribute('content', '' + v);
                }
            });
        }
        Object.defineProperty(Element.prototype, 'disabled', {
            configurable: true,
            get() { return this.hasAttribute('disabled'); },
            set(v) { if (v) this.setAttribute('disabled', ''); else this.removeAttribute('disabled'); }
        });
        Object.defineProperty(HTMLElement.prototype, 'hidden', {
            configurable: true,
            get() { return this.hasAttribute('hidden'); },
            set(v) { if (v) this.setAttribute('hidden', ''); else this.removeAttribute('hidden'); }
        });
        const __innerHtmlDesc = {
            configurable: true,
            get() {
                if (this.tagName === 'TEMPLATE' && this.__tplContent) return this.__tplContent.innerHTML;
                if (this.__nid !== undefined && typeof __aeroLiveGetInnerHtml === 'function') {
                    return __aeroLiveGetInnerHtml(this.__nid);
                }
                return this.__html !== undefined ? this.__html : this.textContent;
            },
            set(v) {
                let s = v === null || v === undefined ? '' : '' + v;
                this.__html = s;
                if (this.tagName === 'TEMPLATE') {
                    let frag = this.content;
                    if (frag.__nid !== undefined && typeof __aeroLiveSetInnerHtml === 'function') {
                        __aeroLiveSetInnerHtml(frag.__nid, s);
                    }
                    return;
                }
                if (this.__nid !== undefined && typeof __aeroLiveSetInnerHtml === 'function') {
                    __aeroLiveSetInnerHtml(this.__nid, s);
                    if (typeof __aeroAttachDeclarativeShadowRoots === 'function') {
                        __aeroAttachDeclarativeShadowRoots(this);
                    }
                    if (this.isConnected || (this.host && this.host.isConnected)) {
                        if (typeof __aeroCeConnected === 'function') {
                            let kids = this.childNodes ? this.childNodes.slice() : [];
                            for (let c of kids) __aeroCeConnected(c);
                        }
                    } else if (typeof __aeroCeUpgradeSubtree === 'function') {
                        let kids = this.childNodes ? this.childNodes.slice() : [];
                        for (let c of kids) __aeroCeUpgradeSubtree(c);
                    }
                }
            }
        };
        Object.defineProperty(Element.prototype, 'innerHTML', __innerHtmlDesc);
        Object.defineProperty(ShadowRoot.prototype, 'innerHTML', __innerHtmlDesc);
        Object.defineProperty(ShadowRoot.prototype, 'activeElement', {
            configurable: true,
            get() {
                let cur = globalThis.__aeroDeepActiveElement || null;
                while (cur) {
                    let root = cur.getRootNode ? cur.getRootNode() : null;
                    if (root === this) return cur;
                    if (root && root.host) { cur = root.host; continue; }
                    break;
                }
                return null;
            }
        });
        Object.defineProperty(Element.prototype, 'outerHTML', {
            configurable: true,
            get() {
                if (this.__nid !== undefined && typeof __aeroLiveGetOuterHtml === 'function') {
                    return __aeroLiveGetOuterHtml(this.__nid);
                }
                return this.innerHTML;
            }
        });
        let __aeroShadowSeq = 0;
        Element.prototype.attachShadow = function(init) {
            if (this.shadowRoot) return this.shadowRoot;
            let sid = String(++__aeroShadowSeq);
            let srObj = null;
            if (this.__nid !== undefined && typeof __aeroLiveCreateElement === 'function' && typeof __aeroLiveAppendChild === 'function') {
                let srNid = __aeroLiveCreateElement('aero-shadow-root');
                if (typeof __aeroLiveSetAttr === 'function') {
                    __aeroLiveSetAttr(srNid, 'data-aero-shadow', sid);
                    __aeroLiveSetAttr(this.__nid, 'data-aero-host', sid);
                }
                __aeroLiveAppendChild(this.__nid, srNid);
                srObj = __aeroWrapNid(srNid);
                srObj.nodeType = 11;
                srObj.nodeName = '#document-fragment';
                srObj.tagName = '#shadow-root';
            } else {
                srObj = {
                    nodeType: 11,
                    nodeName: '#document-fragment',
                    tagName: '#shadow-root',
                    setAttribute() {}
                };
                if (typeof __aeroLiveCreateFragment === 'function') {
                    srObj.__nid = __aeroLiveCreateFragment();
                }
                srObj = __aeroEnhanceNode(srObj);
                if (srObj.__nid !== undefined && typeof __aeroNodeCache !== 'undefined') {
                    __aeroNodeCache.set(srObj.__nid, srObj);
                }
            }
            srObj.mode = (init && init.mode) || 'open';
            srObj.host = this;
            srObj.adoptedStyleSheets = srObj.adoptedStyleSheets || [];
            Object.setPrototypeOf(srObj, ShadowRoot.prototype);
            srObj.getElementById = function(id) {
                return this.querySelector ? this.querySelector('#' + id) : null;
            };
            srObj.__notifySlotChange = function() {
                let slots = srObj.querySelectorAll('slot');
                for (let s of slots) {
                    if (typeof s.dispatchEvent === 'function') s.dispatchEvent(new CustomEvent('slotchange', { bubbles: true }));
                }
            };
            if (!init || init.mode !== 'closed') this.shadowRoot = srObj;
            return srObj;
        };
        Element.prototype.attachInternals = function() {
            if (this.__aeroInternals) return this.__aeroInternals;
            if (typeof ElementInternals === 'function') {
                this.__aeroInternals = new ElementInternals(this);
                return this.__aeroInternals;
            }
            return null;
        };
        function __aeroAttachDeclarativeShadowRoots(root) {
            if (!root || typeof root.querySelectorAll !== 'function') return;
            let tpls = root.querySelectorAll('template');
            for (let tpl of tpls) {
                let mode = tpl.getAttribute ? tpl.getAttribute('shadowrootmode') : null;
                if (mode !== 'open' && mode !== 'closed') continue;
                let host = tpl.parentNode;
                if (!host || typeof host.attachShadow !== 'function' || host.shadowRoot) continue;
                let sr = host.attachShadow({ mode: mode });
                let content = tpl.content;
                if (content && content.childNodes) {
                    while (content.firstChild) sr.appendChild(content.firstChild);
                } else {
                    while (tpl.firstChild) sr.appendChild(tpl.firstChild);
                }
                host.removeChild(tpl);
                __aeroAttachDeclarativeShadowRoots(sr);
            }
        }
        function __aeroToNodesFrag(args) {
            let frag = document.createDocumentFragment();
            for (let i = 0; i < args.length; i++) {
                let item = args[i];
                if (item && typeof item === 'object' && item.nodeType) {
                    frag.appendChild(item);
                } else {
                    frag.appendChild(document.createTextNode(item === undefined ? 'undefined' : '' + item));
                }
            }
            return frag;
        }
        function __aeroMatchCompound(el, comp) {
            if (!el || el.nodeType !== 1 || !comp) return false;
            let rest = comp.trim();
            if (!rest) return false;
            if (rest === '*') return true;
            // Match optional leading tag name
            let mTag = rest.match(/^[a-zA-Z0-9_-]+/);
            if (mTag) {
                if (!el.tagName || el.tagName.toLowerCase() !== mTag[0].toLowerCase()) return false;
                rest = rest.slice(mTag[0].length);
            } else if (rest[0] === '*') {
                rest = rest.slice(1);
            }
            while (rest.length > 0) {
                if (rest[0] === '#') {
                    let m = rest.slice(1).match(/^[a-zA-Z0-9_-]+/);
                    if (!m || el.id !== m[0]) return false;
                    rest = rest.slice(1 + m[0].length);
                } else if (rest[0] === '.') {
                    let m = rest.slice(1).match(/^[a-zA-Z0-9_-]+/);
                    if (!m || !el.classList || !el.classList.contains(m[0])) return false;
                    rest = rest.slice(1 + m[0].length);
                } else if (rest[0] === '[') {
                    let end = rest.indexOf(']');
                    if (end < 0) return false;
                    let inner = rest.slice(1, end);
                    let eq = inner.indexOf('=');
                    if (eq < 0) {
                        if (!el.hasAttribute || !el.hasAttribute(inner.trim())) return false;
                    } else {
                        let k = inner.slice(0, eq).trim();
                        let v = inner.slice(eq + 1).trim().replace(/^['"]|['"]$/g, '');
                        if (!el.getAttribute || el.getAttribute(k) !== v) return false;
                    }
                    rest = rest.slice(end + 1);
                } else {
                    return false;
                }
            }
            return true;
        }
        Element.prototype.matches = function(sel) {
            if (this.__nid !== undefined && typeof __aeroLiveMatches === 'function') {
                return !!__aeroLiveMatches(this.__nid, '' + sel);
            }
            let s = ('' + sel).trim();
            if (!s) return false;
            for (let part of s.split(',')) {
                let p = part.trim();
                if (!p) continue;
                let tokens = p.split(/\s+/);
                if (tokens.length === 1) {
                    if (__aeroMatchCompound(this, tokens[0])) return true;
                } else if (__aeroMatchCompound(this, tokens[tokens.length - 1])) {
                    let cur = this.parentElement;
                    let idx = tokens.length - 2;
                    while (cur && idx >= 0) {
                        if (__aeroMatchCompound(cur, tokens[idx])) idx--;
                        cur = cur.parentElement;
                    }
                    if (idx < 0) return true;
                }
            }
            return false;
        };
        Element.prototype.webkitMatchesSelector = Element.prototype.matches;
        Element.prototype.mozMatchesSelector = Element.prototype.matches;
        Element.prototype.msMatchesSelector = Element.prototype.matches;

        for (let proto of [Element.prototype, Document.prototype, DocumentFragment.prototype]) {
            if (typeof proto.append !== 'function') {
                proto.append = function(...nodes) {
                    this.appendChild(__aeroToNodesFrag(nodes));
                };
            }
            if (typeof proto.prepend !== 'function') {
                proto.prepend = function(...nodes) {
                    this.insertBefore(__aeroToNodesFrag(nodes), this.firstChild || null);
                };
            }
            if (typeof proto.replaceChildren !== 'function') {
                proto.replaceChildren = function(...nodes) {
                    while (this.firstChild) this.removeChild(this.firstChild);
                    if (nodes.length) this.appendChild(__aeroToNodesFrag(nodes));
                };
            }
        }
        class CharacterData extends Node {}
        for (let proto of [Element.prototype, CharacterData.prototype]) {
            if (typeof proto.before !== 'function') {
                proto.before = function(...nodes) {
                    if (this.parentNode) this.parentNode.insertBefore(__aeroToNodesFrag(nodes), this);
                };
            }
            if (typeof proto.after !== 'function') {
                proto.after = function(...nodes) {
                    if (this.parentNode) this.parentNode.insertBefore(__aeroToNodesFrag(nodes), this.nextSibling || null);
                };
            }
            if (typeof proto.replaceWith !== 'function') {
                proto.replaceWith = function(...nodes) {
                    if (this.parentNode) this.parentNode.replaceChild(__aeroToNodesFrag(nodes), this);
                };
            }
        }
        class Text extends CharacterData {}
        class CDATASection extends Text {}
        class Comment extends CharacterData {}
        class ProcessingInstruction extends CharacterData {}
        class DocumentType extends Node {}
        class Attr extends Node {}
        if (typeof window !== 'undefined') {
            window.CharacterData = CharacterData;
            window.Text = Text;
            window.CDATASection = CDATASection;
            window.Comment = Comment;
            window.ProcessingInstruction = ProcessingInstruction;
            window.DocumentType = DocumentType;
            window.Attr = Attr;
        }
        function NodeList() { return []; }
        function HTMLCollection() { return []; }
        class Selection {
            constructor() {
                this.__ranges = [];
                this.anchorNode = null;
                this.anchorOffset = 0;
                this.focusNode = null;
                this.focusOffset = 0;
                this.isCollapsed = true;
            }
            get rangeCount() { return this.__ranges.length; }
            getRangeAt(i) { return this.__ranges[i] || null; }
            addRange(r) { if (r) this.__ranges.push(r); }
            removeRange(r) { this.__ranges = this.__ranges.filter(x => x !== r); }
            removeAllRanges() { this.__ranges = []; }
            collapse() { this.isCollapsed = true; }
            collapseToStart() {}
            collapseToEnd() {}
            selectAllChildren() {}
            toString() { return ''; }
        }
        globalThis.getSelection = function() { return new Selection(); };
        class Range {
            constructor() {
                this.startContainer = (typeof document !== 'undefined' && (document.body || document.documentElement)) || null;
                this.startOffset = 0;
                this.endContainer = this.startContainer;
                this.endOffset = 0;
                this.collapsed = true;
            }
            setStart(n, o) { this.startContainer = n; this.startOffset = o|0; this.collapsed = (this.startContainer === this.endContainer && this.startOffset === this.endOffset); }
            setEnd(n, o) { this.endContainer = n; this.endOffset = o|0; this.collapsed = (this.startContainer === this.endContainer && this.startOffset === this.endOffset); }
            collapse(toStart) { if (toStart) { this.endContainer = this.startContainer; this.endOffset = this.startOffset; } else { this.startContainer = this.endContainer; this.startOffset = this.endOffset; } this.collapsed = true; }
            selectNode(n) { this.startContainer = n; this.startOffset = 0; this.endContainer = n; this.endOffset = 1; this.collapsed = false; }
            selectNodeContents(n) { this.startContainer = n; this.startOffset = 0; this.endContainer = n; this.endOffset = (n && n.childNodes ? n.childNodes.length : 0); this.collapsed = this.endOffset === 0; }
            cloneRange() { let r = new Range(); r.startContainer = this.startContainer; r.startOffset = this.startOffset; r.endContainer = this.endContainer; r.endOffset = this.endOffset; r.collapsed = this.collapsed; return r; }
            getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0 }; }
            getClientRects() { return []; }
            detach() {}
            insertNode(n) { if (this.startContainer && this.startContainer.insertBefore) this.startContainer.insertBefore(n, this.startContainer.childNodes[this.startOffset] || null); }
            deleteContents() {}
            toString() { return this.startContainer && this.startContainer.textContent ? String(this.startContainer.textContent) : ''; }
            createContextualFragment(html) {
                let frag = document.createDocumentFragment();
                let tmp = document.createElement('div');
                tmp.innerHTML = '' + html;
                while (tmp.firstChild) frag.appendChild(tmp.firstChild);
                return frag;
            }
        }
        Document.prototype.createRange = function() { return new Range(); };
        Object.defineProperty(Document.prototype, 'baseURI', {
            configurable: true,
            get() {
                let b = this.querySelector ? this.querySelector('base[href]') : null;
                let loc = (typeof location !== 'undefined' && location.href) || 'about:blank';
                if (b) {
                    try { return new URL(b.getAttribute('href'), loc).href; } catch (_) {}
                }
                return loc;
            }
        });
        function __aeroAnchorUrl(el) {
            let raw = el.getAttribute ? el.getAttribute('href') : null;
            if (!raw) return null;
            let base = (typeof document !== 'undefined' && document.baseURI) || (typeof location !== 'undefined' && location.href) || 'https://localhost/';
            try { return new URL(raw, base); } catch (_) { return null; }
        }
        for (const __uProp of ['protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash', 'origin']) {
            Object.defineProperty(HTMLAnchorElement.prototype, __uProp, {
                configurable: true,
                get() {
                    let u = __aeroAnchorUrl(this);
                    return u ? (u[__uProp] || '') : '';
                },
                set(v) {
                    if (__uProp === 'origin') return;
                    let u = __aeroAnchorUrl(this);
                    if (u) { u[__uProp] = '' + v; this.setAttribute('href', u.href); }
                }
            });
        }
        class DOMParser {
            parseFromString(str, _type) {
                let d = Object.create(Document.prototype);
                let html = document.createElement('html');
                html.innerHTML = '' + str;
                d.documentElement = html;
                d.body = html.querySelector('body') || html;
                d.head = html.querySelector('head') || html;
                d.nodeType = 9;
                d.nodeName = '#document';
                return d;
            }
        }
        if (typeof queueMicrotask !== 'function') {
            globalThis.queueMicrotask = function(fn) { Promise.resolve().then(fn); };
        }

        function __aeroHasLive() {
            return typeof __aeroLiveNodeInfo === 'function';
        }

        function __aeroWrapNid(nid) {
            if (nid === null || nid === undefined) return null;
            let key = Number(nid);
            let existing = __aeroNodeCache.get(key);
            if (existing) return existing;
            let info = __aeroHasLive() ? __aeroLiveNodeInfo(key) : '1|DIV';
            let parts = info ? info.split('|') : ['1', 'DIV'];
            let nt = parseInt(parts[0], 10) || 1;
            let nm = parts[1] || 'DIV';
            let proto = nt === 3 ? Text.prototype
                : nt === 8 ? Comment.prototype
                : nt === 9 ? Document.prototype
                : nt === 11 ? DocumentFragment.prototype
                : nm === 'TEMPLATE' ? HTMLTemplateElement.prototype
                : nm === 'SLOT' ? HTMLSlotElement.prototype
                : nm === 'IFRAME' ? HTMLIFrameElement.prototype
                : nm === 'VIDEO' ? HTMLVideoElement.prototype
                : nm === 'AUDIO' ? HTMLAudioElement.prototype
                : nm === 'IMG' ? HTMLImageElement.prototype
                : nm === 'INPUT' ? HTMLInputElement.prototype
                : nm === 'A' ? HTMLAnchorElement.prototype
                : nm === 'SCRIPT' ? HTMLScriptElement.prototype
                : nm === 'STYLE' ? HTMLStyleElement.prototype
                : nm === 'LINK' ? HTMLLinkElement.prototype
                : HTMLElement.prototype;
            let el = Object.create(proto);
            el.__nid = key;
            el.__nodeType = nt;
            el.__nodeName = nm;
            el.tagName = nt === 1 ? nm : undefined;
            el.nodeType = nt;
            el.nodeName = nm;
            __aeroNodeCache.set(key, el);
            return __aeroEnhanceNode(el);
        }

        function __aeroLiveChildrenList(nid) {
            if (!__aeroHasLive()) return [];
            let raw = __aeroLiveGetChildren(nid);
            if (!raw) return [];
            let ids = raw.split(',');
            let out = [];
            for (let i = 0; i < ids.length; i++) {
                if (ids[i]) out.push(__aeroWrapNid(parseInt(ids[i], 10)));
            }
            return out;
        }

        function __aeroEnhanceNode(el) {
            if (!el) return null;
            if (el.__enhanced) return el;
            el.__enhanced = true;
            el.__listeners = new Map();
            el.classList = new DOMTokenList(el);
            el.style = new CSSStyleDeclaration(el);
            el.__attrs = el.__attrs || new Map();
            if (el.__nid !== undefined) __aeroNodeCache.set(Number(el.__nid), el);
            if (el.nodeType === undefined) {
                let tn = el.tagName || '';
                el.nodeType = tn === '#text' ? 3 : tn === '#comment' ? 8 : tn === '#document' ? 9 : tn === '#document-fragment' ? 11 : 1;
                el.nodeName = tn || 'DIV';
            }

            if (el.tagName === 'META' && !('content' in el)) {
                Object.defineProperty(el, 'content', {
                    configurable: true,
                    get() { return this.getAttribute ? (this.getAttribute('content') || '') : ''; },
                    set(v) { if (this.setAttribute) this.setAttribute('content', '' + v); }
                });
            }
            if (!('src' in el) && (el.tagName === 'SCRIPT' || el.tagName === 'IMG' || el.tagName === 'IFRAME' || el.tagName === 'SOURCE' || el.tagName === 'TRACK' || el.tagName === 'EMBED')) {
                Object.defineProperty(el, 'src', {
                    configurable: true,
                    get() {
                        let raw = this.getAttribute('src');
                        if (!raw) return '';
                        try { return new URL(raw, (typeof document !== 'undefined' && document.baseURI) || (typeof location !== 'undefined' && location.href) || 'about:blank').href; } catch (_) { return raw; }
                    },
                    set(v) {
                        this.setAttribute('src', '' + v);
                        if (this.tagName === 'IMG' && v) {
                            this.__imgLoaded = true;
                            let selfImg = this;
                            if (typeof queueMicrotask === 'function') {
                                queueMicrotask(() => {
                                    if (typeof selfImg.dispatchEvent === 'function') {
                                        selfImg.dispatchEvent(new Event('load'));
                                    }
                                });
                            }
                        }
                    }
                });
            }
            if (el.tagName === 'IMG' && !el.__imgPropsInit) {
                el.__imgPropsInit = true;
                Object.defineProperty(el, 'complete', {
                    configurable: true,
                    get() { return !!(this.__imgLoaded || this.getAttribute('src')); }
                });
                Object.defineProperty(el, 'naturalWidth', {
                    configurable: true,
                    get() { return (this.getAttribute('src')) ? (parseInt(this.getAttribute('width'), 10) || 360) : 0; }
                });
                Object.defineProperty(el, 'naturalHeight', {
                    configurable: true,
                    get() { return (this.getAttribute('src')) ? (parseInt(this.getAttribute('height'), 10) || 202) : 0; }
                });
                el.decode = function() { return Promise.resolve(); };
            }
            if (!('href' in el) && (el.tagName === 'A' || el.tagName === 'LINK' || el.tagName === 'AREA' || el.tagName === 'BASE')) {
                Object.defineProperty(el, 'href', {
                    configurable: true,
                    get() {
                        let raw = this.getAttribute('href');
                        if (!raw) return '';
                        try { return new URL(raw, (typeof document !== 'undefined' && document.baseURI) || (typeof location !== 'undefined' && location.href) || 'about:blank').href; } catch (_) { return raw; }
                    },
                    set(v) { this.setAttribute('href', '' + v); }
                });
            }
            Object.defineProperty(el, 'attributes', {
                configurable: true,
                get() {
                    if (this.__nid !== undefined && typeof __aeroLiveGetAttrs === 'function') {
                        try {
                            let arr = JSON.parse(__aeroLiveGetAttrs(this.__nid));
                            arr.getNamedItem = function(n) { return arr.find(a => a.name === n) || null; };
                            return arr;
                        } catch (_) {}
                    }
                    let arr = [];
                    if (this.__attrs) {
                        for (let kv of this.__attrs) arr.push({ name: kv[0], value: kv[1] });
                    }
                    arr.getNamedItem = function(n) { return arr.find(a => a.name === n) || null; };
                    return arr;
                }
            });
            if (el.tagName === 'TEMPLATE' || el.__nodeName === 'TEMPLATE') {
                let frag = document.createDocumentFragment();
                el.__tplContent = frag;
                el.content = frag;
                if (el.__nid !== undefined && typeof __aeroLiveGetChildren === 'function') {
                    let raw = __aeroLiveGetChildren(el.__nid);
                    if (raw) {
                        for (let cid of raw.split(',')) {
                            if (cid) {
                                let child = __aeroWrapNid(parseInt(cid, 10));
                                if (child) frag.appendChild(child);
                            }
                        }
                    }
                }
            }
            if (el.tagName === 'META' || el.__nodeName === 'META') {
                Object.defineProperty(el, 'content', {
                    get() { return this.getAttribute('content') || ''; },
                    set(v) { this.setAttribute('content', '' + v); },
                    configurable: true
                });
                Object.defineProperty(el, 'httpEquiv', {
                    get() { return this.getAttribute('http-equiv') || ''; },
                    set(v) { this.setAttribute('http-equiv', '' + v); },
                    configurable: true
                });
            }
            if (el.tagName === 'META' || el.tagName === 'INPUT' || el.tagName === 'SELECT' || el.tagName === 'TEXTAREA' || el.tagName === 'BUTTON' || el.tagName === 'FORM' || el.tagName === 'A' || el.tagName === 'IFRAME') {
                Object.defineProperty(el, 'name', {
                    get() { return this.getAttribute('name') || ''; },
                    set(v) { this.setAttribute('name', '' + v); },
                    configurable: true
                });
            }

            // hasChildNodes, cloneNode, getRootNode, contains, compareDocumentPosition,
            // setAttribute, getAttribute, hasAttribute, removeAttribute,
            // querySelector, querySelectorAll, getElementsByTagName,
            // addEventListener, removeEventListener, dispatchEvent inherited from prototypes
            el.getAttributeNode = function(k) {
                let ks = '' + k;
                let v = this.getAttribute(ks);
                if (v === null) return null;
                return { name: ks, nodeName: ks, value: v, nodeValue: v, specified: true, ownerElement: this };
            };
            el.setAttributeNode = function(attr) {
                if (!attr || !attr.name) return null;
                let prev = this.getAttributeNode(attr.name);
                this.setAttribute(attr.name, attr.value === undefined || attr.value === null ? '' : '' + attr.value);
                return prev;
            };
            el.removeAttributeNode = function(attr) {
                if (attr && attr.name) this.removeAttribute(attr.name);
                return attr || null;
            };
            el.getBoundingClientRect = function() {
                if (this.__nid !== undefined && typeof __aeroLiveGetLayoutRect === 'function') {
                    let vpW = (typeof window !== 'undefined' && window.innerWidth) ? window.innerWidth : 1280;
                    let vpH = (typeof window !== 'undefined' && window.innerHeight) ? window.innerHeight : 720;
                    let raw = __aeroLiveGetLayoutRect(this.__nid, vpW, vpH);
                    if (raw) {
                        let p = raw.split(',');
                        let mut x = parseFloat(p[0]) || 0;
                        let mut y = parseFloat(p[1]) || 0;
                        let w = parseFloat(p[2]) || 0;
                        let h = parseFloat(p[3]) || 0;
                        let isFixed = false;
                        let cur = this;
                        while (cur && cur.nodeType === 1) {
                            if (cur.style && cur.style.position === 'fixed') { isFixed = true; break; }
                            if (typeof getComputedStyle === 'function') {
                                try { if (getComputedStyle(cur).position === 'fixed') { isFixed = true; break; } } catch (_) {}
                            }
                            if (cur === document.documentElement) break;
                            cur = cur.parentNode;
                        }
                        if (!isFixed && typeof window !== 'undefined') {
                            x -= (window.scrollX || 0);
                            y -= (window.scrollY || 0);
                        }
                        let anc = this.parentNode;
                        while (anc && anc.nodeType === 1 && anc !== document.documentElement) {
                            if (anc.__scrollLeft) x -= anc.__scrollLeft;
                            if (anc.__scrollTop) y -= anc.__scrollTop;
                            anc = anc.parentNode;
                        }
                        return { x, y, left: x, top: y, width: w, height: h, right: x + w, bottom: y + h };
                    }
                }
                let st = this.style;
                let g = k => (st && (st[k] || (st.getPropertyValue && st.getPropertyValue(k)))) || '0';
                let w = parseFloat(g('width')) || 0;
                let h = parseFloat(g('height')) || 0;
                let l = parseFloat(g('left')) || 0;
                let t = parseFloat(g('top')) || 0;
                return { x: l, y: t, left: l, top: t, width: w, height: h, right: l + w, bottom: t + h };
            };
            if (!Object.getOwnPropertyDescriptor(el, 'clientWidth')) {
                const _getRectParts = (node) => {
                    if (node && node.__nid !== undefined && typeof __aeroLiveGetLayoutRect === 'function') {
                        let vpW = (typeof window !== 'undefined' && window.innerWidth) ? window.innerWidth : 1280;
                        let vpH = (typeof window !== 'undefined' && window.innerHeight) ? window.innerHeight : 720;
                        let raw = __aeroLiveGetLayoutRect(node.__nid, vpW, vpH);
                        if (raw) return raw.split(',').map(v => parseFloat(v) || 0);
                    }
                    let r = node && node.getBoundingClientRect ? node.getBoundingClientRect() : { left: 0, top: 0, width: 0, height: 0 };
                    return [r.left, r.top, r.width, r.height, r.width, r.height, r.width, r.height];
                };
                const _computeOffsetParent = (node) => {
                    if (!node || !node.isConnected) return null;
                    if (typeof document !== 'undefined' && (node === document.body || node === document.documentElement)) return null;
                    let csSelf = typeof getComputedStyle === 'function' ? getComputedStyle(node) : null;
                    if (csSelf && (csSelf.display === 'none' || csSelf.position === 'fixed')) return null;
                    let cur = node.parentElement;
                    while (cur) {
                        if (typeof document !== 'undefined' && cur === document.documentElement) return null;
                        if (typeof document !== 'undefined' && cur === document.body) return cur;
                        let cs = typeof getComputedStyle === 'function' ? getComputedStyle(cur) : null;
                        if (cs && cs.display === 'none') return null;
                        if (cs && cs.position && cs.position !== 'static') return cur;
                        let tn = (cur.tagName || '').toUpperCase();
                        if (tn === 'TD' || tn === 'TH' || tn === 'TABLE') return cur;
                        cur = cur.parentElement;
                    }
                    return (typeof document !== 'undefined' && document.body) ? document.body : null;
                };
                Object.defineProperty(el, 'offsetParent', {
                    configurable: true,
                    get() { return _computeOffsetParent(this); }
                });
                Object.defineProperty(el, 'offsetWidth', { configurable: true, get() { return Math.round(_getRectParts(this)[2]); } });
                Object.defineProperty(el, 'offsetHeight', { configurable: true, get() { return Math.round(_getRectParts(this)[3]); } });
                Object.defineProperty(el, 'offsetLeft', {
                    configurable: true,
                    get() {
                        let p = _getRectParts(this);
                        let op = this.offsetParent;
                        if (op && typeof document !== 'undefined' && op !== document.body && op !== document.documentElement) {
                            let opP = _getRectParts(op);
                            let cs = typeof getComputedStyle === 'function' ? getComputedStyle(op) : null;
                            let bl = cs ? (parseFloat(cs.borderLeftWidth) || 0) : 0;
                            return Math.round(p[0] - (opP[0] + bl));
                        }
                        return Math.round(p[0]);
                    }
                });
                Object.defineProperty(el, 'offsetTop', {
                    configurable: true,
                    get() {
                        let p = _getRectParts(this);
                        let op = this.offsetParent;
                        if (op && typeof document !== 'undefined' && op !== document.body && op !== document.documentElement) {
                            let opP = _getRectParts(op);
                            let cs = typeof getComputedStyle === 'function' ? getComputedStyle(op) : null;
                            let bt = cs ? (parseFloat(cs.borderTopWidth) || 0) : 0;
                            return Math.round(p[1] - (opP[1] + bt));
                        }
                        return Math.round(p[1]);
                    }
                });
                Object.defineProperty(el, 'clientWidth', {
                    configurable: true,
                    get() {
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined') {
                            return window.innerWidth || 1280;
                        }
                        return Math.round(_getRectParts(this)[4]);
                    }
                });
                Object.defineProperty(el, 'clientHeight', {
                    configurable: true,
                    get() {
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined') {
                            return window.innerHeight || 720;
                        }
                        return Math.round(_getRectParts(this)[5]);
                    }
                });
                Object.defineProperty(el, 'scrollWidth', {
                    configurable: true,
                    get() {
                        let sw = _getRectParts(this)[6];
                        return Math.max(this.clientWidth, Math.round(sw || 0));
                    }
                });
                Object.defineProperty(el, 'scrollHeight', {
                    configurable: true,
                    get() {
                        let sh = _getRectParts(this)[7];
                        return Math.max(this.clientHeight, Math.round(sh || 0));
                    }
                });
            }
            el.getClientRects = function() {
                if (!this.isConnected) return [];
                let st = this.style;
                if (st && st.display === 'none') return [];
                return [this.getBoundingClientRect()];
            };
            el.replaceChildren = function(...nodes) {
                while (this.firstChild) this.removeChild(this.firstChild);
                for (let n of nodes) {
                    this.appendChild(typeof n === 'string' ? document.createTextNode(n) : n);
                }
            };
            el.remove = function() {
                if (this.parentNode) this.parentNode.removeChild(this);
            };
            el.before = function(...nodes) {
                if (!this.parentNode) return;
                for (let n of nodes) {
                    this.parentNode.insertBefore(typeof n === 'string' ? document.createTextNode(n) : n, this);
                }
            };
            el.after = function(...nodes) {
                if (!this.parentNode) return;
                let ref = this.nextSibling;
                for (let n of nodes) {
                    this.parentNode.insertBefore(typeof n === 'string' ? document.createTextNode(n) : n, ref);
                }
            };
            // cloneNode inherited from Node.prototype
            // getRootNode, contains, compareDocumentPosition inherited from Node.prototype
            // querySelector, querySelectorAll, getElementsByTagName, matches, closest inherited from Element.prototype
            el.focus = function(opts) {
                if (typeof document !== 'undefined') {
                    let prevDeep = globalThis.__aeroDeepActiveElement || null;
                    let prevLight = document.activeElement;
                    if (prevDeep && prevDeep !== this && typeof prevDeep.blur === 'function') {
                        prevDeep.blur();
                    } else if (prevDeep && prevDeep !== this && typeof prevDeep.dispatchEvent === 'function') {
                        prevDeep.dispatchEvent(new FocusEvent('blur', { bubbles: false, relatedTarget: this }));
                        prevDeep.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: this }));
                    }
                    globalThis.__aeroDeepActiveElement = this;
                    let focusVis = !!(globalThis.__aeroFocusVisiblePending || (opts && opts.focusVisible));
                    globalThis.__aeroFocusVisiblePending = false;
                    if (typeof __aeroLiveSetFocused === 'function') {
                        __aeroLiveSetFocused(this.__nid !== undefined ? this.__nid : -1, focusVis);
                    }
                    if (this.tagName === 'INPUT' || this.tagName === 'TEXTAREA') {
                        let v = this.value || '';
                        this.__focusVal = v;
                        if (this.__selStart === undefined) this.__selStart = v.length;
                        if (this.__selEnd === undefined) this.__selEnd = v.length;
                    } else if (this.isContentEditable && this.__ceCaret === undefined) {
                        this.__ceCaret = (this.textContent || '').length;
                        this.__ceSelStart = this.__ceCaret;
                        this.__ceSelEnd = this.__ceCaret;
                    }
                    this.dispatchEvent(new FocusEvent('focus', { bubbles: false, relatedTarget: prevDeep || prevLight }));
                    this.dispatchEvent(new FocusEvent('focusin', { bubbles: true, relatedTarget: prevDeep || prevLight }));
                }
            };
            el.blur = function() {
                let curDeep = globalThis.__aeroDeepActiveElement || (typeof document !== 'undefined' ? document.activeElement : null);
                if (typeof document !== 'undefined' && curDeep === this) {
                    if ((this.tagName === 'INPUT' || this.tagName === 'TEXTAREA') && this.__focusVal !== undefined && (this.value || '') !== this.__focusVal) {
                        this.__focusVal = this.value || '';
                        this.dispatchEvent(new Event('change', { bubbles: true }));
                    }
                    globalThis.__aeroDeepActiveElement = document.body || null;
                    if (typeof __aeroLiveSetFocused === 'function') {
                        __aeroLiveSetFocused(-1, false);
                    }
                    this.dispatchEvent(new FocusEvent('blur', { bubbles: false }));
                    this.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
                }
            };
            if (!el.__cePropsInit) {
                el.__cePropsInit = true;
                Object.defineProperty(el, 'contentEditable', {
                    configurable: true,
                    get() {
                        let v = this.getAttribute ? this.getAttribute('contenteditable') : null;
                        if (v === null || v === undefined) return 'inherit';
                        let l = ('' + v).toLowerCase();
                        if (l === '' || l === 'true') return 'true';
                        if (l === 'plaintext-only') return 'plaintext-only';
                        if (l === 'false') return 'false';
                        return 'inherit';
                    },
                    set(v) {
                        let s = (v === null || v === undefined) ? 'inherit' : ('' + v).toLowerCase();
                        if (s === 'inherit') {
                            if (this.removeAttribute) this.removeAttribute('contenteditable');
                        } else if (s === '' || s === 'true' || s === 'false' || s === 'plaintext-only') {
                            if (this.setAttribute) this.setAttribute('contenteditable', s);
                        } else {
                            throw new DOMException("The value provided ('" + v + "') is not one of 'true', 'false', 'plaintext-only', or 'inherit'.", 'SyntaxError');
                        }
                    }
                });
                Object.defineProperty(el, 'isContentEditable', {
                    configurable: true,
                    get() {
                        let cur = this;
                        while (cur && cur.nodeType === 1) {
                            let ce = cur.getAttribute ? cur.getAttribute('contenteditable') : null;
                            if (ce !== null && ce !== undefined) {
                                let l = ('' + ce).toLowerCase();
                                if (l === '' || l === 'true' || l === 'plaintext-only') return true;
                                if (l === 'false') return false;
                            }
                            cur = cur.parentNode;
                        }
                        return false;
                    }
                });
            }
            if ((el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') && !el.__inputPropsInit) {
                el.__inputPropsInit = true;
                Object.defineProperty(el, 'value', {
                    configurable: true,
                    get() {
                        if (this.__value !== undefined) return this.__value;
                        return this.getAttribute ? (this.getAttribute('value') || '') : '';
                    },
                    set(v) {
                        let s = (v === null || v === undefined) ? '' : '' + v;
                        this.__value = s;
                        if (this.__selStart === undefined || this.__selStart > s.length) this.__selStart = s.length;
                        if (this.__selEnd === undefined || this.__selEnd > s.length) this.__selEnd = s.length;
                        if (this.setAttribute) this.setAttribute('value', s);
                    }
                });
                Object.defineProperty(el, 'selectionStart', {
                    configurable: true,
                    get() {
                        let len = (this.value || '').length;
                        return this.__selStart === undefined ? len : Math.min(Math.max(0, this.__selStart), len);
                    },
                    set(n) {
                        let len = (this.value || '').length;
                        this.__selStart = Math.min(Math.max(0, n | 0), len);
                        if (this.__selEnd !== undefined && this.__selEnd < this.__selStart) this.__selEnd = this.__selStart;
                    }
                });
                Object.defineProperty(el, 'selectionEnd', {
                    configurable: true,
                    get() {
                        let len = (this.value || '').length;
                        return this.__selEnd === undefined ? len : Math.min(Math.max(0, this.__selEnd), len);
                    },
                    set(n) {
                        let len = (this.value || '').length;
                        this.__selEnd = Math.min(Math.max(0, n | 0), len);
                        if (this.__selStart !== undefined && this.__selStart > this.__selEnd) this.__selStart = this.__selEnd;
                    }
                });
                el.setSelectionRange = function(start, end, dir) {
                    let len = (this.value || '').length;
                    let s = Math.min(Math.max(0, start | 0), len);
                    let e = Math.min(Math.max(s, end | 0), len);
                    this.__selStart = s;
                    this.__selEnd = e;
                    this.selectionDirection = dir || 'none';
                };
                Object.defineProperty(el, 'form', {
                    configurable: true,
                    get() {
                        let p = this.parentNode;
                        while (p) {
                            if (p.tagName === 'FORM') return p;
                            p = p.parentNode;
                        }
                        return null;
                    }
                });
            }
            if (el.tagName === 'FORM' && !el.__formPropsInit) {
                el.__formPropsInit = true;
                const __doFormSubmit = function(formEl) {
                    let method = (formEl.getAttribute('method') || 'GET').toUpperCase();
                    let action = formEl.getAttribute('action') || (typeof location !== 'undefined' ? location.pathname : '');
                    let params = [];
                    if (typeof formEl.querySelectorAll === 'function') {
                        let controls = formEl.querySelectorAll('input, select, textarea');
                        for (let i = 0; i < controls.length; i++) {
                            let c = controls[i];
                            let n = c.getAttribute && c.getAttribute('name');
                            if (!n || c.disabled) continue;
                            let t = ((c.getAttribute && c.getAttribute('type')) || '').toLowerCase();
                            if ((t === 'checkbox' || t === 'radio') && !c.checked) continue;
                            params.push(encodeURIComponent(n) + '=' + encodeURIComponent(c.value || ''));
                        }
                    }
                    if (method === 'GET' && typeof location !== 'undefined' && typeof location.assign === 'function') {
                        let base = action.split('#')[0];
                        let sep = base.indexOf('?') >= 0 ? '&' : '?';
                        let target = params.length > 0 ? (base + sep + params.join('&')) : base;
                        location.assign(target);
                    }
                };
                el.requestSubmit = function(_submitter) {
                    let ok = this.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
                    if (ok) __doFormSubmit(this);
                    return ok;
                };
                el.submit = function() {
                    let ok = this.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
                    if (ok) __doFormSubmit(this);
                    return ok;
                };
            }
            el.scrollIntoView = function() {
                if (typeof this.getBoundingClientRect === 'function' && typeof window !== 'undefined') {
                    let r = this.getBoundingClientRect();
                    let targetY = Math.max(0, (window.scrollY || 0) + (r.top || 0));
                    if (typeof window.scrollTo === 'function') window.scrollTo(window.scrollX || 0, targetY);
                    else window.scrollY = targetY;
                }
            };
            if (!Object.getOwnPropertyDescriptor(el, 'scrollTop')) {
                Object.defineProperty(el, 'scrollTop', {
                    configurable: true,
                    get() {
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined') {
                            return window.scrollY || 0;
                        }
                        return this.__scrollTop || 0;
                    },
                    set(v) {
                        let nv = Math.max(0, +v || 0);
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined' && typeof window.scrollTo === 'function') {
                            window.scrollTo(window.scrollX || 0, nv);
                            return;
                        }
                        let maxT = Math.max(0, (this.scrollHeight || 0) - (this.clientHeight || 0));
                        if (maxT > 0) nv = Math.min(nv, maxT);
                        let changed = nv !== (this.__scrollTop || 0);
                        this.__scrollTop = nv;
                        if (changed) {
                            try { this.dispatchEvent(new Event('scroll', { bubbles: false })); } catch (_) {}
                            if (typeof globalThis.__aeroNotifyLayoutReflow === 'function' && typeof window !== 'undefined') {
                                globalThis.__aeroNotifyLayoutReflow(window.innerWidth || 1280, window.innerHeight || 720);
                            }
                        }
                    }
                });
            }
            if (!Object.getOwnPropertyDescriptor(el, 'scrollLeft')) {
                Object.defineProperty(el, 'scrollLeft', {
                    configurable: true,
                    get() {
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined') {
                            return window.scrollX || 0;
                        }
                        return this.__scrollLeft || 0;
                    },
                    set(v) {
                        let nv = Math.max(0, +v || 0);
                        if (typeof document !== 'undefined' && this === document.documentElement && typeof window !== 'undefined' && typeof window.scrollTo === 'function') {
                            window.scrollTo(nv, window.scrollY || 0);
                            return;
                        }
                        let maxL = Math.max(0, (this.scrollWidth || 0) - (this.clientWidth || 0));
                        if (maxL > 0) nv = Math.min(nv, maxL);
                        let changed = nv !== (this.__scrollLeft || 0);
                        this.__scrollLeft = nv;
                        if (changed) {
                            try { this.dispatchEvent(new Event('scroll', { bubbles: false })); } catch (_) {}
                            if (typeof globalThis.__aeroNotifyLayoutReflow === 'function' && typeof window !== 'undefined') {
                                globalThis.__aeroNotifyLayoutReflow(window.innerWidth || 1280, window.innerHeight || 720);
                            }
                        }
                    }
                });
            }
            el.scrollTo = function(x, y) {
                if (typeof x === 'object' && x) {
                    if (x.left !== undefined) this.scrollLeft = x.left;
                    if (x.top !== undefined) this.scrollTop = x.top;
                } else {
                    if (x !== undefined) this.scrollLeft = +x || 0;
                    if (y !== undefined) this.scrollTop = +y || 0;
                }
            };
            el.scroll = el.scrollTo;
            el.scrollBy = function(dx, dy) {
                let ox = (typeof dx === 'object' && dx) ? (dx.left || 0) : (+dx || 0);
                let oy = (typeof dx === 'object' && dx) ? (dx.top || 0) : (+dy || 0);
                this.scrollLeft = (this.scrollLeft || 0) + ox;
                this.scrollTop = (this.scrollTop || 0) + oy;
            };
            el.click = function() { this.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })); };
            // addEventListener, removeEventListener, dispatchEvent inherited from EventTarget.prototype
            if (el.nodeType === 3 || el.nodeType === 8) {
                Object.defineProperty(el, 'data', {
                    configurable: true,
                    get() { return this.textContent; },
                    set(v) { this.textContent = v; }
                });
            }
            return el;
        }

        if (typeof document !== 'undefined') {
            if (typeof __aeroLiveGetRootIds === 'function') {
                let rids = __aeroLiveGetRootIds().split(',').map(x => parseInt(x, 10));
                document.__nid = rids[0];
                document.nodeType = 9;
                document.nodeName = '#document';
                __aeroNodeCache.set(rids[0], document);
                document.documentElement = __aeroWrapNid(rids[1]);
                document.head = __aeroWrapNid(rids[2]) || document.querySelector('head') || document.documentElement;
                document.body = __aeroWrapNid(rids[3]) || document.querySelector('body') || document.documentElement;
            }
            if (!('cookie' in document)) {
                let __cookieVal = '';
                Object.defineProperty(document, 'cookie', {
                    get() { return __cookieVal; },
                    set(v) { __cookieVal = String(v); },
                    configurable: true
                });
            }
            __aeroEnhanceNode(document);

            let prevCE = document.createElement;
            document.createElement = function(tag, options) {
                let t = ('' + tag).toLowerCase();
                if (typeof __aeroLiveCreateElement === 'function') {
                    let nid = __aeroLiveCreateElement(t);
                    let w = __aeroWrapNid(nid);
                    if (t === 'canvas' && typeof prevCE === 'function') {
                        let legacy = prevCE(tag);
                        if (legacy && legacy.getContext) w.getContext = legacy.getContext;
                    }
                    if (options && options.is) {
                        w.setAttribute('is', '' + options.is);
                    }
                    if ((t.indexOf('-') !== -1 || (options && options.is)) && typeof __aeroCeUpgradeNode === 'function') {
                        __aeroCeUpgradeNode(w);
                    }
                    return w;
                }
                let el = prevCE(tag);
                el.tagName = ('' + tag).toUpperCase();
                let out = __aeroEnhanceNode(el);
                if (t.indexOf('-') !== -1 && typeof __aeroCeUpgradeNode === 'function') {
                    __aeroCeUpgradeNode(out);
                }
                return out;
            };
            document.createElementNS = function(_ns, tag) { return document.createElement(tag); };
            let prevCT = document.createTextNode;
            document.createTextNode = function(txt) {
                let s = txt === null || txt === undefined ? '' : '' + txt;
                if (typeof __aeroLiveCreateTextNode === 'function') {
                    let nid = __aeroLiveCreateTextNode(s);
                    return __aeroWrapNid(nid);
                }
                let el = prevCT(s);
                el.tagName = '#text';
                el.__text = s;
                return __aeroEnhanceNode(el);
            };
            document.createComment = function(txt) {
                let s = txt === null || txt === undefined ? '' : '' + txt;
                if (typeof __aeroLiveCreateComment === 'function') {
                    let nid = __aeroLiveCreateComment(s);
                    return __aeroWrapNid(nid);
                }
                return __aeroEnhanceNode({ tagName: '#comment', nodeType: 8, nodeName: '#comment', __text: s });
            };
            document.createDocumentFragment = function() {
                if (typeof __aeroLiveCreateFragment === 'function') {
                    let nid = __aeroLiveCreateFragment();
                    return __aeroWrapNid(nid);
                }
                return __aeroEnhanceNode({ tagName: '#document-fragment', nodeType: 11, nodeName: '#document-fragment' });
            };
            globalThis.__aeroDeepActiveElement = null;
            Object.defineProperty(document, 'activeElement', {
                configurable: true,
                get() {
                    let cur = globalThis.__aeroDeepActiveElement;
                    if (!cur) return document.body || null;
                    while (cur) {
                        let root = cur.getRootNode ? cur.getRootNode() : null;
                        if (!root || root === document || root === document.documentElement) return cur;
                        if (root.host) { cur = root.host; continue; }
                        return cur;
                    }
                    return document.body || null;
                },
                set(v) {
                    globalThis.__aeroDeepActiveElement = v || null;
                }
            });
            document.createRange = function() { return new Range(); };
            var __aeroSelection = {
                __ranges: [],
                get rangeCount() { return this.__ranges.length; },
                get isCollapsed() { return this.__ranges.length === 0 || !!this.__ranges[0].collapsed; },
                get anchorNode() { return this.__ranges.length ? this.__ranges[0].startContainer : null; },
                get focusNode() { return this.__ranges.length ? this.__ranges[0].endContainer : null; },
                getRangeAt(i) { return this.__ranges[i] || document.createRange(); },
                addRange(r) { if (r) this.__ranges.push(r); },
                removeAllRanges() { this.__ranges = []; },
                collapse(n, o) { let r = document.createRange(); r.setStart(n, o|0); r.collapse(true); this.__ranges = [r]; },
                toString() { return this.__ranges.map(r => r.toString()).join(''); }
            };
            document.getSelection = function() { return __aeroSelection; };
            window.getSelection = function() { return __aeroSelection; };
            if (typeof globalThis.__aero_import_meta_url !== 'string') {
                globalThis.__aero_import_meta_url = (typeof location !== 'undefined' && location.href) ? String(location.href) : '';
            }
            globalThis.NodeFilter = {
                FILTER_ACCEPT: 1,
                FILTER_REJECT: 2,
                FILTER_SKIP: 3,
                SHOW_ALL: 0xFFFFFFFF,
                SHOW_ELEMENT: 0x1,
                SHOW_ATTRIBUTE: 0x2,
                SHOW_TEXT: 0x4,
                SHOW_CDATA_SECTION: 0x8,
                SHOW_ENTITY_REFERENCE: 0x10,
                SHOW_ENTITY: 0x20,
                SHOW_PROCESSING_INSTRUCTION: 0x40,
                SHOW_COMMENT: 0x80,
                SHOW_DOCUMENT: 0x100,
                SHOW_DOCUMENT_TYPE: 0x200,
                SHOW_DOCUMENT_FRAGMENT: 0x400,
                SHOW_NOTATION: 0x800
            };
            function __aeroCollectWalk(root, whatToShow, filter) {
                let out = [];
                if (!root) return out;
                let show = (whatToShow === undefined || whatToShow === null) ? 0xFFFFFFFF : (whatToShow >>> 0);
                function visit(n) {
                    if (!n) return;
                    let nt = n.nodeType || 1;
                    let bit = (nt >= 1 && nt <= 12) ? (1 << (nt - 1)) : 0xFFFFFFFF;
                    let accept = (show === 0xFFFFFFFF) || ((show & bit) !== 0);
                    let fRes = 1;
                    if (accept && filter) {
                        if (typeof filter === 'function') fRes = filter(n);
                        else if (typeof filter.acceptNode === 'function') fRes = filter.acceptNode(n);
                    }
                    if (accept && fRes === 1) out.push(n);
                    if (fRes === 2) return;
                    let ch = n.childNodes || [];
                    for (let i = 0; i < ch.length; i++) visit(ch[i]);
                }
                visit(root);
                return out;
            }
            document.createTreeWalker = function(root, whatToShow, filter) {
                let show = (whatToShow === undefined || whatToShow === null) ? 0xFFFFFFFF : (whatToShow >>> 0);
                let current = root || null;
                function acceptNode(n) {
                    if (!n) return 2;
                    let nt = n.nodeType || 1;
                    let bit = (nt >= 1 && nt <= 12) ? (1 << (nt - 1)) : 0xFFFFFFFF;
                    if (show !== 0xFFFFFFFF && (show & bit) === 0) return 3;
                    if (!filter) return 1;
                    if (typeof filter === 'function') return filter(n);
                    if (typeof filter.acceptNode === 'function') return filter.acceptNode(n);
                    return 1;
                }
                function traverseChildren(first) {
                    if (!current) return null;
                    let node = first ? current.firstChild : current.lastChild;
                    while (node) {
                        let res = acceptNode(node);
                        if (res === 1) { current = node; return node; }
                        if (res === 3) {
                            let child = first ? node.firstChild : node.lastChild;
                            if (child) { node = child; continue; }
                        }
                        while (node) {
                            let sib = first ? node.nextSibling : node.previousSibling;
                            if (sib) { node = sib; break; }
                            let parent = node.parentNode;
                            if (!parent || parent === root || parent === current) return null;
                            node = parent;
                        }
                    }
                    return null;
                }
                function traverseSiblings(next) {
                    let node = current;
                    if (!node || node === root) return null;
                    while (true) {
                        let sib = next ? node.nextSibling : node.previousSibling;
                        while (sib) {
                            node = sib;
                            let res = acceptNode(node);
                            if (res === 1) { current = node; return node; }
                            sib = next ? node.firstChild : node.lastChild;
                            if (res === 2 || !sib) {
                                sib = next ? node.nextSibling : node.previousSibling;
                            }
                        }
                        node = node.parentNode;
                        if (!node || node === root) return null;
                        if (acceptNode(node) === 1) return null;
                    }
                }
                return {
                    root: root || null,
                    whatToShow: show,
                    filter: filter || null,
                    get currentNode() { return current; },
                    set currentNode(v) { current = v; },
                    parentNode() {
                        let node = current;
                        while (node && node !== root) {
                            node = node.parentNode;
                            if (node && acceptNode(node) === 1) { current = node; return node; }
                        }
                        return null;
                    },
                    firstChild() { return traverseChildren(true); },
                    lastChild() { return traverseChildren(false); },
                    nextSibling() { return traverseSiblings(true); },
                    previousSibling() { return traverseSiblings(false); },
                    nextNode() {
                        let node = current;
                        if (!node) return null;
                        let res = 1;
                        while (true) {
                            while (res !== 2 && node.firstChild) {
                                node = node.firstChild;
                                res = acceptNode(node);
                                if (res === 1) { current = node; return node; }
                            }
                            let temp = node;
                            while (true) {
                                if (temp === root) return null;
                                let sib = temp.nextSibling;
                                if (sib) { node = sib; break; }
                                temp = temp.parentNode;
                                if (!temp) return null;
                            }
                            res = acceptNode(node);
                            if (res === 1) { current = node; return node; }
                        }
                    },
                    previousNode() {
                        let node = current;
                        while (node && node !== root) {
                            let sib = node.previousSibling;
                            while (sib) {
                                node = sib;
                                let res = acceptNode(node);
                                while (res !== 2 && node.lastChild) {
                                    node = node.lastChild;
                                    res = acceptNode(node);
                                }
                                if (res === 1) { current = node; return node; }
                                sib = node.previousSibling;
                            }
                            if (node === root || !node.parentNode) return null;
                            node = node.parentNode;
                            if (acceptNode(node) === 1) { current = node; return node; }
                        }
                        return null;
                    }
                };
            };
            document.createNodeIterator = function(root, whatToShow, filter) {
                let nodes = __aeroCollectWalk(root, whatToShow, filter);
                let idx = -1;
                return {
                    root: root || null,
                    whatToShow: (whatToShow === undefined) ? 0xFFFFFFFF : (whatToShow >>> 0),
                    filter: filter || null,
                    get referenceNode() { return idx >= 0 ? (nodes[idx] || null) : (root || null); },
                    pointerBeforeReferenceNode: true,
                    nextNode() { if (idx + 1 < nodes.length) { idx++; return nodes[idx]; } return null; },
                    previousNode() { if (idx > 0) { idx--; return nodes[idx]; } return null; },
                    detach() {}
                };
            };
            class UIEvent extends Event {
                constructor(type, init) { super(type, init); this.view = (init && init.view) || window; this.detail = (init && init.detail) || 0; }
            }
            class MouseEvent extends UIEvent {
                constructor(type, init) {
                    super(type, init);
                    this.clientX = (init && init.clientX) || 0;
                    this.clientY = (init && init.clientY) || 0;
                    this.pageX = (init && init.pageX !== undefined) ? init.pageX : this.clientX + (typeof window !== 'undefined' ? (window.scrollX || 0) : 0);
                    this.pageY = (init && init.pageY !== undefined) ? init.pageY : this.clientY + (typeof window !== 'undefined' ? (window.scrollY || 0) : 0);
                    this.screenX = (init && init.screenX !== undefined) ? init.screenX : this.clientX;
                    this.screenY = (init && init.screenY !== undefined) ? init.screenY : this.clientY;
                    this.offsetX = (init && init.offsetX !== undefined) ? init.offsetX : this.clientX;
                    this.offsetY = (init && init.offsetY !== undefined) ? init.offsetY : this.clientY;
                    this.button = (init && init.button) || 0;
                    this.buttons = (init && init.buttons) || 0;
                    this.which = (init && init.which !== undefined) ? init.which : (this.button + 1);
                    this.detail = (init && init.detail) || 0;
                    this.relatedTarget = (init && init.relatedTarget) || null;
                    this.ctrlKey = !!(init && init.ctrlKey);
                    this.shiftKey = !!(init && init.shiftKey);
                    this.altKey = !!(init && init.altKey);
                    this.metaKey = !!(init && init.metaKey);
                }
            }
            class PointerEvent extends MouseEvent {
                constructor(type, init) {
                    super(type, init);
                    this.pointerId = (init && init.pointerId) || 1;
                    this.pointerType = (init && init.pointerType) || 'mouse';
                    this.width = (init && init.width !== undefined) ? init.width : 1;
                    this.height = (init && init.height !== undefined) ? init.height : 1;
                    this.pressure = (init && init.pressure !== undefined) ? init.pressure : (this.buttons ? 0.5 : 0);
                    this.tiltX = (init && init.tiltX) || 0;
                    this.tiltY = (init && init.tiltY) || 0;
                    this.isPrimary = (init && init.isPrimary !== undefined) ? !!init.isPrimary : true;
                }
            }
            class KeyboardEvent extends UIEvent {
                constructor(type, init) {
                    super(type, init);
                    this.key = (init && init.key) || '';
                    this.code = (init && init.code) || '';
                    this.keyCode = (init && init.keyCode) || 0;
                    this.charCode = (init && init.charCode) || 0;
                    this.which = (init && init.which !== undefined) ? init.which : this.keyCode;
                    this.location = (init && init.location) || 0;
                    this.repeat = !!(init && init.repeat);
                    this.isComposing = !!(init && init.isComposing);
                    this.ctrlKey = !!(init && init.ctrlKey);
                    this.shiftKey = !!(init && init.shiftKey);
                    this.altKey = !!(init && init.altKey);
                    this.metaKey = !!(init && init.metaKey);
                }
            }
            class InputEvent extends UIEvent {
                constructor(type, init) {
                    super(type, init);
                    this.data = (init && init.data !== undefined) ? init.data : null;
                    this.inputType = (init && init.inputType) || '';
                    this.isComposing = !!(init && init.isComposing);
                }
            }
            class FocusEvent extends UIEvent {
                constructor(type, init) { super(type, init); this.relatedTarget = (init && init.relatedTarget) || null; }
            }
            class CustomEvent extends Event {
                constructor(type, init) { super(type, init); this.detail = (init && init.detail !== undefined) ? init.detail : null; }
            }
            class AnimationEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.animationName = (init && init.animationName) || '';
                    this.elapsedTime = (init && init.elapsedTime) || 0;
                    this.pseudoElement = (init && init.pseudoElement) || '';
                }
            }
            class TransitionEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.propertyName = (init && init.propertyName) || '';
                    this.elapsedTime = (init && init.elapsedTime) || 0;
                    this.pseudoElement = (init && init.pseudoElement) || '';
                }
            }
            class WheelEvent extends MouseEvent {
                constructor(type, init) {
                    super(type, init);
                    this.deltaX = (init && init.deltaX) || 0;
                    this.deltaY = (init && init.deltaY) || 0;
                    this.deltaZ = (init && init.deltaZ) || 0;
                    this.deltaMode = (init && init.deltaMode) || 0;
                }
            }
            class TouchEvent extends UIEvent {}
            class CompositionEvent extends UIEvent {
                constructor(type, init) { super(type, init); this.data = (init && init.data) || ''; }
            }
            class HashChangeEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.oldURL = (init && init.oldURL) || '';
                    this.newURL = (init && init.newURL) || '';
                }
            }
            class PopStateEvent extends Event {
                constructor(type, init) { super(type, init); this.state = (init && init.state !== undefined) ? init.state : null; }
            }
            class PageTransitionEvent extends Event {
                constructor(type, init) { super(type, init); this.persisted = !!(init && init.persisted); }
            }
            class StorageEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.key = (init && init.key !== undefined) ? init.key : null;
                    this.oldValue = (init && init.oldValue !== undefined) ? init.oldValue : null;
                    this.newValue = (init && init.newValue !== undefined) ? init.newValue : null;
                    this.url = (init && init.url) || '';
                    this.storageArea = (init && init.storageArea) || null;
                }
            }
            class ProgressEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.lengthComputable = !!(init && init.lengthComputable);
                    this.loaded = (init && init.loaded) || 0;
                    this.total = (init && init.total) || 0;
                }
            }
            class ErrorEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.message = (init && init.message) || '';
                    this.filename = (init && init.filename) || '';
                    this.lineno = (init && init.lineno) || 0;
                    this.colno = (init && init.colno) || 0;
                    this.error = (init && init.error !== undefined) ? init.error : null;
                }
            }
            class PromiseRejectionEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.promise = (init && init.promise) || null;
                    this.reason = (init && init.reason);
                }
            }
            class ClipboardEvent extends Event {
                constructor(type, init) { super(type, init); this.clipboardData = (init && init.clipboardData) || null; }
            }
            class DragEvent extends MouseEvent {
                constructor(type, init) { super(type, init); this.dataTransfer = (init && init.dataTransfer) || null; }
            }
            class MediaQueryListEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.media = (init && init.media) || '';
                    this.matches = !!(init && init.matches);
                }
            }
            class SubmitEvent extends Event {
                constructor(type, init) { super(type, init); this.submitter = (init && init.submitter) || null; }
            }
            class MessageEvent extends Event {
                constructor(type, init) {
                    super(type, init);
                    this.data = (init && init.data !== undefined) ? init.data : null;
                    this.origin = (init && init.origin) || '';
                    this.lastEventId = (init && init.lastEventId) || '';
                    this.source = (init && init.source) || null;
                    this.ports = (init && init.ports) || [];
                }
            }
            globalThis.UIEvent = UIEvent;
            globalThis.MouseEvent = MouseEvent;
            globalThis.PointerEvent = PointerEvent;
            globalThis.KeyboardEvent = KeyboardEvent;
            globalThis.InputEvent = InputEvent;
            globalThis.FocusEvent = FocusEvent;
            globalThis.CustomEvent = CustomEvent;
            globalThis.AnimationEvent = AnimationEvent;
            globalThis.TransitionEvent = TransitionEvent;
            globalThis.WheelEvent = WheelEvent;
            globalThis.TouchEvent = TouchEvent;
            globalThis.CompositionEvent = CompositionEvent;
            globalThis.HashChangeEvent = HashChangeEvent;
            globalThis.PopStateEvent = PopStateEvent;
            globalThis.PageTransitionEvent = PageTransitionEvent;
            globalThis.StorageEvent = StorageEvent;
            globalThis.ProgressEvent = ProgressEvent;
            globalThis.ErrorEvent = ErrorEvent;
            globalThis.PromiseRejectionEvent = PromiseRejectionEvent;
            globalThis.ClipboardEvent = ClipboardEvent;
            globalThis.DragEvent = DragEvent;
            globalThis.MediaQueryListEvent = MediaQueryListEvent;
            globalThis.SubmitEvent = SubmitEvent;
            globalThis.MessageEvent = MessageEvent;
            if (typeof globalThis.postMessage !== 'function') {
                globalThis.postMessage = function(data, targetOrigin) {
                    let ev = new MessageEvent('message', {
                        data: data,
                        origin: (typeof location !== 'undefined' && location.origin) ? location.origin : '',
                        source: globalThis
                    });
                    if (typeof setTimeout === 'function') {
                        setTimeout(() => {
                            if (typeof globalThis.onmessage === 'function') try { globalThis.onmessage(ev); } catch(_) {}
                            if (typeof dispatchEvent === 'function') try { dispatchEvent(ev); } catch(_) {}
                        }, 0);
                    }
                };
            }
            if (typeof console === 'object' && console) {
                for (let k of ['debug', 'info', 'trace', 'dir', 'table', 'group', 'groupCollapsed']) {
                    if (typeof console[k] !== 'function') console[k] = console.log ? console.log.bind(console) : function() {};
                }
                for (let k of ['groupEnd', 'time', 'timeEnd', 'timeLog', 'clear', 'count', 'countReset']) {
                    if (typeof console[k] !== 'function') console[k] = function() {};
                }
                if (typeof console.assert !== 'function') console.assert = function(cond) { if (!cond && console.error) console.error('Assertion failed'); };
            }
            if (typeof HTMLImageElement !== 'undefined' && HTMLImageElement.prototype && !HTMLImageElement.prototype.decode) {
                HTMLImageElement.prototype.decode = function() { return Promise.resolve(); };
            }
            if (typeof Element !== 'undefined' && Element.prototype) {
                if (!Element.prototype.getBBox) {
                    Element.prototype.getBBox = function() {
                        let r = this.getBoundingClientRect ? this.getBoundingClientRect() : { left: 0, top: 0, width: 0, height: 0 };
                        return { x: r.left || 0, y: r.top || 0, width: r.width || 0, height: r.height || 0 };
                    };
                }
                if (!Element.prototype.getComputedTextLength) {
                    Element.prototype.getComputedTextLength = function() {
                        let txt = this.textContent || '';
                        return txt.length * 8;
                    };
                }
            }
            document.createEvent = function(type) {
                let ev = (String(type || '').toLowerCase() === 'customevent')
                    ? new CustomEvent('custom', { detail: null })
                    : new Event(String(type || 'custom'));
                if (!ev.initEvent) ev.initEvent = function(t, b, c) { this.type = String(t); this.bubbles = !!b; this.cancelable = !!c; };
                if (!ev.initCustomEvent) ev.initCustomEvent = function(t, b, c, d) { this.type = String(t); this.bubbles = !!b; this.cancelable = !!c; this.detail = d; };
                if (!ev.initUIEvent) ev.initUIEvent = function(t, b, c, v, d) { this.type = String(t); this.bubbles = !!b; this.cancelable = !!c; this.view = v; this.detail = d; };
                if (!ev.initMouseEvent) ev.initMouseEvent = function(t, b, c) { this.type = String(t); this.bubbles = !!b; this.cancelable = !!c; };
                return ev;
            };
            document.getElementById = function(id) {
                if (typeof __aeroLiveGetById === 'function') {
                    let nid = __aeroLiveGetById('' + id);
                    if (nid !== null && nid !== undefined) return __aeroWrapNid(nid);
                }
                return null;
            };
            document.querySelector = function(sel) {
                if (typeof __aeroLiveQuerySelector === 'function') {
                    let nid = __aeroLiveQuerySelector('' + sel);
                    if (nid !== null && nid !== undefined) return __aeroWrapNid(nid);
                }
                return null;
            };
            document.querySelectorAll = function(sel) {
                return document.documentElement ? document.documentElement.querySelectorAll(sel) : new NodeList();
            };
            document.getElementsByTagName = function(tag) {
                return document.documentElement ? document.documentElement.getElementsByTagName(tag) : new HTMLCollection();
            };
            document.getElementsByTagNameNS = function(ns, tag) {
                return document.documentElement ? document.documentElement.getElementsByTagNameNS(ns, tag) : new HTMLCollection();
            };
            document.getElementsByClassName = function(names) {
                return document.documentElement ? document.documentElement.getElementsByClassName(names) : new HTMLCollection();
            };
            document.getElementsByName = function(name) {
                let ns = '' + name;
                let out = new NodeList();
                if (!document.documentElement) return out;
                for (let el of document.documentElement.querySelectorAll('[name]')) {
                    if (el.getAttribute && el.getAttribute('name') === ns) out.push(el);
                }
                return out;
            };
            document.write = function(html) {
                let s = '' + html;
                let tmp = document.createElement('div');
                tmp.innerHTML = s;
                while (tmp.firstChild) {
                    let c = tmp.firstChild;
                    document.body.appendChild(c);
                }
            };
            if (typeof __aeroLiveGetTitle === 'function' && typeof __aeroLiveSetTitle === 'function') {
                Object.defineProperty(document, 'title', {
                    get() { return __aeroLiveGetTitle(); },
                    set(v) { __aeroLiveSetTitle('' + v); }
                });
            }
            document.getSelection = globalThis.getSelection;
            document.contains = function(other) {
                return other === document || (document.documentElement ? document.documentElement.contains(other) : false);
            };
            document.compareDocumentPosition = function(other) {
                if (other === document) return 0;
                return document.documentElement ? document.documentElement.compareDocumentPosition(other) : 1;
            };
            if (!Object.getOwnPropertyDescriptor(document, 'all')) {
                class HTMLAllCollection extends HTMLCollection {
                    item(i) { return typeof i === 'number' ? (this[i] || null) : this.namedItem(i); }
                    namedItem(name) {
                        for (let i = 0; i < this.length; i++) {
                            let el = this[i];
                            if (el && el.getAttribute && (el.getAttribute('id') === name || el.getAttribute('name') === name)) return el;
                        }
                        return null;
                    }
                }
                if (typeof window !== 'undefined' && !window.HTMLAllCollection) window.HTMLAllCollection = HTMLAllCollection;
                Object.defineProperty(document, 'all', {
                    configurable: true,
                    get() {
                        let c = new HTMLAllCollection();
                        if (document.documentElement && document.documentElement.querySelectorAll) {
                            let els = document.documentElement.querySelectorAll('*');
                            c.push(document.documentElement);
                            for (let i = 0; i < els.length; i++) c.push(els[i]);
                        }
                        return c;
                    }
                });
            }
            if (!Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'innerText')) {
                Object.defineProperty(HTMLElement.prototype, 'innerText', {
                    get() { return this.textContent; },
                    set(v) { this.textContent = v; },
                    configurable: true
                });
            }
            document.importNode = function(node, deep) {
                return node && node.cloneNode ? node.cloneNode(!!deep) : null;
            };
            document.adoptNode = function(node) { return node; };
            function Location() {}
            globalThis.Location = Location;
            globalThis.__aeroMakeLocation = function(urlStr) {
                let u = new URL(urlStr);
                let loc = Object.create(Location.prototype);
                ['href', 'protocol', 'host', 'hostname', 'port', 'hash', 'pathname', 'search', 'origin'].forEach(function(k) {
                    Object.defineProperty(loc, k, {
                        enumerable: true,
                        configurable: true,
                        get() { return u[k]; },
                        set(v) {
                            if (k === 'href') {
                                try {
                                    let prevHref = u.href;
                                    let nextU = new URL('' + v, u.href);
                                    let prevNoHash = prevHref.split('#')[0];
                                    let nextNoHash = nextU.href.split('#')[0];
                                    u = nextU;
                                    if (!globalThis.__aeroSuppressNav) {
                                        if (prevNoHash === nextNoHash && nextU.hash !== '' && prevHref !== nextU.href) {
                                            if (typeof history !== 'undefined' && Array.isArray(history.__entries)) {
                                                history.__entries = history.__entries.slice(0, history.__idx + 1);
                                                history.__entries.push({ state: null, href: u.href });
                                                history.__idx = history.__entries.length - 1;
                                            }
                                            if (typeof globalThis.__aeroRecordSpaEvent === 'function') {
                                                globalThis.__aeroRecordSpaEvent('push', u.href);
                                            }
                                            if (typeof globalThis.dispatchEvent === 'function' && typeof CustomEvent === 'function') {
                                                let hev = new CustomEvent('hashchange', { detail: { oldURL: prevHref, newURL: u.href } });
                                                hev.oldURL = prevHref;
                                                hev.newURL = u.href;
                                                globalThis.dispatchEvent(hev);
                                            }
                                        } else {
                                            globalThis.__aeroPendingNav = u.href;
                                            globalThis.__aeroNavInitiator = 'location.href';
                                        }
                                    }
                                } catch (_) {}
                            } else if (k === 'hash') {
                                try {
                                    let prevHref = u.href;
                                    u.hash = v;
                                    if (!globalThis.__aeroSuppressNav && prevHref !== u.href) {
                                        if (typeof history !== 'undefined' && Array.isArray(history.__entries)) {
                                            history.__entries = history.__entries.slice(0, history.__idx + 1);
                                            history.__entries.push({ state: null, href: u.href });
                                            history.__idx = history.__entries.length - 1;
                                        }
                                        if (typeof globalThis.__aeroRecordSpaEvent === 'function') {
                                            globalThis.__aeroRecordSpaEvent('push', u.href);
                                        }
                                        if (typeof globalThis.dispatchEvent === 'function' && typeof CustomEvent === 'function') {
                                            let hev = new CustomEvent('hashchange', { detail: { oldURL: prevHref, newURL: u.href } });
                                            hev.oldURL = prevHref;
                                            hev.newURL = u.href;
                                            globalThis.dispatchEvent(hev);
                                        }
                                    }
                                } catch (_) {}
                            } else {
                                try {
                                    u[k] = v;
                                    if (!globalThis.__aeroSuppressNav) {
                                        globalThis.__aeroPendingNav = u.href;
                                        globalThis.__aeroNavInitiator = 'location.' + k;
                                    }
                                } catch (_) {}
                            }
                        }
                    });
                });
                Object.defineProperty(loc, 'searchParams', {
                    enumerable: true,
                    configurable: true,
                    get() { return u.searchParams; }
                });
                loc.ancestorOrigins = [];
                loc.assign = function(nextUrl) {
                    try {
                        u = new URL('' + nextUrl, u.href);
                        globalThis.__aeroPendingNav = u.href;
                        globalThis.__aeroNavInitiator = 'location.assign';
                    } catch (_) {}
                };
                loc.replace = function(nextUrl) {
                    try {
                        u = new URL('' + nextUrl, u.href);
                        globalThis.__aeroPendingNav = u.href;
                        globalThis.__aeroNavInitiator = 'location.replace';
                    } catch (_) {}
                };
                loc.reload = function() {
                    globalThis.__aeroPendingNav = u.href;
                    globalThis.__aeroNavInitiator = 'location.reload';
                };
                loc.toString = function() { return u.href; };
                loc.valueOf = function() { return loc; };
                return loc;
            };
            if (!document.location && typeof globalThis.location !== 'undefined') {
                Object.defineProperty(document, 'location', {
                    get() { return globalThis.location; },
                    set(v) { globalThis.location = v; },
                    configurable: true
                });
            }
            document.implementation = {
                hasFeature() { return true; },
                createHTMLDocument(title) {
                    let sub = Object.create(Document.prototype);
                    sub.nodeType = 9;
                    sub.nodeName = '#document';
                    sub.location = globalThis.location || null;
                    sub.implementation = document.implementation;
                    let html = document.createElement('html');
                    let head = document.createElement('head');
                    let body = document.createElement('body');
                    if (title !== undefined) {
                        let t = document.createElement('title');
                        t.textContent = '' + title;
                        head.appendChild(t);
                    }
                    html.appendChild(head);
                    html.appendChild(body);
                    sub.documentElement = html;
                    sub.head = head;
                    sub.body = body;
                    sub.createElement = function(tag) {
                        let el = document.createElement(tag);
                        el.ownerDocument = sub;
                        return el;
                    };
                    sub.createTextNode = function(txt) { return document.createTextNode(txt); };
                    sub.createComment = function(txt) { return document.createComment(txt); };
                    sub.createDocumentFragment = function() { return document.createDocumentFragment(); };
                    sub.querySelector = function(sel) { return html.querySelector(sel); };
                    sub.querySelectorAll = function(sel) { return html.querySelectorAll(sel); };
                    sub.getElementsByTagName = function(tag) { return html.getElementsByTagName(tag); };
                    sub.getElementById = function(id) { return html.querySelector('#' + id); };
                    return sub;
                }
            };
        }
        if (typeof window !== 'undefined' && !window.addEventListener) {
            window.addEventListener = EventTarget.prototype.addEventListener;
            window.removeEventListener = EventTarget.prototype.removeEventListener;
            window.dispatchEvent = EventTarget.prototype.dispatchEvent;
        }
        if (typeof window !== 'undefined') {
            if (window.top === undefined) window.top = window;
            if (window.parent === undefined) window.parent = window;
            if (window.self === undefined) window.self = window;
            if (window.frames === undefined) window.frames = window;
            if (!window.removeEventListener) {
                window.removeEventListener = function() {};
            }
            if (!window.visualViewport) {
                window.visualViewport = {
                    width: window.innerWidth || 1280,
                    height: window.innerHeight || 720,
                    scale: 1, offsetLeft: 0, offsetTop: 0, pageLeft: 0, pageTop: 0,
                    addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; }
                };
            }
            if (typeof Window === 'undefined') {
                globalThis.Window = function Window() {};
                globalThis.Window.prototype = window;
            }
        }
        if (typeof document !== 'undefined') {
            if (!(document instanceof Node)) {
                try { Object.setPrototypeOf(document, Document.prototype); } catch (_) {}
            }
            if (document.domain === undefined) {
                Object.defineProperty(document, 'domain', {
                    configurable: true,
                    get() { return (typeof location !== 'undefined' && location.hostname) ? location.hostname : ''; },
                    set(_v) {}
                });
            }
            if (document.styleSheets === undefined) {
                Object.defineProperty(document, 'styleSheets', {
                    configurable: true,
                    get() {
                        if (typeof document.querySelectorAll !== 'function') return [];
                        let list = document.querySelectorAll('style, link[rel="stylesheet"]');
                        let out = [];
                        for (let i = 0; i < list.length; i++) {
                            if (list[i] && list[i].sheet) out.push(list[i].sheet);
                        }
                        return out;
                    }
                });
            }
            if (typeof Document !== 'undefined' && !Document.prototype.hasFocus) {
                Document.prototype.hasFocus = function() { return true; };
            }
            if (typeof document.hasFocus !== 'function') {
                document.hasFocus = function() { return true; };
            }
            if (document.visibilityState === undefined) {
                Object.defineProperty(document, 'visibilityState', { configurable: true, get() { return 'visible'; } });
            }
            if (document.hidden === undefined) {
                Object.defineProperty(document, 'hidden', { configurable: true, get() { return false; } });
            }
            if (document.referrer === undefined) {
                Object.defineProperty(document, 'referrer', { configurable: true, get() { return ''; } });
            }
            if (document.defaultView === undefined) {
                Object.defineProperty(document, 'defaultView', { configurable: true, get() { return typeof window !== 'undefined' ? window : globalThis; } });
            }
            if (!document.fonts) {
                document.fonts = {
                    ready: Promise.resolve(),
                    status: 'loaded',
                    addEventListener() {}, removeEventListener() {},
                    check() { return true; },
                    load() { return Promise.resolve([]); }
                };
            }
            if (typeof HTMLDocument === 'undefined') {
                globalThis.HTMLDocument = function HTMLDocument() {};
                globalThis.HTMLDocument.prototype = document;
            }
            if (!Array.isArray(document.adoptedStyleSheets)) {
                document.adoptedStyleSheets = [];
            }
            if (typeof document.documentElement !== 'undefined' && document.documentElement) {
                __aeroAttachDeclarativeShadowRoots(document.documentElement);
            }
        }
        if (typeof HTMLElement !== 'undefined') {
            for (const __tagCtor of [
                'HTMLMetaElement', 'HTMLHeadElement', 'HTMLBodyElement', 'HTMLHtmlElement',
                'HTMLTitleElement', 'HTMLBaseElement', 'HTMLParagraphElement', 'HTMLHeadingElement',
                'HTMLUListElement', 'HTMLOListElement', 'HTMLLIElement', 'HTMLDListElement',
                'HTMLTableElement', 'HTMLTableRowElement', 'HTMLTableCellElement', 'HTMLTableSectionElement',
                'HTMLLabelElement', 'HTMLOptionElement', 'HTMLOptGroupElement', 'HTMLFieldSetElement',
                'HTMLLegendElement', 'HTMLDialogElement', 'HTMLDetailsElement', 'HTMLPreElement',
                'HTMLQuoteElement', 'HTMLTimeElement', 'HTMLDataElement', 'HTMLOutputElement',
                'HTMLProgressElement', 'HTMLMeterElement', 'HTMLPictureElement', 'HTMLSourceElement',
                'HTMLTrackElement', 'HTMLEmbedElement', 'HTMLObjectElement', 'HTMLParamElement',
                'HTMLBRElement', 'HTMLHRElement', 'HTMLModElement', 'HTMLAreaElement', 'HTMLMapElement',
                'HTMLMenuElement', 'HTMLCanvasElement', 'HTMLIFrameElement', 'HTMLDivElement',
                'HTMLSpanElement', 'HTMLAnchorElement', 'HTMLImageElement', 'HTMLScriptElement',
                'HTMLStyleElement', 'HTMLLinkElement', 'HTMLFormElement', 'HTMLInputElement',
                'HTMLButtonElement', 'HTMLSelectElement', 'HTMLTextAreaElement', 'HTMLVideoElement',
                'HTMLAudioElement', 'HTMLMediaElement', 'HTMLTemplateElement', 'HTMLSlotElement'
            ]) {
                if (typeof globalThis[__tagCtor] === 'undefined') {
                    globalThis[__tagCtor] = class extends HTMLElement {};
                }
                if (typeof window !== 'undefined' && typeof window[__tagCtor] === 'undefined') {
                    window[__tagCtor] = globalThis[__tagCtor];
                }
            }
        }
        function __aeroEditableGet(el) {
            if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') return el.value || '';
            return el.textContent || '';
        }
        function __aeroEditableSet(el, nv, np) {
            if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') {
                el.__value = nv;
                el.__selStart = np; el.__selEnd = np;
                if (el.setAttribute) el.setAttribute('value', nv);
            } else {
                el.textContent = nv;
                el.__ceCaret = np;
                el.__ceSelStart = np; el.__ceSelEnd = np;
                if (typeof Selection !== 'undefined' || (typeof document !== 'undefined' && document.getSelection)) {
                    let sel = document.getSelection();
                    if (sel && sel.collapse) sel.collapse(el.firstChild || el, Math.min(np, (el.firstChild ? (el.firstChild.textContent || '').length : 0)));
                }
            }
        }
        function __aeroEditableSel(el) {
            if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') {
                return [el.selectionStart | 0, el.selectionEnd | 0];
            }
            let len = (el.textContent || '').length;
            let s = el.__ceSelStart !== undefined ? (el.__ceSelStart | 0) : len;
            let e = el.__ceSelEnd !== undefined ? (el.__ceSelEnd | 0) : s;
            return [Math.max(0, Math.min(s, len)), Math.max(0, Math.min(e, len))];
        }
        globalThis.__aeroDispatchKey = function(keyCode, ch, ctrl, shift, alt, meta) {
            if (typeof document === 'undefined') return false;
            let el = globalThis.__aeroDeepActiveElement || document.activeElement;
            if (!el || typeof el.dispatchEvent !== 'function') return false;
            let isInput = (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA');
            let isCE = !isInput && !!el.isContentEditable;
            let isEditable = isInput || isCE;
            let isComposing = !!el.__composing;
            let normCode = keyCode === 10 ? 13 : keyCode;
            let key = normCode === 13 ? 'Enter'
                : normCode === 8 || normCode === 127 ? 'Backspace'
                : normCode === 46 ? 'Delete'
                : normCode === 37 ? 'ArrowLeft'
                : normCode === 39 ? 'ArrowRight'
                : normCode === 38 ? 'ArrowUp'
                : normCode === 40 ? 'ArrowDown'
                : normCode === 36 ? 'Home'
                : normCode === 35 ? 'End'
                : normCode === 27 ? 'Escape'
                : normCode === 9 ? 'Tab'
                : (ch && ch !== '\0') ? ch : '';
            if (!key) return false;
            if (normCode === 0 && key.length === 1) {
                normCode = key.toUpperCase().charCodeAt(0);
            }
            let code = key.length === 1 && key >= 'a' && key <= 'z' ? 'Key' + key.toUpperCase()
                : key.length === 1 && key >= 'A' && key <= 'Z' ? 'Key' + key
                : key.length === 1 && key >= '0' && key <= '9' ? 'Digit' + key
                : key;
            let mods = { key, code, keyCode: normCode, which: normCode, isComposing, ctrlKey: !!ctrl, shiftKey: !!shift, altKey: !!alt, metaKey: !!meta, bubbles: true, cancelable: true };
            let kd = new KeyboardEvent('keydown', mods);
            let kdNotCanceled = el.dispatchEvent(kd);
            let isPrintable = (key.length === 1 && !ctrl && !alt && !meta);
            if (kdNotCanceled && !isComposing) {
                if (ctrl && (key === 'a' || key === 'A') && isEditable) {
                    let len = __aeroEditableGet(el).length;
                    if (isInput && el.setSelectionRange) el.setSelectionRange(0, len);
                    else { el.__ceSelStart = 0; el.__ceSelEnd = len; }
                    el.dispatchEvent(new Event('select', { bubbles: true }));
                } else if (ctrl && (key === 'x' || key === 'X') && isEditable) {
                    let v = __aeroEditableGet(el);
                    let [s, e] = __aeroEditableSel(el);
                    if (s < e) {
                        let bi = new InputEvent('beforeinput', { data: null, inputType: 'deleteByCut', bubbles: true, cancelable: true });
                        if (el.dispatchEvent(bi)) {
                            __aeroEditableSet(el, v.slice(0, s) + v.slice(e), s);
                            el.dispatchEvent(new InputEvent('input', { data: null, inputType: 'deleteByCut', bubbles: true, cancelable: false }));
                        }
                    }
                } else if (key === 'ArrowLeft' && isEditable) {
                    let [s, e] = __aeroEditableSel(el);
                    let np = (s !== e) ? s : Math.max(0, s - 1);
                    if (isInput) { el.__selStart = np; el.__selEnd = np; } else { el.__ceSelStart = np; el.__ceSelEnd = np; }
                } else if (key === 'ArrowRight' && isEditable) {
                    let v = __aeroEditableGet(el);
                    let [s, e] = __aeroEditableSel(el);
                    let np = (s !== e) ? e : Math.min(v.length, e + 1);
                    if (isInput) { el.__selStart = np; el.__selEnd = np; } else { el.__ceSelStart = np; el.__ceSelEnd = np; }
                } else if (key === 'Home' && isEditable) {
                    if (isInput) { el.__selStart = 0; el.__selEnd = 0; } else { el.__ceSelStart = 0; el.__ceSelEnd = 0; }
                } else if (key === 'End' && isEditable) {
                    let len = __aeroEditableGet(el).length;
                    if (isInput) { el.__selStart = len; el.__selEnd = len; } else { el.__ceSelStart = len; el.__ceSelEnd = len; }
                } else if ((key === 'Backspace' || key === 'Delete') && isEditable) {
                    let inputType = key === 'Backspace' ? 'deleteContentBackward' : 'deleteContentForward';
                    let bi = new InputEvent('beforeinput', { data: null, inputType, bubbles: true, cancelable: true });
                    if (el.dispatchEvent(bi)) {
                        let v = __aeroEditableGet(el);
                        let [s, e] = __aeroEditableSel(el);
                        let nv = v, np = s;
                        if (s !== e) {
                            nv = v.slice(0, s) + v.slice(e);
                            np = s;
                        } else if (key === 'Backspace' && s > 0) {
                            nv = v.slice(0, s - 1) + v.slice(s);
                            np = s - 1;
                        } else if (key === 'Delete' && s < v.length) {
                            nv = v.slice(0, s) + v.slice(s + 1);
                            np = s;
                        }
                        if (nv !== v) {
                            __aeroEditableSet(el, nv, np);
                            el.dispatchEvent(new InputEvent('input', { data: null, inputType, bubbles: true, cancelable: false }));
                        }
                    }
                } else if (key === 'Enter') {
                    let kp = new KeyboardEvent('keypress', { key: 'Enter', code: 'Enter', keyCode: 13, charCode: 13, which: 13, ctrlKey: !!ctrl, shiftKey: !!shift, altKey: !!alt, metaKey: !!meta, bubbles: true, cancelable: true });
                    if (el.dispatchEvent(kp)) {
                        let bi = new InputEvent('beforeinput', { data: null, inputType: 'insertLineBreak', bubbles: true, cancelable: true });
                        if (el.dispatchEvent(bi)) {
                            if (el.tagName === 'TEXTAREA' || isCE) {
                                let v = __aeroEditableGet(el);
                                let [s, e] = __aeroEditableSel(el);
                                __aeroEditableSet(el, v.slice(0, s) + '\n' + v.slice(e), s + 1);
                                el.dispatchEvent(new InputEvent('input', { data: null, inputType: 'insertLineBreak', bubbles: true, cancelable: false }));
                            } else if (el.tagName === 'INPUT') {
                                if (el.__focusVal !== undefined && (el.value || '') !== el.__focusVal) {
                                    el.__focusVal = el.value || '';
                                    el.dispatchEvent(new Event('change', { bubbles: true }));
                                }
                                let f = el.form;
                                if (f) {
                                    if (typeof f.requestSubmit === 'function') f.requestSubmit();
                                    else if (typeof f.submit === 'function') f.submit();
                                    else f.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
                                }
                            }
                        }
                    }
                } else if (isPrintable) {
                    let cc = key.charCodeAt(0);
                    let kp = new KeyboardEvent('keypress', { key, code, keyCode: cc, charCode: cc, which: cc, ctrlKey: !!ctrl, shiftKey: !!shift, altKey: !!alt, metaKey: !!meta, bubbles: true, cancelable: true });
                    if (el.dispatchEvent(kp)) {
                        let bi = new InputEvent('beforeinput', { data: key, inputType: 'insertText', bubbles: true, cancelable: true });
                        if (el.dispatchEvent(bi) && isEditable) {
                            let v = __aeroEditableGet(el);
                            let [s, e] = __aeroEditableSel(el);
                            __aeroEditableSet(el, v.slice(0, s) + key + v.slice(e), s + key.length);
                            el.dispatchEvent(new InputEvent('input', { data: key, inputType: 'insertText', bubbles: true, cancelable: false }));
                        }
                    }
                }
            }
            el.dispatchEvent(new KeyboardEvent('keyup', mods));
            return true;
        };
        globalThis.__aeroDispatchPaste = function(text) {
            if (typeof document === 'undefined') return false;
            let el = globalThis.__aeroDeepActiveElement || document.activeElement;
            if (!el || (el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA' && !el.isContentEditable)) return false;
            let str = '' + (text || '');
            let bi = new InputEvent('beforeinput', { data: str, inputType: 'insertFromPaste', bubbles: true, cancelable: true });
            if (el.dispatchEvent(bi)) {
                let v = __aeroEditableGet(el);
                let [s, e] = __aeroEditableSel(el);
                __aeroEditableSet(el, v.slice(0, s) + str + v.slice(e), s + str.length);
                el.dispatchEvent(new InputEvent('input', { data: str, inputType: 'insertFromPaste', bubbles: true, cancelable: false }));
            }
            return true;
        };
        globalThis.__aeroDispatchComposition = function(phase, data) {
            if (typeof document === 'undefined') return false;
            let el = globalThis.__aeroDeepActiveElement || document.activeElement;
            if (!el || typeof el.dispatchEvent !== 'function') return false;
            let str = (data === null || data === undefined) ? '' : '' + data;
            let isEditable = (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || !!el.isContentEditable);
            if (phase === 'start') {
                el.__composing = true;
                el.__compBase = isEditable ? __aeroEditableGet(el) : '';
                let [s, e] = isEditable ? __aeroEditableSel(el) : [0, 0];
                el.__compStart = s;
                el.__compEnd = e;
                return el.dispatchEvent(new CompositionEvent('compositionstart', { data: str, bubbles: true, cancelable: true }));
            } else if (phase === 'update') {
                if (!el.__composing) {
                    el.__composing = true;
                    el.__compBase = isEditable ? __aeroEditableGet(el) : '';
                    let [s, e] = isEditable ? __aeroEditableSel(el) : [0, 0];
                    el.__compStart = s;
                    el.__compEnd = e;
                    el.dispatchEvent(new CompositionEvent('compositionstart', { data: '', bubbles: true, cancelable: true }));
                }
                el.dispatchEvent(new CompositionEvent('compositionupdate', { data: str, bubbles: true, cancelable: false }));
                let bi = new InputEvent('beforeinput', { data: str, inputType: 'insertCompositionText', isComposing: true, bubbles: true, cancelable: true });
                if (el.dispatchEvent(bi) && isEditable) {
                    let base = el.__compBase || '';
                    let s = el.__compStart | 0, e = el.__compEnd | 0;
                    __aeroEditableSet(el, base.slice(0, s) + str + base.slice(e), s + str.length);
                    el.dispatchEvent(new InputEvent('input', { data: str, inputType: 'insertCompositionText', isComposing: true, bubbles: true, cancelable: false }));
                }
                return true;
            } else if (phase === 'end') {
                let base = (el.__composing && el.__compBase !== undefined) ? el.__compBase : (isEditable ? __aeroEditableGet(el) : '');
                let [cs, ce] = isEditable ? __aeroEditableSel(el) : [0, 0];
                let s = el.__composing ? (el.__compStart | 0) : cs;
                let e = el.__composing ? (el.__compEnd | 0) : ce;
                el.__composing = false;
                let bi = new InputEvent('beforeinput', { data: str, inputType: 'insertCompositionText', isComposing: false, bubbles: true, cancelable: true });
                if (el.dispatchEvent(bi) && isEditable) {
                    __aeroEditableSet(el, base.slice(0, s) + str + base.slice(e), s + str.length);
                    el.dispatchEvent(new InputEvent('input', { data: str, inputType: 'insertCompositionText', isComposing: false, bubbles: true, cancelable: false }));
                }
                el.dispatchEvent(new CompositionEvent('compositionend', { data: str, bubbles: true, cancelable: false }));
                return true;
            }
            return false;
        };
        function __aeroAncestors(el) {
            let list = [];
            let cur = el;
            while (cur && cur.nodeType === 1) {
                list.push(cur);
                cur = cur.parentNode;
            }
            return list;
        }
        globalThis.__aeroDispatchMouse = function(type, x, y, button, buttons, detail, ctrl, shift, alt, meta, targetNid) {
            if (typeof document === 'undefined') return false;
            let el = (targetNid !== undefined && targetNid !== null && targetNid >= 0 && typeof __aeroWrapNid === 'function')
                ? __aeroWrapNid(targetNid)
                : (document.body || document.documentElement);
            if (!el || typeof el.dispatchEvent !== 'function') return false;
            let base = { clientX: x || 0, clientY: y || 0, button: button | 0, buttons: buttons | 0, detail: detail | 0, ctrlKey: !!ctrl, shiftKey: !!shift, altKey: !!alt, metaKey: !!meta };
            if (type === 'mousemove') {
                let prev = globalThis.__aeroLastHoverEl || null;
                if (prev !== el) {
                    if (prev && typeof prev.dispatchEvent === 'function') {
                        prev.dispatchEvent(new PointerEvent('pointerout', Object.assign({}, base, { bubbles: true, relatedTarget: el })));
                        prev.dispatchEvent(new MouseEvent('mouseout', Object.assign({}, base, { bubbles: true, relatedTarget: el })));
                        let newAnc = new Set(__aeroAncestors(el));
                        for (let a of __aeroAncestors(prev)) {
                            if (!newAnc.has(a)) {
                                a.dispatchEvent(new PointerEvent('pointerleave', Object.assign({}, base, { bubbles: false, relatedTarget: el })));
                                a.dispatchEvent(new MouseEvent('mouseleave', Object.assign({}, base, { bubbles: false, relatedTarget: el })));
                            }
                        }
                    }
                    globalThis.__aeroLastHoverEl = el;
                    el.dispatchEvent(new PointerEvent('pointerover', Object.assign({}, base, { bubbles: true, relatedTarget: prev })));
                    el.dispatchEvent(new MouseEvent('mouseover', Object.assign({}, base, { bubbles: true, relatedTarget: prev })));
                    let prevAnc = new Set(prev ? __aeroAncestors(prev) : []);
                    for (let a of __aeroAncestors(el).reverse()) {
                        if (!prevAnc.has(a)) {
                            a.dispatchEvent(new PointerEvent('pointerenter', Object.assign({}, base, { bubbles: false, relatedTarget: prev })));
                            a.dispatchEvent(new MouseEvent('mouseenter', Object.assign({}, base, { bubbles: false, relatedTarget: prev })));
                        }
                    }
                }
                el.dispatchEvent(new PointerEvent('pointermove', Object.assign({}, base, { bubbles: true })));
                el.dispatchEvent(new MouseEvent('mousemove', Object.assign({}, base, { bubbles: true })));
                return true;
            }
            if (type === 'mousedown') {
                el.dispatchEvent(new PointerEvent('pointerdown', Object.assign({}, base, { bubbles: true, cancelable: true })));
                let notCanceled = el.dispatchEvent(new MouseEvent('mousedown', Object.assign({}, base, { bubbles: true, cancelable: true })));
                if (notCanceled) {
                    let f = el;
                    while (f && f.nodeType === 1) {
                        let t = f.tagName;
                        if (t === 'INPUT' || t === 'TEXTAREA' || t === 'SELECT' || t === 'BUTTON' || t === 'A' || f.isContentEditable || (f.hasAttribute && f.hasAttribute('tabindex'))) {
                            if (typeof f.focus === 'function') f.focus();
                            break;
                        }
                        f = f.parentNode;
                    }
                }
                return true;
            }
            if (type === 'mouseup') {
                el.dispatchEvent(new PointerEvent('pointerup', Object.assign({}, base, { bubbles: true, cancelable: true })));
                el.dispatchEvent(new MouseEvent('mouseup', Object.assign({}, base, { bubbles: true, cancelable: true })));
                let notCanceled = true;
                if ((button | 0) === 0) {
                    notCanceled = el.dispatchEvent(new MouseEvent('click', Object.assign({}, base, { detail: Math.max(1, detail | 0), bubbles: true, cancelable: true })));
                    if (notCanceled && typeof location !== 'undefined' && typeof location.assign === 'function') {
                        let a = el;
                        while (a && a.nodeType === 1) {
                            if (a.tagName === 'A' || a.tagName === 'AREA') {
                                let rawHref = a.getAttribute && a.getAttribute('href');
                                if (rawHref && rawHref !== '#' && !rawHref.startsWith('javascript:')) {
                                    location.assign(a.href || rawHref);
                                }
                                break;
                            }
                            a = a.parentNode;
                        }
                    }
                    if ((detail | 0) >= 2) {
                        el.dispatchEvent(new MouseEvent('dblclick', Object.assign({}, base, { detail: detail | 0, bubbles: true, cancelable: true })));
                    }
                } else if ((button | 0) === 2) {
                    notCanceled = el.dispatchEvent(new MouseEvent('contextmenu', Object.assign({}, base, { bubbles: true, cancelable: true })));
                }
                return notCanceled;
            }
            return el.dispatchEvent(new MouseEvent(type, Object.assign({}, base, { bubbles: true, cancelable: true })));
        };
        globalThis.__aeroDispatchWheel = function(x, y, deltaX, deltaY, deltaMode, ctrl, shift, alt, meta, targetNid) {
            if (typeof document === 'undefined') return false;
            let el = (targetNid !== undefined && targetNid !== null && targetNid >= 0 && typeof __aeroWrapNid === 'function')
                ? __aeroWrapNid(targetNid)
                : (globalThis.__aeroLastHoverEl || document.body || document.documentElement);
            if (!el || typeof el.dispatchEvent !== 'function') return false;
            return el.dispatchEvent(new WheelEvent('wheel', {
                clientX: x || 0, clientY: y || 0,
                deltaX: deltaX || 0, deltaY: deltaY || 0, deltaZ: 0, deltaMode: deltaMode | 0,
                ctrlKey: !!ctrl, shiftKey: !!shift, altKey: !!alt, metaKey: !!meta,
                bubbles: true, cancelable: true
            }));
        };
        if (typeof HTMLElement !== 'undefined') {
            if (!HTMLElement.prototype.showPopover) {
                HTMLElement.prototype.showPopover = function() {
                    this.__popoverOpen = true;
                    if (this.setAttribute) this.setAttribute('data-aero-popover-open', 'true');
                    this.dispatchEvent(new Event('toggle'));
                };
            }
            if (!HTMLElement.prototype.hidePopover) {
                HTMLElement.prototype.hidePopover = function() {
                    this.__popoverOpen = false;
                    if (this.removeAttribute) this.removeAttribute('data-aero-popover-open');
                    this.dispatchEvent(new Event('toggle'));
                };
            }
            if (!HTMLElement.prototype.togglePopover) {
                HTMLElement.prototype.togglePopover = function(force) {
                    let open = force === undefined ? !this.__popoverOpen : !!force;
                    if (open) { this.showPopover(); } else { this.hidePopover(); }
                    return open;
                };
            }
        }
        if (typeof navigator !== 'undefined' && !navigator.connection) {
            navigator.connection = {
                effectiveType: '4g', rtt: 50, downlink: 10, saveData: false,
                addEventListener() {}, removeEventListener() {}
            };
        }
        if (typeof screen === 'undefined') {
            globalThis.screen = {
                width: 1280, height: 720, availWidth: 1280, availHeight: 720,
                colorDepth: 24, pixelDepth: 24, availLeft: 0, availTop: 0,
                orientation: { type: 'landscape-primary', angle: 0, addEventListener() {}, removeEventListener() {} }
            };
            if (typeof window !== 'undefined' && window.screen === undefined) window.screen = globalThis.screen;
        }
        if (typeof screen !== 'undefined' && !screen.orientation) {
            screen.orientation = {
                type: 'landscape-primary', angle: 0,
                addEventListener() {}, removeEventListener() {}
            };
        }
        "#,
    )
    .expect("install_full_dom_webidl");
}
