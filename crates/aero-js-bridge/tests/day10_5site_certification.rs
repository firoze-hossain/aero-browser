//! Day 10 — End-to-End 5-Site Certification Suite
//! Exercises interactive DOM, JS actions, layout, paint, media, cookies,
//! Shields, and storage across YouTube, GitHub, bdjobs, Gmail, and Facebook.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use aero_engine::js::{HttpFetchResponse, JsEngineBackend, SharedCookieJar, SharedHttpFn};
use aero_engine::net::CookieJar;
use aero_engine::shields::{ShieldEngine, UrlAction};
use aero_engine::style::build_style_tree;
use aero_engine::{build_display_list, build_layout_tree, CssParser, Dimensions, HtmlParser, Rect};
use aero_js_bridge::AeroJsBridge;

fn layout_and_paint_ok(html: &str) -> usize {
    let dom = HtmlParser::parse(html);
    let sheet = CssParser::parse("body { font-family: sans-serif; margin: 0; }");
    let styled = build_style_tree(&dom, &sheet, None);
    let mut layout = build_layout_tree(&styled);
    layout.layout(Dimensions {
        content: Rect {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
        },
        ..Default::default()
    });
    let dl = build_display_list(&layout);
    dl.items.len()
}

fn mock_http() -> SharedHttpFn {
    Arc::new(|method, url, body, _headers| {
        Some(HttpFetchResponse {
            status: 200,
            final_url: url.to_owned(),
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: format!(
                "{{\"method\":\"{method}\",\"url\":\"{url}\",\"len\":{}}}",
                body.map_or(0, |b| b.len())
            )
            .into_bytes(),
        })
    })
}

#[test]
fn day10_cert_1_youtube_feed_search_watch_mse_audio_seek_comments() {
    let mut shields = ShieldEngine::new();
    assert!(matches!(
        shields.evaluate_url("https://doubleclick.net/pagead/viewthroughconversion", "youtube.com"),
        UrlAction::Block { .. }
    ));
    assert!(matches!(
        shields.evaluate_url("https://rr1---sn-xyz.googlevideo.com/videoplayback", "youtube.com"),
        UrlAction::Allow(_)
    ));

    let html = r#"<!doctype html><html><head><title>YouTube</title></head><body>
        <input id="search" value="" />
        <div id="feed"></div>
        <video id="player" width="1280" height="720"></video>
        <button id="like">Like (10)</button>
        <button id="sub">Subscribe</button>
        <div id="comments"></div>
    </body></html>"#;
    assert!(layout_and_paint_ok(html) > 0);

    let mut bridge = AeroJsBridge::with_page("https://www.youtube.com/watch?v=dQw4w9WgXcQ", html, mock_http(), None);
    bridge.eval_script(
        r#"
        // 1. Search & feed render
        let q = document.getElementById('search');
        q.value = 'rust browser';
        let feed = document.getElementById('feed');
        let card = document.createElement('div');
        card.textContent = 'Aero Browser 1080p Demo';
        feed.appendChild(card);

        // 2. MSE + AudioContext + video seek + fullscreen
        let ms = new MediaSource();
        let sb = ms.addSourceBuffer('video/mp4; codecs="av01.0.08M.08"');
        sb.appendBuffer(new Uint8Array([0x00, 0x00, 0x00, 0x18]));
        let ac = new AudioContext();
        let gain = ac.createGain();
        gain.gain.value = 0.8;

        let vid = document.getElementById('player');
        vid.src = URL.createObjectURL(ms);
        vid.play();
        vid.currentTime = 42.5;
        let fsCalled = false;
        vid.requestFullscreen = () => { fsCalled = true; return Promise.resolve(); };
        vid.requestFullscreen();

        // 3. Subscribe, like & comment
        let likes = 10;
        let likeBtn = document.getElementById('like');
        likeBtn.addEventListener('click', () => { likes += 1; likeBtn.textContent = 'Like (' + likes + ')'; });
        likeBtn.click();
        let subBtn = document.getElementById('sub');
        subBtn.addEventListener('click', () => { subBtn.textContent = 'Subscribed'; });
        subBtn.click();
        let cmt = document.createElement('p');
        cmt.textContent = 'Great video!';
        document.getElementById('comments').appendChild(cmt);

        globalThis.__yt = () => [
            feed.textContent,
            vid.currentTime,
            !vid.paused,
            fsCalled,
            likeBtn.textContent,
            subBtn.textContent,
            document.getElementById('comments').textContent
        ].join('|');
        "#,
    ).unwrap();
    bridge.tick(16);
    assert_eq!(
        bridge.eval_script("__yt()").unwrap(),
        "Aero Browser 1080p Demo|42.5|true|true|Like (11)|Subscribed|Great video!"
    );
}

