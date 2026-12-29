export function h(t,a,c){return {t,a,c};}
export function mount(el,v){const n=r(v);el.appendChild(n);}
function r(v){if(typeof v==='string')return document.createTextNode(v);const e=document.createElement(v.t);for(const k in v.a)e.setAttribute(k,v.a[k]);for(const c of (v.c||v.c===''?[v.c].flat():[]))e.appendChild(r(c));return e;}
