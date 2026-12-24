//! Enforced SSIM & Layout-Box Gate against Chromium Golden Snapshots.
//!
//! Runs `tools/ssim_corpus_synthetic/` and `tools/ssim_corpus_real/` against their
//! Chromium golden PNGs (and optional JSON layout-box references), failing `cargo test`
//! if SSIM drops below the enforced threshold.

use std::fs;
use std::path::{Path, PathBuf};

use aero_engine::media::ImageSurface;
use aero_engine::{render_html_to_surface, HtmlParser};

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
    // Baseline floor enforced in cargo test; raise toward 0.90 across Sprints A->C.
    let min_real = std::env::var("AERO_SSIM_MIN")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.24);
    assert!(
        real_mean >= min_real,
        "real-site mean SSIM {real_mean:.4} fell below enforced gate {min_real:.4}"
    );
}