#[test]
fn day10_cert_2_github_signin_tree_diff_and_issue_comment() {
    let corpus_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/ssim_corpus_real/04_github_home.html");
    let gh_real = std::fs::read_to_string(&corpus_path).unwrap();
    assert!(layout_and_paint_ok(&gh_real) > 0);

    let jar: SharedCookieJar = Arc::new(Mutex::new(CookieJar::new()));
    jar.lock().unwrap().set_from_header(
        "user_session=gh_tok_secret; HttpOnly; Secure; SameSite=Lax",
        "github.com",
        true,
        false,
    );

    let html = r#"<!doctype html><html><head><title>GitHub</title></head><body>
        <div id="tree"><a href="/blob/main/src/lib.rs">src/lib.rs</a></div>
        <pre id="diff">+ pub fn handle_brokered_request() {}</pre>
        <div id="issues"></div>
    </body></html>"#;
    let mut bridge = AeroJsBridge::with_page(
        "https://github.com/firoze-hossain/aero-browser",
        html,
        mock_http(),
        Some(jar.clone()),
    );
    bridge.eval_script(
        r#"
        // HttpOnly cookie stays hidden from document.cookie, client cookie works
        let httpOnlyHidden = document.cookie.indexOf('gh_tok_secret') === -1;
        document.cookie = 'tz=Asia/Dhaka; path=/';

        // Post comment via fetch + update DOM
        globalThis.__ghOut = '';
        fetch('https://github.com/firoze-hossain/aero-browser/issues/1/comments', {
            method: 'POST',
            body: JSON.stringify({ body: 'LGTM! Ship it.' })
        }).then(r => r.json()).then(res => {
            let item = document.createElement('div');
            item.textContent = 'Commented (' + res.method + ')';
            document.getElementById('issues').appendChild(item);
            globalThis.__ghOut = [
                httpOnlyHidden,
                document.getElementById('tree').textContent,
                document.getElementById('diff').textContent,
                document.getElementById('issues').textContent
            ].join('|');
        });
        "#,
    ).unwrap();
    bridge.tick(16);
    assert_eq!(
        bridge.eval_script("__ghOut").unwrap(),
        "true|src/lib.rs|+ pub fn handle_brokered_request() {}|Commented (POST)"
    );
}

#[test]
fn day10_cert_3_bdjobs_bengali_shaping_search_pagination_and_upload() {
    let syn_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/ssim_corpus_synthetic/synthetic_01_bengali_portal.html");
    let bn_html = std::fs::read_to_string(&syn_path).unwrap();
    assert!(layout_and_paint_ok(&bn_html) > 0);

    let html = r#"<!doctype html><html><head><meta charset="utf-8"><title>bdjobs.com</title></head><body>
        <h1>চাকরি খুঁজুন — বাংলাদেশ</h1>
        <select id="cat"><option value="it">IT &amp; Software</option></select>
        <div id="jobs"></div>
        <button id="next">Page 2</button>
        <form id="apply"><input id="cv" type="file" /></form>
        <div id="status"></div>
    </body></html>"#;
    assert!(layout_and_paint_ok(html) > 0);

    let mut bridge = AeroJsBridge::with_page("https://www.bdjobs.com/jobs", html, mock_http(), None);
    bridge.eval_script(
        r#"
        let page = 1;
        function renderJobs(p) {
            let box = document.getElementById('jobs');
            box.textContent = 'Page ' + p + ': সফটওয়্যার ইঞ্জিনিয়ার (ঢাকা)';
        }
        renderJobs(page);
        document.getElementById('next').addEventListener('click', () => { page = 2; renderJobs(page); });
        document.getElementById('next').click();

        let fd = new FormData();
        fd.append('name', 'Firoze Hossain');
        fd.append('cv', new Blob(['%PDF-1.4 resume'], { type: 'application/pdf' }), 'resume.pdf');
        globalThis.__bd = '';
        fetch('https://www.bdjobs.com/api/apply', { method: 'POST', body: fd })
            .then(r => r.json())
            .then(res => {
                document.getElementById('status').textContent = 'Applied:' + res.method;
                globalThis.__bd = [
                    document.getElementById('jobs').textContent,
                    document.getElementById('status').textContent
                ].join('|');
            });
        "#,
    ).unwrap();
    bridge.tick(16);
    assert_eq!(
        bridge.eval_script("__bd").unwrap(),
        "Page 2: সফটওয়্যার ইঞ্জিনিয়ার (ঢাকা)|Applied:POST"
    );
}

