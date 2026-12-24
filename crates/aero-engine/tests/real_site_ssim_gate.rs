//! Enforced SSIM & Chromium JSON Layout-Box Gate.
//!
//! Runs `tools/ssim_corpus_synthetic/` and `tools/ssim_corpus_real/` against their
//! Chromium golden PNGs and optional `.layout.json` layout-box references, failing
//! `cargo test` if SSIM or layout-box geometry regresses.

use std::fs;
use std::path::{Path, PathBuf};

use aero_engine::media::ImageSurface;
use aero_engine::{compute_dom_layout_and_styles, render_html_to_surface, HtmlParser};

fn compute_ssim_luma(a: &[u32], b: &[u32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let n = a.len() as f64;
    let luma = |px: u32| -> f64 {
        let r = ((px >> 16) & 0xff) as f64;
        let g = ((px >> 8) & 0xff) as f64;
        let bl = (px & 0xff) as f64;
        0.2126 * r + 0.7152 * g + 0.0722 * bl
    };
    let (mut sum_x, mut sum_y) = (0.0, 0.0);
    for (&pa, &pb) in a.iter().zip(b.iter()) {
        sum_x += luma(pa);
        sum_y += luma(pb);
    }
    let mu_x = sum_x / n;
    let mu_y = sum_y / n;
    let (mut var_x, mut var_y, mut cov) = (0.0, 0.0, 0.0);
    for (&pa, &pb) in a.iter().zip(b.iter()) {
        let dx = luma(pa) - mu_x;
        let dy = luma(pb) - mu_y;
        var_x += dx * dx;
        var_y += dy * dy;
        cov += dx * dy;
    }
    var_x /= n;
    var_y /= n;
    cov /= n;
    let c1 = (0.01 * 255.0_f64).powi(2);
    let c2 = (0.03 * 255.0_f64).powi(2);
    ((2.0 * mu_x * mu_y + c1) * (2.0 * cov + c2))
        / ((mu_x * mu_x + mu_y * mu_y + c1) * (var_x + var_y + c2))
}

#[derive(Debug)]
struct JsonBox {
    id: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn parse_chromium_layout_json(raw: &str) -> Vec<JsonBox> {
    let mut out = Vec::new();
    for obj in raw.split('{').skip(1) {
        let body = obj.split('}').next().unwrap_or("");
        let mut id = None;
        let (mut x, mut y, mut w, mut h) = (None, None, None, None);
        for pair in body.split(',') {
            let Some((k_raw, v_raw)) = pair.split_once(':') else {
                continue;
            };
            let k = k_raw.trim().trim_matches('"');
            let v = v_raw.trim().trim_matches('"');
            match k {
                "id" => id = Some(v.to_owned()),
                "x" | "left" => x = v.parse::<f64>().ok(),
                "y" | "top" => y = v.parse::<f64>().ok(),
                "w" | "width" => w = v.parse::<f64>().ok(),
                "h" | "height" => h = v.parse::<f64>().ok(),
                _ => {}
            }
        }
        if let (Some(id), Some(x), Some(y), Some(w), Some(h)) = (id, x, y, w, h) {
            out.push(JsonBox { id, x, y, w, h });
        }
    }
    out
}

fn verify_layout_json(html: &str, json_str: &str, vp_w: usize, vp_h: usize, tol_px: f64) {
    let expected = parse_chromium_layout_json(json_str);
    assert!(!expected.is_empty(), "expected non-empty layout JSON boxes");
    let dom = HtmlParser::parse(html);
    let (rects, _) = compute_dom_layout_and_styles(&dom, vp_w, vp_h);
    for b in expected {
        let nid = dom
            .get_element_by_id(&b.id)
            .unwrap_or_else(|| panic!("layout-box diff: missing #{}", b.id));
        let (ax, ay, aw, ah) = rects
            .get(&nid)
            .unwrap_or_else(|| panic!("layout-box diff: no computed rect for #{}", b.id))
            .border;
        assert!(
            (ax - b.x).abs() <= tol_px
                && (ay - b.y).abs() <= tol_px
                && (aw - b.w).abs() <= tol_px
                && (ah - b.h).abs() <= tol_px,
            "layout-box mismatch for #{}: aero=({ax:.1},{ay:.1},{aw:.1},{ah:.1}) vs chromium=({:.1},{:.1},{:.1},{:.1})",
            b.id, b.x, b.y, b.w, b.h
        );
    }
}

fn evaluate_corpus(html_dir: &Path, golden_dir: &Path) -> (usize, f64) {
    let mut entries: Vec<PathBuf> = fs::read_dir(html_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("html"))
        .collect();
    entries.sort();

    let mut count = 0usize;
    let mut sum = 0.0_f64;
    for html_path in entries {
        let Some(stem) = html_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let golden_path = golden_dir.join(format!("{stem}.png"));
        let Ok(golden_bytes) = fs::read(&golden_path) else {
            continue;
        };
        let Some(golden) = ImageSurface::decode_auto(&golden_bytes) else {
            continue;
        };
        let Ok(html) = fs::read_to_string(&html_path) else {
            continue;
        };
        let dom = HtmlParser::parse(&html);
        assert!(
            !dom.nodes.is_empty(),
            "parsed DOM for {stem} should not be empty"
        );
        let mut aero_buf = vec![0u32; golden.width * golden.height];
        let _ = render_html_to_surface(&html, &mut aero_buf, golden.width, golden.height, 0.0);
        let ssim = compute_ssim_luma(&aero_buf, &golden.pixels);
        eprintln!("[ssim_gate] {stem:<22} ssim={ssim:.4}");

        let json_path = golden_dir.join(format!("{stem}.layout.json"));
        if let Ok(json_str) = fs::read_to_string(&json_path) {
            verify_layout_json(&html, &json_str, golden.width, golden.height, 2.0);
        }
        sum += ssim;
        count += 1;
    }
    (count, if count > 0 { sum / count as f64 } else { 0.0 })
}

#[test]
fn real_site_ssim_gate() {
    let tools_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tools");

    let (syn_n, syn_mean) = evaluate_corpus(
        &tools_dir.join("ssim_corpus_synthetic"),
        &tools_dir.join("ssim_goldens_synthetic"),
    );
    assert!(syn_n > 0, "expected synthetic SSIM corpus with goldens");
    eprintln!("[ssim_gate] synthetic mean SSIM = {syn_mean:.4} (n={syn_n})");
    assert!(
        syn_mean >= 0.60,
        "synthetic corpus mean SSIM {syn_mean:.4} fell below 0.60 gate"
    );

    let (real_n, real_mean) = evaluate_corpus(
        &tools_dir.join("ssim_corpus_real"),
        &tools_dir.join("ssim_goldens_real"),
    );
    assert!(real_n > 0, "expected real-site SSIM corpus with goldens");
    eprintln!("[ssim_gate] real-site mean SSIM = {real_mean:.4} (n={real_n})");
    let min_real = std::env::var("AERO_SSIM_MIN")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.24);
    assert!(
        real_mean >= min_real,
        "real-site mean SSIM {real_mean:.4} fell below enforced gate {min_real:.4}"
    );
}

#[test]
fn layout_box_json_diff_gate() {
    let html = "<!doctype html><html><body style='margin:8px;font:16px sans-serif'><svg id='s' viewBox='0 0 24 24'></svg><table id='t' width='300' cellspacing='0'><tr><td id='a' width='100'>x</td><td id='b'>y</td></tr></table></body></html>";
    let chromium_json = r#"[
        {"id":"s","x":8,"y":8,"w":300,"h":150},
        {"id":"t","x":8,"y":158,"w":300,"h":26},
        {"id":"a","x":8,"y":158,"w":100,"h":26},
        {"id":"b","x":108,"y":158,"w":200,"h":26}
    ]"#;
    verify_layout_json(html, chromium_json, 1280, 720, 2.0);
}
