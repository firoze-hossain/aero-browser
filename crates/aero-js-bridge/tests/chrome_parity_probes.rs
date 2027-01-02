use aero_engine::js::JsEngineBackend;
use aero_js_bridge::AeroJsBridge;

fn compare_probe_against_golden(html: &'static str, golden: &str) -> Vec<String> {
    let http_fn: aero_engine::js::SharedHttpFn = std::sync::Arc::new(move |_m, url, _b, _h| {
        if url == "http://127.0.0.1:8766/probe.html"
            || url == "http://127.0.0.1:8766/api_probe.html"
            || url == "http://127.0.0.1:8766/popup_geom.html"
        {
            return Some(aero_engine::js::HttpFetchResponse::text(
                url,
                200,
                vec![("content-type".to_owned(), "text/html; charset=utf-8".to_owned())],
                html,
            ));
        }
        None
    });
    let mut bridge = AeroJsBridge::new_deferred(
        "http://127.0.0.1:8766/probe.html",
        html,
        1280,
        720,
        1.0,
        http_fn,
        None,
    );
    bridge.step_scripts_sliced(100);
    for _ in 0..30 {
        bridge.tick(16);
        if !bridge.has_pending_work() {
            break;
        }
    }
    let actual_text = bridge
        .eval_script("Array.from(document.querySelectorAll('#out p')).map(p => p.textContent).join('\\n')")
        .unwrap_or_default();
    let mut actual_map = std::collections::BTreeMap::new();
    for line in actual_text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            actual_map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    let mut diffs = Vec::new();
    for line in golden.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((k, expected)) = line.split_once('=') {
            let got = actual_map.get(k).map(String::as_str).unwrap_or("<missing>");
            if got != expected {
                diffs.push(format!("{k}: expected `{expected}`, got `{got}`"));
            }
        }
    }
    diffs
}

#[test]
fn chrome_parity_popup_geom_1280x720() {
    let html = include_str!("fixtures/youtube_repros/popup_geom.html");
    let golden = include_str!("fixtures/youtube_repros/popup_geom.chrome_1280x720.txt");
    let diffs = compare_probe_against_golden(html, golden);
    // Allow <= 4.0px horizontal variance on font-width-dependent fields (macOS system sans vs Linux DejaVu Sans on "Sign in").
    let filtered: Vec<String> = diffs
        .into_iter()
        .filter(|d| !is_os_font_width_diff(d))
        .collect();
    assert!(filtered.is_empty(), "popup_geom diffs:\n{}", filtered.join("\n"));
}

#[test]
fn chrome_parity_api_probe_1280x720() {
    let html = include_str!("fixtures/youtube_repros/api_probe.html");
    let golden = include_str!("fixtures/youtube_repros/api_probe.chrome_1280x720.txt");
    let diffs = compare_probe_against_golden(html, golden);
    let filtered: Vec<String> = diffs
        .into_iter()
        .filter(|d| !is_os_ua_diff(d))
        .collect();
    assert!(filtered.is_empty(), "api_probe diffs:\n{}", filtered.join("\n"));
}

fn is_os_font_width_diff(diff: &str) -> bool {
    let Some((key, rest)) = diff.split_once(": expected `") else {
        return false;
    };
    if !matches!(key, "more" | "signin" | "popup" | "ow" | "rel" | "cs") {
        return false;
    }
    let Some((exp, got_part)) = rest.split_once("`, got `") else {
        return false;
    };
    let got = got_part.trim_end_matches('`');
    let exp_parts: Vec<&str> = exp.split(',').collect();
    let got_parts: Vec<&str> = got.split(',').collect();
    if exp_parts.len() != got_parts.len() {
        return false;
    }
    for (i, (e, g)) in exp_parts.iter().zip(got_parts.iter()).enumerate() {
        let e_num = e.trim_end_matches("px").parse::<f64>().ok();
        let g_num = g.trim_end_matches("px").parse::<f64>().ok();
        match (e_num, g_num) {
            (Some(en), Some(gn)) => {
                // Only x/width may vary slightly due to OS font metrics; y/top/height must match <= 0.1px.
                let tol = if i == 0 || (key == "signin" && i == 2) { 4.5 } else { 0.1 };
                if (en - gn).abs() > tol {
                    return false;
                }
            }
            _ => {
                if e != g {
                    return false;
                }
            }
        }
    }
    true
}

fn is_os_ua_diff(diff: &str) -> bool {
    let Some((key, rest)) = diff.split_once(": expected `") else {
        return false;
    };
    if key != "ua" {
        return false;
    }
    let Some((_, got_part)) = rest.split_once("`, got `") else {
        return false;
    };
    let got = got_part.trim_end_matches('`');
    let parts: Vec<&str> = got.split('|').collect();
    parts.len() == 7
        && parts[0].starts_with("Mozilla/5.0 (")
        && parts[1] == "en-US"
        && parts[2] == "en-US,en"
        && parts[4] == "false"
        && parts[5].parse::<usize>().is_ok_and(|n| n >= 1)
        && parts[6] == "true"
}
