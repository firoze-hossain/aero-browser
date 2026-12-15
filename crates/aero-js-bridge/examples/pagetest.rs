use aero_engine::js::{HttpFetchResponse, JsEngineBackend};
use std::sync::Arc;
fn main() {
    let url = std::env::args().nth(1).unwrap();
    let html = String::from_utf8(std::process::Command::new("curl").args(["-s", &url]).output().unwrap().stdout).unwrap();
    let base = url.clone();
    let http: aero_engine::js::SharedHttpFn = Arc::new(move |method, u, _body, _h| {
        if method != "GET" { return None; }
        let full = if u.starts_with("http") { u.to_string() } else { format!("{}/{}", base.rsplit_once('/').unwrap().0, u) };
        let o = std::process::Command::new("curl").args(["-s", "-L", &full]).output().ok()?;
        eprintln!("[http] {} -> {} bytes", full, o.stdout.len());
        Some(HttpFetchResponse::bytes(full, 200, vec![], o.stdout))
    });
    let t = std::time::Instant::now();
    let mut s = aero_js_bridge::AeroJsBridge::new_deferred(&url, &html, 1280, 720, 1.0, http, None);
    let mut n = 0;
    loop { let ran = JsEngineBackend::step_scripts(&mut s, 32); s.tick(16); n += 1; if (!ran && n > 20) || n > 400 { break; } }
    println!("loop iterations {} elapsed {:?}", n, t.elapsed());
    for l in s.console_output().iter().take(8) { println!("console: {}", l); }
    for i in s.issues().iter().take(8) { println!("issue: {:?}", i); }
    let d = s.export_dom_tree();
    let txt = d.text_content(d.doc_id);
    println!("TEXT: {}", txt.split_whitespace().collect::<Vec<_>>().join(" "));
}