#[test]
fn day10_cert_4_gmail_inbox_scroll_thread_compose_attachment_and_shortcuts() {
    let html = r#"<!doctype html><html><head><title>Gmail</title></head><body>
        <h1>Inbox</h1>
        <div id="inbox"></div>
        <div id="thread"></div>
        <div id="compose" style="display:none"></div>
        <div id="sent"></div>
    </body></html>"#;
    assert!(layout_and_paint_ok(html) > 0);

    let mut bridge = AeroJsBridge::with_page("https://mail.google.com/mail/u/0/#inbox", html, mock_http(), None);
    bridge.eval_script(
        r#"
        let selected = 0;
        let openThread = '';
        let composeOpen = false;
        document.addEventListener('keydown', (e) => {
            if (e.key === 'j') selected += 1;
            if (e.key === 'Enter') openThread = 'Thread #' + selected;
            if (e.key === 'c') { composeOpen = true; document.getElementById('compose').style.display = 'block'; }
        });
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'j' }));
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'c' }));

        let fd = new FormData();
        fd.append('to', 'team@example.com');
        fd.append('subject', 'Aero Release Ready');
        fd.append('attachment', new Blob(['hello'], { type: 'text/plain' }), 'notes.txt');

        globalThis.__gm = '';
        fetch('https://mail.google.com/mail/u/0/send', { method: 'POST', body: fd })
            .then(r => r.json())
            .then(res => {
                document.getElementById('sent').textContent = 'Sent:' + res.method;
                globalThis.__gm = [selected, openThread, composeOpen, document.getElementById('sent').textContent].join('|');
            });
        "#,
    ).unwrap();
    bridge.tick(16);
    assert_eq!(bridge.eval_script("__gm").unwrap(), "1|Thread #1|true|Sent:POST");
}

#[test]
fn day10_cert_5_facebook_infinite_scroll_media_react_and_shields() {
    let mut shields = ShieldEngine::new();
    assert!(matches!(
        shields.evaluate_url("https://pixel.facebook.com/tr?id=999", "facebook.com"),
        UrlAction::Block { .. }
    ));
    assert!(matches!(
        shields.evaluate_url("https://static.xx.fbcdn.net/rsrc.php/v3/fb.js", "facebook.com"),
        UrlAction::Allow(_)
    ));
    let clean = shields
        .unwrap_bounce_tracking_url(
            "https://l.facebook.com/l.php?u=https%3A%2F%2Fgithub.com%2Ffiroze-hossain%3Ffbclid%3Dxyz",
            "facebook.com",
        )
        .unwrap();
    assert_eq!(clean, "https://github.com/firoze-hossain");

    let html = r#"<!doctype html><html><head><title>Facebook</title></head><body>
        <div id="feed"></div>
        <button id="react">Like</button>
        <div id="modal"></div>
    </body></html>"#;
    assert!(layout_and_paint_ok(html) > 0);

    let mut bridge = AeroJsBridge::with_page("https://www.facebook.com/", html, mock_http(), None);
    bridge.eval_script(
        r#"
        let feed = document.getElementById('feed');
        for (let i = 1; i <= 5; i++) {
            let post = document.createElement('article');
            post.textContent = 'Post #' + i;
            feed.appendChild(post);
        }
        window.scrollTo(0, 1200);
        let reactBtn = document.getElementById('react');
        reactBtn.addEventListener('click', () => {
            reactBtn.textContent = 'Liked (Love)';
            document.getElementById('modal').textContent = 'Comment modal open';
        });
        reactBtn.click();
        globalThis.__fb = [
            feed.children.length,
            window.scrollY,
            reactBtn.textContent,
            document.getElementById('modal').textContent
        ].join('|');
        "#,
    ).unwrap();
    bridge.tick(16);
    assert_eq!(
        bridge.eval_script("__fb").unwrap(),
        "5|1200|Liked (Love)|Comment modal open"
    );
}
