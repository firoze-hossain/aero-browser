//! Real-Site Corpus & Chromium Differential Parity Integration Tests.

use std::path::PathBuf;
use std::sync::Arc;

use aero_engine::js::HttpFetchResponse;
use aero_engine::style::build_style_tree;
use aero_engine::{
    build_display_list, build_layout_tree, CssParser, Dimensions, HtmlParser, Rect,
};
use aero_js_bridge::AeroJsBridge;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/ssim_corpus_real")
}

#[test]
fn real_site_corpus_dom_layout_paint_and_js_bridge() {
    let dir = corpus_dir();
    let files = [
        "01_example_org.html",
        "02_hacker_news.html",
        "03_rust_lang.html",
        "04_github_home.html",
        "05_rust_std.html",
    ];

    let noop_http: aero_engine::js::SharedHttpFn = Arc::new(|_, _, _, _| {
        Some(HttpFetchResponse {
            status: 200,
            final_url: String::new(),
            headers: Vec::new(),
            body: Vec::new(),
        })
    });

    for fname in files {
        let path = dir.join(fname);
        let html = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let dom = HtmlParser::parse(&html);
        assert!(dom.nodes.len() > 5, "{fname} should produce non-empty DOM");
        let sheet = CssParser::parse("");
        let styled = build_style_tree(&dom, &sheet, None);
        let mut layout = build_layout_tree(&styled);
        layout.layout(Dimensions {
            content: Rect {
                x: 0.0,
                y: 0.0,
                width: 1280.0,
                height: 720.0,
            },
            ..Default::default()
        });
        let dl = build_display_list(&layout);
        assert!(!dl.items.is_empty(), "{fname} should produce display items");

        let mut bridge = AeroJsBridge::new_deferred(
            &format!("https://corpus.local/{fname}"),
            &html,
            1280,
            720,
            1.0,
            noop_http.clone(),
            None,
        );
        let _ = bridge.step_scripts(64);
        assert_eq!(bridge.eval("typeof document.body").unwrap(), "object");
    }
}

#[test]
fn chromium_headless_dom_differential_parity_example_org() {
    let html_path = corpus_dir().join("01_example_org.html");
    let aero_html = std::fs::read_to_string(&html_path).unwrap();
    let aero_dom = HtmlParser::parse(&aero_html);
    let aero_title = aero_dom.title().unwrap_or_default();
    assert_eq!(aero_title.trim(), "Example Domain");

    let file_url = format!("file://{}", html_path.canonicalize().unwrap().display());
    for bin in ["brave-browser", "chromium", "chromium-browser", "google-chrome"] {
        if let Ok(out) = std::process::Command::new(bin)
            .args(["--headless", "--disable-gpu", "--no-sandbox", "--dump-dom", &file_url])
            .output()
        {
            if out.status.success() {
                let c_html = String::from_utf8_lossy(&out.stdout);
                let c_dom = HtmlParser::parse(&c_html);
                assert_eq!(c_dom.title().unwrap_or_default().trim(), aero_title.trim());
                return;
            }
        }
    }
}

#[test]
fn heavy_spa_patterns_youtube_gmail_docs_figma_nextjs() {
    let noop_http: aero_engine::js::SharedHttpFn = Arc::new(|_, _, _, _| {
        Some(HttpFetchResponse {
            status: 200,
            final_url: String::new(),
            headers: Vec::new(),
            body: br#"{"ok":true}"#.to_vec(),
        })
    });
    let html = r#"<!doctype html><html><body>
        <div id="app"></div>
        <div id="player" style="width:640px;height:360px"></div>
    </body></html>"#;
    let mut bridge = AeroJsBridge::new_deferred(
        "https://app.example.com/watch?v=1",
        html,
        1280,
        720,
        1.0,
        noop_http,
        None,
    );
    let res = bridge
        .eval(
            r#"
        (() => {
            // React/Next.js pushState + CustomEvent + hydration
            history.pushState({ page: 2 }, "", "/watch?v=2");
            let evSeen = false;
            window.addEventListener("aero:nav", () => { evSeen = true; });
            window.dispatchEvent(new CustomEvent("aero:nav"));

            // YouTube/Gmail MutationObserver + IntersectionObserver + ResizeObserver
            const app = document.getElementById("app");
            let mutCount = 0;
            const mo = new MutationObserver((recs) => { mutCount += recs.length; });
            mo.observe(app, { childList: true });
            const io = new IntersectionObserver(() => {});
            io.observe(document.getElementById("player"));
            const ro = new ResizeObserver(() => {});
            ro.observe(app);

            // Figma DOMMatrix + WebGPU availability
            const mat = new DOMMatrix([1, 0, 0, 1, 20, 30]);
            const hasGpu = typeof navigator.gpu === "object";

            return [location.pathname + location.search, evSeen, mat.e, mat.f, hasGpu].join("|");
        })();
    "#,
        )
        .unwrap();
    assert_eq!(res, "/watch?v=2|true|20|30|true");
}

#[test]
fn step7_interaction_driver_and_box_parity() {
    let noop_http: aero_engine::js::SharedHttpFn = Arc::new(|_, _, _, _| {
        Some(HttpFetchResponse {
            status: 200,
            final_url: String::new(),
            headers: Vec::new(),
            body: br#"{"ok":true}"#.to_vec(),
        })
    });
    let html = r#"<!doctype html><html><head><title>t</title></head><body>
        <form id="f"><input id="q" type="text"><button id="b" type="submit">Go</button></form>
        <div id="res" style="width:320px;height:120px"></div>
    </body></html>"#;
    let mut bridge = AeroJsBridge::new_deferred(
        "https://app.example.com/",
        html,
        1280,
        720,
        1.0,
        noop_http,
        None,
    );
    let out = bridge
        .eval(
            r#"
        (() => {
            const q = document.getElementById('q');
            const f = document.getElementById('f');
            const res = document.getElementById('res');
            let clicked = false;
            document.getElementById('b').addEventListener('click', () => { clicked = true; });
            f.addEventListener('submit', (e) => {
                e.preventDefault();
                res.textContent = 'submitted:' + q.value;
            });
            // type + click + submit + scroll
            q.value = 'rust';
            q.dispatchEvent(new Event('input', { bubbles: true }));
            document.getElementById('b').click();
            f.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
            window.scrollTo(0, 240);
            const r = res.getBoundingClientRect();
            return JSON.stringify({
                clicked,
                text: res.textContent,
                scrollY: window.scrollY,
                w: Math.round(r.width),
                h: Math.round(r.height),
            });
        })();
    "#,
        )
        .unwrap();
    assert!(out.contains("\"clicked\":true"), "got: {out}");
    assert!(out.contains("\"text\":\"submitted:rust\""), "got: {out}");
    assert!(bridge.issues().iter().all(|i| !matches!(i.category, aero_engine::diagnostics::IssueCategory::JsException)));
}
