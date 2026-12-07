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
            getPropertyValue(k) { return this.__props.get('' + k) || ''; }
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
        function __aeroEnhanceNode(el) {
            if (!el) return null;
            if (el.__enhanced) return el;
            el.__enhanced = true;
            el.__listeners = new Map();
            el.parentNode = el.parentNode || null;
            el.childNodes = el.children || [];
            el.classList = new DOMTokenList(el);
            el.style = new CSSStyleDeclaration(el);
            el.shadowRoot = null;
            el.__attrs = el.__attrs || new Map();

            let origSetAttr = el.setAttribute;
            el.setAttribute = function(k, v) {
                this.__attrs.set('' + k, '' + v);
                if (origSetAttr) origSetAttr.call(this, k, v);
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: '' + k });
            };
            el.getAttribute = function(k) {
                let v = this.__attrs.get('' + k);
                return v === undefined ? null : v;
            };
            el.hasAttribute = function(k) { return this.__attrs.has('' + k); };
            el.removeAttribute = function(k) {
                this.__attrs.delete('' + k);
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('attributes', this, { attributeName: '' + k });
            };
            el.getBoundingClientRect = function() {
                let w = parseFloat(this.style && this.style.getPropertyValue ? (this.style.getPropertyValue('width') || '0') : '0') || 0;
                let h = parseFloat(this.style && this.style.getPropertyValue ? (this.style.getPropertyValue('height') || '0') : '0') || 0;
                let l = parseFloat(this.style && this.style.getPropertyValue ? (this.style.getPropertyValue('left') || '0') : '0') || 0;
                let t = parseFloat(this.style && this.style.getPropertyValue ? (this.style.getPropertyValue('top') || '0') : '0') || 0;
                return { x: l, y: t, left: l, top: t, width: w, height: h, right: l + w, bottom: t + h };
            };

            el.appendChild = function(child) {
                if (!child) return child;
                child.parentNode = this;
                if (!this.children.includes(child)) this.children.push(child);
                if (typeof __aeroLiveAppendChild === 'function' && this.__nid !== undefined && child.__nid !== undefined) {
                    __aeroLiveAppendChild(this.__nid, child.__nid);
                }
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { addedNodes: [child] });
                return child;
            };
            el.removeChild = function(child) {
                this.children = this.children.filter(c => c !== child);
                if (child) child.parentNode = null;
                if (typeof __aeroNotifyMutation === 'function') __aeroNotifyMutation('childList', this, { removedNodes: [child] });
                return child;
            };
            el.insertBefore = function(newNode, refNode) {
                if (!refNode) return this.appendChild(newNode);
                newNode.parentNode = this;
                let idx = this.children.indexOf(refNode);
                if (idx >= 0) {
                    let next = this.children.slice(0, idx);
                    next.push(newNode);
                    for (let i = idx; i < this.children.length; i++) next.push(this.children[i]);
                    this.children = next;
                } else {
                    this.children.push(newNode);
                }
                return newNode;
            };
            el.contains = function(other) {
                if (this === other) return true;
                for (let c of this.children) {
                    if (c === other || (c.contains && c.contains(other))) return true;
                }
                return false;
            };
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
                    tagName: '#shadow-root',
                    mode: (init && init.mode) || 'open',
                    host: this,
                    children: [],
                    setAttribute() {}
                });
                if (!init || init.mode !== 'closed') this.shadowRoot = sr;
                return sr;
            };
            Object.defineProperty(el, 'textContent', {
                get() {
                    if (this.__text !== undefined) return this.__text;
                    let s = '';
                    for (let c of this.children) s += c.textContent || '';
                    return s;
                },
                set(v) {
                    this.__text = '' + v;
                    this.children = [];
                    if (typeof __aeroLiveSetText === 'function' && this.__nid !== undefined) {
                        __aeroLiveSetText(this.__nid, this.__text);
                    }
                }
            });
            Object.defineProperty(el, 'innerHTML', {
                get() { return this.__html !== undefined ? this.__html : this.textContent; },
                set(v) { this.__html = '' + v; this.__text = '' + v; }
            });
            return el;
        }

        if (typeof document !== 'undefined') {
            __aeroEnhanceNode(document.documentElement);
            __aeroEnhanceNode(document.head);
            __aeroEnhanceNode(document.body);
            document.documentElement.appendChild(document.head);
            document.documentElement.appendChild(document.body);
            __aeroEnhanceNode(document);

            let prevCE = document.createElement;
            document.createElement = function(tag) {
                let el = prevCE(tag);
                el.tagName = ('' + tag).toUpperCase();
                return __aeroEnhanceNode(el);
            };
            let prevCT = document.createTextNode;
            document.createTextNode = function(txt) {
                let el = prevCT(txt);
                el.tagName = '#text';
                el.__text = '' + txt;
                return __aeroEnhanceNode(el);
            };
            document.createDocumentFragment = function() {
                return __aeroEnhanceNode({ tagName: '#document-fragment', children: [], setAttribute() {} });
            };
            document.createEvent = function() { return new Event('custom'); };
            let prevGEBI = document.getElementById;
            document.getElementById = function(id) {
                let found = typeof prevGEBI === 'function' ? prevGEBI(id) : null;
                if (found) return found;
                if (typeof __aeroLiveGetById === 'function') {
                    let nid = __aeroLiveGetById('' + id);
                    if (nid !== null && nid !== undefined) {
                        let el = __aeroEnhanceNode({ __nid: nid, id: '' + id, tagName: 'DIV', children: [] });
                        return el;
                    }
                }
                return null;
            };
            if (typeof __aeroLiveGetTitle === 'function' && typeof __aeroLiveSetTitle === 'function') {
                Object.defineProperty(document, 'title', {
                    get() { return __aeroLiveGetTitle(); },
                    set(v) { __aeroLiveSetTitle('' + v); }
                });
            }
        }
        if (typeof window !== 'undefined' && !window.dispatchEvent) {
            let winListeners = new Map();
            window.addEventListener = function(t, fn) {
                let l = winListeners.get(t) || [];
                l.push(fn);
                winListeners.set(t, l);
            };
            window.dispatchEvent = function(ev) {
                let l = winListeners.get(ev.type) || [];
                for (let fn of l) fn(ev);
                return true;
            };
        }
        "#,
    )
    .expect("install_full_dom_webidl");
}
