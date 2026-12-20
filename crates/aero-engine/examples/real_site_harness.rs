//! Real-Site Offline Snapshot Harness (P1)
//!
//! Loads real recorded HTML pages from `tools/ssim_corpus_real/` and `tools/snapshots/`,
//! measures parse + render timings, and computes SSIM against headless Chromium/Brave golden PNGs.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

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
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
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

fn run_corpus_dir(html_dir: &Path, golden_dir: &Path, filter: Option<&str>) -> (usize, usize, f64) {
    if !html_dir.is_dir() {
        return (0, 0, 0.0);
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(html_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("html"))
        .collect();
    entries.sort();

    let mut total = 0usize;
    let mut with_golden = 0usize;
    let mut ssim_sum = 0.0_f64;

    for html_path in entries {
        let Some(stem) = html_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(f) = filter {
            if !stem.contains(f) {
                continue;
            }
        }
        let Ok(html) = fs::read_to_string(&html_path) else {
            continue;
        };
        total += 1;

        let t0 = Instant::now();
        let dom = HtmlParser::parse(&html);
        let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let dom_nodes = dom.nodes.len();

        let golden_path = golden_dir.join(format!("{stem}.png"));
        let golden_opt = fs::read(&golden_path)
            .ok()
            .and_then(|b| ImageSurface::decode_auto(&b));
        let (w, h) = golden_opt
            .as_ref()
            .map_or((800usize, 600usize), |g| (g.width, g.height));

        let t1 = Instant::now();
        let mut aero_buf = vec![0u32; w * h];
        let _ = render_html_to_surface(&html, &mut aero_buf, w, h, 0.0);
        let render_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let ssim_str = if let Some(golden) = golden_opt {
            with_golden += 1;
            let ssim = compute_ssim_luma(&aero_buf, &golden.pixels);
            ssim_sum += ssim;
            format!("{ssim:.4}")
        } else {
            "no-golden".to_owned()
        };

        println!(
            "{stem:<22} bytes={:<8} nodes={:<6} parse={:>7.1}ms render={:>7.1}ms ssim={}",
            html.len(),
            dom_nodes,
            parse_ms,
            render_ms,
            ssim_str
        );
    }
    (total, with_golden, ssim_sum)
}

fn main() {
    let filter: Option<String> = std::env::args().skip_while(|a| a != "--filter").nth(1);
    let tools_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools");

    println!("=== Aero Real-Site Offline Snapshot Harness (P1) ===");
    let (n1, g1, s1) = run_corpus_dir(
        &tools_dir.join("ssim_corpus_real"),
        &tools_dir.join("ssim_goldens_real"),
        filter.as_deref(),
    );
    let (n2, g2, s2) = run_corpus_dir(
        &tools_dir.join("snapshots"),
        &tools_dir.join("snapshots"),
        filter.as_deref(),
    );
    let total_g = g1 + g2;
    let mean_ssim = if total_g > 0 {
        (s1 + s2) / total_g as f64
    } else {
        0.0
    };
    println!(
        "Checked {} real-site pages ({} with Chromium golden PNGs, mean SSIM = {:.4}).",
        n1 + n2,
        total_g,
        mean_ssim
    );
}
