import { h, mount } from './chunk.js';
import cfg, * as ns from './cfg.js';
const base = new URL('./', import.meta.url).href;
const data = await fetch('/vite/data.json').then(r=>r.json());
const mod = await import('./lazy.js');
mount(document.getElementById('app'), h('div',{class:'box'},[h('h1',{},'Hello '+data.name),h('p',{},base+' '+cfg.k+' '+ns.extra+' '+mod.default()),h('button',{id:'b'},'click')]));
document.getElementById('b').addEventListener('click',()=>{document.title='clicked'});
document.title='mounted';
