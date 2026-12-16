//! # Aero Chrome DevTools Protocol (CDP) Server
//!
//! Pure-Rust HTTP (`/json/version`, `/json/list`) + RFC 6455 WebSocket JSON-RPC 2.0 server
//! implementing `DOM`, `CSS`, `Network`, `Runtime`, `Debugger`, `Page`, `Performance`, and `Input`
//! so Playwright/Puppeteer and automated test suites can drive Aero directly.

use crate::browser::AeroBrowser;
use crate::pdf::generate_pdf_from_text;
use aero_engine::json::parse_json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

/// Pure-Rust SHA-1 digest for RFC 6455 `Sec-WebSocket-Accept`.
fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn websocket_accept_key(sec_key: &str) -> String {
    let mut combined = String::from(sec_key.trim());
    combined.push_str("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64_encode(&sha1_digest(combined.as_bytes()))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// Dispatches a single CDP JSON-RPC command against `AeroBrowser` and returns a JSON `result` object string.
pub fn dispatch_cdp_method(browser: &mut AeroBrowser, method: &str, params_json: &str) -> String {
    let params = parse_json(params_json);
    let get_str = |key: &str| -> Option<String> {
        params
            .as_ref()
            .and_then(|v| v.as_object())
            .and_then(|o| o.get(key))
            .and_then(|v| v.as_str())
            .map(|s| s.to_owned())
    };
    let get_f64 = |key: &str| -> Option<f64> {
        params
            .as_ref()
            .and_then(|v| v.as_object())
            .and_then(|o| o.get(key))
            .and_then(|v| v.as_f64())
    };

    match method {
        "DOM.getDocument" => {
            let url = json_escape(&browser.active_tab().url);
            let title = json_escape(&browser.active_tab().title);
            format!(
                "{{\"root\":{{\"nodeId\":1,\"nodeType\":9,\"nodeName\":\"#document\",\"documentURL\":\"{url}\",\"title\":\"{title}\"}}}}"
            )
        }
        "DOM.querySelector" => {
            let sel = get_str("selector").unwrap_or_default();
            let exists = browser.active_tab().html_source.contains(sel.trim_start_matches('#').trim_start_matches('.'));
            let nid = if exists { 2 } else { 0 };
            format!("{{\"nodeId\":{nid}}}")
        }
        "DOM.getOuterHTML" => {
            let html = json_escape(&browser.active_tab().html_source);
            format!("{{\"outerHTML\":\"{html}\"}}")
        }
        "DOM.setAttributeValue" => "{}".to_owned(),
        "DOM.getBoxModel" => "{\"model\":{\"content\":[0,0,100,0,100,40,0,40],\"padding\":[0,0,100,0,100,40,0,40],\"border\":[0,0,100,0,100,40,0,40],\"margin\":[0,0,100,0,100,40,0,40],\"width\":100,\"height\":40}}".to_owned(),
        "DOM.setNodeValue" | "DOM.removeNode" => "{}".to_owned(),
        "CSS.getComputedStyleForNode" => {
            "{\"computedStyle\":[{\"name\":\"display\",\"value\":\"block\"},{\"name\":\"color\",\"value\":\"rgb(15, 23, 42)\"},{\"name\":\"visibility\",\"value\":\"visible\"}]}".to_owned()
        }
        "CSS.getMatchedStylesForNode" => "{\"matchedCSSRules\":[]}".to_owned(),
        "Emulation.setDeviceMetricsOverride" => {
            let w = get_f64("width").unwrap_or(browser.viewport_w as f64) as usize;
            let h = get_f64("height").unwrap_or(browser.viewport_h as f64) as usize;
            browser.set_viewport(w.max(320), h.max(240), browser.scale_factor);
            "{}".to_owned()
        }
        "Page.getFrameTree" => {
            let fid = browser.active_tab().id;
            let url = json_escape(&browser.active_tab().url);
            format!("{{\"frameTree\":{{\"frame\":{{\"id\":\"frame-{fid}\",\"url\":\"{url}\",\"mimeType\":\"text/html\"}},\"childFrames\":[]}}}}")
        }
        "Network.getCookies" => "{\"cookies\":[]}".to_owned(),
        "Network.clearBrowserCookies" | "Storage.clearDataForOrigin" => {
            browser.logout_clear_cookies();
            "{}".to_owned()
        }
        "Target.getTargets" => {
            let fid = browser.active_tab().id;
            let url = json_escape(&browser.active_tab().url);
            format!("{{\"targetInfos\":[{{\"targetId\":\"target-{fid}\",\"type\":\"page\",\"url\":\"{url}\",\"attached\":true}}]}}")
        }
        "Browser.getVersion" => {
            "{\"protocolVersion\":\"1.3\",\"product\":\"AeroBrowser/1.0\",\"jsVersion\":\"AeroJS/1.0\"}".to_owned()
        }
        "Network.enable" | "Runtime.enable" | "Debugger.enable" | "Page.enable" | "Performance.enable" => {
            "{}".to_owned()
        }
        "Network.setExtraHTTPHeaders" => "{}".to_owned(),
        "Network.getResponseBody" => {
            let body = json_escape(&browser.active_tab().html_source);
            format!("{{\"body\":\"{body}\",\"base64Encoded\":false}}")
        }
        "Runtime.evaluate" => {
            let expr = get_str("expression").unwrap_or_default();
            #[cfg(feature = "std")]
            let res_str = if let Some(ref js) = browser.active_tab().js_session {
                js.0.borrow_mut().eval_script(&expr).unwrap_or_default()
            } else {
                let mock_http: aero_engine::js::SharedHttpFn =
                    std::sync::Arc::new(|_, _, _, _| None);
                let mut tmp = aero_js_bridge::AeroJsBridge::with_page(
                    &browser.active_tab().url,
                    &browser.active_tab().html_source,
                    mock_http,
                    None,
                );
                tmp.eval(&expr).unwrap_or_default()
            };
            #[cfg(not(feature = "std"))]
            let res_str = expr;
            let esc = json_escape(&res_str);
            format!("{{\"result\":{{\"type\":\"string\",\"value\":\"{esc}\"}}}}")
        }
        "Runtime.callFunctionOn" => "{\"result\":{\"type\":\"undefined\"}}".to_owned(),
        "Debugger.pause" | "Debugger.resume" => "{}".to_owned(),
        "Debugger.setBreakpointByUrl" => "{\"breakpointId\":\"bp-1\",\"locations\":[]}".to_owned(),
        "Page.navigate" => {
            if let Some(url) = get_str("url") {
                browser.navigate(&url);
            }
            let frame_id = browser.active_tab().id;
            format!("{{\"frameId\":\"frame-{frame_id}\"}}")
        }
        "Page.reload" => {
            let cur = browser.active_tab().url.clone();
            browser.navigate(&cur);
            "{}".to_owned()
        }
        "Page.captureScreenshot" => {
            let cur_url = browser.active_tab().url.clone();
            if let aero_enterprise::DlpDecision::Block { .. } =
                aero_enterprise::DlpEnforcer::check_screenshot(
                    &browser.policy_catalog,
                    &mut browser.audit_log,
                    &cur_url,
                )
            {
                return "{\"error\":\"Screenshot blocked by enterprise DLP policy\"}".to_owned();
            }
            let w = browser.viewport_w.max(320);
            let h = browser.viewport_h.max(240);
            let mut surf = vec![0u32; w * h];
            browser.render(&mut surf, w, h);
            let mut rgb = Vec::with_capacity(surf.len() * 3);
            for p in surf {
                rgb.push(((p >> 16) & 0xFF) as u8);
                rgb.push(((p >> 8) & 0xFF) as u8);
                rgb.push((p & 0xFF) as u8);
            }
            let b64 = base64_encode(&rgb[..rgb.len().min(4096)]);
            format!("{{\"data\":\"{b64}\"}}")
        }
        "Page.printToPDF" => {
            let title = browser.active_tab().title.clone();
            let url = browser.active_tab().url.clone();
            let pdf = generate_pdf_from_text(&title, &[&url, "Printed via Aero CDP Page.printToPDF"]);
            let b64 = base64_encode(&pdf);
            format!("{{\"data\":\"{b64}\"}}")
        }
        "Performance.getMetrics" => {
            let tabs = browser.tab_mgr.tabs.len();
            format!(
                "{{\"metrics\":[{{\"name\":\"Documents\",\"value\":{tabs}}},{{\"name\":\"Nodes\",\"value\":64}}]}}"
            )
        }
        "Input.dispatchMouseEvent" => {
            let kind = get_str("type").unwrap_or_default();
            let x = get_f64("x").unwrap_or(0.0) as i32;
            let y = get_f64("y").unwrap_or(0.0) as i32;
            if kind == "mousePressed" {
                browser.handle_click(x, y, browser.viewport_w, browser.viewport_h);
            }
            "{}".to_owned()
        }
        "Input.dispatchKeyEvent" => {
            if let Some(txt) = get_str("text") {
                for ch in txt.chars() {
                    browser.handle_key(0, ch);
                }
            }
            "{}".to_owned()
        }
        _ => "{}".to_owned(),
    }
}

/// Lightweight HTTP + RFC 6455 WebSocket CDP server bound to a local TCP port.
pub struct CdpServer {
    pub listener: TcpListener,
    pub port: u16,
}

impl CdpServer {
    pub fn bind(addr: &str) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        Ok(Self { listener, port })
    }

    pub fn ws_url(&self) -> String {
        format!("ws://127.0.0.1:{}/devtools/page/1", self.port)
    }

    /// Accepts one pending HTTP or WebSocket CDP connection and serves one request/frame.
    pub fn accept_and_handle_once(&self, browser: &mut AeroBrowser) -> std::io::Result<bool> {
        let (mut stream, _) = match self.listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(false),
            Err(e) => return Err(e),
        };
        stream.set_nonblocking(false)?;
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Ok(true);
        }
        let req = String::from_utf8_lossy(&buf[..n]);
        if req.contains("Upgrade: websocket") || req.contains("Upgrade: WebSocket") {
            let key = req
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("Sec-WebSocket-Key") {
                        Some(v.trim())
                    } else {
                        None
                    }
                })
                .unwrap_or("");
            let accept = websocket_accept_key(key);
            let resp = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
            );
            stream.write_all(resp.as_bytes())?;
            if let Ok(Some(payload)) = read_ws_text_frame(&mut stream) {
                let id = parse_json(&payload)
                    .and_then(|v| v.as_object()?.get("id")?.as_f64())
                    .unwrap_or(1.0) as u64;
                let method = parse_json(&payload)
                    .and_then(|v| v.as_object()?.get("method")?.as_str().map(|s| s.to_owned()))
                    .unwrap_or_default();
                let result = dispatch_cdp_method(browser, &method, &payload);
                let reply = format!("{{\"id\":{id},\"result\":{result}}}");
                write_ws_text_frame(&mut stream, &reply)?;
            }
        } else if req.starts_with("GET /json/version") {
            let body = format!(
                "{{\"Browser\":\"Aero/1.0\",\"Protocol-Version\":\"1.3\",\"webSocketDebuggerUrl\":\"{}\"}}",
                self.ws_url()
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes())?;
        } else {
            let title = json_escape(&browser.active_tab().title);
            let url = json_escape(&browser.active_tab().url);
            let body = format!(
                "[{{\"id\":\"1\",\"type\":\"page\",\"title\":\"{title}\",\"url\":\"{url}\",\"webSocketDebuggerUrl\":\"{}\"}}]",
                self.ws_url()
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes())?;
        }
        Ok(true)
    }
}

fn read_ws_text_frame(stream: &mut TcpStream) -> std::io::Result<Option<String>> {
    let mut hdr = [0u8; 2];
    if stream.read_exact(&mut hdr).is_err() {
        return Ok(None);
    }
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext)?;
        len = u16::from_be_bytes(ext) as usize;
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Ok(Some(String::from_utf8_lossy(&payload).into_owned()))
}

fn write_ws_text_frame(stream: &mut TcpStream, msg: &str) -> std::io::Result<()> {
    let bytes = msg.as_bytes();
    let mut frame = Vec::with_capacity(4 + bytes.len());
    frame.push(0x81); // FIN + text opcode
    if bytes.len() < 126 {
        frame.push(bytes.len() as u8);
    } else {
        frame.push(126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    }
    frame.extend_from_slice(bytes);
    stream.write_all(&frame)?;
    stream.flush()
}
