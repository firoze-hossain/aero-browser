use std::sync::Arc;
use aero_engine::js::JsEngineBackend;
use aero_js_bridge::AeroJsBridge;

fn bridge_with_html(html: &str) -> AeroJsBridge {
    AeroJsBridge::with_page("https://example.test/", html, Arc::new(|_, _, _, _| None), None)
}

#[test]
fn wpt_custom_elements_and_shadow_dom_slots() {
    let mut b = bridge_with_html(
        "<!doctype html><html><body><my-widget title='init'><span slot='hdr'>H</span><p>Body</p></my-widget></body></html>",
    );
    let out = b
        .eval_script(
            r#"
            let log = [];
            class MyWidget extends HTMLElement {
                static get observedAttributes() { return ['title', 'data-x']; }
                connectedCallback() { log.push('conn'); }
                disconnectedCallback() { log.push('disc'); }
                attributeChangedCallback(n, o, v) { log.push('attr:' + n + ':' + o + '->' + v); }
            }
            let p = customElements.whenDefined('my-widget').then(c => { log.push('when:' + (c === MyWidget)); });
            customElements.define('my-widget', MyWidget);
            let el = document.querySelector('my-widget');
            el.setAttribute('data-x', '42');
            let sr = el.attachShadow({ mode: 'open' });
            let slotHdr = document.createElement('slot');
            slotHdr.setAttribute('name', 'hdr');
            let slotDef = document.createElement('slot');
            sr.appendChild(slotHdr);
            sr.appendChild(slotDef);
            let hdrNodes = slotHdr.assignedElements().map(n => n.textContent).join(',');
            let defNodes = slotDef.assignedElements().map(n => n.textContent).join(',');
            let isSr = (sr instanceof ShadowRoot) && (sr instanceof DocumentFragment) && (sr.host === el);
            el.remove();
            log.push('hdr=' + hdrNodes, 'def=' + defNodes, 'sr=' + isSr);
            p;
            log.join('|');
            "#,
        )
        .unwrap();
    let check = b.eval_script("log.join('|')").unwrap();
    assert!(out.contains("attr:title:null->init"), "got {out}");
    assert!(out.contains("conn"), "got {out}");
    assert!(out.contains("attr:data-x:null->42"), "got {out}");
    assert!(out.contains("disc"), "got {out}");
    assert!(out.contains("hdr=H|def=Body|sr=true"), "got {out}");
    assert!(check.contains("when:true"), "got {check}");
}

#[test]
fn wpt_mutation_observer_filtering_and_old_value() {
    let mut b = bridge_with_html("<!doctype html><html><body><div id='a'></div></body></html>");
    b.eval_script(
        r#"
        let records = [];
        let el = document.getElementById('a');
        el.setAttribute('data-a', 'v1');
        let mo = new MutationObserver(rs => {
            for (let r of rs) records.push(r.type + ':' + r.attributeName + ':' + r.oldValue);
        });
        mo.observe(el, { attributes: true, attributeOldValue: true, attributeFilter: ['data-a'] });
        el.setAttribute('data-a', 'v2');
        el.setAttribute('data-b', 'ignored');
        "#,
    )
    .unwrap();
    let res = b.eval_script("records.join('|')").unwrap();
    assert_eq!(res, "attributes:data-a:v1");
}

#[test]
fn wpt_observers_refire_on_viewport_change() {
    let mut b = bridge_with_html("<!doctype html><html><body><div id='box'></div></body></html>");
    b.eval_script(
        r#"
        let ioLog = [];
        let roLog = [];
        let box = document.getElementById('box');
        box.style.left = '2000px';
        box.style.top = '0px';
        box.style.width = '100px';
        box.style.height = '100px';
        let io = new IntersectionObserver(entries => {
            for (let e of entries) ioLog.push(e.isIntersecting);
        });
        let ro = new ResizeObserver(entries => {
            for (let e of entries) roLog.push(e.contentRect.width);
        });
        io.observe(box);
        ro.observe(box);
        "#,
    )
    .unwrap();
    b.eval_script("box.style.left = '10px'; box.style.width = '250px';").unwrap();
    b.notify_viewport_change(1280.0, 720.0);
    let io_res = b.eval_script("ioLog.join(',')").unwrap();
    let ro_res = b.eval_script("roLog.join(',')").unwrap();
    assert_eq!(io_res, "false,true");
    assert_eq!(ro_res, "100,250");
}

#[test]
fn wpt_history_popstate_and_fetch_streams_apis() {
    let mut b = bridge_with_html("<!doctype html><html><body></body></html>");
    b.eval_script(
        r#"
        let pops = [];
        window.addEventListener('popstate', ev => pops.push(location.pathname + ':' + (ev.state && ev.state.page)));
        history.pushState({ page: 1 }, '', '/one');
        history.pushState({ page: 2 }, '', '/two');
        let len = history.length;
        history.back();
        history.forward();
        let req = new Request('https://example.com/api', { method: 'POST', body: 'hi' });
        let f = new File(['hello'], 'a.txt', { type: 'text/plain' });
        let rs = new ReadableStream({ start(c) { c.enqueue('chunk1'); c.close(); } });
        let out = '';
        rs.getReader().read().then(r => { out = r.value; });
        "#,
    )
    .unwrap();
    let res = b
        .eval_script("len + '|' + pops.join(',') + '|' + req.method + '|' + f.name + '|' + out")
        .unwrap();
    assert_eq!(res, "3|/one:1,/two:2|POST|a.txt|chunk1");
}

