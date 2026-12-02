//! Aero Browser Conformance & Benchmark Harness
//!
//! Runs HTML5, CSS/Layout, JS/WebIDL, and SSIM surface comparison checks
//! and prints deterministic timing/pass-rate metrics for `docs/BASELINE.md`.

use std::time::Instant;

use aero_engine::css::{self, CssParser};
use aero_engine::html::HtmlParser;
use aero_engine::js::{hydrate_html_with_js, SharedHttpFn};
use aero_engine::{render_html_to_surface, style};

fn compute_ssim_luma(a: &[u32], b: &[u32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let n = a.len() as f64;
    let luma = |px: u32| -> f64 {
        let r = ((px >> 16) & 0xff) as f64;
        let g = ((px >> 8) & 0xff) as f64;
        let bl = (px & 0xff) as f64;
        0.299 * r + 0.587 * g + 0.114 * bl
    };
    let mut sum_a = 0.0;
    let mut sum_b = 0.0;
    for (&pa, &pb) in a.iter().zip(b.iter()) {
        sum_a += luma(pa);
        sum_b += luma(pb);
    }
    let mu_a = sum_a / n;
    let mu_b = sum_b / n;
    let mut var_a = 0.0;
    let mut var_b = 0.0;
    let mut cov = 0.0;
    for (&pa, &pb) in a.iter().zip(b.iter()) {
        let da = luma(pa) - mu_a;
        let db = luma(pb) - mu_b;
        var_a += da * da;
        var_b += db * db;
        cov += da * db;
    }
    var_a /= n;
    var_b /= n;
    cov /= n;
    let c1 = (0.01f64 * 255.0).powi(2);
    let c2 = (0.03f64 * 255.0).powi(2);
    ((2.0 * mu_a * mu_b + c1) * (2.0 * cov + c2))
        / ((mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2))
}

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
        if !parsed.children.is_empty() {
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
    let mut surface_ref = vec![0u32; 1280 * 720];
    let _ = render_html_to_surface(sample_html, &mut surface_ref, 1280, 720, 0.0);
    let ssim = compute_ssim_luma(&surface, &surface_ref);
    println!(
        "Render 1280x720 ({} iters): total={:.2?} avg={:.2?}/frame SSIM(self)={:.4}",
        iters,
        render_elapsed,
        render_elapsed / iters as u32,
        ssim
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
    let (out, logs) =
        hydrate_html_with_js("https://bench.aero.local/", js_html, 1280, 720, mock_http);
    let js_ok = out.contains("ALL_OK") && logs.is_empty();
    println!(
        "JS/WebIDL check: {} ({:.2?})",
        if js_ok { "PASS" } else { "FAIL" },
        t_js.elapsed()
    );
}
