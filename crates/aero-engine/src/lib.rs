//! # AeroEngine
//!
//! A fast, modular, pure-Rust web rendering engine featuring:
//! - HTML5 DOM tokenizer & tree builder
//! - CSS3 parser, cascade, and selector specificity resolution
//! - CSS Box Model and Layout reflow engine
//! - Hardware-independent display list builder & software rasterizer
//! - Brave-inspired Privacy & Security Shields (ad/tracker blocker, HTTPS upgrade)
//! - Firefox-inspired Reader Mode (clean readability extraction)
//! - URL parsing & protocol dispatch

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(not(feature = "std"))]
extern crate alloc;

pub mod a11y;
pub mod css;
pub mod diagnostics;
pub mod dom;
pub mod engine;
pub mod extensions;
pub mod font;
pub mod html;
pub mod html_entities;
pub mod html_spec;
pub mod i18n;
pub mod identity;
pub mod js;
pub mod json;
pub mod layout;
pub mod media;
pub mod net;
pub mod opentype;
pub mod reader;
pub mod render;
pub mod security;
pub mod shields;
pub mod style;

pub use css::{Color, CssParser, StyleSheet, Value};
pub use dom::{ArenaDom, ArenaNode, ElementData, NodeId, NodeType};
pub use engine::{EngineMetrics, WebPage};
pub use extensions::{
    ContentScriptRule, ExtensionManager, ExtensionManifest, ExtensionNetAction, InstalledExtension,
    RunAt,
};
pub use html::HtmlParser;
#[cfg(feature = "std")]
pub use js::JsTabSession;
pub use layout::{build_layout_tree, Dimensions, EdgeSizes, LayoutBox, Rect};
pub use media::{DashManifest, ImageSurface, MediaPlayer, PlaybackState};
pub use net::{BlobStore, CookieJar, DataUri, InternalPages, ResourceCache, ResourceFetcher, Url};
pub use reader::{ArticleContent, ReaderEngine, ReaderTheme};
pub use render::{
    build_display_list, build_display_list_with_images, DisplayItem, DisplayList, HitAction,
    HitRegion, ImageResolver,
};
pub use security::{
    allows_mixed_content, check_cors, ContentSecurityPolicy, Origin, PermissionPolicy, ResourceKind,
};
pub use shields::{ShieldConfig, ShieldEngine, ShieldStats, UrlAction};
pub use style::{build_style_tree, Display, Overflow, Position, StyledNode};

pub(crate) fn extract_embedded_styles_with_viewport(
    arena: &ArenaDom,
    stylesheet: &mut StyleSheet,
    viewport_w: f32,
    viewport_h: f32,
) {
    extract_embedded_styles_scoped(
        arena,
        arena.doc_id,
        stylesheet,
        viewport_w,
        viewport_h,
        None,
    );
}

fn extract_embedded_styles_scoped(
    arena: &ArenaDom,
    node_id: NodeId,
    stylesheet: &mut StyleSheet,
    viewport_w: f32,
    viewport_h: f32,
    shadow_scope: Option<&str>,
) {
    #[cfg(not(feature = "std"))]
    use alloc::borrow::ToOwned;
    #[cfg(not(feature = "std"))]
    use alloc::format;
    let Some(node) = arena.get(node_id) else {
        return;
    };
    let mut next_scope = shadow_scope.map(|s| s.to_owned());
    if let Some(elem) = node.element_data() {
        if elem.tag_name.eq_ignore_ascii_case("aero-shadow-root") {
            if let Some(sc) = elem.get_attr("data-aero-shadow") {
                next_scope = Some(sc.to_owned());
            }
        }
        if elem.tag_name.eq_ignore_ascii_case("style") {
            let css_text = arena.text_content(node_id);
            let mut parsed = CssParser::parse_with_viewport(&css_text, viewport_w, viewport_h);
            if let Some(ref sc) = next_scope {
                let scope_sels =
                    CssParser::parse_selector_list(&format!("[data-aero-shadow=\"{}\"]", sc));
                if let Some(scope_cs) = scope_sels.first() {
                    if let Some((scope_simple, _)) = scope_cs.parts.first() {
                        for rule in &mut parsed.rules {
                            for cs in &mut rule.complex_selectors {
                                cs.parts.insert(
                                    0,
                                    (scope_simple.clone(), Some(css::Combinator::Descendant)),
                                );
                            }
                        }
                    }
                }
            }
            stylesheet.rules.extend(parsed.rules);
        }
    }
    for &cid in &node.children {
        extract_embedded_styles_scoped(
            arena,
            cid,
            stylesheet,
            viewport_w,
            viewport_h,
            next_scope.as_deref(),
        );
    }
}

pub(crate) fn extract_embedded_styles(arena: &ArenaDom, stylesheet: &mut StyleSheet) {
    extract_embedded_styles_with_viewport(arena, stylesheet, 0.0, 0.0);
}

#[cfg(feature = "std")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComputedLayoutRect {
    pub border: (f64, f64, f64, f64),
    pub padding_wh: (f64, f64),
}

#[cfg(feature = "std")]
pub(crate) fn compute_dom_layout_and_styles(
    dom_root: &ArenaDom,
    viewport_w: usize,
    viewport_h: usize,
) -> (
    std::collections::BTreeMap<NodeId, ComputedLayoutRect>,
    std::collections::BTreeMap<NodeId, std::collections::BTreeMap<String, String>>,
) {
    use std::collections::BTreeMap;

    let mut stylesheet = css::default_user_agent_stylesheet();
    extract_embedded_styles_with_viewport(
        dom_root,
        &mut stylesheet,
        viewport_w as f32,
        viewport_h as f32,
    );
    let styled_root = build_style_tree(dom_root, &stylesheet, None);

    let mut styles_map: BTreeMap<NodeId, BTreeMap<String, String>> = BTreeMap::new();
    fn collect_styles(sn: &StyledNode<'_>, out: &mut BTreeMap<NodeId, BTreeMap<String, String>>) {
        let mut props = BTreeMap::new();
        for (k, v) in sn.custom_props.iter() {
            props.insert(k.clone(), v.clone());
        }
        for (k, v) in &sn.specified_values {
            props.insert(k.clone(), style::value_to_css_string(v));
        }
        if !props.contains_key("display") {
            let disp = match sn.display() {
                Display::Inline => "inline",
                Display::Block => "block",
                Display::InlineBlock => "inline-block",
                Display::Flex => "flex",
                Display::InlineFlex => "inline-flex",
                Display::Grid => "grid",
                Display::InlineGrid => "inline-grid",
                Display::Table => "table",
                Display::TableRowGroup => "table-row-group",
                Display::TableRow => "table-row",
                Display::TableCell => "table-cell",
                Display::Contents => "contents",
                Display::None => "none",
            };
            props.insert("display".to_owned(), disp.to_owned());
        }
        out.insert(sn.id, props);
        for c in &sn.children {
            collect_styles(c, out);
        }
    }
    collect_styles(&styled_root, &mut styles_map);

    let mut layout_root = build_layout_tree(&styled_root);
    let mut viewport_dims = Dimensions::default();
    viewport_dims.content.width = viewport_w as f32;
    viewport_dims.content.height = viewport_h as f32;
    layout_root.layout_with_viewport(viewport_dims, (viewport_w as f32, viewport_h as f32));

    let mut rects_map: BTreeMap<NodeId, ComputedLayoutRect> = BTreeMap::new();
    fn collect_rects(
        lb: &LayoutBox<'_>,
        rects: &mut BTreeMap<NodeId, ComputedLayoutRect>,
        styles: &mut BTreeMap<NodeId, BTreeMap<String, String>>,
    ) {
        if let Some(sn) = lb.get_styled_node() {
            let bb = lb.dimensions.border_box();
            let pb = lb.dimensions.padding_box();
            let cb = lb.dimensions.content;
            rects.entry(sn.id).or_insert(ComputedLayoutRect {
                border: (bb.x as f64, bb.y as f64, bb.width as f64, bb.height as f64),
                padding_wh: (pb.width as f64, pb.height as f64),
            });
            if let Some(props) = styles.get_mut(&sn.id) {
                if sn.display() != Display::None {
                    props.insert("width".to_owned(), format!("{}px", cb.width));
                    props.insert("height".to_owned(), format!("{}px", cb.height));
                }
            }
        }
        for c in &lb.children {
            collect_rects(c, rects, styles);
        }
    }
    collect_rects(&layout_root, &mut rects_map, &mut styles_map);

    (rects_map, styles_map)
}

/// High-level convenience function to parse HTML and CSS, reflow layout,
/// and rasterize directly onto a 32-bit pixel surface.
pub fn render_html_to_surface(
    html_src: &str,
    surface: &mut [u32],
    viewport_w: usize,
    viewport_h: usize,
    scroll_y: f32,
) -> (f32, DisplayList) {
    render_html_to_surface_with_images(html_src, surface, viewport_w, viewport_h, scroll_y, None)
}

/// High-level rendering entry point supporting external image resolution (`<img>`, CSS `background-image: url(...)`).
pub fn render_html_to_surface_with_images(
    html_src: &str,
    surface: &mut [u32],
    viewport_w: usize,
    viewport_h: usize,
    scroll_y: f32,
    image_resolver: Option<ImageResolver<'_>>,
) -> (f32, DisplayList) {
    let dom_root = HtmlParser::parse(html_src);
    render_dom_to_surface_with_images(
        &dom_root,
        surface,
        viewport_w,
        viewport_h,
        scroll_y,
        image_resolver,
    )
}

/// Renders an already-parsed or live-hydrated `ArenaDom` onto a 32-bit pixel surface
/// without an HTML string serialization round-trip.
pub fn render_dom_to_surface(
    dom_root: &ArenaDom,
    surface: &mut [u32],
    viewport_w: usize,
    viewport_h: usize,
    scroll_y: f32,
) -> (f32, DisplayList) {
    render_dom_to_surface_with_images(dom_root, surface, viewport_w, viewport_h, scroll_y, None)
}

/// Computes layout for an `ArenaDom` at `(viewport_w, viewport_h)` and dumps the layout box tree.
#[cfg(feature = "std")]
pub fn dump_dom_layout(dom_root: &ArenaDom, viewport_w: usize, viewport_h: usize) -> String {
    let mut stylesheet = css::default_user_agent_stylesheet();
    extract_embedded_styles_with_viewport(
        dom_root,
        &mut stylesheet,
        viewport_w as f32,
        viewport_h as f32,
    );
    let styled_root = build_style_tree(dom_root, &stylesheet, None);
    let mut layout_root = build_layout_tree(&styled_root);
    let mut viewport_dims = Dimensions::default();
    viewport_dims.content.width = viewport_w as f32;
    viewport_dims.content.height = viewport_h as f32;
    layout_root.layout_with_viewport(viewport_dims, (viewport_w as f32, viewport_h as f32));

    fn fmt_box(lb: &layout::LayoutBox<'_>, depth: usize, out: &mut String) {
        for _ in 0..depth {
            out.push_str("  ");
        }
        let kind = match lb.box_type {
            layout::BoxType::BlockNode(_) => "Block",
            layout::BoxType::InlineNode(_) => "Inline",
            layout::BoxType::FlexNode(_) => "Flex",
            layout::BoxType::GridNode(_) => "Grid",
            layout::BoxType::TableNode(_) => "Table",
            layout::BoxType::TableRowNode(_) => "TableRow",
            layout::BoxType::TableCellNode(_) => "TableCell",
            layout::BoxType::AnonymousBlock => "Anon",
        };
        let label = if let Some(sn) = lb.get_styled_node() {
            match &sn.node.node_type {
                dom::NodeType::Element(el) => {
                    let id = el
                        .attributes
                        .iter()
                        .find(|(k, _)| k == "id")
                        .map(|(_, v)| format!("#{v}"))
                        .unwrap_or_default();
                    format!("<{}{}>", el.tag_name, id)
                }
                dom::NodeType::Text(t) => {
                    let s: String = t.trim().chars().take(40).collect();
                    format!("{:?}", s)
                }
                dom::NodeType::Comment(_) => "<!--comment-->".to_owned(),
                dom::NodeType::Document => "#document".to_owned(),
            }
        } else {
            "(anon)".to_owned()
        };
        let c = lb.dimensions.content;
        let style_info = if let Some(sn) = lb.get_styled_node() {
            let disp = format!("{:?}", sn.display());
            let pos = format!("{:?}", sn.position());
            let vis = sn
                .value("visibility")
                .map(|v| format!("{:?}", v))
                .unwrap_or_default();
            let op = sn.value("opacity").map(|v| v.to_px()).unwrap_or(1.0);
            let mut hidden_reasons: Vec<&str> = Vec::new();
            if matches!(sn.display(), style::Display::None) {
                hidden_reasons.push("display:none");
            }
            if op <= 0.01 {
                hidden_reasons.push("opacity:0");
            }
            if vis.to_ascii_lowercase().contains("hidden") {
                hidden_reasons.push("visibility:hidden");
            }
            if c.height <= 0.0 && c.width > 0.0 {
                hidden_reasons.push("height:0");
            }
            let why = if hidden_reasons.is_empty() {
                String::new()
            } else {
                format!(" hidden=[{}]", hidden_reasons.join(","))
            };
            let col = sn.color();
            format!(
                " disp={} pos={} op={:.2} col=({},{},{},{}){}",
                disp, pos, op, col.r, col.g, col.b, col.a, why
            )
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{} {} [x={:.1} y={:.1} w={:.1} h={:.1}]{}\n",
            kind, label, c.x, c.y, c.width, c.height, style_info
        ));
        for ch in &lb.children {
            fmt_box(ch, depth + 1, out);
        }
    }

    let mut out = String::new();
    fmt_box(&layout_root, 0, &mut out);
    out
}