#[test]
fn day3_mse_video_element_and_media_player_e2e() {
    let before_pipes = aero_engine::js::active_mse_pipeline_count();
    let mut b = bridge_with_html("<!doctype html><html><body><video id='v'></video></body></html>");
    b.eval_script(
        r#"
        let events = [];
        let v = document.getElementById('v');
        let ms = new MediaSource();
        ms.addEventListener('sourceopen', () => {
            events.push('sourceopen');
            let sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
            sb.addEventListener('updateend', () => events.push('updateend'));
            // Minimal ftyp box (16 bytes) passed directly as Uint8Array
            let seg = new Uint8Array([
                0,0,0,16, 0x66,0x74,0x79,0x70, 0x69,0x73,0x6f,0x6d, 0,0,0,1
            ]);
            sb.appendBuffer(seg);
        });
        v.src = URL.createObjectURL(ms);
        v.play();
        v.currentTime = 12.5;
        "#,
    )
    .unwrap();
    let res = b
        .eval_script("events.join(',') + '|' + v.canPlayType('video/mp4') + '|' + v.paused + '|' + v.currentTime + '|' + v.buffered.length + '|' + v.buffered.end(0)")
        .unwrap();
    assert_eq!(res, "sourceopen,updateend|probably|false|12.5|1|10");
    assert!(aero_engine::js::active_mse_pipeline_count() > before_pipes);
    assert_eq!(b.mse_audio().borrow().appended_bytes, 16);
    assert_eq!(b.mse_audio().borrow().parsed_boxes, vec!["ftyp"]);
    assert!((b.mse_audio().borrow().player.current_time_sec - 12.5).abs() < 0.01);
}

#[test]
fn wpt_step6_custom_elements_is_dsd_internals_adopted_and_modules() {
    let html = r#"<!doctype html>
    <html>
    <head>
      <script type="importmap">{"imports":{"@pkg/math":"https://example.test/math.js"}}</script>
      <script type="module">
        import { add } from '@pkg/math';
        const val = await Promise.resolve(add(20, 22));
        window.__modVal = val;
      </script>
    </head>
    <body>
      <dsd-card>
        <template shadowrootmode="open"><slot></slot></template>
        <span>Slotted</span>
      </dsd-card>
      <button is="fancy-btn" id="fb">Click</button>
    </body>
    </html>"#;
    let http: aero_engine::js::SharedHttpFn = Arc::new(|_m, url, _b, _h| {
        if url == "https://example.test/math.js" {
            return Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                vec![("content-type".into(), "application/javascript".into())],
                "export function add(a, b) { return a + b; }",
            ));
        }
        None
    });
    let mut b = AeroJsBridge::with_page("https://example.test/", html, http, None);
    b.step_scripts(50);
    for _ in 0..20 {
        b.tick(16);
        if b.eval_script("String(window.__modVal || '')").unwrap_or_default() == "42" {
            break;
        }
    }
    let out = b
        .eval_script(
            r#"
            class FancyBtn extends HTMLButtonElement {
                connectedCallback() { this.__fancy = true; }
            }
            customElements.define('fancy-btn', FancyBtn, { extends: 'button' });
            const fb = document.getElementById('fb');
            const fb2 = document.createElement('button', { is: 'fancy-btn' });
            const card = document.querySelector('dsd-card');
            const sr = card.shadowRoot;
            const slot = sr.querySelector('slot');
            let slotChanged = false;
            slot.addEventListener('slotchange', () => { slotChanged = true; });
            const extra = document.createElement('em');
            card.appendChild(extra);
            const rootDoc = slot.getRootNode({ composed: true }) === document;
            const sheet = new CSSStyleSheet();
            sheet.replaceSync('div { color: red; }');
            sr.adoptedStyleSheets = [sheet];
            const internals = card.attachInternals();
            internals.setFormValue('v1');
            internals.setValidity({ valueMissing: true }, 'Required');
            const valid1 = internals.checkValidity();
            internals.setValidity({});
            const valid2 = internals.checkValidity();
            [
                fb.__fancy,
                fb2 instanceof FancyBtn,
                !!sr && sr.mode === 'open',
                slot.assignedElements().length === 2,
                slotChanged,
                rootDoc,
                sr.adoptedStyleSheets.length === 1,
                valid1 === false && valid2 === true,
                window.__modVal === 42
            ].join('|');
            "#,
        )
        .unwrap();
    assert_eq!(out, "true|true|true|true|true|true|true|true|true");
}
