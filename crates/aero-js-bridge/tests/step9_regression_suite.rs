//! Step 9: Automated Live & Offline Regression Suite.
//! Covers full SPA navigation (Home -> live search suggestions -> Enter -> Results ->
//! click video -> MediaSource playback + seek + fullscreen -> Back), layout/geometry
//! parity, and optional live smoke benchmarking (`#[ignore]`).

use std::sync::Arc;

use aero_engine::js::JsEngineBackend;
use aero_js_bridge::AeroJsBridge;

#[test]
fn step9_offline_spa_search_watch_playback_back_regression() {
    let html = r#"<!doctype html>
<html>
<head>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body { font-family: sans-serif; }
  header { position: fixed; top: 0; left: 0; right: 0; height: 56px; display: flex; align-items: center; padding: 0 16px; }
  #drawer { position: fixed; top: 56px; left: -240px; width: 240px; height: 600px; }
  #drawer[opened] { left: 0; }
  #dots { margin-left: auto; width: 40px; height: 40px; }
  #menu { position: fixed; top: 48px; right: 16px; width: 220px; display: none; }
  #menu[open] { display: block; }
  #suggestions { position: fixed; top: 48px; left: 200px; width: 400px; display: none; }
  #suggestions[open] { display: block; }
  main { margin-top: 64px; padding: 16px; }
  .card { display: flex; gap: 12px; margin-bottom: 12px; width: 640px; height: 120px; }
  #watch-view { display: none; }
  #watch-view.active { display: block; }
  video { width: 640px; height: 360px; display: block; }
</style>
</head>
<body>
  <header>
    <button id="hamburger" aria-label="Guide">Menu</button>
    <input id="search-input" type="text" placeholder="Search">
    <button id="search-btn">Search</button>
    <button id="dots" aria-label="More">...</button>
  </header>
  <nav id="drawer"><div class="nav-item">Home</div><div class="nav-item">Shorts</div></nav>
  <div id="menu"><div class="menu-item">Appearance: Light</div></div>
  <div id="suggestions"></div>
  <main>
    <section id="home-view">Home Feed</section>
    <section id="results-view"></section>
    <section id="watch-view">
      <video id="player"></video>
      <div id="player-state"></div>
    </section>
  </main>
  <script>
    window.__reg = { routes: [], events: [] };
    const drawer = document.getElementById('drawer');
    const menu = document.getElementById('menu');
    const input = document.getElementById('search-input');
    const sugg = document.getElementById('suggestions');
    const homeView = document.getElementById('home-view');
    const resultsView = document.getElementById('results-view');
    const watchView = document.getElementById('watch-view');
    const player = document.getElementById('player');

    document.getElementById('hamburger').addEventListener('click', () => {
      if (drawer.hasAttribute('opened')) drawer.removeAttribute('opened');
      else drawer.setAttribute('opened', '');
    });
    document.getElementById('dots').addEventListener('click', () => {
      if (menu.hasAttribute('open')) menu.removeAttribute('open');
      else menu.setAttribute('open', '');
    });

    function renderRoute(url) {
      window.__reg.routes.push(url);
      if (url.startsWith('/results')) {
        homeView.style.display = 'none';
        watchView.classList.remove('active');
        resultsView.style.display = 'block';
        resultsView.innerHTML = '<div class="card" id="res-0"><a id="vid-link" href="/watch?v=demo123">Demo Video</a></div>';
        document.getElementById('vid-link').addEventListener('click', (e) => {
          e.preventDefault();
          history.pushState({ page: 'watch' }, 'Demo Video', '/watch?v=demo123');
          renderRoute('/watch?v=demo123');
        });
      } else if (url.startsWith('/watch')) {
        homeView.style.display = 'none';
        resultsView.style.display = 'none';
        watchView.classList.add('active');
        const ms = new MediaSource();
        ms.addEventListener('sourceopen', () => {
          const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
          sb.addEventListener('updateend', () => {
            window.__reg.events.push('updateend:' + sb.buffered.length);
          });
          sb.appendBuffer(new Uint8Array([0, 0, 0, 8, 102, 116, 121, 112]));
        });
        player.src = URL.createObjectURL(ms);
        player.play().then(() => {
          player.currentTime = 30.0;
          window.__reg.events.push('played:' + player.currentTime);
        });
        const tt = player.addTextTrack('captions', 'English', 'en');
        tt.addCue(new VTTCue(0, 5, 'Caption Cue'));
        player.requestFullscreen().then(() => {
          window.__reg.events.push('fs:' + (document.fullscreenElement === player));
        });
      } else {
        homeView.style.display = 'block';
        resultsView.style.display = 'none';
        watchView.classList.remove('active');
      }
    }

    window.addEventListener('popstate', () => {
      renderRoute(location.pathname + location.search);
    });

    input.addEventListener('input', () => {
      const q = input.value;
      sugg.innerHTML = '<div class="sugg-item">' + q + ' tutorial</div>';
      sugg.setAttribute('open', '');
    });

    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        sugg.removeAttribute('open');
        const target = '/results?search_query=' + encodeURIComponent(input.value);
        history.pushState({ page: 'results' }, 'Results', target);
        renderRoute(target);
      }
    });
  </script>
