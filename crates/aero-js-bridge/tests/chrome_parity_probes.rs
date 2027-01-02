use aero_engine::js::JsEngineBackend;
use aero_js_bridge::AeroJsBridge;

fn compare_probe_against_golden(html: &str, golden: &str) -> Vec<String> {
    let http_fn: aero_engine::js::SharedHttpFn = std::sync::Arc::new(|_m, url, _b, _h| {
        if url == "http://127.0.0.1:8766/api_probe.html"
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
#[ignore = "Step 2 Chrome-parity gate (enable once Step 2 geometry/CSSOM/API fixes land)"]
fn chrome_parity_popup_geom_1280x720() {
    let html = include_str!("fixtures/youtube_repros/popup_geom.html");
    let golden = include_str!("fixtures/youtube_repros/popup_geom.chrome_1280x720.txt");
    let diffs = compare_probe_against_golden(html, golden);
    assert!(diffs.is_empty(), "popup_geom diffs:\n{}", diffs.join("\n"));
}

#[test]
#[ignore = "Step 2 Chrome-parity gate (enable once Step 2 geometry/CSSOM/API fixes land)"]
fn chrome_parity_api_probe_1280x720() {
    let html = include_str!("fixtures/youtube_repros/api_probe.html");
    let golden = include_str!("fixtures/youtube_repros/api_probe.chrome_1280x720.txt");
    let diffs = compare_probe_against_golden(html, golden);
    assert!(diffs.is_empty(), "api_probe diffs:\n{}", diffs.join("\n"));
}
