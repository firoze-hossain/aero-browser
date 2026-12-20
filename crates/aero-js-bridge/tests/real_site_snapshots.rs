//! Real-Site Recorded Snapshot Integration Test (P1)
//!
//! Replaces `day10_5site_certification.rs` with real offline-recorded HTML pages from
//! `tools/ssim_corpus_real/`.
//! Verifies HTML parsing, JS hydration under step-budget protection, layout, and rendering.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use aero_engine::js::SharedHttpFn;
use aero_engine::style::build_style_tree;
use aero_engine::{build_display_list, build_layout_tree, render_dom_to_surface, CssParser, Dimensions, Rect};
use aero_js_bridge::session::hydrate_html_with_js;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/ssim_corpus_real")
}

#[test]
fn real_site_snapshots_parse_hydrate_and_render() {
    let dir = corpus_dir();
    assert!(dir.is_dir(), "Missing recorded corpus dir: {}", dir.display());

    let mut pages: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("html"))
        .collect();
    pages.sort();
    assert!(!pages.is_empty(), "No .html files in {}", dir.display());

    let offline_http: SharedHttpFn = Arc::new(|_method, _url, _body, _headers| None);

    for path in pages {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let html = fs::read_to_string(&path).expect("read recorded html");

        let t0 = Instant::now();
        let dom = hydrate_html_with_js(&format!("https://snapshot.local/{name}"), &html, offline_http.clone());
        let mut surface = vec![0u32; 800 * 600];
        let (_h, dl) = render_dom_to_surface(&dom, &mut surface, 800, 600, 0.0);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let sheet = CssParser::parse("body { margin: 0; }");
        let styled = build_style_tree(&dom, &sheet, None);
        let mut layout = build_layout_tree(&styled);
        layout.layout(Dimensions {
            content: Rect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 },
            ..Default::default()
        });
        let _dl2 = build_display_list(&layout);

        assert!(!dl.items.is_empty(), "{name}: display list should not be empty");
        assert!(
            surface.iter().any(|&px| px != 0),
            "{name}: rendered surface should contain non-zero pixels"
        );
        eprintln!("[real_site_snapshots] {name}: ok in {elapsed_ms:.1} ms ({} dl items)", dl.items.len());
    }
}