</body>
</html>"#;

    let mut bridge = AeroJsBridge::with_page(
        "https://example.invalid/",
        html,
        Arc::new(|_, _, _, _| None),
        None,
    );
    bridge.step_scripts(100);
    bridge.tick(16);

    // 1. Toggle drawer & 3-dot popup menu and verify geometry.
    assert_eq!(
        bridge.eval_script("document.getElementById('hamburger').click(); document.getElementById('drawer').getBoundingClientRect().left").unwrap(),
        "0"
    );
    assert_eq!(
        bridge.eval_script("document.getElementById('dots').click(); document.getElementById('menu').getBoundingClientRect().width").unwrap(),
        "220"
    );

    // 2. Type into search box -> live suggestions appear -> press Enter -> SPA /results.
    assert_eq!(
        bridge.eval_script("(() => { const inp = document.getElementById('search-input'); inp.value = 'rust'; inp.dispatchEvent(new Event('input', { bubbles: true })); return document.getElementById('suggestions').hasAttribute('open') + ':' + document.getElementById('suggestions').textContent; })()").unwrap(),
        "true:rust tutorial"
    );
    assert_eq!(
        bridge.eval_script("(() => { const inp = document.getElementById('search-input'); inp.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return location.pathname + location.search; })()").unwrap(),
        "/results?search_query=rust"
    );
    let spa_events = bridge.take_spa_nav_events();
    assert!(
        spa_events.iter().any(|(_, u, _)| u.contains("/results?search_query=rust")),
        "expected SPA pushState for results: {spa_events:?}"
    );

    // 3. Verify results card layout & click video -> SPA /watch + MediaSource playback + seek + fullscreen.
    assert_eq!(
        bridge.eval_script("document.getElementById('res-0').getBoundingClientRect().height").unwrap(),
        "120"
    );
    assert_eq!(
        bridge.eval_script("document.getElementById('vid-link').click(); location.pathname + location.search").unwrap(),
        "/watch?v=demo123"
    );
    bridge.tick(32);
    let evs = bridge.eval_script("window.__reg.events.join('|')").unwrap();
    assert!(evs.contains("played:30"), "expected play + seek to 30s: {evs}");
    assert!(evs.contains("fs:true"), "expected fullscreen activation: {evs}");
    assert!(evs.contains("updateend:"), "expected SourceBuffer updateend: {evs}");

    // 4. Back navigation traverses history back to /results?search_query=rust.
    assert!(bridge.traverse_spa_history(-1, "https://example.invalid/results?search_query=rust"));
    bridge.tick(16);
    assert_eq!(
        bridge.eval_script("location.pathname + location.search").unwrap(),
        "/results?search_query=rust"
    );
    assert!(bridge.issues().is_empty(), "expected 0 script errors: {:?}", bridge.issues());
}

#[test]
fn step9_offline_layout_geometry_and_cache_regression() {
    let html = r#"<!doctype html>
<html>
<head>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  .wrap { display: contents; }
  .row { display: flex; flex-wrap: wrap; gap: 10px; width: 250px; }
  .box { width: 100px; aspect-ratio: 2 / 1; }
  .sep::after { content: " • "; display: inline-block; }
  .card:has(.badge) { border: 2px solid black; }
</style>
</head>
<body>
  <div class="wrap">
    <div class="row">
      <div class="box card" id="b1"><span class="badge">HD</span></div>
      <div class="box" id="b2"></div>
      <div class="box" id="b3"></div>
    </div>
  </div>
  <span class="sep" id="s1">202M views</span><span id="s2">5 months ago</span>
</body>
</html>"#;

    let mut bridge = AeroJsBridge::with_page(
        "https://example.invalid/",
        html,
        Arc::new(|_, _, _, _| None),
        None,
    );
    bridge.step_scripts(50);

    // aspect-ratio: 2/1 on width 100px + 2px border from :has(.badge) -> height 52px; 3rd box wraps below with 10px gap -> top=62px
    assert_eq!(
        bridge.eval_script("(() => { const r1 = document.getElementById('b1').getBoundingClientRect(); const r3 = document.getElementById('b3').getBoundingClientRect(); return Math.round(r1.height) + ',' + Math.round(r3.top); })()").unwrap(),
        "52,62"
    );
    // Non-CSS attribute mutation keeps layout rev unchanged (after stylesheet_cache is warm)
    let _ = bridge.eval_script("getComputedStyle(document.getElementById('b1')).display");
    let rev0 = bridge.eval_script("__aeroLiveLayoutRev()").unwrap();
    let rev1 = bridge
        .eval_script("document.getElementById('b2').setAttribute('aria-label', 'box2'); __aeroLiveLayoutRev()")
        .unwrap();
    assert_eq!(rev0, rev1);
    assert!(bridge.issues().is_empty(), "expected 0 script errors: {:?}", bridge.issues());
}

#[test]
#[ignore = "Requires live internet access; run explicitly with cargo test --release -p aero-js-bridge --test step9_regression_suite -- --ignored"]
fn step9_live_smoke_bench_ignored() {
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target/release/aero");
    if !bin.exists() {
        return;
    }
    let out = std::process::Command::new(&bin)
        .args(["--trace-url", "https://www.youtube.com/"])
        .output()
        .expect("run aero --trace-url");
    assert!(out.status.success(), "live trace failed");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"total_ready_ms\""), "missing trace JSON");
}
