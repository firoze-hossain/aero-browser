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
                return c.trim() ? c.trim().split(' ').filter(x => x.length > 0) : [];
            }
            _save(arr) { this.__el.setAttribute('class', arr.join(' ')); }
            add(tok) {
                let a = this._tokens();
                if (!a.includes(tok)) { a.push(tok); this._save(a); }
            }
            remove(tok) {
                let a = this._tokens().filter(x => x !== tok);
                this._save(a);
            }
            contains(tok) { return this._tokens().includes(tok); }
            toggle(tok) {
                if (this.contains(tok)) { this.remove(tok); return false; }
                this.add(tok); return true;
            }
            get length() { return this._tokens().length; }
        }

        class CSSStyleDeclaration {
            constructor(el) { this.__el = el; this.__props = new Map(); }
            setProperty(k, v) { this.__props.set('' + k, '' + v); this._sync(); }
            getPropertyValue(k) { let ks = '' + k; return this.__props.get(ks) || (this[ks] !== undefined ? '' + this[ks] : ''); }
            removeProperty(k) { this.__props.delete('' + k); this._sync(); }
            _sync() {
                let parts = [];
                for (let kv of this.__props) parts.push(kv[0] + ':' + kv[1]);
                if (this.__el && this.__el.setAttribute) {
                    this.__el.setAttribute('style', parts.join(';'));
                }
            }
            get cssText() {
                let parts = [];
                for (let kv of this.__props) parts.push(kv[0] + ':' + kv[1]);
                return parts.join(';');
            }
        }

        var __aeroNodeCache = new Map();
        class EventTarget {
            constructor() { this.__etListeners = {}; }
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
        class Element extends Node {}
        class HTMLElement extends Element {}
        class SVGElement extends Element {}
        class MathMLElement extends Element {}
        class HTMLTemplateElement extends HTMLElement {}
        class HTMLSlotElement extends HTMLElement {}
        class HTMLDivElement extends HTMLElement {}
        class HTMLSpanElement extends HTMLElement {}
        class HTMLAnchorElement extends HTMLElement {}
        class HTMLImageElement extends HTMLElement {}
        class HTMLScriptElement extends HTMLElement {}
        class HTMLStyleElement extends HTMLElement {}
        class HTMLLinkElement extends HTMLElement {}
        class HTMLFormElement extends HTMLElement {}
        class HTMLInputElement extends HTMLElement {}
        class HTMLButtonElement extends HTMLElement {}
        class HTMLSelectElement extends HTMLElement {}
        class HTMLTextAreaElement extends HTMLElement {}
        class HTMLIFrameElement extends HTMLElement {}
        class Document extends Node {}
        class XMLDocument extends Document {}
        class CustomElementRegistry {
            constructor() { this.__defs = new Map(); }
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
            set volume(v) { this.__volume = Math.max(0, Math.min(1, +v || 0)); }
            get muted() { return !!this.__muted; }
            set muted(v) { this.__muted = !!v; }
            get playbackRate() { return this.__playbackRate || 1.0; }
            set playbackRate(v) { this.__playbackRate = +v || 1.0; }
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
        class HTMLScriptElement extends HTMLElement {}
        class HTMLStyleElement extends HTMLElement {}
        class HTMLLinkElement extends HTMLElement {}
        class HTMLCanvasElement extends HTMLElement {}
        class Document extends Node {}
        class DocumentFragment extends Node {}
        class ShadowRoot extends DocumentFragment {}
        if (typeof window !== 'undefined') {
            window.DocumentFragment = DocumentFragment;
            window.ShadowRoot = ShadowRoot;
        }
        class CharacterData extends Node {}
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
            setStart() {}
            setEnd() {}
            selectNodeContents() {}
            createContextualFragment(html) {
                let frag = document.createDocumentFragment();
                let tmp = document.createElement('div');
                tmp.innerHTML = '' + html;
                while (tmp.firstChild) frag.appendChild(tmp.firstChild);
                return frag;
            }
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
                : nm === 'IFRAME' ? HTMLIFrameElement.prototype
                : nm === 'VIDEO' ? HTMLVideoElement.prototype
                : nm === 'AUDIO' ? HTMLAudioElement.prototype
                : nm === 'IMG' ? HTMLImageElement.prototype
                : nm === 'INPUT' ? HTMLInputElement.prototype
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
            el.shadowRoot = null;
            el.__attrs = el.__attrs || new Map();
            if (el.__nid !== undefined) __aeroNodeCache.set(Number(el.__nid), el);
            if (el.nodeType === undefined) {
                let tn = el.tagName || '';
                el.nodeType = tn === '#text' ? 3 : tn === '#comment' ? 8 : tn === '#document' ? 9 : tn === '#document-fragment' ? 11 : 1;
                el.nodeName = tn || 'DIV';
            }

            Object.defineProperty(el, 'ownerDocument', {
                configurable: true,
                get() { return typeof document !== 'undefined' ? (this === document ? null : document) : null; }
            });
            Object.defineProperty(el, 'parentNode', {
                configurable: true,
                get() {
                    if (this.__nid !== undefined && __aeroHasLive()) {
                        let pid = __aeroLiveGetParent(this.__nid);
                        if (pid !== null && pid !== undefined) return __aeroWrapNid(pid);
                    }
                    return this.__parent || null;
                },
                set(v) { this.__parent = v; }
            });
            Object.defineProperty(el, 'parentElement', {
                configurable: true,
                get() {
                    let p = this.parentNode;
                    return p && p.nodeType === 1 ? p : null;
                }
            });
            Object.defineProperty(el, 'isConnected', {
                configurable: true,
                get() {
                    return !!(document.documentElement && document.documentElement.contains(this));
                }
            });
            Object.defineProperty(el, 'childNodes', {
                configurable: true,
                get() {
                    if (this.__nid !== undefined && __aeroHasLive()) return __aeroLiveChildrenList(this.__nid);
                    return this.__children || (this.__children = new NodeList());
                }
            });
            Object.defineProperty(el, 'children', {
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
            Object.defineProperty(el, 'firstChild', {
                configurable: true,
                get() { let c = this.childNodes; return c.length ? c[0] : null; }
            });
            Object.defineProperty(el, 'lastChild', {
                configurable: true,
                get() { let c = this.childNodes; return c.length ? c[c.length - 1] : null; }
            });
            Object.defineProperty(el, 'firstElementChild', {
                configurable: true,
                get() { let c = this.children; return c.length ? c[0] : null; }
            });
            Object.defineProperty(el, 'lastElementChild', {
                configurable: true,
                get() { let c = this.children; return c.length ? c[c.length - 1] : null; }
            });
            Object.defineProperty(el, 'nextSibling', {
                configurable: true,
                get() {
                    let p = this.parentNode;
                    if (!p) return null;
                    let c = p.childNodes;
                    let idx = c.indexOf(this);
                    return idx >= 0 && idx + 1 < c.length ? c[idx + 1] : null;
                }
            });
            Object.defineProperty(el, 'previousSibling', {
                configurable: true,
                get() {
                    let p = this.parentNode;
                    if (!p) return null;
                    let c = p.childNodes;
                    let idx = c.indexOf(this);
                    return idx > 0 ? c[idx - 1] : null;
                }
            });
            Object.defineProperty(el, 'nextElementSibling', {
                configurable: true,
                get() {
                    let s = this.nextSibling;
                    while (s && s.nodeType !== 1) s = s.nextSibling;
                    return s || null;
                }
            });
            Object.defineProperty(el, 'previousElementSibling', {
                configurable: true,
                get() {
                    let s = this.previousSibling;
                    while (s && s.nodeType !== 1) s = s.previousSibling;
                    return s || null;
                }
            });
            Object.defineProperty(el, 'id', {
                configurable: true,
                get() { return this.getAttribute('id') || ''; },
                set(v) { this.setAttribute('id', '' + v); }
            });
            Object.defineProperty(el, 'className', {
                configurable: true,
                get() { return this.getAttribute('class') || ''; },
                set(v) { this.setAttribute('class', '' + v); }
            });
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

            el.hasChildNodes = function() { return this.childNodes.length > 0; };
            el.setAttribute = function(k, v) {
                let ks = '' + k, vs = '' + v;
                let oldVal = this.getAttribute(ks);
                this.__attrs.set(ks, vs);
                if (typeof __aeroLiveSetAttr === 'function' && this.__nid !== undefined) {
                    __aeroLiveSetAttr(this.__nid, ks, vs);
                }
                if (typeof __aeroCeAttrChanged === 'function') __aeroCeAttrChanged(this, ks, oldVal, vs);
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: ks, oldValue: oldVal });
            };
            el.getAttribute = function(k) {
                let ks = '' + k;
                if (this.__nid !== undefined && typeof __aeroLiveGetAttr === 'function') {
                    let v = __aeroLiveGetAttr(this.__nid, ks);
                    if (v !== '\x00NULL') return v;
                }
                let v = this.__attrs.get(ks);
                return v === undefined ? null : v;
            };
            el.hasAttribute = function(k) { return this.getAttribute(k) !== null; };
            el.removeAttribute = function(k) {
                let ks = '' + k;
                let oldVal = this.getAttribute(ks);
                this.__attrs.delete(ks);
                if (typeof __aeroLiveRemoveAttr === 'function' && this.__nid !== undefined) {
                    __aeroLiveRemoveAttr(this.__nid, ks);
                }
                if (typeof __aeroCeAttrChanged === 'function') __aeroCeAttrChanged(this, ks, oldVal, null);
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: ks, oldValue: oldVal });
            };
            el.getBoundingClientRect = function() {
                let st = this.style;
                let g = k => (st && (st[k] || (st.getPropertyValue && st.getPropertyValue(k)))) || '0';
                let w = parseFloat(g('width')) || 0;
                let h = parseFloat(g('height')) || 0;
                let l = parseFloat(g('left')) || 0;
                let t = parseFloat(g('top')) || 0;
                return { x: l, y: t, left: l, top: t, width: w, height: h, right: l + w, bottom: t + h };
            };

            el.appendChild = function(child) {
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
                    __aeroLiveQueueScript(child.getAttribute('type') || 'text/javascript', child.getAttribute('src') || '', child.textContent || '');
                }
                if (typeof __aeroCeConnected === 'function' && this.isConnected) __aeroCeConnected(child);
                if (this.shadowRoot && typeof this.shadowRoot.__notifySlotChange === 'function') this.shadowRoot.__notifySlotChange();
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { addedNodes: [child] });
                return child;
            };
            el.removeChild = function(child) {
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
            el.insertBefore = function(newNode, refNode) {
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
                if (typeof __aeroCeConnected === 'function' && this.isConnected) __aeroCeConnected(newNode);
                if (this.shadowRoot && typeof this.shadowRoot.__notifySlotChange === 'function') this.shadowRoot.__notifySlotChange();
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { addedNodes: [newNode] });
                return newNode;
            };
            el.replaceChild = function(newNode, oldNode) {
                this.insertBefore(newNode, oldNode);
                return this.removeChild(oldNode);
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
            el.cloneNode = function(deep) {
                if (this.__nid !== undefined && typeof __aeroLiveCloneNode === 'function') {
                    let nid = __aeroLiveCloneNode(this.__nid, !!deep);
                    return __aeroWrapNid(nid);
                }
                let copy = document.createElement(this.tagName || 'div');
                if (deep) {
                    for (let c of this.childNodes) copy.appendChild(c.cloneNode(true));
                }
                return copy;
            };
            el.getRootNode = function(opts) {
                let cur = this;
                while (cur) {
                    if (cur.parentNode) { cur = cur.parentNode; continue; }
                    if (opts && opts.composed && cur.host) { cur = cur.host; continue; }
                    break;
                }
                return cur;
            };
            el.contains = function(other) {
                if (!other) return false;
                if (this === other) return true;
                for (let c of this.childNodes) {
                    if (c === other || (c.contains && c.contains(other))) return true;
                }
                return false;
            };
            el.compareDocumentPosition = function(other) {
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
            el.querySelector = function(sel) {
                let list = this.querySelectorAll(sel);
                return list.length > 0 ? list[0] : null;
            };
            el.querySelectorAll = function(sel) {
                let out = new NodeList();
                if (typeof __aeroLiveQuerySelectorAll === 'function') {
                    let isEl = this.nodeType === 1;
                    let connected = !isEl || (document.documentElement && document.documentElement.contains(this));
                    let raw = (isEl && !connected && this.__nid !== undefined)
                        ? __aeroLiveQuerySelectorAll('' + sel, this.__nid)
                        : __aeroLiveQuerySelectorAll('' + sel);
                    if (raw) {
                        for (let id of raw.split(',')) {
                            if (id) {
                                let n = __aeroWrapNid(parseInt(id, 10));
                                if (n && (!isEl || (n !== this && this.contains(n)))) {
                                    out.push(n);
                                }
                            }
                        }
                    }
                }
                return out;
            };
            el.getElementsByTagName = function(tag) {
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
            el.matches = function(sel) {
                let s = ('' + sel).trim();
                if (!s) return false;
                for (let part of s.split(',')) {
                    let p = part.trim();
                    if (!p) continue;
                    if (p === '*') return true;
                    if (p.startsWith('#') && this.id === p.slice(1)) return true;
                    if (p.startsWith('.') && this.classList && this.classList.contains(p.slice(1))) return true;
                    if (p.startsWith('[') && p.endsWith(']')) {
                        let inner = p.slice(1, -1);
                        let eq = inner.indexOf('=');
                        if (eq < 0) {
                            if (this.hasAttribute && this.hasAttribute(inner.trim())) return true;
                        } else {
                            let k = inner.slice(0, eq).trim();
                            let v = inner.slice(eq + 1).trim().replace(/^['"]|['"]$/g, '');
                            if (this.getAttribute && this.getAttribute(k) === v) return true;
                        }
                    }
                    if (this.tagName && this.tagName.toLowerCase() === p.toLowerCase()) return true;
                }
                return false;
            };
            el.closest = function(sel) {
                let cur = this;
                while (cur && cur.nodeType === 1) {
                    if (typeof cur.matches === 'function' && cur.matches(sel)) return cur;
                    cur = cur.parentNode;
                }
                return null;
            };
            el.focus = function() {
                if (typeof document !== 'undefined') {
                    let prev = document.activeElement;
                    if (prev && prev !== this && typeof prev.dispatchEvent === 'function') {
                        prev.dispatchEvent(new FocusEvent('blur', { bubbles: false, relatedTarget: this }));
                        prev.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: this }));
                    }
                    document.activeElement = this;
                    this.dispatchEvent(new FocusEvent('focus', { bubbles: false, relatedTarget: prev }));
                    this.dispatchEvent(new FocusEvent('focusin', { bubbles: true, relatedTarget: prev }));
                }
            };
            el.blur = function() {
                if (typeof document !== 'undefined' && document.activeElement === this) {
                    document.activeElement = document.body || null;
                    this.dispatchEvent(new FocusEvent('blur', { bubbles: false }));
                    this.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
                }
            };
            el.scrollIntoView = function() {
                if (typeof this.getBoundingClientRect === 'function' && typeof window !== 'undefined') {
                    let r = this.getBoundingClientRect();
                    window.scrollY = Math.max(0, r.top || 0);
                }
            };
            el.scrollTo = function(x, y) {
                if (typeof x === 'object' && x) { this.scrollLeft = x.left || 0; this.scrollTop = x.top || 0; }
                else { this.scrollLeft = +x || 0; this.scrollTop = +y || 0; }
            };
            el.scrollBy = function(dx, dy) {
                this.scrollLeft = (this.scrollLeft || 0) + (+dx || 0);
                this.scrollTop = (this.scrollTop || 0) + (+dy || 0);
            };
            el.click = function() { this.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })); };
            el.addEventListener = function(type, fn, opts) {
                let t = '' + type;
                let list = this.__listeners.get(t);
                if (!list) { list = []; this.__listeners.set(t, list); }
                list.push({ fn: fn, capture: !!(opts && opts.capture) });
            };
            el.removeEventListener = function(type, fn) {
                let t = '' + type;
                let list = this.__listeners.get(t);
                if (list) this.__listeners.set(t, list.filter(x => x.fn !== fn));
            };
            el.dispatchEvent = function(ev) {
                if (!ev) return true;
                ev.target = this;
                let stopped = false;
                ev.stopPropagation = function() { stopped = true; };
                let path = [];
                let cur = this;
                while (cur) { path.push(cur); cur = cur.parentNode; }
                // Capture phase (root -> target)
                for (let i = path.length - 1; i >= 1 && !stopped; i--) {
                    let node = path[i];
                    let list = node.__listeners ? node.__listeners.get(ev.type) : null;
                    if (list) {
                        for (let l of list) {
                            if (l.capture && typeof l.fn === 'function') {
                                ev.currentTarget = node;
                                l.fn.call(node, ev);
                            }
                        }
                    }
                }
                // Target + Bubble phase
                for (let i = 0; i < path.length && !stopped; i++) {
                    if (i > 0 && !ev.bubbles) break;
                    let node = path[i];
                    let list = node.__listeners ? node.__listeners.get(ev.type) : null;
                    if (list) {
                        for (let l of list) {
                            if (!l.capture && typeof l.fn === 'function') {
                                ev.currentTarget = node;
                                l.fn.call(node, ev);
                            }
                        }
                    }
                }
                return !ev.defaultPrevented;
            };
            el.attachShadow = function(init) {
                let sr = __aeroEnhanceNode({
                    nodeType: 11,
                    nodeName: '#document-fragment',
                    tagName: '#shadow-root',
                    mode: (init && init.mode) || 'open',
                    host: this,
                    adoptedStyleSheets: [],
                    setAttribute() {}
                });
                Object.setPrototypeOf(sr, ShadowRoot.prototype);
                sr.querySelectorAll = function(sel) {
                    let out = new NodeList();
                    (function walk(n) {
                        for (let c of (n.childNodes || [])) {
                            if (c.nodeType === 1 && c.matches && c.matches(sel)) out.push(c);
                            walk(c);
                        }
                    })(sr);
                    return out;
                };
                sr.querySelector = function(sel) { let l = sr.querySelectorAll(sel); return l.length ? l[0] : null; };
                sr.__notifySlotChange = function() {
                    let slots = sr.querySelectorAll('slot');
                    for (let s of slots) {
                        if (typeof s.dispatchEvent === 'function') s.dispatchEvent(new CustomEvent('slotchange', { bubbles: true }));
                    }
                };
                if (!init || init.mode !== 'closed') this.shadowRoot = sr;
                return sr;
            };
            if (el.tagName === 'SLOT') {
                Object.defineProperty(el, 'name', {
                    configurable: true,
                    get() { return this.getAttribute('name') || ''; },
                    set(v) { this.setAttribute('name', '' + v); }
                });
                el.assignedNodes = function(opts) {
                    let root = this.getRootNode ? this.getRootNode() : null;
                    let host = root && root.host;
                    if (!host) return [];
                    let slotName = this.getAttribute('name') || '';
                    let out = [];
                    for (let c of host.childNodes) {
                        let cSlot = (c.nodeType === 1 && c.getAttribute) ? (c.getAttribute('slot') || '') : '';
                        if (cSlot === slotName) out.push(c);
                    }
                    if (out.length === 0 && opts && opts.flatten) {
                        return Array.from(this.childNodes);
                    }
                    return out;
                };
                el.assignedElements = function(opts) {
                    return this.assignedNodes(opts).filter(n => n.nodeType === 1);
                };
            }
            Object.defineProperty(el, 'textContent', {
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
            Object.defineProperty(el, 'nodeValue', {
                configurable: true,
                get() { return (this.nodeType === 3 || this.nodeType === 8) ? this.textContent : null; },
                set(v) { if (this.nodeType === 3 || this.nodeType === 8) this.textContent = v; }
            });
            Object.defineProperty(el, 'data', {
                configurable: true,
                get() { return this.textContent; },
                set(v) { this.textContent = v; }
            });
            Object.defineProperty(el, 'innerHTML', {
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
                    }
                }
            });
            Object.defineProperty(el, 'outerHTML', {
                configurable: true,
                get() {
                    if (this.__nid !== undefined && typeof __aeroLiveGetOuterHtml === 'function') {
                        return __aeroLiveGetOuterHtml(this.__nid);
                    }
                    return this.innerHTML;
                }
            });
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
            document.createElement = function(tag) {
                let t = ('' + tag).toLowerCase();
                if (typeof __aeroLiveCreateElement === 'function') {
                    let nid = __aeroLiveCreateElement(t);
                    let w = __aeroWrapNid(nid);
                    if (t === 'canvas' && typeof prevCE === 'function') {
                        let legacy = prevCE(tag);
                        if (legacy && legacy.getContext) w.getContext = legacy.getContext;
                    }
                    return w;
                }
                let el = prevCE(tag);
                el.tagName = ('' + tag).toUpperCase();
                return __aeroEnhanceNode(el);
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
            document.activeElement = null;
            document.createRange = function() {
                return {
                    startContainer: document.body || document.documentElement,
                    startOffset: 0,
                    endContainer: document.body || document.documentElement,
                    endOffset: 0,
                    collapsed: true,
                    setStart(n, o) { this.startContainer = n; this.startOffset = o|0; this.collapsed = (this.startContainer === this.endContainer && this.startOffset === this.endOffset); },
                    setEnd(n, o) { this.endContainer = n; this.endOffset = o|0; this.collapsed = (this.startContainer === this.endContainer && this.startOffset === this.endOffset); },
                    collapse(toStart) { if (toStart) { this.endContainer = this.startContainer; this.endOffset = this.startOffset; } else { this.startContainer = this.endContainer; this.startOffset = this.endOffset; } this.collapsed = true; },
                    selectNode(n) { this.startContainer = n; this.startOffset = 0; this.endContainer = n; this.endOffset = 1; this.collapsed = false; },
                    selectNodeContents(n) { this.startContainer = n; this.startOffset = 0; this.endContainer = n; this.endOffset = (n && n.childNodes ? n.childNodes.length : 0); this.collapsed = this.endOffset === 0; },
                    cloneRange() { return Object.assign({}, this); },
                    getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0 }; },
                    toString() { return this.startContainer && this.startContainer.textContent ? String(this.startContainer.textContent) : ''; }
                };
            };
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
                let nodes = __aeroCollectWalk(root, whatToShow, filter);
                let idx = 0;
                return {
                    root: root || null,
                    whatToShow: (whatToShow === undefined) ? 0xFFFFFFFF : (whatToShow >>> 0),
                    filter: filter || null,
                    get currentNode() { return nodes[idx] || root || null; },
                    set currentNode(v) { let p = nodes.indexOf(v); if (p >= 0) idx = p; },
                    parentNode() { if (idx > 0) { idx = 0; return nodes[0]; } return null; },
                    firstChild() { if (idx + 1 < nodes.length) { idx++; return nodes[idx]; } return null; },
                    lastChild() { if (nodes.length > 1) { idx = nodes.length - 1; return nodes[idx]; } return null; },
                    nextSibling() { if (idx + 1 < nodes.length) { idx++; return nodes[idx]; } return null; },
                    previousSibling() { if (idx > 0) { idx--; return nodes[idx]; } return null; },
                    nextNode() { if (idx + 1 < nodes.length) { idx++; return nodes[idx]; } return null; },
                    previousNode() { if (idx > 0) { idx--; return nodes[idx]; } return null; }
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
                    this.button = (init && init.button) || 0;
                    this.buttons = (init && init.buttons) || 0;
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
                    this.isPrimary = (init && init.isPrimary !== undefined) ? !!init.isPrimary : true;
                }
            }
            class KeyboardEvent extends UIEvent {
                constructor(type, init) {
                    super(type, init);
                    this.key = (init && init.key) || '';
                    this.code = (init && init.code) || '';
                    this.keyCode = (init && init.keyCode) || 0;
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
            globalThis.UIEvent = UIEvent;
            globalThis.MouseEvent = MouseEvent;
            globalThis.PointerEvent = PointerEvent;
            globalThis.KeyboardEvent = KeyboardEvent;
            globalThis.InputEvent = InputEvent;
            globalThis.FocusEvent = FocusEvent;
            globalThis.CustomEvent = CustomEvent;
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
            let winListeners = new Map();
            window.addEventListener = function(t, fn) {
                let l = winListeners.get(t) || [];
                if (!l.includes(fn)) l.push(fn);
                winListeners.set(t, l);
            };
            window.removeEventListener = function(t, fn) {
                let l = winListeners.get(t);
                if (l) winListeners.set(t, l.filter(x => x !== fn));
            };
            window.dispatchEvent = function(ev) {
                let l = winListeners.get(ev.type) || [];
                for (let fn of l) fn(ev);
                return true;
            };
        }
        if (typeof window !== 'undefined') {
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
        }
        if (typeof navigator !== 'undefined' && !navigator.connection) {
            navigator.connection = {
                effectiveType: '4g', rtt: 50, downlink: 10, saveData: false,
                addEventListener() {}, removeEventListener() {}
            };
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
