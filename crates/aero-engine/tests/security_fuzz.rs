//! Deterministic security fuzz tests for HTML, CSS, URL, CSP, and layout/render pipelines.

use aero_engine::{
    allows_mixed_content, build_display_list, build_layout_tree, check_cors,
    ContentSecurityPolicy, CssParser, HtmlParser, Origin, ResourceKind, Url,
};

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = (self.next() as usize) % (max_len + 1);
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push((self.next() & 0xff) as u8);
        }
        out
    }
}

#[test]
fn fuzz_html_css_url_csp_no_panics() {
    let mut rng = XorShift64(0xA3F0_9911_DEAD_BEEF);
    let tokens = [
        "<div", "</div>", "<script>", "</script>", "<style>", "</style>", "<svg>", "</svg>",
        "<!--", "-->", "style=\"", "href=\"javascript:alert(1)\"", "&amp;", "&#xdeadbeef;",
        "{", "}", ":", ";", "/*", "*/", "@media", "@layer", "calc(", "var(--x)", "://", "@",
        "..", "?", "#", "\0",
    ];

    let base_url = Url::parse("https://example.com/app.js").unwrap();
    let base_origin = Origin::from_url(&base_url);

    for i in 0..1000 {
        let raw = rng.bytes(192);
        let mut s = String::from_utf8_lossy(&raw).into_owned();
        for _ in 0..4 {
            let tok = tokens[(rng.next() as usize) % tokens.len()];
            s.push_str(tok);
        }

        let dom = HtmlParser::parse(&s);
        let sheet = CssParser::parse(&s);
        if let Some(parsed_url) = Url::parse(&s) {
            let origin = Origin::from_url(&parsed_url);
            let csp = ContentSecurityPolicy::parse(&s);
            let _ = csp.allows(ResourceKind::Script, &parsed_url, &base_origin);
            let _ = allows_mixed_content(&base_origin, &parsed_url, ResourceKind::Script);
            let _ = check_cors(Some(&s), &base_origin, &origin);
        }

        if i % 20 == 0 {
            let styled = aero_engine::style::build_style_tree(&dom, &sheet, None);
            let layout = build_layout_tree(&styled);
            let _ = build_display_list(&layout);
        }
    }
}

#[test]
fn fuzz_deeply_nested_html_and_css_no_stack_overflow() {
    let deep_html = format!(
        "{}hello{}",
        "<div><span>".repeat(300),
        "</span></div>".repeat(300)
    );
    let dom = HtmlParser::parse(&deep_html);
    assert!(dom.nodes.len() > 10);

    let deep_css = format!(
        "{}body{{color:red}}{}",
        "@media all { ".repeat(150),
        " }".repeat(150)
    );
    let _ = CssParser::parse(&deep_css);
}