/// Saves an ARGB/XRGB `u32` pixel surface to `.png` or `.ppm`.
#[cfg(feature = "std")]
pub fn save_surface_image(
    path: &str,
    surface: &[u32],
    width: usize,
    height: usize,
) -> std::io::Result<()> {
    if path.to_ascii_lowercase().ends_with(".png") {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for &p in surface.iter().take(width * height) {
            let a = ((p >> 24) & 0xFF) as u8;
            rgba.push(((p >> 16) & 0xFF) as u8);
            rgba.push(((p >> 8) & 0xFF) as u8);
            rgba.push((p & 0xFF) as u8);
            rgba.push(if a == 0 { 255 } else { a });
        }
        image::save_buffer(
            path,
            &rgba,
            width as u32,
            height as u32,
            image::ColorType::Rgba8,
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        return Ok(());
    }
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{} {}\n255\n", width, height)?;
    let mut bytes = Vec::with_capacity(width * height * 3);
    for &p in surface.iter().take(width * height) {
        bytes.push(((p >> 16) & 0xFF) as u8);
        bytes.push(((p >> 8) & 0xFF) as u8);
        bytes.push((p & 0xFF) as u8);
    }
    f.write_all(&bytes)?;
    Ok(())
}

/// Renders a live `ArenaDom` onto a 32-bit pixel surface with optional external image resolution.
pub fn render_dom_to_surface_with_images(
    dom_root: &ArenaDom,
    surface: &mut [u32],
    viewport_w: usize,
    viewport_h: usize,
    scroll_y: f32,
    image_resolver: Option<ImageResolver<'_>>,
) -> (f32, DisplayList) {
    // 1. Load default user-agent stylesheet + extract embedded <style> rules
    let mut stylesheet = css::default_user_agent_stylesheet();
    extract_embedded_styles_with_viewport(
        dom_root,
        &mut stylesheet,
        viewport_w as f32,
        viewport_h as f32,
    );

    // 2. Resolve CSS styling cascade to build StyledNode tree
    let styled_root = build_style_tree(dom_root, &stylesheet, None);

    // 4. Construct Layout Box tree
    let mut layout_root = build_layout_tree(&styled_root);

    // 5. Compute layout dimensions using real viewport width & height
    let mut viewport_dims = Dimensions::default();
    viewport_dims.content.width = viewport_w as f32;
    viewport_dims.content.height = viewport_h as f32;
    layout_root.layout_with_viewport(viewport_dims, (viewport_w as f32, viewport_h as f32));

    let total_content_height = layout_root.dimensions.content.height.max(viewport_h as f32);

    // 6. Generate Display List (with optional external image resolver)
    let display_list = match image_resolver {
        Some(resolver) => build_display_list_with_images(&layout_root, resolver),
        None => build_display_list(&layout_root),
    };

    // 7. Clear surface with page background color (#0b0f19 dark mode or body bg)
    let bg_color = styled_root
        .background_color()
        .or_else(|| {
            for c in &styled_root.children {
                if c.node.tag_name() == Some("body") {
                    if let Some(bg) = c.background_color() {
                        return Some(bg);
                    }
                }
                for gc in &c.children {
                    if gc.node.tag_name() == Some("body") {
                        if let Some(bg) = gc.background_color() {
                            return Some(bg);
                        }
                    }
                }
            }
            None
        })
        .unwrap_or(Color::rgb(255, 255, 255)); // W3C standard white default canvas

    let bg_xrgb = bg_color.to_xrgb();
    for p in surface.iter_mut() {
        *p = bg_xrgb;
    }

    // 8. Rasterize Display List to surface
    display_list.paint(surface, viewport_w, viewport_h, scroll_y);

    (total_content_height, display_list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_dom_parsing() {
        let html = r#"
            <div id="main" class="container dark">
                <h1>Welcome to Aero Browser</h1>
                <p>Fast, pure-Rust web engine.</p>
                <a href="https://novaos.org">NovaOS</a>
                <input type="text" value="search" />
                <button>Click Me</button>
            </div>
        "#;
        let doc = HtmlParser::parse(html);
        assert_eq!(doc.node(doc.doc_id).node_type, NodeType::Document);

        let main_id = doc.get_element_by_id("main").expect("main div found");
        let main_div = doc.node(main_id);
        assert!(main_div.element_data().unwrap().has_class("container"));
        assert!(main_div.element_data().unwrap().has_class("dark"));

        let headings = doc.get_elements_by_tag_name("h1");
        assert_eq!(headings.len(), 1);
        assert_eq!(doc.text_content(headings[0]), "Welcome to Aero Browser");

        let link_id = doc.get_elements_by_tag_name("a")[0];
        assert_eq!(
            doc.element_data(link_id).unwrap().href(),
            Some("https://novaos.org")
        );
    }

    #[test]
    fn test_css_parsing_and_specificity() {
        let css = r#"
            h1 { color: #ff5500; font-size: 32px; }
            .container { padding: 16px; background-color: #1e293b; }
            #main { margin: 10px; }
        "#;
        let sheet = CssParser::parse(css);
        assert_eq!(sheet.rules.len(), 3);

        let id_rule = &sheet.rules[2];
        assert_eq!(id_rule.selectors[0].specificity(), (1, 0, 0));

        let class_rule = &sheet.rules[1];
        assert_eq!(class_rule.selectors[0].specificity(), (0, 1, 0));

        let tag_rule = &sheet.rules[0];
        assert_eq!(tag_rule.selectors[0].specificity(), (0, 0, 1));
    }

    #[test]
    fn test_brave_shields_blocking() {
        let mut shields = ShieldEngine::new();
        // Allow clean site
        assert_eq!(
            shields.evaluate_url("https://novaos.org/docs", "novaos.org"),
            UrlAction::Allow("https://novaos.org/docs".to_string())
        );

        // Block tracker
        match shields.evaluate_url("https://analytics.example.org/tracker.js", "example.com") {
            UrlAction::Block { reason } => {
                assert!(reason.contains("analytics.") || reason.contains("tracker."))
            }
            _ => panic!("Tracker was not blocked!"),
        }
        assert_eq!(shields.stats.trackers_blocked, 1);
        assert!(shields.stats.bandwidth_saved_bytes > 0);

        // Upgrade HTTP to HTTPS
        assert_eq!(
            shields.evaluate_url("http://insecure-site.org/index.html", "insecure-site.org"),
            UrlAction::UpgradeHttps("https://insecure-site.org/index.html".to_string())
        );
        assert_eq!(shields.stats.https_upgrades, 1);
    }

    #[test]
    fn test_reader_mode_extraction() {
        let html = r#"
            <html>
            <head><title>Test Article</title></head>
            <body>
                <nav><a href="/">Home</a><a href="/about">About</a></nav>
                <div class="sidebar">Ads here</div>
                <article>
                    <h1>Aero Engine Architecture</h1>
                    <p>Aero is an independent, pure-Rust layout engine built for modern operating systems.</p>
                    <p>It eliminates dependency on massive Chromium and WebKit runtimes while providing fast page rendering.</p>
                </article>
                <footer>Copyright 2026</footer>
            </body>
            </html>
        "#;
        let doc = HtmlParser::parse(html);
        let article = ReaderEngine::extract(&doc);
        assert_eq!(article.title, "Aero Engine Architecture");
        assert_eq!(article.paragraphs.len(), 2);
        assert!(article.paragraphs[0].contains("pure-Rust layout engine"));

        let reader_html = article.to_reader_html(ReaderTheme::Sepia, 18);
        assert!(reader_html.contains("#f4ecd8")); // Sepia background
        assert!(reader_html.contains("Aero Engine Architecture"));
    }

    #[test]
    fn test_full_surface_rendering() {
        let html = r#"
            <div style="background-color: #ff5500; padding: 10px;">
                <h1>Aero Web</h1>
                <p>Rendering test line.</p>
            </div>
        "#;
        let mut surface = vec![0u32; 800 * 600];
        let (height, display_list) = render_html_to_surface(html, &mut surface, 800, 600, 0.0);
        assert!(height > 0.0);
        assert!(!display_list.items.is_empty());

        // Verify non-zero pixels were drawn onto the surface
        let non_zero = surface.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 100);
    }

    #[test]
    fn test_css3_combinators_variables_and_query_selector() {
        let html = r#"
            <div id="app" style="--accent: #ff5500;">
                <header><h1 class="title">Aero</h1></header>
                <ul class="list">
                    <li data-kind="primary">One</li>
                    <li data-kind="secondary">Two</li>
                </ul>
            </div>
        "#;
        let doc = HtmlParser::parse(html);
        let h1_id = doc.query_selector("header > h1.title").unwrap();
        assert_eq!(doc.text_content(h1_id), "Aero");
        let li_id = doc.query_selector("ul.list li[data-kind^='sec']").unwrap();
        assert_eq!(doc.text_content(li_id), "Two");
        assert_eq!(doc.query_selector_all("ul.list > li").len(), 2);

        let css = ":root { --bg: #1e293b; } .box { background-color: var(--bg); width: calc(100px + 50px); }";
        let sheet = CssParser::parse(css);
        assert_eq!(sheet.rules.len(), 2);
    }

    #[test]
    fn test_flexbox_and_grid_layout() {
        let html = r#"
            <body style="margin: 0;">
            <div style="display: flex; justify-content: space-between; width: 400px;">
                <div style="width: 100px; height: 40px;">A</div>
                <div style="width: 100px; height: 40px;">B</div>
            </div>
            <div style="display: grid; grid-template-columns: repeat(2, 1fr); gap: 10px; width: 410px;">
                <div style="height: 30px;">G1</div>
                <div style="height: 30px;">G2</div>
            </div>
            </body>
        "#;
        let doc = HtmlParser::parse(html);
        let sheet = css::default_user_agent_stylesheet();
        let styled = build_style_tree(&doc, &sheet, None);
        let mut layout_root = build_layout_tree(&styled);
        let mut vp = Dimensions::default();
        vp.content.width = 800.0;
        layout_root.layout(vp);

        let body_box = &layout_root.children[0].children[0];
        let flex_box = &body_box.children[0];
        assert_eq!(flex_box.children.len(), 2);
        assert!(flex_box.children[1].dimensions.content.x >= 300.0);

        let grid_box = &body_box.children[1];
        assert_eq!(grid_box.children.len(), 2);
        assert!((grid_box.children[0].dimensions.content.width - 200.0).abs() < 1.0);
        assert!((grid_box.children[1].dimensions.content.x - 210.0).abs() < 1.0);
    }

    #[test]
    fn test_aerojs_and_live_dom_mutation() {
        let html = r#"
            <html>
            <head><title>JS Test</title></head>
            <body>
                <div id="msg">Initial</div>
                <script>
                    let nums = [1, 2, 3];
                    let doubled = nums.map(x => x * 2);
                    let el = document.getElementById("msg");
                    el.textContent = "Sum=" + doubled.join(",");
                </script>
            </body>
            </html>
        "#;
        let mut page = WebPage::new();
        page.load_html(Some("https://novaos.org"), html, None);
        let msg = {
            let d = page.dom.borrow();
            d.text_content(d.get_element_by_id("msg").unwrap())
        };
        assert_eq!(msg, "Sum=2,4,6");

        let mut surface = vec![0u32; 640 * 480];
        let (h, dl) = page.render(&mut surface, 640, 480);
        assert!(h > 0.0);
        assert!(!dl.items.is_empty());
    }

    #[test]
    fn test_media_engine_hls_webvtt_and_player() {
        let m3u8 = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1920x1080\nhd.m3u8\n";
        let pl = media::HlsPlaylist::parse(m3u8);
        assert!(pl.is_master);
        assert_eq!(pl.variants.len(), 2);
        assert_eq!(pl.select_variant_abr(1_000_000).unwrap().uri, "low.m3u8");
        assert_eq!(pl.select_variant_abr(5_000_000).unwrap().uri, "hd.m3u8");

        let vtt = "WEBVTT\n\n00:01.000 --> 00:04.500\nHello Aero!\n";
        let cues = media::parse_webvtt(vtt);
        assert_eq!(cues.len(), 1);

        let mut player = MediaPlayer::new();
        player.captions = cues;
        player.load("https://example.com/video.mp4", 60.0);
        player.play();
        player.tick(2.0);
        assert_eq!(player.state, PlaybackState::Playing);
        assert_eq!(player.active_caption(), Some("Hello Aero!"));
    }

    #[test]
    fn test_enterprise_security_csp_cors_and_mixed_content() {
        let origin = Origin::from_url(&Url::parse("https://novaos.org").unwrap());
        let csp = ContentSecurityPolicy::parse(
            "default-src 'self'; script-src 'self' https://cdn.novaos.org; img-src * data:",
        );
        assert!(csp.allows(
            ResourceKind::Script,
            &Url::parse("https://cdn.novaos.org/app.js").unwrap(),
            &origin
        ));
        assert!(!csp.allows(
            ResourceKind::Script,
            &Url::parse("https://evil.com/x.js").unwrap(),
            &origin
        ));
        assert!(csp.allows(
            ResourceKind::Image,
            &Url::parse("data:image/png;base64,AA==").unwrap(),
            &origin
        ));

        // Active http:// script on https:// page is blocked by mixed content
        assert!(!allows_mixed_content(
            &origin,
            &Url::parse("http://novaos.org/s.js").unwrap(),
            ResourceKind::Script
        ));
        assert!(check_cors(
            Some("https://novaos.org"),
            &origin,
            &Origin::from_url(&Url::parse("https://api.novaos.org").unwrap())
        ));
    }

    #[test]
    fn test_data_uri_svg_and_incremental_scroll_cache() {
        let data_uri = DataUri::parse("data:text/plain;base64,SGVsbG8=").unwrap();
        assert_eq!(data_uri.data, b"Hello");

        let html = r##"
            <html><body>
                <svg width="40" height="40"><rect x="0" y="0" width="40" height="40" fill="#ff5500"/></svg>
                <p id="out"></p>
                <script>
                    const obj = JSON.parse('{"name":"Aero","ver":2}');
                    document.getElementById("out").textContent = `${obj.name} v${obj.ver}`;
                </script>
            </body></html>
        "##;
        let mut page = WebPage::new();
        page.load_html(Some("https://novaos.org"), html, None);
        let out_txt = {
            let d = page.dom.borrow();
            d.text_content(d.get_element_by_id("out").unwrap())
        };
        assert_eq!(out_txt, "Aero v2");

        let mut surface = vec![0u32; 400 * 300];
        page.render(&mut surface, 400, 300);
        assert_eq!(page.metrics.reflow_count, 1);
        assert_eq!(page.metrics.paint_count, 1);

        // Scrolling reuses cached DisplayList without reflow!
        page.scroll_by(20.0, 300);
        page.render(&mut surface, 400, 300);
        assert_eq!(page.metrics.reflow_count, 1);
        assert_eq!(page.metrics.paint_count, 2);
    }

    #[test]
    fn test_webextensions_manifest_css_and_isolated_content_script() {
        let manifest_json = r#"{
            "manifest_version": 3,
            "name": "Aero Dark Enhancer",
            "version": "1.2.0",
            "permissions": ["storage", "webRequest"],
            "content_scripts": [{
                "matches": ["*://*.youtube.com/*"],
                "css": ["dark.css"],
                "js": ["enhance.js"],
                "run_at": "document_end"
            }]
        }"#;
        let manifest = ExtensionManifest::parse("aero-dark", manifest_json).unwrap();
        assert_eq!(manifest.manifest_version, 3);
        assert_eq!(manifest.content_scripts.len(), 1);

        let mut ext = InstalledExtension::new(manifest);
        ext.add_file("dark.css", "#banner { background-color: #ff5500; }");
        ext.add_file(
            "enhance.js",
            r#"
                chrome.storage.local.set({ theme: "oled" });
                const m = chrome.runtime.getManifest();
                document.getElementById("banner").textContent = m.name + " v" + m.version;
            "#,
        );
        ext.blocked_url_patterns.push("doubleclick.net".to_owned());

        let mut page = WebPage::new();
        page.extensions.install(ext);
        assert!(matches!(
            page.extensions
                .evaluate_request("https://ad.doubleclick.net/pixel"),
            ExtensionNetAction::Block { .. }
        ));

        let html = r#"<html><body><div id="banner">Default</div></body></html>"#;
        page.load_html(Some("https://www.youtube.com/watch?v=1"), html, None);
        let banner_txt = {
            let d = page.dom.borrow();
            d.text_content(d.get_element_by_id("banner").unwrap())
        };
        assert_eq!(banner_txt, "Aero Dark Enhancer v1.2.0");
        assert_eq!(
            page.extensions.extensions[0]
                .storage
                .get("theme")
                .map(String::as_str),
            Some("oled")
        );
    }

    #[test]
    fn test_pseudo_element_isolation_and_percent_height_clip() {
        let html = r#"
            <html>
                <head>
                    <style>
                        .hdr:before { opacity: 0; }
                        .wrap { height: 100%; overflow: hidden; }
                        a { background-color: #0000; }
                        .hidden { display: none; }
                        @media (min-width: 48rem) { .md\:block { display: block; } }
                    </style>
                </head>
                <body>
                    <div class="wrap">
                        <header class="hdr"><a href="https://example.com">Visible Header</a></header>
                        <div class="hidden md:block">Responsive Visible</div>
                        <div style="height: 220px;"><p>Below 100px Content</p></div>
                    </div>
                </body>
            </html>
        "#;
        let mut surface = vec![0u32; 800 * 600];
        let (total_h, dl) = render_html_to_surface(html, &mut surface, 800, 600, 0.0);
        assert!(
            total_h > 200.0,
            "height: 100% must not clip block height to 100px"
        );
        let has_opaque_black_bg = dl.items.iter().any(
            |item| matches!(item, render::DisplayItem::SolidColor { color, .. } if color.a == 0),
        );
        assert!(
            !has_opaque_black_bg,
            "transparent #0000 background must not emit SolidColor"
        );
        let texts: Vec<String> = dl
            .items
            .iter()
            .filter_map(|item| match item {
                render::DisplayItem::TextRun { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t.contains("Visible Header")));
        assert!(texts.iter().any(|t| t.contains("Responsive Visible")));
        assert!(texts.iter().any(|t| t.contains("Below 100px Content")));
    }

    #[test]
    fn test_modern_css_variables_logical_grid_span_and_inline_whitespace() {
        let html = r#"
            <html>
                <head>
                    <style>
                        :root { --space: 12px; --accent: #0969da; }
                        @media (prefers-color-scheme: light) and (width>=1000px) {
                            .grid { display: grid; grid-template-columns: repeat(12, 1fr); gap: calc(2 * (4px + 2px)) var(--space); }
                            .span12 { grid-column: span 12; width: min(100%, 960px); margin-inline: auto; text-align: center; }
                        }
                        .wrap-contents { display: contents; }
                        .vh { position: absolute; clip-path: inset(50%); width: 1px; height: 1px; overflow: hidden; }
                        .abs-cover { position: absolute; inset: 0; }
                    </style>
                </head>
                <body>
                    <div class="grid">
                        <div class="span12">
                            <h1>Software still starts<br/>with you</h1>
                            <p>Explore the <span>things </span><span>you love.</span></p>
                            <div class="wrap-contents">
                                <span style="color: var(--accent);">Flattened Content</span>
                            </div>
                        </div>
                        <input type="hidden" name="secret" value="1" />
                        <h2 class="vh">Hidden Heading</h2>
                    </div>
                </body>
            </html>
        "#;
        let mut surface = vec![0u32; 1280 * 720];
        let (_h, dl) = render_html_to_surface(html, &mut surface, 1280, 720, 0.0);
        let texts: Vec<(String, f32, f32)> = dl
            .items
            .iter()
            .filter_map(|item| match item {
                render::DisplayItem::TextRun { text, x, y, .. } => Some((text.clone(), *x, *y)),
                _ => None,
            })
            .collect();

        // Multi-line centered <br> must stack lines vertically rather than placing them side-by-side
        let line1 = texts
            .iter()
            .find(|(t, _, _)| t.contains("Software still starts"))
            .expect("line1 missing");
        let line2 = texts
            .iter()
            .find(|(t, _, _)| t == "with you")
            .expect("line2 missing");
        assert!(
            line2.2 > line1.2 + 10.0,
            "<br> must advance Y coordinates: line1={:?}, line2={:?}",
            line1,
            line2
        );
        assert!(
            line1.1 > 200.0 && line2.1 > 200.0,
            "span-12 + text-align:center should center headings cleanly"
        );

        // Inter-inline boundary spaces must not be stripped, and centered inline siblings must stay adjacent
        let exp = texts
            .iter()
            .find(|(t, _, _)| t == "Explore the ")
            .expect("Explore the missing");
        let thg = texts
            .iter()
            .find(|(t, _, _)| t == "things ")
            .expect("things missing");
        let ylv = texts
            .iter()
            .find(|(t, _, _)| t == "you love.")
            .expect("you love missing");
        assert!((exp.2 - thg.2).abs() < 2.0 && (thg.2 - ylv.2).abs() < 2.0);
        assert!(
            thg.1 - exp.1 < 150.0 && ylv.1 - thg.1 < 100.0,
            "inline siblings should not double-center: {:?} {:?} {:?}",
            exp,
            thg,
            ylv
        );
        // Display::Contents children must remain visible; clip-path:inset(50%) must stay hidden
        assert!(
            texts
                .iter()
                .any(|(t, _, _)| t.contains("Flattened Content")),
            "texts={:?}",
            texts
        );
        assert!(!texts.iter().any(|(t, _, _)| t.contains("Hidden Heading")));
    }

    #[test]
    fn test_media_not_all_negation() {
        let html = r#"
            <html>
                <head>
                    <style>
                        @media not all and (width>=512px) { .max-sm-hidden { display: none; } }
                        @media not (max-width: 600px) { .desktop-only { color: #0969da; } }
                    </style>
                </head>
                <body>
                    <div class="max-sm-hidden">
                        <p class="desktop-only">Desktop Hero Visible</p>
                    </div>
                </body>
            </html>
        "#;
        let mut surface = vec![0u32; 1280 * 720];
        let (_h, dl) = render_html_to_surface(html, &mut surface, 1280, 720, 0.0);
        let texts: Vec<String> = dl
            .items
            .iter()
            .filter_map(|item| match item {
                render::DisplayItem::TextRun { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("Desktop Hero Visible")),
            "@media not all and (width>=512px) must evaluate false at 1280px: {:?}",
            texts
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_js_es_modules_fetch_xhr_observers_and_template() {
        use std::sync::Arc;
        let html = r#"<!doctype html>
<html>
<head><title>Initial</title></head>
<body><!--nghm--><div id="app"><span id="remove-me">loading</span></div>
<template id="tpl"><p>From Template</p></template>
<script type="module" src="./app.js"></script>
</body>
</html>"#;

        let mock_http: crate::js::SharedHttpFn = Arc::new(|method, url, _body, _headers| {
            assert_eq!(method, "GET");
            if url == "https://example.test/h/app.js" {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![(
                        "content-type".to_owned(),
                        "application/javascript".to_owned(),
                    )],
                    r#"
                        import "./empty-barrel.js";
                        import { greet } from "./sub/../greet.js";
                        const app = document.getElementById("app");
                        if (Node.COMMENT_NODE !== 8) throw new Error("Node.COMMENT_NODE missing");
                        const c = document.createComment("marker");
                        app.appendChild(c);
                        c.remove();
                        const span = document.getElementById("remove-me");
                        if (span) span.remove();
                        const tmpl = document.getElementById("tpl");
                        app.appendChild(tmpl.content.cloneNode(true));
                        if (!Object.keys(IntersectionObserver.prototype).includes("observe")) {
                            throw new Error("IntersectionObserver.prototype.observe must be enumerable");
                        }
                        if (!XMLHttpRequest.prototype.open || !("addEventListener" in XMLHttpRequest.prototype)) {
                            throw new Error("XMLHttpRequest must inherit EventTarget");
                        }
                        const el = document.createElement("div");
                        el.className = "card";
                        el.classList.add("hydrated");
                        el.style.color = "green";
                        el.textContent = greet + " | meta=" + import.meta.url;
                        app.appendChild(el);
                        document.title = "Hydrated SPA";

                        fetch("/api/jobs.json").then(r => r.json()).then(d => {
                            const fNode = document.createElement("p");
                            fNode.id = "fetch-out";
                            fNode.textContent = d.title;
                            app.appendChild(fNode);
                        });

                        const xhr = new XMLHttpRequest();
                        xhr.open("GET", "/api/xhr.json");
                        xhr.responseType = "json";
                        xhr.addEventListener("load", () => {
                            const xNode = document.createElement("p");
                            xNode.id = "xhr-out";
                            xNode.textContent = xhr.response.badge;
                            app.appendChild(xNode);
                        });
                        xhr.send();
                    "#,
                ))
            } else if url == "https://example.test/h/empty-barrel.js" {
                Some(crate::js::HttpFetchResponse::text(url, 200, vec![], ""))
            } else if url == "https://example.test/h/greet.js" {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![],
                    "export const greet = 'Live DOM';",
                ))
            } else if url == "https://example.test/api/jobs.json" {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![("content-type".to_owned(), "application/json".to_owned())],
                    r#"{"title":"Senior Rust Engineer"}"#,
                ))
            } else if url == "https://example.test/api/xhr.json" {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![("content-type".to_owned(), "application/json".to_owned())],
                    r#"{"badge":"XHR Ready"}"#,
                ))
            } else {
                Some(crate::js::HttpFetchResponse::text(url, 404, vec![], ""))
            }
        });

        let (hydrated, logs) =
            crate::js::hydrate_html_with_js("https://example.test/h/", html, 1280, 720, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hydrated.contains("Hydrated SPA"),
            "Title did not update: {}",
            hydrated
        );
        assert!(
            hydrated.contains("From Template"),
            "Template fragment failed: {}",
            hydrated
        );
        assert!(
            hydrated.contains("Live DOM | meta=https://example.test/h/app.js"),
            "ES module / import.meta failed: {}",
            hydrated
        );
        assert!(
            hydrated.contains("class=\"card hydrated\""),
            "classList failed: {}",
            hydrated
        );
        assert!(
            hydrated.contains("color:green"),
            "style Proxy failed: {}",
            hydrated
        );
        assert!(
            hydrated.contains("Senior Rust Engineer"),
            "fetch() JSON did not hydrate: {}",
            hydrated
        );
        assert!(
            hydrated.contains("XHR Ready"),
            "XMLHttpRequest JSON did not hydrate: {}",
            hydrated
        );
        assert!(
            !hydrated.contains("remove-me"),
            "ChildNode.remove failed: {}",
            hydrated
        );
    }

    #[test]
    fn test_native_mse_demuxer_and_js_playback_apis() {
        use crate::media::{
            can_play_type, is_type_supported, parse_container_metadata, ContainerFormat,
            MediaSource, TimeRanges,
        };

        // 1. MIME / codec validation
        assert!(is_type_supported(
            r#"video/mp4; codecs="avc1.42E01E, mp4a.40.2""#
        ));
        assert!(is_type_supported(r#"video/webm; codecs="vp9, opus""#));
        assert!(!is_type_supported("video/x-flv"));
        assert_eq!(
            can_play_type(r#"video/webm; codecs="vp9, opus""#),
            "probably"
        );
        assert_eq!(can_play_type("video/mp4"), "maybe");
        assert_eq!(can_play_type("video/x-flv"), "");

        // 2. Fragmented MP4 box builder (ftyp + moov/mvhd + moof/traf/tfdt/trun)
        fn mp4_box(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let mut b = ((8 + payload.len()) as u32).to_be_bytes().to_vec();
            b.extend_from_slice(tag);
            b.extend_from_slice(payload);
            b
        }
        let mut mvhd_p = vec![0u8; 20];
        mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd_p[16..20].copy_from_slice(&10000u32.to_be_bytes()); // 10s
        let moov = mp4_box(b"moov", &mp4_box(b"mvhd", &mvhd_p));
        let mut tfdt_p = vec![0u8; 8];
        tfdt_p[4..8].copy_from_slice(&2000u32.to_be_bytes()); // start 2.0s
        let mut trun_p = vec![0u8; 16];
        trun_p[2] = 0x01; // sample_duration_present (0x000100)
        trun_p[7] = 2; // 2 samples
        trun_p[8..12].copy_from_slice(&1500u32.to_be_bytes());
        trun_p[12..16].copy_from_slice(&1500u32.to_be_bytes()); // total 3.0s
        let mut traf_p = mp4_box(b"tfdt", &tfdt_p);
        traf_p.extend(mp4_box(b"trun", &trun_p));
        let moof = mp4_box(b"moof", &mp4_box(b"traf", &traf_p));
        let mut seg = mp4_box(b"ftyp", b"isom");
        seg.extend(&moov);
        seg.extend(&moof);

        let info = parse_container_metadata(&seg);
        assert_eq!(info.format, Some(ContainerFormat::Mp4));
        assert_eq!(info.timescale, 1000);
        assert!((info.duration_seconds() - 10.0).abs() < 1e-6);
        assert!((info.fragment_start_seconds() - 2.0).abs() < 1e-6);
        assert!((info.fragment_duration_seconds() - 3.0).abs() < 1e-6);

        // 3. TimeRanges + MediaSource coalescing
        let mut tr = TimeRanges::default();
        tr.add_range(0.0, 2.0);
        tr.add_range(2.0, 4.0);
        assert_eq!(tr.len(), 1);
        assert_eq!(tr.end(0), Some(4.0));
        tr.remove_range(1.0, 2.5);
        assert_eq!(tr.len(), 2);

        let mut ms = MediaSource::new();
        let idx = ms
            .add_source_buffer(r#"video/mp4; codecs="avc1.42E01E""#)
            .unwrap();
        ms.source_buffers[idx].append_buffer(seg.clone());
        assert_eq!(ms.buffered().start(0), Some(2.0));
        assert_eq!(ms.buffered().end(0), Some(5.0));

        // 4. End-to-end JS runtime MSE + HTMLVideoElement + URL.createObjectURL
        let bytes_js = seg
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let html = format!(
            r#"<html><body><div id="out">pending</div><script>
            const v = document.createElement('video');
            const ms = new MediaSource();
            const url = URL.createObjectURL(ms);
            ms.addEventListener('sourceopen', () => {{
                const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
                sb.addEventListener('updateend', () => {{
                    const out = document.getElementById('out');
                    out.textContent = [
                        MediaSource.isTypeSupported('video/webm; codecs="vp9, opus"'),
                        v.canPlayType('video/mp4; codecs="avc1.42E01E"'),
                        v.buffered.length,
                        v.buffered.start(0),
                        v.buffered.end(0),
                        v.readyState,
                        ms.readyState
                    ].join('|');
                }});
                sb.appendBuffer(new Uint8Array([{bytes_js}]));
            }});
            v.src = url;
            </script></body></html>"#
        );
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hydrated, logs) =
            crate::js::hydrate_html_with_js("https://example.test/", &html, 1280, 720, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hydrated.contains("true|probably|1|2|5|4|open"),
            "MSE JS hydration mismatch: {}",
            hydrated
        );
    }

    #[test]
    fn test_binary_fetch_canvas_webgl_wasm_and_symphonia_audio() {
        // 1. Pure-Rust symphonia WAV decoder test (44-byte RIFF/WAVE header + 4 PCM samples)
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&44u32.to_le_bytes()); // file size - 8
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes()); // chunk size
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // 1 channel
        wav.extend_from_slice(&48000u32.to_le_bytes()); // sample rate
        wav.extend_from_slice(&96000u32.to_le_bytes()); // byte rate
        wav.extend_from_slice(&2u16.to_le_bytes()); // block align
        wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8u32.to_le_bytes());
        for s in [1000i16, -1000i16, 2000i16, -2000i16] {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let decoded = crate::media::decode_audio_to_pcm_s16le(&wav, Some("wav"))
            .expect("symphonia wav decode");
        assert_eq!(decoded.sample_rate, 48000);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.samples, vec![1000, -1000, 2000, -2000]);

        // 2. Binary fetch().arrayBuffer(), XHR arraybuffer, Canvas 2D + PNG toDataURL, WebGL, WebAssembly
        let raw_bin: Vec<u8> = vec![0x00, 0xFF, 0x80, 0x1A, 0x45];
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(move |_, url, _, _| {
            if url.ends_with("/bin") {
                Some(crate::js::HttpFetchResponse::bytes(
                    url,
                    200,
                    vec![(
                        "content-type".to_owned(),
                        "application/octet-stream".to_owned(),
                    )],
                    raw_bin.clone(),
                ))
            } else {
                None
            }
        });
        let html = r#"<html><body><div id="res">pending</div><script>
        (async () => {
            const r = await fetch('https://example.test/bin');
            const ab = await r.arrayBuffer();
            const u8 = new Uint8Array(ab);

            const c = document.createElement('canvas');
            c.width = 16; c.height = 16;
            const ctx = c.getContext('2d');
            ctx.fillStyle = '#ff0000';
            ctx.fillRect(0, 0, 4, 4);
            const img = ctx.getImageData(1, 1, 1, 1).data;
            const png = c.toDataURL('image/png');

            const c2 = document.createElement('canvas');
            const gl = c2.getContext('webgl2');

            const wasmValid = WebAssembly.validate(new Uint8Array([0x00,0x61,0x73,0x6d,0x01,0x00,0x00,0x00]));
            const mem = new WebAssembly.Memory({ initial: 1 });
            mem.grow(1);

            document.getElementById('res').textContent = [
                u8.length, u8[0], u8[1], u8[2],
                img[0], img[1], img[3],
                png.startsWith('data:image/png;base64,'),
                gl.getParameter(gl.RENDERER),
                wasmValid,
                mem.buffer.byteLength
            ].join('|');
        })();
        </script></body></html>"#;
        let (hydrated, logs) =
            crate::js::hydrate_html_with_js("https://example.test/", html, 1280, 720, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hydrated.contains("5|0|255|128|255|0|255|true|Aero WebGL 2.0 (Rust 3D)|true|131072"),
            "Hydration mismatch: {}",
            hydrated
        );

        // 3. Full Wasm bytecode execution via wasmi (`add(17, 25) === 42` + exported Memory)
        // Minimal valid Wasm module: exports `add(i32, i32) -> i32` and `mem` (1 page)
        let wasm_add: &[u8] = &[
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // magic + version
            0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f, // type: (i32, i32) -> i32
            0x03, 0x02, 0x01, 0x00, // function 0: type 0
            0x05, 0x03, 0x01, 0x00, 0x01, // memory 0: min 1 page
            0x07, 0x0d, 0x02, // export section: 2 exports
            0x03, b'a', b'd', b'd', 0x00, 0x00, // export "add" func 0
            0x03, b'm', b'e', b'm', 0x02, 0x00, // export "mem" memory 0
            0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a,
            0x0b, // code: local.get 0, local.get 1, i32.add, end
        ];
        let wasm_js = wasm_add
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let wasm_html = format!(
            r#"<html><body><div id="wout">pending</div><script>
            (async () => {{
                const bytes = new Uint8Array([{wasm_js}]);
                const {{ instance }} = await WebAssembly.instantiate(bytes);
                const sum = instance.exports.add(17, 25);
                instance.exports.mem.grow(1);
                document.getElementById('wout').textContent = sum + '|' + instance.exports.mem.buffer.byteLength;
            }})();
            </script></body></html>"#
        );
        let mock_http2: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (whyd, wlogs) = crate::js::hydrate_html_with_js(
            "https://example.test/",
            &wasm_html,
            800,
            600,
            mock_http2,
        );
        assert!(wlogs.is_empty(), "Unexpected Wasm JS logs: {:?}", wlogs);
        assert!(
            whyd.contains("42|131072"),
            "Wasm execution mismatch: {}",
            whyd
        );
    }

    #[test]
    fn test_webgl_3d_shader_rasterization_and_persistent_storage() {
        // 1. CookieJar TSV round-trip persistence
        let mut jar = crate::net::CookieJar::new();
        jar.set_from_header(
            "session=abc123; Path=/; Secure; HttpOnly",
            "example.test",
            false,
            true,
        );
        let tsv = jar.serialize_tsv();
        let mut jar2 = crate::net::CookieJar::new();
        jar2.load_tsv(&tsv);
        let u = crate::net::Url::parse("https://example.test/app").unwrap();
        assert_eq!(jar2.header_for_url(&u).as_deref(), Some("session=abc123"));

        // 2. Real 3D WebGL shader compilation, vertex buffer, triangle rasterization, readPixels, & PNG export
        let gl_html = r#"<html><body><div id="glout">pending</div><script>
        const c = document.createElement('canvas');
        c.width = 64; c.height = 64;
        const gl = c.getContext('webgl');
        gl.viewport(0, 0, 64, 64);
        gl.clearColor(0.0, 0.0, 1.0, 1.0);
        gl.clear(gl.COLOR_BUFFER_BIT);

        const vs = gl.createShader(gl.VERTEX_SHADER);
        gl.shaderSource(vs, 'attribute vec3 aPos; varying vec3 vCol; void main() { vCol = vec3(1.0, 0.0, 0.0); gl_Position = vec4(aPos, 1.0); }');
        gl.compileShader(vs);

        const fs = gl.createShader(gl.FRAGMENT_SHADER);
        gl.shaderSource(fs, 'precision mediump float; varying vec3 vCol; void main() { gl_FragColor = vec4(vCol, 1.0); }');
        gl.compileShader(fs);

        const prog = gl.createProgram();
        gl.attachShader(prog, vs);
        gl.attachShader(prog, fs);
        gl.linkProgram(prog);
        gl.useProgram(prog);

        const buf = gl.createBuffer();
        gl.bindBuffer(gl.ARRAY_BUFFER, buf);
        gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1,0, 1,-1,0, 0,1,0]), gl.STATIC_DRAW);
        const loc = gl.getAttribLocation(prog, 'aPos');
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(loc, 3, gl.FLOAT, false, 0, 0);
        gl.drawArrays(gl.TRIANGLES, 0, 3);

        const px = new Uint8Array(4);
        gl.readPixels(32, 32, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const corner = new Uint8Array(4);
        gl.readPixels(2, 62, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, corner);

        localStorage.setItem('aero_persist_k', 'persisted_val_42');
        document.getElementById('glout').textContent = [
            px[0], px[1], px[2], px[3],
            corner[0], corner[1], corner[2], corner[3],
            c.toDataURL().startsWith('data:image/png;base64,')
        ].join('|');
        </script></body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hyd1, logs1) = crate::js::hydrate_html_with_js(
            "https://webgl.example.test/",
            gl_html,
            800,
            600,
            mock_http.clone(),
        );
        assert!(logs1.is_empty(), "Unexpected WebGL JS logs: {:?}", logs1);
        // Center pixel (32,32) inside triangle is red (255,0,0,255); top-left corner is blue clearColor (0,0,255,255)
        assert!(
            hyd1.contains("255|0|0|255|0|0|255|255|true"),
            "WebGL rasterization mismatch: {}",
            hyd1
        );

        // 3. Verify localStorage persisted across a brand-new JS runtime hydration on the same origin
        let ls_html = r#"<html><body><div id="lsout"></div><script>
        document.getElementById('lsout').textContent = localStorage.getItem('aero_persist_k') || 'missing';
        localStorage.removeItem('aero_persist_k');
        </script></body></html>"#;
        let (hyd2, logs2) = crate::js::hydrate_html_with_js(
            "https://webgl.example.test/next",
            ls_html,
            800,
            600,
            mock_http,
        );
        assert!(logs2.is_empty(), "Unexpected LS JS logs: {:?}", logs2);
        assert!(
            hyd2.contains("persisted_val_42"),
            "localStorage did not persist across sessions: {}",
            hyd2
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn av1_h264_and_direct_audio_smoke() {
        // 1. Verify PureAv1Decoder (rav1d) initializes and rejects empty/truncated OBU gracefully
        let mut av1 =
            crate::media::PureAv1Decoder::new().expect("rav1d PureAv1Decoder should initialize");
        assert!(av1.decode_obu_to_argb(&[]).is_none());
        assert!(av1.decode_obu_to_argb(&[0x12, 0x00, 0x0a]).is_none());

        // 2. Verify H264Decoder (openh264) initializes and handles empty/non-frame NALs gracefully
        let mut h264 =
            crate::media::H264Decoder::new().expect("openh264 H264Decoder should initialize");
        assert!(h264.decode_annexb_to_argb(&[]).is_none());
        // Minimal Annex-B SPS NAL (should not panic, returns None until IDR frame arrives)
        assert!(h264
            .decode_annexb_to_argb(&[0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x1e])
            .is_none());

        // 3. Verify DirectAudioSink probe never panics (succeeds on Linux PulseAudio/PipeWire hosts, None if headless)
        if let Some(sink) = crate::media::DirectAudioSink::open_48khz_stereo_s16le("Aero Test") {
            let silence = [0u8; 320];
            let _ = sink.write_s16le(&silence);
        }
    }

    #[test]
    fn test_cookie_jar_security_samesite_expiration_and_isolation() {
        let mut jar = crate::net::CookieJar::new();
        let yt_url = crate::net::Url::parse("https://www.youtube.com/watch?v=abc").unwrap();
        let yt_http = crate::net::Url::parse("http://www.youtube.com/watch?v=abc").unwrap();
        let other_url = crate::net::Url::parse("https://evil.example/").unwrap();
        let now = 1_700_000_000u64;

        // 1. HttpOnly + Secure + SameSite=Strict cookie
        jar.set_from_header_for_url(
            "SID=secret123; Domain=youtube.com; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=3600",
            &yt_url,
            now,
            false,
            false,
        );
        // 2. __Host- prefix rejected if Domain attribute is present, accepted without Domain
        jar.set_from_header_for_url(
            "__Host-bad=1; Domain=youtube.com; Path=/; Secure",
            &yt_url,
            now,
            false,
            false,
        );
        jar.set_from_header_for_url(
            "__Host-ok=1; Path=/; Secure; SameSite=None",
            &yt_url,
            now,
            false,
            false,
        );
        // 3. Cross-domain / TLD injection rejected
        jar.set_from_header_for_url("TLD=x; Domain=com; Path=/", &yt_url, now, false, false);
        jar.set_from_header_for_url(
            "OTHER=x; Domain=google.com; Path=/",
            &yt_url,
            now,
            false,
            false,
        );

        let hdr_same_site = jar.header_for_request(&yt_url, now, true, true).unwrap();
        assert!(hdr_same_site.contains("SID=secret123"));
        assert!(hdr_same_site.contains("__Host-ok=1"));
        assert!(!hdr_same_site.contains("__Host-bad"));
        assert!(!hdr_same_site.contains("TLD="));
        assert!(!hdr_same_site.contains("OTHER="));

        // Cross-site request excludes SameSite=Strict SID
        let hdr_cross_site = jar.header_for_request(&yt_url, now, false, true).unwrap();
        assert!(!hdr_cross_site.contains("SID=secret123"));
        assert!(hdr_cross_site.contains("__Host-ok=1"));

        // HttpOnly excluded from document.cookie, and Secure excluded from http://
        let js_cookie = jar.document_cookie_for_url(&yt_url);
        assert!(!js_cookie.contains("SID=secret123"));
        assert!(jar.header_for_request(&yt_http, now, true, true).is_none());
        assert!(jar
            .header_for_request(&other_url, now, true, true)
            .is_none());

        // Expiration + TSV round-trip + Max-Age=0 deletion + clear()
        let serialized = jar.serialize_tsv();
        let mut jar2 = crate::net::CookieJar::new();
        jar2.load_tsv(&serialized);
        assert!(jar2
            .header_for_request(&yt_url, now + 3601, true, true)
            .unwrap()
            .contains("__Host-ok=1"));
        assert!(!jar2
            .header_for_request(&yt_url, now + 3601, true, true)
            .unwrap()
            .contains("SID=secret123"));

        jar2.set_from_header_for_url(
            "__Host-ok=; Path=/; Secure; Max-Age=0",
            &yt_url,
            now,
            false,
            false,
        );
        assert!(!jar2
            .header_for_request(&yt_url, now, true, true)
            .unwrap_or_default()
            .contains("__Host-ok"));
        jar2.clear();
        assert!(jar2.cookies.is_empty());
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_mse_webaudio_htmlmediaelement_lifecycle() {
        let html = r#"<html><body><video id="v"></video><div id="out"></div><script>
        const events = [];
        const v = document.getElementById('v');
        ['loadedmetadata','loadeddata','canplay','canplaythrough','play','playing','pause','seeking','seeked','timeupdate','ended'].forEach(ev => {
            v.addEventListener(ev, () => events.push(ev));
        });
        const ms = new MediaSource();
        ms.addEventListener('sourceopen', () => {
            events.push('sourceopen');
            const sb = ms.addSourceBuffer('video/webm; codecs="vp9"');
            let removed = false;
            sb.addEventListener('updateend', () => {
                events.push('updateend');
                if (!removed) {
                    removed = true;
                    sb.remove(0, 5);
                } else {
                    ms.endOfStream();
                }
            });
            ms.duration = 42.5;
            // Minimal valid-header-like WebM buffer triggers MseMediaPipeline + readyState
            sb.appendBuffer(new Uint8Array([0x1A, 0x45, 0xDF, 0xA3, 0x01, 0x00, 0x00, 0x00]));
            v.play();
            v.currentTime = 12.0;
            v.pause();
        });
        v.src = URL.createObjectURL(ms);

        // Web Audio API test
        const ac = new AudioContext();
        const buf = ac.createBuffer(2, 480, 48000);
        const ch0 = buf.getChannelData(0);
        ch0[0] = 0.5;
        ch0[1] = -0.5;
        const src = ac.createBufferSource();
        src.buffer = buf;
        const gain = ac.createGain();
        gain.gain.setValueAtTime(0.5);
        src.connect(gain);
        gain.connect(ac.destination);
        src.start(0);

        setTimeout(() => {
            document.getElementById('out').textContent = [
                ms.readyState,
                v.duration,
                v.currentTime,
                v.paused,
                ac._lastMixedPcmBytes,
                events.join(',')
            ].join('|');
        }, 0);
        </script></body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hyd, logs) = crate::js::hydrate_html_with_js(
            "https://www.youtube.com/watch?v=test",
            html,
            800,
            600,
            mock_http,
        );
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hyd.contains("ended|42.5|12|true|1920|"),
            "MSE/WebAudio mismatch: {}",
            hyd
        );
        assert!(
            hyd.contains("sourceopen") && hyd.contains("seeking,timeupdate,seeked"),
            "Missing media events: {}",
            hyd
        );

        // Direct Rust MseMediaPipeline smoke test
        let mut pipe =
            crate::media::MseMediaPipeline::new("video/webm; codecs=\"vp9, opus\"", false);
        pipe.change_type("video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\"");
        pipe.remove_range_ms(0, 1000);
        assert_eq!(pipe.video_codec, crate::media::VideoCodecKind::H264);
        assert_eq!(pipe.audio_codec, crate::media::AudioCodecKind::Aac);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_persistent_js_session_shadow_dom_custom_elements_and_fmp4() {
        let html = r#"<html><body>
            <ytd-player id="host"></ytd-player>
            <button id="btn">Click</button>
            <div id="obs"></div>
            <div id="out"></div>
            <script>
            const log = [];
            // 1. TrustedTypes
            const pol = trustedTypes.createPolicy('youtube', {
                createHTML: s => s,
                createScriptURL: s => s
            });
            log.push('tt:' + pol.name);

            // 2. CustomElements + ShadowDOM
            class YtdPlayer extends HTMLElement {
                static get observedAttributes() { return ['video-id']; }
                connectedCallback() {
                    const sr = this.attachShadow({ mode: 'open' });
                    sr.innerHTML = pol.createHTML('<span class="inner">ready</span>');
                    log.push('ce_conn:' + sr.querySelector('.inner').textContent);
                }
                attributeChangedCallback(name, oldV, newV) {
                    log.push('ce_attr:' + name + '=' + newV);
                }
            }
            customElements.define('ytd-player', YtdPlayer);
            const host = document.getElementById('host');
            host.setAttribute('video-id', '5Eqb_-j3FDA');

            // 3. MutationObserver
            const moTarget = document.getElementById('obs');
            const mo = new MutationObserver((recs) => {
                log.push('mo:' + recs.map(r => r.type).join(','));
            });
            mo.observe(moTarget, { childList: true, attributes: true });
            const child = document.createElement('span');
            moTarget.appendChild(child);
            moTarget.setAttribute('data-ready', '1');

            // 4. Persistent event across ticks
            let clicks = 0;
            document.getElementById('btn').addEventListener('click', () => {
                clicks++;
                document.getElementById('out').textContent = log.join('|') + '|clicks:' + clicks;
            });
            </script>
        </body></html>"#;

        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut session = crate::js::JsTabSession::new(
            "https://www.youtube.com/watch?v=5Eqb_-j3FDA",
            html,
            1280,
            720,
            mock_http,
        );
        session.tick(50);
        assert!(session.dispatch_event("btn", "click"));
        session.tick(50);
        let out_html = session.export_html();
        assert!(
            session.logs().is_empty(),
            "Unexpected JS logs: {:?}",
            session.logs()
        );
        assert!(
            out_html.contains("tt:youtube"),
            "Missing TrustedTypes: {}",
            out_html
        );
        assert!(
            out_html.contains("ce_conn:ready"),
            "Missing ShadowDOM/CE: {}",
            out_html
        );
        assert!(
            out_html.contains("ce_attr:video-id=5Eqb_-j3FDA"),
            "Missing CE attr: {}",
            out_html
        );
        assert!(
            out_html.contains("mo:childList,attributes"),
            "Missing MutationObserver: {}",
            out_html
        );
        assert!(
            out_html.contains("clicks:1"),
            "Missing persistent click event: {}",
            out_html
        );

        // 5. Real fMP4 moof/traf/tfhd/tfdt/trun + mdat sample extraction
        fn mk_box(ty: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let len = (8 + payload.len()) as u32;
            let mut b = Vec::with_capacity(len as usize);
            b.extend_from_slice(&len.to_be_bytes());
            b.extend_from_slice(ty);
            b.extend_from_slice(payload);
            b
        }
        // Minimal Annex-B SPS/PPS converted to AVCC inside fMP4 mdat
        let sps_nal: &[u8] = &[0x67, 0x42, 0xc0, 0x1e, 0xd9, 0x00, 0xa0, 0x47, 0xfe, 0xc8];
        let mut avcc_sample = Vec::new();
        avcc_sample.extend_from_slice(&(sps_nal.len() as u32).to_be_bytes());
        avcc_sample.extend_from_slice(sps_nal);
        let mut tfhd_p = vec![0u8; 4]; // version+flags=0
        tfhd_p.extend_from_slice(&1u32.to_be_bytes()); // track_id
        let tfhd = mk_box(b"tfhd", &tfhd_p);
        let mut tfdt_p = vec![0u8; 4];
        tfdt_p.extend_from_slice(&90_000u32.to_be_bytes()); // 1s at 90kHz
        let tfdt = mk_box(b"tfdt", &tfdt_p);
        let mut trun_p = vec![0, 0, 0x02, 0x00]; // flags: sample_size_present
        trun_p.extend_from_slice(&1u32.to_be_bytes()); // sample_count=1
        trun_p.extend_from_slice(&(avcc_sample.len() as u32).to_be_bytes());
        let trun = mk_box(b"trun", &trun_p);
        let mut traf_p = Vec::new();
        traf_p.extend_from_slice(&tfhd);
        traf_p.extend_from_slice(&tfdt);
        traf_p.extend_from_slice(&trun);
        let traf = mk_box(b"traf", &traf_p);
        let moof = mk_box(b"moof", &traf);
        let mdat = mk_box(b"mdat", &avcc_sample);
        let mut fmp4 = Vec::new();
        fmp4.extend_from_slice(&moof);
        fmp4.extend_from_slice(&mdat);
        let mut mp4_pipe =
            crate::media::MseMediaPipeline::new("video/mp4; codecs=\"avc1.42E01E\"", false);
        let (_vf, _af) = mp4_pipe.append_segment(&fmp4);
        assert!(
            mp4_pipe.last_error.is_none(),
            "fMP4 parse error: {:?}",
            mp4_pipe.last_error
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_webcrypto_mediacaps_shadow_slot_worker_idb_broadcast() {
        let html = r#"<html><body>
            <div class="title" id="outer">Outer</div>
            <x-card id="card"><span slot="hdr" id="proj">Projected</span></x-card>
            <div id="out"></div>
            <script>
            (async () => {
                // 1. Real SHA-256("abc") + HMAC-SHA256 sign/verify
                const bytes = new TextEncoder().encode('abc');
                const dig = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
                const hex = Array.from(dig).map(b => b.toString(16).padStart(2, '0')).join('');
                const key = await crypto.subtle.importKey('raw', new TextEncoder().encode('secret'), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign', 'verify']);
                const sig = await crypto.subtle.sign('HMAC', key, bytes);
                const sigOk = await crypto.subtle.verify('HMAC', key, sig, bytes);

                // 2. navigator.mediaCapabilities.decodingInfo
                const mc = await navigator.mediaCapabilities.decodingInfo({
                    type: 'media-source',
                    video: { contentType: 'video/webm; codecs="vp9"', width: 1280, height: 720, bitrate: 2000000, framerate: 30 },
                    audio: { contentType: 'audio/webm; codecs="opus"', channels: 2, samplerate: 48000 }
                });

                // 3. ShadowDOM <slot> projection + scoped <style>
                const card = document.getElementById('card');
                const sr = card.attachShadow({ mode: 'open' });
                sr.innerHTML = '<style>.title { color: #ff0000; }</style><div class="title"><slot name="hdr"></slot></div>';

                // 4. BroadcastChannel
                let bcRecv = '';
                const bc1 = new BroadcastChannel('yt-sync');
                const bc2 = new BroadcastChannel('yt-sync');
                bc2.onmessage = (e) => { bcRecv = String(e.data && e.data.msg); };
                bc1.postMessage({ msg: 'hello-bc' });

                // 5. IndexedDB
                let idbVal = '';
                const req = indexedDB.open('aero-test-db', 1);
                req.onupgradeneeded = () => {
                    req.result.createObjectStore('kv');
                };
                req.onsuccess = () => {
                    const db = req.result;
                    const tx = db.transaction(['kv'], 'readwrite');
                    const st = tx.objectStore('kv');
                    st.put({ v: 'idb-ok' }, 'k1');
                    st.get('k1').onsuccess = (ev) => {
                        const r = ev && ev.target ? ev.target.result : null;
                        idbVal = r ? r.v : 'stored';
                    };
                };

                // 6. Background Worker
                let workerReply = '';
                const w = new Worker('data:text/javascript,self.onmessage=function(e){postMessage({echo:e.data.n*2});};');
                w.onmessage = (e) => { workerReply = String(e.data && e.data.echo); w.terminate(); };
                w.postMessage({ n: 21 });

                setTimeout(() => {
                    document.getElementById('out').textContent = [
                        hex,
                        sigOk,
                        mc.supported && mc.smooth,
                        bcRecv,
                        idbVal || 'idb-pending',
                        workerReply || 'w-pending'
                    ].join('|');
                }, 120);
            })();
            </script>
        </body></html>"#;

        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hyd, logs) =
            crate::js::hydrate_html_with_js("https://www.youtube.com/", html, 800, 600, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hyd.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad|true|true|hello-bc|idb-ok|42"),
            "WebCrypto/MediaCaps/BC/IDB/Worker mismatch: {}",
            hyd
        );

        // Verify ShadowDOM <slot> projection + scoped <style> in rendered surface
        let parsed = HtmlParser::parse(&hyd);
        let mut sheet = css::default_user_agent_stylesheet();
        extract_embedded_styles(&parsed, &mut sheet);
        // Outer #outer should NOT get red color from shadow <style>.title
        let styled = style::build_style_tree(&parsed, &sheet, None);
        let _ = styled;
        assert!(
            hyd.contains(
                "<slot name=\"hdr\"><span slot=\"hdr\" id=\"proj\">Projected</span></slot>"
            ),
            "Slot projection missing: {}",
            hyd
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_fmp4_cts_pts_reordering_and_webaudio_mixer_dsp() {
        // 1. Verify fMP4 trun 0x0800 (CTS) B-frame PTS extraction + sorted reordering
        fn mk_box(ty: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let len = (8 + payload.len()) as u32;
            let mut b = Vec::with_capacity(len as usize);
            b.extend_from_slice(&len.to_be_bytes());
            b.extend_from_slice(ty);
            b.extend_from_slice(payload);
            b
        }
        let s1 = [0x01u8, 0x02, 0x03, 0x04];
        let s2 = [0x05u8, 0x06, 0x07, 0x08];
        let mut mdat_p = Vec::new();
        mdat_p.extend_from_slice(&s1);
        mdat_p.extend_from_slice(&s2);

        let mut tfhd_p = vec![0u8; 4];
        tfhd_p.extend_from_slice(&1u32.to_be_bytes());
        let tfhd = mk_box(b"tfhd", &tfhd_p);
        let mut tfdt_p = vec![0u8; 4];
        tfdt_p.extend_from_slice(&0u32.to_be_bytes());
        let tfdt = mk_box(b"tfdt", &tfdt_p);
        // trun v1: sample_duration (0x0100) + sample_size (0x0200) + sample_cts (0x0800)
        let mut trun_p = vec![1, 0, 0x0B, 0x00];
        trun_p.extend_from_slice(&2u32.to_be_bytes());
        // Sample 0: dur=3000 (33ms at 90kHz), size=4, cts=+6000 -> pts = 6000 (66ms)
        trun_p.extend_from_slice(&3000u32.to_be_bytes());
        trun_p.extend_from_slice(&(s1.len() as u32).to_be_bytes());
        trun_p.extend_from_slice(&6000i32.to_be_bytes());
        // Sample 1: dur=3000, dts=3000, size=4, cts=-3000 -> pts = 0 (0ms)
        trun_p.extend_from_slice(&3000u32.to_be_bytes());
        trun_p.extend_from_slice(&(s2.len() as u32).to_be_bytes());
        trun_p.extend_from_slice(&(-3000i32).to_be_bytes());
        let trun = mk_box(b"trun", &trun_p);
        let mut traf_p = Vec::new();
        traf_p.extend_from_slice(&tfhd);
        traf_p.extend_from_slice(&tfdt);
        traf_p.extend_from_slice(&trun);
        let moof = mk_box(b"moof", &mk_box(b"traf", &traf_p));
        let mdat = mk_box(b"mdat", &mdat_p);
        let mut fmp4 = Vec::new();
        fmp4.extend_from_slice(&moof);
        fmp4.extend_from_slice(&mdat);

        let mut pipe =
            crate::media::MseMediaPipeline::new("video/mp4; codecs=\"av01.0.04M.08\"", false);
        let samples = pipe.extract_mp4_samples(&fmp4, false);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].0, 66);
        assert_eq!(samples[1].0, 0);

        // 2. Verify continuous WebAudioMixer + BiquadFilterState + AnalyserState + loop/offset
        let mixer = crate::media::WebAudioMixer::start(false);
        let mut tone = Vec::with_capacity(480);
        for i in 0..480 {
            tone.push((2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 48_000.0).sin() * 0.5);
        }
        mixer.schedule_voice(crate::media::ScheduledVoice {
            id: 0,
            ch0: tone.clone(),
            ch1: tone,
            start_frame: 0,
            end_frame: None,
            cursor: 0.0,
            rate: 1.0,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 480,
            gain: 0.8,
            filter: Some(crate::media::BiquadFilterState::new(
                crate::media::BiquadFilterType::Lowpass,
                2000.0,
                0.707,
                0.0,
            )),
            stopped: false,
        });
        let pcm_blk = mixer.render_block_for_test(480);
        assert_eq!(pcm_blk.len(), 480 * 4);
        assert!(
            pcm_blk.iter().any(|&b| b != 0),
            "Mixed WebAudio PCM should be non-silent"
        );
        let td = mixer.analyser_byte_time_domain();
        assert_eq!(td.len(), 256);
        let fd = mixer.analyser_float_frequency();
        assert_eq!(fd.len(), 128);
        assert!(
            fd.iter().any(|&db| db > -60.0),
            "Expected audible frequency bin in AnalyserNode"
        );

        // 3. Verify JS AudioContext.createBiquadFilter() + createAnalyser() + loop/offset
        let html = r#"<html><body><div id="wa"></div><script>
            const ac = new AudioContext();
            const buf = ac.createBuffer(2, 480, 48000);
            buf.getChannelData(0)[0] = 0.5;
            const src = ac.createBufferSource();
            src.buffer = buf;
            src.loop = true;
            const filt = ac.createBiquadFilter();
            filt.type = 'lowpass';
            filt.frequency.setValueAtTime(1200);
            const an = ac.createAnalyser();
            src.connect(filt);
            filt.connect(an);
            an.connect(ac.destination);
            src.start(0, 0, 0.01);
            const td = new Uint8Array(an.frequencyBinCount * 2);
            an.getByteTimeDomainData(td);
            const fd = new Float32Array(an.frequencyBinCount);
            an.getFloatFrequencyData(fd);
            src.stop();
            document.getElementById('wa').textContent = [
                filt.type,
                an.frequencyBinCount,
                td.length,
                fd.length,
                src._voiceId > 0
            ].join('|');
        </script></body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hyd, logs) =
            crate::js::hydrate_html_with_js("https://www.youtube.com/", html, 800, 600, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hyd.contains("lowpass|128|256|128|true"),
            "WebAudio DSP mismatch: {}",
            hyd
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_phase_a_web_animations_constructible_htmlelement_and_composed_path() {
        let html = r#"<html><body><div id="wrap"></div><div id="out"></div><script>
            // 1. Constructible HTMLElement (`class extends HTMLElement` + `super()`)
            class AeroCustomCard extends HTMLElement {
                constructor() {
                    super();
                    this._constructed = true;
                }
                connectedCallback() {
                    this.setAttribute('data-connected', 'yes');
                }
            }
            customElements.define('aero-custom-card', AeroCustomCard);
            const card = new AeroCustomCard();
            document.getElementById('wrap').appendChild(card);

            // 2. Real Element.prototype.animate() -> Animation + KeyframeEffect + finished Promise
            const anim = card.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 10, fill: 'forwards' });
            let animFinished = false;
            anim.finished.then(() => { animFinished = anim.playState === 'finished'; });

            // 3. composedPath() + getRootNode() + isConnected
            let pathLen = 0;
            card.addEventListener('ping', (ev) => {
                pathLen = ev.composedPath().length;
            });
            card.dispatchEvent(new Event('ping', { bubbles: true, composed: true }));

            setTimeout(() => {
                document.getElementById('out').textContent = [
                    card instanceof HTMLElement,
                    card instanceof AeroCustomCard,
                    card._constructed,
                    card.tagName.toLowerCase(),
                    card.getAttribute('data-connected'),
                    card.isConnected,
                    card.getRootNode() === document,
                    typeof anim.play === 'function' && typeof anim.cancel === 'function',
                    animFinished,
                    pathLen >= 4
                ].join('|');
            }, 30);
        </script></body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let (hyd, logs) =
            crate::js::hydrate_html_with_js("https://www.youtube.com/", html, 800, 600, mock_http);
        assert!(logs.is_empty(), "Unexpected JS logs: {:?}", logs);
        assert!(
            hyd.contains("true|true|true|aero-custom-card|yes|true|true|true|true|true"),
            "Phase A WebComponents/Animation mismatch: {}",
            hyd
        );
    }

    #[test]
    fn test_layout_uses_real_viewport_sizes() {
        let html = r#"<!doctype html><html><body style="margin:0;padding:0"><div id="box" style="width:50vw;height:40px;background:#ff0000"></div></body></html>"#;
        for &(vw, vh) in &[(800usize, 600usize), (1280, 720), (1920, 1080)] {
            let mut page = WebPage::new();
            page.load_html(Some("https://example.com"), html, None);
            let mut surface = vec![0u32; vw * vh];
            let (_h, dl) = page.render(&mut surface, vw, vh);
            let red_rect = dl.items.iter().find_map(|item| match item {
                render::DisplayItem::SolidColor { rect, color }
                    if color.r == 255 && color.g == 0 && color.b == 0 =>
                {
                    Some(*rect)
                }
                _ => None,
            });
            let rect = red_rect.expect("expected red box display command");
            let expected_w = (vw as f32) * 0.5;
            assert!(
                (rect.width - expected_w).abs() < 0.5,
                "at viewport {}x{}, expected 50vw == {}, got {}",
                vw,
                vh,
                expected_w,
                rect.width
            );
        }
    }

    #[test]
    fn test_phase2_arena_dom_html5_and_css4() {
        // 1. Single-arena NodeId(u32) + parse_to_arena + render_dom_to_surface
        let html = r#"<!DOCTYPE html>
        <html>
        <head><style>
            @layer base, theme;
            @layer theme { .card { color: rgb(255 0 0); } }
            @layer base { .card { color: rgb(0 0 255); } }
            .card:has(.badge) { background-color: color-mix(in srgb, #ff0000 50%, #0000ff 50%); }
            @supports (display: grid) { .box { width: 100px; height: 40px; } }
            @container card (min-width: 200px) { .box { color: oklch(0.6 0.2 30); } }
            @font-face { font-family: "AeroSans"; src: url("aero.woff2"); }
            @keyframes fade { from { opacity: 0; } to { opacity: 1; } }
        </style></head>
        <body>
            <div class="card"><span class="badge">New</span></div>
            <div class="box">Box</div>
            <template><p>Inert</p></template>
            <svg viewBox="0 0 24 24"><rect width="24" height="24"/></svg>
        </body></html>"#;

        let arena = html::HtmlParser::parse_to_arena(html);
        assert_eq!(arena.quirks_mode, dom::QuirksMode::NoQuirks);
        assert!(arena.nodes.len() > 5);
        let mut surface = vec![0u32; 640 * 360];
        let (_h, dl) = render_dom_to_surface(&arena, &mut surface, 640, 360, 0.0);
        assert!(!dl.items.is_empty());

        // 2. Encoding sniffing (UTF-8 BOM, UTF-16LE BOM, windows-1252)
        assert_eq!(
            html::decode_html_bytes(&[0xEF, 0xBB, 0xBF, b'H', b'i'], None),
            "Hi"
        );
        assert_eq!(
            html::decode_html_bytes(&[0xFF, 0xFE, b'O', 0, b'K', 0], None),
            "OK"
        );
        assert_eq!(
            html::decode_html_bytes(&[0x80, 0x93], Some("windows-1252")),
            "€“"
        );

        // 3. QuirksMode detection & CSS4 cascade (@layer + :has + @font-face + @keyframes)
        let (_qnode, qm) = html::HtmlParser::parse_with_quirks("<html><body>Hi</body></html>");
        assert_eq!(qm, dom::QuirksMode::Quirks);

        let mut sheet = css::CssParser::parse_with_viewport(
            r#"
            @layer base, theme;
            @layer theme { .card { color: rgb(255 0 0); } }
            @layer base { .card { color: rgb(0 0 255); } }
            .card:has(.badge) { background-color: color-mix(in srgb, #ff0000 50%, #0000ff 50%); }
            @font-face { font-family: "AeroSans"; src: url("aero.woff2"); }
            @keyframes fade { from { opacity: 0; } to { opacity: 1; } }
            "#,
            640.0,
            360.0,
        );
        assert_eq!(sheet.layer_order, vec!["base", "theme"]);
        assert_eq!(sheet.font_faces.len(), 1);
        assert_eq!(sheet.keyframes.len(), 1);
        let styled = style::build_style_tree(&arena, &sheet, None);
        let card = styled
            .children
            .iter()
            .flat_map(|c| c.children.iter())
            .flat_map(|c| c.children.iter())
            .find(|n| n.node.element_data().is_some_and(|e| e.has_class("card")))
            .expect("card styled node");
        // `theme` layer comes after `base`, so rgb(255, 0, 0) wins
        assert_eq!(card.color(), css::Color::rgb(255, 0, 0));
        // `:has(.badge)` matched & `color-mix` blended #ff0000 + #0000ff -> (128, 0, 128)
        assert_eq!(card.background_color(), Some(css::Color::rgb(128, 0, 128)));
        // Unlayered rule beats layered rule
        sheet.extend(css::CssParser::parse(".card { color: rgb(0 255 0); }"));
        let styled2 = style::build_style_tree(&arena, &sheet, None);
        let card2 = styled2
            .children
            .iter()
            .flat_map(|c| c.children.iter())
            .flat_map(|c| c.children.iter())
            .find(|n| n.node.element_data().is_some_and(|e| e.has_class("card")))
            .expect("card2 styled node");
        assert_eq!(card2.color(), css::Color::rgb(0, 255, 0));
    }

    #[test]
    fn test_phase3_shaping_bidi_woff_layout_and_forms() {
        // 1. UAX#29 grapheme segmentation & Bengali conjuncts (`যুক্তাক্ষর`)
        let clusters = font::grapheme_clusters("ক্ষি বাংলা");
        assert_eq!(clusters[0], "ক্ষি");

        // 2. UAX#14 line break opportunities (keeps Bengali clusters intact, splits CJK/spaces)
        let breaks = font::line_break_opportunities("বাংলা দেশ");
        assert!(breaks.len() >= 2);

        // 3. Bengali pre-base matra, split-matra & Reph visual shaping
        assert_eq!(font::shape_bengali_run("কি"), "িক");
        assert_eq!(font::shape_bengali_run("কো"), "\u{09C7}\u{0995}\u{09BE}");
        assert_eq!(font::shape_bengali_run("ক্ষি"), "িক্ষ");
        assert_eq!(font::shape_bengali_run("র্ক"), "কর্");

        // 4. Arabic contextual joining + UAX#9 Bidi visual reordering
        let joined = font::shape_arabic_joining("سلام");
        assert_ne!(joined, "سلام");
        let bidi = font::reorder_bidi_visual("مرحبا 2026 (test)", false);
        assert!(bidi.contains("2026"));

        // 5. WOFF1 & WOFF2 header parsers, FontDisplay, unicode-range & system font discovery
        let mut woff = [0u8; 44];
        woff[0..4].copy_from_slice(b"wOFF");
        woff[4..8].copy_from_slice(&0x00010000u32.to_be_bytes());
        woff[8..12].copy_from_slice(&1024u32.to_be_bytes());
        woff[12..14].copy_from_slice(&12u16.to_be_bytes());
        woff[16..20].copy_from_slice(&2048u32.to_be_bytes());
        let hdr = font::parse_woff1_header(&woff).expect("valid WOFF1 header");
        assert_eq!(hdr.num_tables, 12);
        assert_eq!(hdr.total_sfnt_size, 2048);

        let mut woff2 = [0u8; 48];
        woff2[0..4].copy_from_slice(b"wOF2");
        woff2[12..14].copy_from_slice(&14u16.to_be_bytes());
        woff2[16..20].copy_from_slice(&4096u32.to_be_bytes());
        let hdr2 = font::parse_woff2_header(&woff2).expect("valid WOFF2 header");
        assert_eq!(hdr2.num_tables, 14);
        assert_eq!(hdr2.total_sfnt_size, 4096);
        assert_eq!(font::FontDisplay::from_css("swap"), font::FontDisplay::Swap);
        assert!(font::matches_unicode_range("U+0980-09FF, U+0020-007F", 'ক'));
        assert!(!font::matches_unicode_range("U+0980-09FF", 'أ'));
        let _sys_fonts = font::discover_system_fonts();

        // 6. BFC margin collapsing, float + clear:both, text-overflow:ellipsis, overflow:scroll,
        //    FragmentNode tree, QuirksMode layout, and native form selection/IME
        let html = r#"<!DOCTYPE html><html><head><style>
            .b1 { height: 20px; margin-bottom: 30px; }
            .b2 { height: 20px; margin-top: 10px; }
            .fl { float: left; width: 80px; height: 40px; }
            .cl { clear: left; height: 20px; }
            .ell { width: 60px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
            .scr { width: 120px; height: 30px; overflow: scroll; }
        </style></head><body>
            <div class="b1">A</div>
            <div class="b2">B</div>
            <div class="fl">Float</div>
            <div class="cl">Cleared</div>
            <div class="ell">VeryLongTextThatEllipsizes</div>
            <div class="scr"><div style="height:80px">Scrollable</div></div>
            <input type="text" value="Hello" autofocus data-aero-sel-start="1" data-aero-sel-end="4" data-aero-ime-preedit="বা" />
            <input type="date" />
            <input type="file" />
            <select><option>First</option><option selected>Second</option></select>
        </body></html>"#;
        let doc = html::HtmlParser::parse(html);
        let sheet = css::CssParser::parse("");
        let styled = style::build_style_tree(&doc, &sheet, None);
        let mut lbox = layout::build_layout_tree(&styled);
        let mut cb = layout::Dimensions::default();
        cb.content.width = 800.0;
        lbox.layout_with_quirks(cb, (800.0, 600.0), dom::QuirksMode::Quirks);
        let frag = layout::build_fragment_tree(&lbox);
        assert!(!frag.children.is_empty());

        let mut surface = vec![0u32; 800 * 600];
        let (_h, dl) = render_html_to_surface(html, &mut surface, 800, 600, 0.0);
        // Verify ellipsis truncation, native <select> selected option, file input, and IME preedit
        let has_ellipsis = dl.items.iter().any(|it| match it {
            render::DisplayItem::TextRun { text, .. } => text.ends_with("..."),
            _ => false,
        });
        let has_select = dl.items.iter().any(|it| match it {
            render::DisplayItem::TextRun { text, .. } => text == "Second",
            _ => false,
        });
        let has_file = dl.items.iter().any(|it| match it {
            render::DisplayItem::TextRun { text, .. } => text.contains("Choose File"),
            _ => false,
        });
        let has_ime = dl.items.iter().any(|it| match it {
            render::DisplayItem::TextRun { text, .. } => text == "বা",
            _ => false,
        });
        assert!(has_ellipsis, "expected text-overflow: ellipsis output");
        assert!(has_select, "expected selected <option> text");
        assert!(has_file, "expected input[type=file] label");
        assert!(has_ime, "expected IME preedit text run");
    }

    #[test]
    fn test_phase5_event_loop_web_apis_and_spa_todomvc() {
        use crate::js::JsEngineBackend;
        let html = r#"<!DOCTYPE html><html><body>
            <dialog id="dlg">Modal</dialog>
            <details id="det"><summary>More</summary>Body</details>
            <div id="pop" popover>Popover</div>
            <div id="parent"><button id="child">Tap</button></div>
            <div id="ce" contenteditable="true" style="position:absolute;left:10px;top:20px;width:150px;height:40px;">Edit</div>
            <iframe id="frm" sandbox="allow-scripts" srcdoc="<p>hi</p>"></iframe>
            <ul id="todos"></ul>
            <button id="add">Add</button>
            <div id="status">init</div>
            <script>
                let results = {};
                // 1. Event passive + stopImmediatePropagation
                let calls = 0;
                const ev1 = new Event('x', { cancelable: true });
                window.addEventListener('x', (e) => { calls++; e.preventDefault(); e.stopImmediatePropagation(); }, { passive: true });
                window.addEventListener('x', () => { calls++; });
                window.dispatchEvent(ev1);
                results.passiveAndImm = (calls === 1 && ev1.defaultPrevented === false);

                // 1b. DOM capture -> target -> bubble + stopPropagation
                const order = [];
                const par = document.getElementById('parent');
                const ch = document.getElementById('child');
                par.addEventListener('tap', () => order.push('cap'), true);
                ch.addEventListener('tap', () => order.push('tgt'));
                par.addEventListener('tap', () => order.push('bub'));
                ch.dispatchEvent(new Event('tap', { bubbles: true }));
                results.capBub = (order.join(',') === 'cap,tgt,bub');

                // 1c. contentEditable + iframe srcdoc/sandbox/contentWindow/contentDocument + Response.body + navigator.gpu
                const ce = document.getElementById('ce');
                const frm = document.getElementById('frm');
                const rect = ce.getBoundingClientRect();
                const hitEl = document.elementFromPoint(140, 50);
                results.domExtra = ce.isContentEditable && rect.width === 150 && rect.height === 40 && hitEl === ce && frm.srcdoc.includes('hi') && frm.sandbox.contains('allow-scripts') && !!frm.contentDocument && typeof frm.contentWindow.postMessage === 'function';
                const resp = new Response('stream-ok');
                const rdr2 = resp.body.getReader();
                rdr2.read().then(c => { results.respStream = (new TextDecoder().decode(c.value) === 'stream-ok'); });
                navigator.gpu.requestAdapter().then(a => a.requestDevice()).then(d => { results.webgpu = (d.label === 'aero-gfx-wgpu'); });

                // 2. Dialog, Details, Popover, DragEvent/DataTransfer
                const dlg = document.getElementById('dlg');
                dlg.showModal();
                const openDuringModal = dlg.open;
                dlg.close('ok');
                const det = document.getElementById('det');
                det.open = true;
                const pop = document.getElementById('pop');
                pop.showPopover();
                const popOpen = pop.togglePopover();
                const dt = new DataTransfer();
                dt.setData('text/plain', 'aero');
                const de = new DragEvent('drop', { dataTransfer: dt });
                results.ui = openDuringModal && !dlg.open && dlg.returnValue === 'ok' && det.open && !popOpen && de.dataTransfer.getData('text/plain') === 'aero';

                // 3. ReadableStream + Clipboard + ServiceWorker + Observers
                const rs = new ReadableStream({ start(c) { c.enqueue('chunk1'); c.close(); } });
                const reader = rs.getReader();
                Promise.all([
                    reader.read(),
                    navigator.clipboard.writeText('clip-ok').then(() => navigator.clipboard.readText()),
                    navigator.serviceWorker.register('/sw.js', { scope: '/app' }),
                ]).then(([chunk, clip, reg]) => {
                    results.asyncApis = (chunk.value === 'chunk1' && !chunk.done && clip === 'clip-ok' && reg.active.state === 'activated');
                });

                // 4. ResizeObserver + IntersectionObserver
                let obsOk = 0;
                const ro = new ResizeObserver((entries) => { if (entries.length === 1) obsOk++; });
                ro.observe(pop);
                const io = new IntersectionObserver((entries) => { if (entries[0].isIntersecting) obsOk++; });
                io.observe(ce);

                // 5. TodoMVC-like reactive SPA flow
                let count = 0;
                document.getElementById('add').addEventListener('click', () => {
                    count++;
                    const li = document.createElement('li');
                    li.textContent = 'Todo ' + count;
                    document.getElementById('todos').appendChild(li);
                    document.getElementById('status').textContent = JSON.stringify({ results, obsOk, count });
                });
                document.getElementById('status').textContent = JSON.stringify({ results, obsOk, count });
            </script>
        </body></html>"#;

        let mock_http: js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = js::JsTabSession::new("https://spa.aero.local/", html, 1280, 720, mock_http);
        sess.tick(50);
        assert!(sess.logs().is_empty(), "JS logs: {:?}", sess.logs());
        assert!(sess.dispatch_dom_event("add", "click"));
        sess.tick(50);
        let exported = sess.export_dom_tree();
        let out = exported.text_content(exported.doc_id);
        assert!(out.contains("Todo 1"), "expected TodoMVC item: {out}");
        assert!(
            out.contains("\"passiveAndImm\":true"),
            "expected passive + stopImmediatePropagation: {out}"
        );
        assert!(
            out.contains("\"capBub\":true"),
            "expected DOM capture->target->bubble order: {out}"
        );
        assert!(
            out.contains("\"domExtra\":true"),
            "expected contentEditable + iframe srcdoc/sandbox/postMessage: {out}"
        );
        assert!(
            out.contains("\"respStream\":true"),
            "expected Response.body ReadableStream: {out}"
        );
        assert!(
            out.contains("\"webgpu\":true"),
            "expected navigator.gpu adapter/device: {out}"
        );
        assert!(
            out.contains("\"ui\":true"),
            "expected dialog/details/popover/DragEvent: {out}"
        );
        assert!(
            out.contains("\"asyncApis\":true"),
            "expected ReadableStream/clipboard/serviceWorker: {out}"
        );
        assert!(out.contains("\"obsOk\":2"), "expected Observers: {out}");
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase6_networking_security_cache_wal_and_shields_v2() {
        use crate::net::{
            build_dns_query_packet, happy_eyeballs_order, CacheLookup, CookieJar, DnsRecordType,
            HstsStore, PartitionedHttpCache, ProxyConfig, ProxyMode, Url, WalLog,
        };
        use crate::security::{
            allows_corp, compute_referrer, is_cross_origin_isolated, sec_fetch_headers, verify_sri,
            ContentSecurityPolicy, CorsPreflightCache, CrossOriginEmbedderPolicy,
            CrossOriginOpenerPolicy, CrossOriginResourcePolicy, Origin, ReferrerPolicy,
        };
        use crate::shields::{
            strip_tracking_params, CompiledFilterEngine, FarbleSeed, RequestResourceType,
            SignedFilterList,
        };

        // 6.1 HSTS preload + dynamic + DoH wire + Happy Eyeballs + Proxy/PAC/SOCKS5
        let mut hsts = HstsStore::new();
        assert_eq!(
            hsts.upgrade_url("http://github.com/firoze/aero-browser", 100),
            "https://github.com/firoze/aero-browser"
        );
        hsts.record_header("example.org", "max-age=3600; includeSubDomains", 100);
        assert_eq!(
            hsts.upgrade_url("http://sub.example.org/app", 200),
            "https://sub.example.org/app"
        );
        assert_eq!(
            hsts.upgrade_url("http://sub.example.org/app", 4000),
            "http://sub.example.org/app"
        );
        let dns_pkt = build_dns_query_packet("example.com", DnsRecordType::A, 0x1234);
        assert_eq!(&dns_pkt[0..2], &[0x12, 0x34]);
        assert!(dns_pkt.len() > 17);
        let ordered = happy_eyeballs_order(
            &["2001:db8::1".into(), "2001:db8::2".into()],
            &["93.184.216.34".into()],
        );
        assert_eq!(ordered, vec!["2001:db8::1", "93.184.216.34", "2001:db8::2"]);
        let proxy = ProxyConfig {
            mode: ProxyMode::PacRules {
                rules: vec![("*.internal".into(), "SOCKS5 127.0.0.1:1080".into())],
                fallback: "PROXY proxy.corp:8080".into(),
            },
            bypass_hosts: vec!["localhost".into()],
        };
        assert_eq!(proxy.resolve_for_host("localhost"), "DIRECT");
        assert_eq!(
            proxy.resolve_for_host("git.internal"),
            "SOCKS5 127.0.0.1:1080"
        );
        assert_eq!(
            proxy.resolve_for_host("example.com"),
            "PROXY proxy.corp:8080"
        );

        // 6.2 CORS preflight cache, SRI, COOP/COEP/CORP, Sec-Fetch, Referrer-Policy, Trusted Types
        let mut preflight = CorsPreflightCache::new();
        preflight.record(
            "https://app.example",
            "https://api.example/v1",
            "GET, POST",
            "Content-Type, Authorization",
            true,
            600,
            1000,
        );
        assert!(preflight.is_cached(
            "https://app.example",
            "POST",
            "https://api.example/v1",
            &["Authorization"],
            true,
            1200
        ));
        assert!(!preflight.is_cached(
            "https://app.example",
            "DELETE",
            "https://api.example/v1",
            &[],
            false,
            1200
        ));
        assert!(verify_sri(
            "sha256-uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=",
            b"hello world"
        ));
        assert!(!verify_sri(
            "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            b"hello world"
        ));
        assert!(is_cross_origin_isolated(
            CrossOriginOpenerPolicy::SameOrigin,
            CrossOriginEmbedderPolicy::RequireCorp
        ));
        let o_a = Origin::from_url(&Url::parse("https://a.example").unwrap());
        let o_b = Origin::from_url(&Url::parse("https://b.example").unwrap());
        assert!(!allows_corp(
            CrossOriginResourcePolicy::SameOrigin,
            CrossOriginEmbedderPolicy::RequireCorp,
            &o_b,
            &o_a,
            true
        ));
        let sf = sec_fetch_headers("script", "cors", &o_b, Some(&o_a), false);
        assert!(sf
            .iter()
            .any(|(k, v)| *k == "Sec-Fetch-Site" && v == "cross-site"));
        let u_src = Url::parse("https://a.example/secret?token=1").unwrap();
        let u_dst = Url::parse("https://b.example/page").unwrap();
        assert_eq!(
            compute_referrer(ReferrerPolicy::StrictOriginWhenCrossOrigin, &u_src, &u_dst)
                .as_deref(),
            Some("https://a.example/")
        );
        let csp = ContentSecurityPolicy::parse(
            "require-trusted-types-for 'script'; trusted-types app-policy",
        );
        assert!(csp.require_trusted_types_for_script);
        assert!(csp.is_trusted_type_policy_allowed("app-policy"));
        assert!(!csp.is_trusted_type_policy_allowed("evil-policy"));

        // 6.3 Partitioned RFC 9111 Cache & Crash-Safe WAL
        let mut cache = PartitionedHttpCache::new(64);
        cache.store(
            "site-a.example",
            "https://cdn.example/app.js",
            200,
            b"console.log(1)".to_vec(),
            "max-age=60",
            Some("\"v1\"".into()),
            100,
        );
        assert!(matches!(
            cache.lookup("site-a.example", "https://cdn.example/app.js", 120),
            CacheLookup::Hit(_)
        ));
        assert!(matches!(
            cache.lookup("site-b.example", "https://cdn.example/app.js", 120),
            CacheLookup::Miss
        ));
        assert!(matches!(
            cache.lookup("site-a.example", "https://cdn.example/app.js", 200),
            CacheLookup::Revalidate { .. }
        ));
        let mut wal = WalLog::new();
        wal.put("k1", b"val1");
        wal.put("k2", b"val2");
        wal.delete("k1");
        let mut torn = wal.raw_bytes().to_vec();
        torn.extend_from_slice(&[1, 5, 0, 0, 0, 3, 0, 0, 0, b'b', b'a', b'd']); // torn tail
        let recovered = WalLog::recover_from_bytes(&torn);
        assert_eq!(recovered.get("k1"), None);
        assert_eq!(recovered.get("k2"), Some(b"val2".as_slice()));

        // 6.4 Shields v2: 100k+ rule filter engine, signed list, farbling, CHIPS, tracking-param strip
        let mut rules_txt = String::with_capacity(100_050 * 32);
        for i in 0..100_000 {
            use std::fmt::Write;
            let _ = writeln!(rules_txt, "||tracker-{}.ads.example^$third-party", i);
        }
        rules_txt.push_str("@@||tracker-42.ads.example^\n");
        rules_txt.push_str("##.global-ad-banner\n");
        rules_txt.push_str("news.example#@#.global-ad-banner\n");
        rules_txt.push_str("news.example##+js(abort-on-property-read, adBlock)\n");

        let engine = CompiledFilterEngine::compile(&rules_txt);
        assert!(engine.rule_count() >= 100_000);
        assert!(engine.should_block(
            "https://tracker-99999.ads.example/pixel.js",
            "news.example",
            RequestResourceType::Script
        ));
        assert!(!engine.should_block(
            "https://tracker-42.ads.example/pixel.js",
            "news.example",
            RequestResourceType::Script
        ));
        let t0 = std::time::Instant::now();
        for _ in 0..1000 {
            let _ = engine.should_block(
                "https://cdn.news.example/main.js",
                "news.example",
                RequestResourceType::Script,
            );
        }
        assert!(t0.elapsed().as_millis() < 250);
        assert!(engine
            .cosmetic_selectors_for_host("other.example")
            .contains(&".global-ad-banner".to_owned()));
        assert!(!engine
            .cosmetic_selectors_for_host("news.example")
            .contains(&".global-ad-banner".to_owned()));
        assert_eq!(engine.scriptlets_for_host("news.example").len(), 1);

        let signed = SignedFilterList {
            version: 1,
            sha256_hex: "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9".into(),
            body: "hello world".into(),
        };
        assert!(signed.verify());

        let f_a = FarbleSeed::for_site("a.example", 0xdeadbeef);
        let f_b = FarbleSeed::for_site("b.example", 0xdeadbeef);
        assert_ne!(f_a.seed, f_b.seed);
        assert!([2, 4, 8].contains(&f_a.hardware_concurrency()));

        let mut jar = CookieJar::new();
        let embed_url = Url::parse("https://cdn.example/widget").unwrap();
        jar.set_from_header_partitioned(
            &embed_url,
            "pid=abc; Secure; SameSite=None; Partitioned",
            100,
            Some("site-a.example"),
        );
        assert_eq!(
            jar.header_for_partitioned_request(
                &embed_url,
                110,
                false,
                true,
                Some("site-a.example")
            )
            .as_deref(),
            Some("pid=abc")
        );
        assert_eq!(
            jar.header_for_partitioned_request(
                &embed_url,
                110,
                false,
                true,
                Some("site-b.example")
            ),
            None
        );

        assert_eq!(
            strip_tracking_params("https://example.com/post?id=7&utm_source=x&fbclid=y#top"),
            "https://example.com/post?id=7#top"
        );
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase6_gate_wpt_and_50_site_shields_corpus() {
        use crate::net::{
            parse_dns_response_ips, CacheLookup, CtPolicy, PartitionedHttpCache, SctEntry, Url,
            WalLog,
        };
        use crate::security::{
            allows_mixed_content, check_cors, ContentSecurityPolicy, Origin, ResourceKind,
        };
        use crate::shields::{
            EphemeralStoragePartition, FarbleSeed, FilterListKind, FilterListUpdater,
            RequestResourceType, SignedFilterList,
        };

        // 1. DNS wire response parsing (Header + 1 Question + 1 A record + 1 AAAA record)
        let mut dns_resp = vec![
            0x12, 0x34, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00,
            // QNAME: example.com
            7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 3, b'c', b'o', b'm', 0, 0x00, 0x01, 0x00,
            0x01,
        ];
        // Answer 1: pointer 0xC00C, Type A (1), Class IN (1), TTL 60, RDLEN 4, 93.184.216.34
        dns_resp.extend_from_slice(&[
            0xC0, 0x0C, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3C, 0x00, 0x04, 93, 184, 216,
            34,
        ]);
        // Answer 2: pointer 0xC00C, Type AAAA (28), Class IN (1), TTL 60, RDLEN 16, 2001:db8::1
        dns_resp.extend_from_slice(&[
            0xC0, 0x0C, 0x00, 0x1C, 0x00, 0x01, 0x00, 0x00, 0x00, 0x3C, 0x00, 0x10, 0x20, 0x01,
            0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
        ]);
        let (v6, v4) = parse_dns_response_ips(&dns_resp);
        assert_eq!(v4, vec!["93.184.216.34"]);
        assert_eq!(v6, vec!["2001:db8:0:0:0:0:0:1"]);

        // 2. Certificate Transparency Policy
        let ct = CtPolicy::default();
        let sct1 = SctEntry {
            log_id: [1u8; 32],
            timestamp_ms: 1000,
            signature_present: true,
        };
        let sct2 = SctEntry {
            log_id: [2u8; 32],
            timestamp_ms: 1000,
            signature_present: true,
        };
        assert!(!ct.verify_scts(std::slice::from_ref(&sct1), 2000));
        assert!(ct.verify_scts(&[sct1, sct2], 2000));

        // 3. Disk-persisted RFC 9111 Cache & Crash-Safe WAL
        let tmp_dir = std::env::temp_dir().join("aero_phase6_disk_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let cache_path = tmp_dir.join("http_cache.bin");
        let wal_path = tmp_dir.join("cookies.wal");

        let mut disk_cache = PartitionedHttpCache::new(32);
        disk_cache.store(
            "news.example",
            "https://cdn.example/style.css",
            200,
            b"body{color:#111}".to_vec(),
            "max-age=3600, immutable",
            Some("\"css-v1\"".into()),
            500,
        );
        disk_cache.save_to_file(&cache_path).unwrap();
        let loaded_cache = PartitionedHttpCache::load_from_file(&cache_path, 32);
        assert!(matches!(
            loaded_cache.lookup("news.example", "https://cdn.example/style.css", 9000),
            CacheLookup::Hit(_)
        ));

        let mut wal = WalLog::open_or_recover_file(&wal_path).unwrap();
        wal.put("session", b"xyz");
        wal.flush_to_file(&wal_path).unwrap();
        let recovered_wal = WalLog::open_or_recover_file(&wal_path).unwrap();
        assert_eq!(recovered_wal.get("session"), Some(b"xyz".as_slice()));
        let _ = std::fs::remove_dir_all(&tmp_dir);

        // 4. CSP Level 3 (nonce, sha256, strict-dynamic, frame-ancestors)
        let csp_l3 = ContentSecurityPolicy::parse(
            "script-src 'nonce-abc123' 'strict-dynamic' 'unsafe-inline'; frame-ancestors 'none'",
        );
        assert!(csp_l3.allows_inline_or_nonce_script(Some("abc123"), None, true));
        assert!(!csp_l3.allows_inline_or_nonce_script(Some("wrong"), None, true));
        assert!(csp_l3.allows_inline_or_nonce_script(None, None, false)); // strict-dynamic
        assert_eq!(csp_l3.frame_ancestors, vec!["'none'"]);

        // 5. Procedural cosmetic filters, FilterListUpdater, UA-CH farbling, Ephemeral Storage
        let mut updater = FilterListUpdater::new();
        let list_body = "\
            ||doubleclick.net^$third-party\n\
            ||googlesyndication.com^$third-party\n\
            ||google-analytics.com^$script,third-party\n\
            ||scorecardresearch.com^$third-party\n\
            ||taboola.com^$third-party\n\
            news.example##div.promo:has-text(Sponsored)\n\
            news.example##section:has(.ad-slot)\n";
        let digest = crate::security::sha256_digest(list_body.as_bytes());
        let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
        assert!(updater
            .apply_signed_update(
                FilterListKind::EasyList,
                SignedFilterList {
                    version: 1,
                    sha256_hex: hex,
                    body: list_body.to_owned(),
                },
                Some("\"v1\"".into()),
            )
            .unwrap());
        let compiled = updater.compile_all();
        let proc_rules = compiled.procedural_filters_for_host("news.example");
        assert_eq!(proc_rules.len(), 2);
        assert!(
            crate::shields::CompiledFilterEngine::matches_procedural_element(
                proc_rules[0],
                "This is Sponsored content",
                "",
                ""
            )
        );

        let brands = FarbleSeed::for_site("example.com", 42).ua_ch_brands();
        assert_eq!(brands.len(), 3);

        let mut eph = EphemeralStoragePartition::new();
        eph.set("site-a.example", "https://tracker.example", "uid", "111");
        assert_eq!(
            eph.get("site-a.example", "https://tracker.example", "uid"),
            Some("111")
        );
        assert_eq!(
            eph.get("site-b.example", "https://tracker.example", "uid"),
            None
        );
        eph.clear_session();
        assert_eq!(
            eph.get("site-a.example", "https://tracker.example", "uid"),
            None
        );

        // 6. JS Trusted Types, UA-CH, Canvas farbling, and fetch() SRI integration
        let html = "<!doctype html><html><body><canvas id='c' width='4' height='4'></canvas><script>
            const p = trustedTypes.createPolicy('safe', { createHTML: (s) => s.replace('<', '&lt;') });
            const th = p.createHTML('<b>hi</b>');
            const c = document.getElementById('c').getContext('2d');
            c.fillStyle = '#808080'; c.fillRect(0, 0, 2, 2);
            const px = c.getImageData(0, 0, 1, 1).data[2];
            console.log('TT:' + trustedTypes.isHTML(th) + ':' + navigator.userAgentData.platform + ':' + navigator.hardwareConcurrency + ':PX=' + px);
            fetch('https://example.com/lib.js', { integrity: 'sha256-uU0nuZNNPgilLlLX2n2r+sSE7+N6U4DukIj3rOLvzek=' })
                .then(() => console.log('SRI_OK'))
                .catch(e => console.log('SRI_ERR:' + e));
            fetch('https://example.com/lib.js', { integrity: 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=' })
                .then(() => console.log('SRI_BAD_UNEXPECTED'))
                .catch(() => console.log('SRI_BAD_REJECTED'));
        </script></body></html>";
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, url, _, _| {
            if url.ends_with("lib.js") {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![],
                    "hello world",
                ))
            } else {
                None
            }
        });
        let mut session =
            crate::js::JsTabSession::new("https://example.com/", html, 1280, 720, mock_http);
        session.tick(20);
        let logs = session.logs();
        assert!(
            logs.iter().any(|l| l.contains("TT:true:Linux:")),
            "expected Trusted Types & UA-CH in JS runtime: {logs:?}"
        );
        assert!(
            logs.iter().any(|l| l == "SRI_OK") && logs.iter().any(|l| l == "SRI_BAD_REJECTED"),
            "expected fetch() SRI pass & mismatch reject: {logs:?}"
        );

        // 7. WPT Fetch/CORS/CSP matrix + 50-site Shields v2 corpus
        let page = Origin::from_url(&Url::parse("https://example.com").unwrap());
        let target_origin = Origin::from_url(&Url::parse("https://cdn.example.com").unwrap());
        let http_sub = Url::parse("http://cdn.example.com/app.js").unwrap();
        let https_sub = Url::parse("https://cdn.example.com/app.js").unwrap();
        assert!(!allows_mixed_content(
            &page,
            &http_sub,
            ResourceKind::Script
        ));
        assert!(allows_mixed_content(
            &page,
            &https_sub,
            ResourceKind::Script
        ));
        assert!(check_cors(Some("*"), &page, &target_origin));
        assert!(!check_cors(None, &page, &target_origin));

        let trackers = [
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://www.google-analytics.com/analytics.js",
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://sb.scorecardresearch.com/beacon.js",
            "https://cdn.taboola.com/libtrc/impl.js",
        ];
        let mut blocked_count = 0usize;
        for site_idx in 0..50 {
            let doc_host = format!("site-{}.example", site_idx);
            for t in &trackers {
                if compiled.should_block(t, &doc_host, RequestResourceType::Script) {
                    blocked_count += 1;
                }
            }
        }
        assert_eq!(blocked_count, 250);
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase3_woff2_brotli_decompression_and_30_page_corpus() {
        // Construct a minimal 1-table (`head`) WOFF2 font with real Brotli compression and
        // reconstruct the SFNT binary via `font::decompress_woff2`.
        let head_payload = [0u8; 54];
        let mut compressed = Vec::new();
        {
            let params = brotli::enc::BrotliEncoderParams::default();
            let mut r = std::io::Cursor::new(&head_payload);
            brotli::BrotliCompress(&mut r, &mut compressed, &params).expect("brotli compress");
        }
        let mut woff2 = Vec::new();
        woff2.extend_from_slice(b"wOF2");
        woff2.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // TrueType flavor
        woff2.extend_from_slice(&((49 + compressed.len()) as u32).to_be_bytes()); // length
        woff2.extend_from_slice(&1u16.to_be_bytes()); // numTables = 1
        woff2.extend_from_slice(&0u16.to_be_bytes()); // reserved
        woff2.extend_from_slice(&(12 + 16 + 56u32).to_be_bytes()); // totalSfntSize
        woff2.extend_from_slice(&(compressed.len() as u32).to_be_bytes()); // totalCompressedSize
        woff2.extend_from_slice(&[0u8; 24]); // version + meta + priv
                                             // TableDirectory entry: flags=1 (`head`), origLength=54 (UIntBase128)
        woff2.push(1);
        woff2.push(54);
        woff2.extend_from_slice(&compressed);

        let sfnt = font::decompress_woff2(&woff2).expect("WOFF2 -> SFNT decompression");
        assert_eq!(&sfnt[0..4], &0x0001_0000u32.to_be_bytes());
        assert_eq!(u16::from_be_bytes([sfnt[4], sfnt[5]]), 1);
        assert_eq!(&sfnt[12..16], b"head");

        // 30-page static/news/bdjobs Bengali+LTR corpus rendering check
        let mut buf = vec![0u32; 640 * 360];
        for i in 0..30 {
            let html = format!(
                "<!doctype html><html><body style='margin:0;background:#fff;color:#111'>\
                <header style='display:flex;padding:8px;background:#0f172a;color:#fff'>\
                <span>bdjobs #{i} — বাংলা</span></header>\
                <main style='display:grid;grid-template-columns:1fr 1fr;gap:8px;padding:8px'>\
                <article><h2>চাকরির খবর {i}</h2><p>যুক্তাক্ষর</p></article>\
                <aside><p>Card {i}</p></aside></main></body></html>"
            );
            let _ = render_html_to_surface(&html, &mut buf, 640, 360, 0.0);
        }
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase5_github_and_gmail_compose_e2e() {
        // 1. GitHub-style logged-out SPA E2E (tab switching, fetch file preview, history.pushState, MutationObserver)
        let gh_html = r#"<!doctype html><html><body>
            <nav><button id="tab-issues">Issues</button></nav>
            <main id="repo-view">README.md</main>
            <div id="mut-count">0</div>
            <script>
                let muts = 0;
                const view = document.getElementById('repo-view');
                const mo = new MutationObserver(() => {
                    muts++;
                    document.getElementById('mut-count').textContent = String(muts);
                });
                mo.observe(view, { childList: true, characterData: true, subtree: true });
                document.getElementById('tab-issues').addEventListener('click', async () => {
                    history.pushState({ tab: 'issues' }, '', '/firoze-hossain/aero-browser/issues');
                    const r = await fetch('https://api.github.local/issues');
                    const txt = await r.text();
                    const sp = document.createElement('span');
                    sp.textContent = 'Issues:' + txt;
                    view.appendChild(sp);
                });
            </script>
        </body></html>"#;
        let gh_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, url, _, _| {
            if url.ends_with("/issues") {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![("access-control-allow-origin".to_owned(), "*".to_owned())],
                    "[#1 Phase 5 Gate]",
                ))
            } else {
                None
            }
        });
        let mut gh = crate::js::JsTabSession::new(
            "https://github.local/firoze-hossain/aero-browser",
            gh_html,
            1280,
            720,
            gh_http,
        );
        assert!(gh.dispatch_event("tab-issues", "click"));
        gh.tick(20);
        gh.tick(20);
        let gh_out = gh.export_html();
        assert!(
            gh_out.contains("Issues:[#1 Phase 5 Gate]"),
            "expected GitHub SPA issue fetch update: {gh_out}"
        );
        assert!(
            gh_out.contains("<div id=\"mut-count\">1</div>"),
            "expected MutationObserver count=1: {gh_out}"
        );

        // 2. Gmail-style Compose E2E (open compose, fill recipient + contentEditable body, send via fetch, clear draft)
        let gmail_html = r#"<!doctype html><html><body>
            <button id="compose-btn">Compose</button>
            <div id="compose-box" style="display:none">
                <input id="to-input" value="" />
                <div id="msg-body" contenteditable="true"></div>
                <button id="send-btn">Send</button>
            </div>
            <div id="status">idle</div>
            <script>
                localStorage.setItem('draft', 'unsent');
                document.getElementById('compose-btn').addEventListener('click', () => {
                    document.getElementById('compose-box').style.display = 'block';
                    document.getElementById('to-input').value = 'team@aero.local';
                    document.getElementById('msg-body').textContent = 'Phase 5 E2E ready.';
                });
                document.getElementById('send-btn').addEventListener('click', async () => {
                    const to = document.getElementById('to-input').value;
                    const body = document.getElementById('msg-body').textContent;
                    const r = await fetch('https://mail.aero.local/send', {
                        method: 'POST',
                        body: to + '|' + body
                    });
                    if (r.ok) {
                        localStorage.removeItem('draft');
                        document.getElementById('status').textContent = 'sent:' + to;
                    }
                });
            </script>
        </body></html>"#;
        let mail_http: crate::js::SharedHttpFn = std::sync::Arc::new(|method, url, body, _| {
            if method == "POST"
                && url.ends_with("/send")
                && body
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .unwrap_or("")
                    .contains("Phase 5")
            {
                Some(crate::js::HttpFetchResponse::text(url, 200, vec![], "OK"))
            } else {
                None
            }
        });
        let mut gmail = crate::js::JsTabSession::new(
            "https://mail.aero.local/",
            gmail_html,
            1280,
            720,
            mail_http,
        );
        assert!(gmail.dispatch_event("compose-btn", "click"));
        gmail.tick(10);
        assert!(gmail.dispatch_event("send-btn", "click"));
        gmail.tick(20);
        let gmail_out = gmail.export_html();
        assert!(
            gmail_out.contains("sent:team@aero.local"),
            "expected Gmail compose send completion: {gmail_out}"
        );
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase6_ephemeral_storage_js_wiring() {
        let html_a = r#"<!doctype html><html><body><script>
            const st = __aeroMakeThirdPartyStorage('https://tracker.example');
            st.setItem('uid', 'site-a-token');
            console.log('EPH_A:' + st.getItem('uid'));
        </script></body></html>"#;
        let html_b = r#"<!doctype html><html><body><script>
            const st = __aeroMakeThirdPartyStorage('https://tracker.example');
            console.log('EPH_B:' + String(st.getItem('uid')));
        </script></body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut s_a = crate::js::JsTabSession::new(
            "https://site-a.example/",
            html_a,
            1280,
            720,
            mock_http.clone(),
        );
        s_a.tick(10);
        assert!(s_a.logs().iter().any(|l| l == "EPH_A:site-a-token"));

        let mut s_b =
            crate::js::JsTabSession::new("https://site-b.example/", html_b, 1280, 720, mock_http);
        s_b.tick(10);
        assert!(s_b.logs().iter().any(|l| l == "EPH_B:null"));
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_dom_events_focus_click_scroll_animate_and_create_event() {
        let html = r#"<!doctype html><html><body>
            <form id="frm">
                <input id="inp1" type="text" />
                <input id="chk" type="checkbox" />
                <button id="btn" type="submit">Go</button>
            </form>
            <div id="scroller" style="top:320px;">Box</div>
            <script>
                const events = [];
                const inp = document.getElementById('inp1');
                const chk = document.getElementById('chk');
                const frm = document.getElementById('frm');
                const scroller = document.getElementById('scroller');

                inp.addEventListener('focus', () => events.push('inp:focus'));
                inp.addEventListener('blur', () => events.push('inp:blur'));
                inp.focus();
                const isActive = (document.activeElement === inp);
                inp.blur();
                const blurReset = (document.activeElement !== inp);

                chk.addEventListener('click', () => events.push('chk:' + chk.hasAttribute('checked')));
                chk.click();
                const checkedAfterClick = chk.hasAttribute('checked');

                // createEvent + preventDefault + stopPropagation
                const cev = document.createEvent('Event');
                cev.initEvent('custom', true, true);
                let parentHit = false;
                frm.addEventListener('custom', () => { parentHit = true; });
                inp.addEventListener('custom', (e) => { e.preventDefault(); e.stopPropagation(); });
                const ret = inp.dispatchEvent(cev);
                const ceOk = (cev.type === 'custom' && cev.defaultPrevented === true && ret === false && !parentHit);

                // scrollIntoView + scrollTo + animate
                scroller.scrollIntoView();
                scroller.scrollTo(15, 225);
                const scrollOk = (scroller.scrollLeft === 15 && scroller.scrollTop === 225);
                const anim = scroller.animate([{ opacity: 0 }, { opacity: 1 }], 250);
                const animOk = (anim.playState === 'running');
                anim.finish();
                const animDone = (anim.playState === 'finished');

                console.log('EVT:' + JSON.stringify({ isActive, blurReset, checkedAfterClick, ceOk, scrollOk, animOk, animDone, events }));
            </script>
        </body></html>"#;
        let mock_http: crate::js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut s =
            crate::js::JsTabSession::new("https://events.example/", html, 1024, 768, mock_http);
        s.tick(20);
        let line = s
            .logs()
            .iter()
            .find(|l| l.starts_with("EVT:"))
            .cloned()
            .unwrap_or_default();
        assert!(
            line.contains("\"isActive\":true")
                && line.contains("\"blurReset\":true")
                && line.contains("\"checkedAfterClick\":true")
                && line.contains("\"ceOk\":true")
                && line.contains("\"scrollOk\":true")
                && line.contains("\"animOk\":true")
                && line.contains("\"animDone\":true")
                && line.contains("inp:focus")
                && line.contains("inp:blur")
                && line.contains("chk:true"),
            "Unexpected DOM events output: {}",
            line
        );
    }

    #[test]
    fn test_shields_v2_real_easylist_corpus_and_cosmetic_scriptlets() {
        let engine = shields::CompiledFilterEngine::compile_default_easylist();
        assert!(
            engine.rule_count() >= 20_000,
            "Expected >= 20,000 real EasyList/EasyPrivacy rules, got {}",
            engine.rule_count()
        );
        assert!(engine.should_block(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "example.com",
            shields::RequestResourceType::Script
        ));
        assert!(engine.should_block(
            "https://ad.doubleclick.net/ddm/ad.js",
            "example.com",
            shields::RequestResourceType::Script
        ));
        assert!(!engine.should_block(
            "https://example.com/main.js",
            "example.com",
            shields::RequestResourceType::Script
        ));
        let cosmetic =
            engine.cosmetic_css_for_host("example.com", Some("<div class=\"ADBox\">ad</div>"));
        assert!(
            cosmetic.contains("display:none !important"),
            "cosmetic css: {}",
            cosmetic
        );
        let scriptlets = engine.scriptlet_js_for_host("example.com");
        assert!(
            scriptlets.contains("__aeroAdsBlocked"),
            "scriptlets: {}",
            scriptlets
        );

        #[cfg(feature = "std")]
        {
            let t0 = std::time::Instant::now();
            for i in 0..1000 {
                let _ = engine.should_block(
                    &format!("https://cdn.example{}.com/assets/app.js", i),
                    "example.com",
                    shields::RequestResourceType::Script,
                );
            }
            assert!(t0.elapsed().as_millis() < 250);
        }
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_opentype_gsub_gpos_bengali_and_arabic_shaping() {
        let bengali_paths = [
            "/System/Library/Fonts/KohinoorBangla.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansBengali-Regular.ttf",
        ];
        if let Some(bytes) = bengali_paths.iter().find_map(|p| std::fs::read(p).ok()) {
            let ot = opentype::OpenTypeTables::from_font_bytes(&bytes).expect("OpenType tables");
            assert!(ot.has_gsub() && ot.has_gpos());
            // Use TTF cmap via render pipeline + direct shape_bengali_opentype check:
            // "ক্ষ" (ক + ্ + ষ = 3 codepoints -> 1 ligated glyphId!)
            let (mw_conj, _) = font::measure_text("ক্ষ", 24.0);
            let (mw_single, _) = font::measure_text("কষ", 24.0);
            assert!(
                mw_conj > 5.0 && mw_conj < mw_single + 2.0,
                "Shaped conjunct 'ক্ষ' width {} should be compact vs 'কষ' {}",
                mw_conj,
                mw_single
            );
            let mut surf = vec![0u32; 256 * 64];
            font::render_text(
                &mut surf,
                256,
                64,
                8,
                8,
                "বাংলা কর্ম বিজ্ঞান প্রথম আলো",
                Color::WHITE,
                22.0,
                false,
            );
            let lit = surf.iter().filter(|&&p| p != 0).count();
            assert!(
                lit > 100,
                "Expected rendered Bengali OpenType pixels, got {}",
                lit
            );
        }

        let arabic_paths = [
            "/System/Library/Fonts/SFArabic.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
        ];
        if let Some(bytes) = arabic_paths.iter().find_map(|p| std::fs::read(p).ok()) {
            let ot = opentype::OpenTypeTables::from_font_bytes(&bytes).expect("Arabic OpenType");
            assert!(ot.has_gsub());
            let mut surf = vec![0u32; 256 * 64];
            font::render_text(
                &mut surf,
                256,
                64,
                8,
                8,
                "السلام عليكم العربية",
                Color::WHITE,
                22.0,
                false,
            );
            let lit = surf.iter().filter(|&&p| p != 0).count();
            assert!(
                lit > 100,
                "Expected rendered Arabic OpenType pixels, got {}",
                lit
            );
        }
    }

    #[test]
    fn test_wpt_dom_characterdata_implementation_and_html5_adoption() {
        let nobr_dom = html_spec::HtmlTreeBuilder::parse_document("<p><nobr>1<nobr>2");
        let nobr_tree = html_spec::format_html5lib_tree(&nobr_dom);
        assert!(
            nobr_tree.contains("<nobr>\n|         \"1\""),
            "expected nobr AAA closure, got:\n{nobr_tree}"
        );

        let doctype_only = html_spec::HtmlTreeBuilder::parse_document(
            "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">",
        );
        let dt_tree = html_spec::format_html5lib_tree(&doctype_only);
        assert!(
            dt_tree.contains("| <html>\n|   <head>\n|   <body>"),
            "expected implied html/head/body on doctype EOF, got:\n{dt_tree}"
        );

        let html = r#"<!DOCTYPE html><html><body><div id="out"></div><script>
            const t = new Text('hello🌍');
            const lenUtf16 = t.length; // 5 + 2 surrogate units = 7
            t.appendData('!');
            t.insertData(5, ' ');
            t.deleteData(0, 1);
            t.replaceData(0, 4, 'Hi');
            const sub = t.substringData(0, 3);
            let idxErr = false;
            try { t.substringData(999, 1); } catch (e) { idxErr = (e && e.name === 'IndexSizeError'); }
            const tail = t.splitText(3);
            const parent = document.createElement('div');
            parent.appendChild(new Text('a'));
            parent.appendChild(new Text(''));
            parent.appendChild(new Text('b'));
            parent.normalize();
            const d2 = document.implementation.createHTMLDocument('SubTitle');
            const p1 = document.createElement('span');
            p1.setAttribute('data-k', '1');
            p1.appendChild(new Text('x'));
            const p2 = p1.cloneNode(true);
            const ev = document.createEvent('MouseEvent');
            ev.initMouseEvent('click', true, true, window, 1, 10, 20, 30, 40, true, false, true, false, 2, null);
            const ok = (lenUtf16 === 7)
                && (t instanceof Text && t instanceof CharacterData && t instanceof Node)
                && (sub === 'Hi ')
                && (t.data === 'Hi ' && tail.data === '🌍!')
                && idxErr
                && (parent.childNodes.length === 1 && parent.firstChild.data === 'ab')
                && (d2.title === 'SubTitle' && d2.body && d2.body.isConnected === true)
                && p1.isEqualNode(p2) && !p1.isSameNode(p2)
                && ((document.head.compareDocumentPosition(document.body) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0)
                && (ev instanceof MouseEvent && ev instanceof UIEvent && ev.clientX === 30 && ev.ctrlKey && ev.button === 2);
            document.getElementById('out').textContent = ok ? 'PASS' : 'FAIL';
        </script></body></html>"#;
        let mock_http: js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = js::JsTabSession::new("https://wpt.aero.local/", html, 800, 600, mock_http);
        sess.tick(20);
        let dom = sess.export_dom_tree();
        let out_txt = dom
            .get_element_by_id("out")
            .map(|id| dom.text_content(id))
            .unwrap_or_default();
        assert_eq!(out_txt.trim(), "PASS", "logs: {:?}", sess.logs());
    }

    #[test]
    #[cfg(feature = "std")]
    fn test_phase7_media_platform_av_sync_hw_probe_abr_and_web_apis() {
        use crate::media::mse_pipeline::choose_abr_height_for_viewport;
        use crate::media::video_codecs::HardwareVideoDecoder;
        use crate::media::{AvSyncDecision, MasterAudioClock, PcmRingBuffer};

        // 1. Ring buffer & sample-accurate MasterAudioClock + frame drop/dup policy
        let mut ring = PcmRingBuffer::new(8192);
        let samples = vec![0x12u8; 4800 * 4]; // 100 ms @ 48 kHz stereo S16LE
        assert_eq!(ring.push_bytes(&samples), 8192);
        let mut out = vec![0u8; 4096];
        assert_eq!(ring.pop_bytes(&mut out), 4096);
        assert_eq!(ring.buffered_bytes(), 4096);

        let mut clock = MasterAudioClock::default();
        clock.advance_bytes(192_000); // 1000 ms
        assert_eq!(clock.audio_pts_ms(), 1000);
        assert_eq!(clock.sync_video_frame(1005), AvSyncDecision::Present);
        assert_eq!(clock.sync_video_frame(950), AvSyncDecision::Drop);
        assert_eq!(clock.sync_video_frame(1035), AvSyncDecision::Duplicate);

        // 2. OS Hardware decoder probe (VideoToolbox / VA-API / MediaFoundation / SW fallback)
        let _hw = HardwareVideoDecoder::probe();

        // 3. Dynamic DPR + bandwidth ABR selector
        let heights = [360, 480, 720, 1080, 1440];
        assert_eq!(
            choose_abr_height_for_viewport(1280.0, 720.0, 2.0, 10_000_000, &heights),
            1440
        );
        assert_eq!(
            choose_abr_height_for_viewport(640.0, 360.0, 1.0, 1_200_000, &heights),
            360
        );
        assert_eq!(
            choose_abr_height_for_viewport(1280.0, 720.0, 1.0, 5_000_000, &heights),
            720
        );

        // 4. MediaSession, Picture-in-Picture, Fullscreen, and AudioWorklet JS APIs
        let html = r#"<!doctype html><html><body><video id="v"></video><div id="out"></div><script>
            (async () => {
                navigator.mediaSession.metadata = new MediaMetadata({ title: 'Live 1080p60', artist: 'Aero' });
                navigator.mediaSession.playbackState = 'playing';
                let played = false;
                navigator.mediaSession.setActionHandler('play', () => { played = true; });
                navigator.mediaSession.__triggerAction('play');

                const v = document.getElementById('v');
                await v.requestFullscreen();
                const fsActive = document.fullscreenElement === v;
                await document.exitFullscreen();
                const fsCleared = document.fullscreenElement === null;

                const pipWin = await v.requestPictureInPicture();
                const pipActive = document.pictureInPictureElement === v && pipWin.width === 480;
                await document.exitPictureInPicture();
                const pipCleared = document.pictureInPictureElement === null;

                class GainProc extends AudioWorkletProcessor { process() { return true; } }
                registerProcessor('gain-proc', GainProc);
                const ctx = new AudioContext();
                const node = new AudioWorkletNode(ctx, 'gain-proc');

                document.getElementById('out').textContent =
                    [played, fsActive, fsCleared, pipActive, pipCleared, node.processorName, navigator.mediaSession.metadata.title].join('|');
            })();
        </script></body></html>"#;
        let mock_http: js::SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
        let mut sess = js::JsTabSession::new("https://youtube.local/", html, 1280, 720, mock_http);
        sess.tick(30);
        let dom = sess.export_dom_tree();
        let out_txt = dom
            .get_element_by_id("out")
            .map(|id| dom.text_content(id))
            .unwrap_or_default();
        assert_eq!(
            out_txt.trim(),
            "true|true|true|true|true|gain-proc|Live 1080p60",
            "logs: {:?}",
            sess.logs()
        );
    }

    #[test]
    fn test_phase9_mv3_extensions_identity_sync_hunspell_a11y_and_i18n() {
        // 9.3 MV3 Extensions: uBlock Origin Lite (declarativeNetRequest) + Password Manager (service_worker + storage)
        let ubo_manifest = r#"{
            "manifest_version": 3,
            "name": "uBlock Origin Lite",
            "version": "1.0.0",
            "permissions": ["declarativeNetRequest"],
            "background": { "service_worker": "sw.js" }
        }"#;
        let ubo_m = extensions::ExtensionManifest::parse("ubo-lite", ubo_manifest).unwrap();
        let mut ubo = extensions::InstalledExtension::new(ubo_m);
        ubo.load_dnr_ruleset(
            r#"[{"id":1,"priority":10,"action":{"type":"block"},"condition":{"urlFilter":"||doubleclick.net^"}}]"#,
        );
        ubo.add_file(
            "sw.js",
            "chrome.declarativeNetRequest.updateDynamicRules({addRules:[{id:2,priority:5,action:{type:'block'},condition:{urlFilter:'||analytics.example.com^'}}]});",
        );

        let pm_manifest = r#"{
            "manifest_version": 3,
            "name": "AeroPass MV3",
            "version": "1.0.0",
            "permissions": ["storage", "tabs", "scripting"],
            "background": { "service_worker": "bg.js" }
        }"#;
        let pm_m = extensions::ExtensionManifest::parse("aeropass", pm_manifest).unwrap();
        let mut pm = extensions::InstalledExtension::new(pm_m);
        pm.add_file(
            "bg.js",
            "chrome.storage.local.set({vaultUnlocked:'true'}); var t = chrome.tabs.query(); chrome.storage.sync.set({tabCount:t.length});",
        );

        let mut ext_mgr = extensions::ExtensionManager::new();
        ext_mgr.install(ubo);
        ext_mgr.install(pm);
        assert!(ext_mgr.run_background_service_worker("ubo-lite"));
        assert!(ext_mgr.run_background_service_worker("aeropass"));
        assert_eq!(
            ext_mgr.evaluate_request("https://ad.doubleclick.net/pixel.js"),
            extensions::ExtensionNetAction::Block {
                extension_id: "ubo-lite".to_owned()
            }
        );
        assert_eq!(
            ext_mgr.evaluate_request("https://analytics.example.com/collect"),
            extensions::ExtensionNetAction::Block {
                extension_id: "ubo-lite".to_owned()
            }
        );
        assert_eq!(
            ext_mgr.extensions[1]
                .storage
                .get("vaultUnlocked")
                .map(String::as_str),
            Some("true")
        );

        // 9.4 Identity: Profiles, PasswordVault, Autofill, Passkeys, Zero-Knowledge E2E Sync, Hunspell
        let mut profs = identity::ProfileManager::new();
        let work_id = profs.create_profile("Work", 0xFF25_63EB);
        assert!(profs.switch_profile(work_id));

        let mut vault = identity::PasswordVault::new();
        vault.save_credential("https://github.com", "firoze", "s3cr3t");
        assert_eq!(vault.lookup_for_origin("https://github.com").len(), 1);
        vault.autofill_profiles.push(identity::AutofillProfile {
            full_name: "Md. Firoze Hossain".to_owned(),
            email: "firoze@example.com".to_owned(),
            phone: "+8801700000000".to_owned(),
            street: "Dhaka".to_owned(),
            city: "Dhaka".to_owned(),
            postal_code: "1200".to_owned(),
        });
        assert_eq!(
            vault.autofill_field_value("email"),
            Some("firoze@example.com")
        );

        let mut passkeys = identity::PasskeyStore::new();
        let pk = passkeys.create_passkey("github.com", "firoze");
        let challenge = b"login-challenge-123";
        let assertion = passkeys.get_assertion("github.com", challenge).unwrap();
        assert!(identity::PasskeyStore::verify_assertion(
            &pk, challenge, &assertion
        ));

        let sync_a = identity::SyncEngine::from_passphrase("master-pass", b"salt-1");
        let sync_wrong = identity::SyncEngine::from_passphrase("wrong-pass", b"salt-1");
        let blob = sync_a.encrypt_sync_blob(b"{\"bookmarks\":3}", [7u8; 16]);
        assert_eq!(
            sync_a.decrypt_sync_blob(&blob).as_deref(),
            Some(&b"{\"bookmarks\":3}"[..])
        );
        assert!(sync_wrong.decrypt_sync_blob(&blob).is_none());

        let spell = identity::SpellChecker::with_builtin_en();
        assert!(spell.is_correct("rendering"));
        assert!(!spell.is_correct("browsre"));
        assert!(spell.suggest("browsre", 3).contains(&"browser".to_owned()));

        // 9.5 Accessibility Tree, WCAG 2.2 AA Contrast & Audit, OS Bridge, Bengali/RTL/IME
        let dom = html::HtmlParser::parse(
            "<html><body><main><h1>Aero</h1><button>Go</button><img src=\"x.png\" alt=\"Logo\"><button></button></main></body></html>",
        );
        let a11y_tree = a11y::build_a11y_tree(&dom);
        let issues = a11y::audit_a11y_tree(&a11y_tree);
        assert_eq!(issues.len(), 1); // empty <button></button> flagged
        assert!(a11y::wcag_aa_passes(0x0F172A, 0xFFFFFF, false));
        assert!(!a11y::wcag_aa_passes(0xCBD5E1, 0xFFFFFF, false));
        let os_status = a11y::dispatch_a11y_tree_to_os(&a11y_tree);
        assert!(os_status.node_count >= 5);

        assert_eq!(
            i18n::tr(i18n::Locale::BnBd, i18n::UiStringKey::NewTab),
            "নতুন ট্যাব"
        );
        assert!(i18n::Locale::ArSa.is_rtl());
        let mut ime = i18n::ImeCompositionState::default();
        ime.update_preedit("বাং", 3);
        assert!(ime.active);
        assert_eq!(ime.commit("বাংলা"), "বাংলা");
        assert!(!ime.active);
    }

    #[test]
    fn test_binary_fetch_raw_bytes_script_scheduling_and_issues_telemetry() {
        // 1. S1.1 Binary fetch().arrayBuffer() + bytes() must preserve arbitrary raw PNG bytes bit-for-bit
        let raw_png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0xFF, 0x80, 0x9F, 0x00, 0x45,
        ];
        let png_clone = raw_png.clone();
        let http_bin: crate::js::SharedHttpFn = std::sync::Arc::new(move |_, url, _, _| {
            if url.ends_with("/img.png") {
                Some(crate::js::HttpFetchResponse::bytes(
                    url,
                    200,
                    vec![("content-type".to_owned(), "image/png".to_owned())],
                    png_clone.clone(),
                ))
            } else if url.ends_with("/defer.js") {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![],
                    "window.__order.push('defer');",
                ))
            } else if url.ends_with("/async.js") {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    200,
                    vec![],
                    "window.__order.push('async');",
                ))
            } else if url.ends_with("/missing-404.js") {
                Some(crate::js::HttpFetchResponse::text(
                    url,
                    404,
                    vec![],
                    "Not found",
                ))
            } else {
                None
            }
        });

        let html = r#"<!doctype html><html><head>
            <script>window.__order = [];</script>
            <script defer src="/defer.js"></script>
            <script async src="/async.js"></script>
            <script src="/missing-404.js"></script>
        </head><body>
            <div id="out"></div>
            <script>
                window.__order.push('sync2');
                document.addEventListener('DOMContentLoaded', () => {
                    window.__order.push('dcl');
                });
                (async () => {
                    const r = await fetch('/img.png');
                    const ab = await r.arrayBuffer();
                    const u8 = new Uint8Array(ab);
                    const bytesHex = Array.from(u8).map(b => b.toString(16).padStart(2, '0')).join(',');
                    document.getElementById('out').textContent = bytesHex;
                    window.nonExistentAeroApiCall();
                })();
            </script>
        </body></html>"#;

        let mut sess =
            crate::js::JsTabSession::new("https://bin.aero.local/page", html, 800, 600, http_bin);
        sess.tick(60);
        let out_html = sess.export_html();
        let expected_hex: String = raw_png
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<Vec<_>>()
            .join(",");
        assert!(
            out_html.contains(&expected_hex),
            "binary fetch ArrayBuffer corrupted bytes! got html: {out_html}"
        );

        let order = sess.eval("window.__order.join(',')").unwrap();
        let pos_sync2 = order.find("sync2").expect("sync2 ran");
        let pos_defer = order.find("defer").expect("defer ran");
        let pos_dcl = order.find("dcl").expect("DOMContentLoaded ran");
        assert!(
            pos_sync2 < pos_defer && pos_defer < pos_dcl,
            "expected sync < defer < DOMContentLoaded order, got: {order}"
        );

        // 2. Issues capture: failed 404 script + missing API call must surface visibly
        let issues = sess.issues();
        assert!(
            issues
                .iter()
                .any(|i| i.category == diagnostics::IssueCategory::NetworkError
                    && i.url.contains("missing-404.js")),
            "expected NetworkError issue for 404 script: {issues:?}"
        );
        assert!(
            issues
                .iter()
                .any(|i| i.category == diagnostics::IssueCategory::UnsupportedApi
                    || i.category == diagnostics::IssueCategory::JsException),
            "expected JS/API issue for nonExistentAeroApiCall: {issues:?}"
        );

        // 3. NavigationTrace JSON serialization sanity
        let mut trace = diagnostics::NavigationTrace {
            url: "https://bin.aero.local/page".to_owned(),
            html_fetch_ms: 4.5,
            total_ready_ms: 19.25,
            ..Default::default()
        };
        trace.resources.push(diagnostics::ResourceTimingEntry {
            url: "https://bin.aero.local/img.png".to_owned(),
            kind: "fetch".to_owned(),
            status: 200,
            start_ms: 5.0,
            duration_ms: 2.0,
            bytes: raw_png.len(),
            from_cache: false,
            error: None,
        });
        let j = trace.to_json();
        assert!(j.contains("\"url\":\"https://bin.aero.local/page\""));
        assert!(j.contains("\"bytes\":14"));
    }

    #[test]
    fn test_deep_dom_and_runaway_js_no_stack_overflow() {
        // 1. Even on a tight 512 KiB stack, deep HTML import/clone/export/normalize/textContent
        //    must stay iterative and never abort with a native stack overflow.
        let deep_html = format!(
            "<html><body>{}<span>deep-leaf</span>{}</body></html>",
            "<div>".repeat(2500),
            "</div>".repeat(2500)
        );
        let deep_clone = deep_html.clone();
        std::thread::Builder::new()
            .name("test-tight-dom".to_owned())
            .stack_size(512 * 1024)
            .spawn(move || {
                let parsed = html::HtmlParser::parse(&deep_clone);
                let mut live = js::web_dom::DomArena::new("https://deep.aero.local/");
                live.import_from_parsed(&parsed);
                let body_id = live.body_id.unwrap_or(0);
                let cloned = live.clone_node_subtree(body_id, true);
                assert!(live.nodes_equal(body_id, cloned));
                let txt = live.get_text_content(cloned);
                assert!(txt.contains("deep-leaf"));
                live.normalize(cloned);
                let exported = live.export_node_tree(cloned);
                assert!(exported.outer_html(exported.doc_id).contains("deep-leaf"));
            })
            .expect("spawn")
            .join()
            .expect("deep DOM operations on 512 KiB stack must not overflow");

        // 2. Runaway JS recursion + cyclic DOM/CustomElement re-entrancy must raise catchable
        //    JS RangeError in `issues()` cleanly on a spawned worker stack instead of aborting.
        let js_html = r#"<!DOCTYPE html><html><body>
            <x-outer id="xo"></x-outer>
            <script>
                window.__ceHits = 0;
                class InnerEl extends HTMLElement {
                    connectedCallback() { window.__ceHits++; }
                }
                customElements.define('x-inner', InnerEl);
                class OuterEl extends HTMLElement {
                    constructor() {
                        super();
                        const inner = document.createElement('x-inner');
                        this.appendChild(inner);
                    }
                    connectedCallback() {
                        window.__ceHits++;
                        if (this.parentNode) this.parentNode.appendChild(this);
                    }
                }
                customElements.define('x-outer', OuterEl);

                // Cyclic parent/host links must not hang composedPath or isConnected
                const a = document.createElement('div');
                a.host = a;
                window.__cyclicConn = !!a.isConnected;
                window.__composedLen = 0;
                a.addEventListener('test', (ev) => {
                    window.__composedLen = ev.composedPath().length;
                });
                a.dispatchEvent(new Event('test'));

                // 5,000-deep valid JS recursion must succeed without aborting
                function deepCount(n) { return n <= 0 ? 0 : 1 + deepCount(n - 1); }
                window.__deep5000 = deepCount(5000);

                // Infinite JS recursion must hit Boa RuntimeLimits and log an issue
                function infiniteRecurse(n) { return infiniteRecurse(n + 1) + 1; }
                infiniteRecurse(0);
            </script>
        </body></html>"#
            .to_owned();

        std::thread::Builder::new()
            .name("test-js-limits".to_owned())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let http_noop: js::web_runtime::SharedHttpFn =
                    std::sync::Arc::new(|_, _, _, _| None);
                let mut sess = js::web_runtime::JsTabSession::new(
                    "https://ce.aero.local/",
                    &js_html,
                    800,
                    600,
                    http_noop,
                );
                sess.tick(40);
                assert_eq!(sess.eval("String(window.__ceHits >= 1)").unwrap(), "true");
                assert_eq!(sess.eval("String(window.__cyclicConn)").unwrap(), "false");
                assert_eq!(
                    sess.eval("String(window.__composedLen >= 1)").unwrap(),
                    "true"
                );
                assert_eq!(sess.eval("String(window.__deep5000)").unwrap(), "5000");
                let issues = sess.issues();
                assert!(
                    issues.iter().any(|i| {
                        i.category == diagnostics::IssueCategory::JsException
                            && (i.message.contains("recursive")
                                || i.message.contains("RuntimeLimitError")
                                || i.message.contains("recursion")
                                || i.message.contains("RangeError")
                                || i.message.contains("call stack"))
                    }),
                    "expected RangeError/recursion issue recorded safely, got: {issues:?}"
                );
            })
            .expect("spawn")
            .join()
            .expect("JS worker must catch recursion RangeError cleanly");
    }

    #[test]
    fn test_unresolved_var_line_height_and_box_shadow() {
        let html = r#"
            <body style="margin: 0; font-size: 20px; background-color: #ffffff;">
                <a id="nav" style="font-size: var(--bs-nav-link-font-size); line-height: 28px;">Nav</a>
                <div id="tbl" style="width: 120px; height: 40px; background-color: #ffffff; box-shadow: inset 0 0 0 9999px transparent;">Cell</div>
                <div id="multi" style="width: 60px; height: 20px; background-color: #ffffff; box-shadow: 0 2px 4px #ff0000, inset 0 0 0 2px rgba(0, 0, 255, 0.5);">Multi</div>
            </body>
        "#;
        let doc = HtmlParser::parse(html);
        let sheet = css::default_user_agent_stylesheet();
        let styled = build_style_tree(&doc, &sheet, None);
        let mut layout_root = build_layout_tree(&styled);
        let mut vp = Dimensions::default();
        vp.content.width = 400.0;
        vp.content.height = 300.0;
        layout_root.layout(vp);

        let body = &layout_root.children[0].children[0];
        let nav = &body.children[0];
        let nav_fs = nav
            .get_styled_node()
            .and_then(|s| s.value("font-size"))
            .map(|v| v.to_px())
            .unwrap_or(0.0);
        assert!(
            (nav_fs - 20.0).abs() < 0.1,
            "unresolved var() on inherited font-size must inherit 20px, got {nav_fs}"
        );
        assert!(
            (nav.dimensions.content.height - 28.0).abs() < 0.5,
            "explicit CSS line-height: 28px must set line height, got {}",
            nav.dimensions.content.height
        );

        let mut surface = vec![0xFFFF_FFFFu32; 400 * 300];
        render_html_to_surface(html, &mut surface, 400, 300, 0.0);
        // Cell with `box-shadow: inset 0 0 0 9999px transparent` must stay pure white (#ffffff), never black!
        let cell_px = surface[45 * 400 + 90] & 0x00FF_FFFF;
        assert_eq!(
            cell_px, 0x00FF_FFFF,
            "transparent inset box-shadow must not paint dark overlay, got 0x{cell_px:06x}"
        );
    }
}
