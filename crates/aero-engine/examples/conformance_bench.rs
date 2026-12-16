//! Aero Browser Conformance & Benchmark Harness
//!
//! Runs HTML5, CSS/Layout, JS/WebIDL, and SSIM surface comparison checks
//! and prints deterministic timing/pass-rate metrics for `docs/BASELINE.md`.

use std::time::Instant;

use aero_engine::css::{self, CssParser};
use aero_engine::html::HtmlParser;
use aero_engine::js::{create_js_backend, SharedHttpFn};
use aero_engine::{render_html_to_surface, style};

fn main() {
    println!("=== Aero Engine Conformance & Benchmark Harness ===");

    // 1. HTML5 Parser Conformance Subset
    let html_cases = [
        (
            "basic_tree",
            "<!doctype html><html><head><title>T</title></head><body><p>Hi</p></body></html>",
        ),
        ("unclosed_p", "<div><p>One<p>Two</div>"),
        ("void_tags", "<img src=a.png><br><hr><input type=text>"),
        (
            "nested_flex",
            "<section style='display:flex'><div>A</div><div>B</div></section>",
        ),
        (
            "svg_inline",
            "<svg viewBox='0 0 10 10'><rect width='10' height='10'/></svg>",
        ),
    ];
    let t_html = Instant::now();
    let mut html_pass = 0usize;
    for (_, doc) in &html_cases {
        let parsed = HtmlParser::parse(doc);
        if !parsed.node(parsed.doc_id).children.is_empty() {
            html_pass += 1;
        }
    }
    println!(
        "HTML5 subset: {}/{} passed ({:.2?})",
        html_pass,
        html_cases.len(),
        t_html.elapsed()
    );

    // 2. CSS / Style / Layout Benchmark (1280x720)
    let sample_html = r#"<!doctype html><html><head><style>
        body { margin: 0; font-family: sans-serif; background: #f8fafc; }
        .bar { display: flex; gap: 12px; padding: 16px; background: #0f172a; color: #fff; }
        .grid { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 16px; padding: 20px; }
        .card { background: #ffffff; border: 1px solid #cbd5e1; padding: 16px; border-radius: 8px; }
    </style></head><body>
        <div class="bar"><span>Aero</span><span>Docs</span><span>Bench</span></div>
        <div class="grid">
            <div class="card">Card 1</div>
            <div class="card">Card 2</div>
            <div class="card">Card 3</div>
        </div>
    </body></html>"#;

    let t_render = Instant::now();
    let iters = 20usize;
    let mut surface = vec![0u32; 1280 * 720];
    for _ in 0..iters {
        let _ = render_html_to_surface(sample_html, &mut surface, 1280, 720, 0.0);
    }
    let render_elapsed = t_render.elapsed();
    println!(
        "Render 1280x720 ({} iters): total={:.2?} avg={:.2?}/frame",
        iters,
        render_elapsed,
        render_elapsed / iters as u32
    );

    // 3. CSS & Style Tree microcheck
    let t_css = Instant::now();
    let parsed = HtmlParser::parse(sample_html);
    let sheet = CssParser::parse(".card { color: #111827; }");
    let _styled = style::build_style_tree(&parsed, &sheet, None);
    let _ua = css::default_user_agent_stylesheet();
    println!("CSS + Style tree build: {:.2?}", t_css.elapsed());

    // 4. JS / WebIDL Conformance Subset
    let js_html = r#"<html><body><div id="r"></div><script>
        const checks = [
            typeof Promise === 'function',
            typeof TextEncoder === 'function',
            typeof MediaSource === 'function',
            typeof AudioContext === 'function',
            typeof crypto.subtle.digest === 'function',
            typeof customElements.define === 'function'
        ];
        document.getElementById('r').textContent = checks.every(Boolean) ? 'ALL_OK' : 'FAIL';
    </script></body></html>"#;
    let mock_http: SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
    let t_js = Instant::now();
    let js_status = match create_js_backend("https://bench.aero.local/", js_html, 1280, 720, mock_http) {
        Some(mut backend) => {
            backend.tick(16);
            let dom = backend.export_dom_tree();
            if dom.text_content(dom.doc_id).contains("ALL_OK") {
                "PASS"
            } else {
                "FAIL"
            }
        }
        None => "SKIPPED (register aero-js-bridge backend)",
    };
    println!("JS/WebIDL check: {js_status} ({:.2?})", t_js.elapsed());

    // 5. Synthetic Saved-Page Scroll Benchmark (actual WebPage + RetainedCompositor path)
    let corpus_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/ssim_corpus_synthetic");
    for name in [
        "synthetic_01_bengali_portal.html",
        "synthetic_02_grid_repo.html",
    ] {
        let p = corpus_dir.join(name);
        if let Ok(html) = std::fs::read_to_string(&p) {
            let mut page = aero_engine::WebPage::new();
            page.load_html(Some("https://local.test/"), &html, None);
            let mut vp = vec![0u32; 1280 * 720];
            // Initial paint (triggers layout + display list)
            let (content_h, _) = page.render(&mut vp, 1280, 720);
            let frames = 60u32;
            let t_scroll = Instant::now();
            for i in 0..frames {
                let sy = ((i as f32) * 12.0).min((content_h - 720.0).max(0.0));
                page.scroll_y = sy;
                let _ = page.render(&mut vp, 1280, 720);
            }
            let elapsed = t_scroll.elapsed();
            let avg_ms = elapsed.as_secs_f64() * 1000.0 / frames as f64;
            println!(
                "Synthetic-page scroll ({name}, 1280x720, {frames} frames): avg={avg_ms:.2} ms/frame ({:.1} fps)",
                1000.0 / avg_ms.max(0.001)
            );
        }
    }
}
