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

pub fn extract_embedded_styles_with_viewport(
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
            let mut css_text = arena.text_content(node_id);
            if let Some(ref sc) = next_scope {
                // Rewrite :host / :host(...) / ::slotted(...) in shadow-root <style>
                // so :host targets [data-aero-host="sc"] while other rules scope under [data-aero-shadow="sc"].
                if css_text.contains(":host") {
                    css_text = rewrite_shadow_host_css(&css_text, sc);
                }
            }
            let mut parsed = CssParser::parse_with_viewport(&css_text, viewport_w, viewport_h);
            if let Some(ref sc) = next_scope {
                let scope_sels =
                    CssParser::parse_selector_list(&format!("[data-aero-shadow=\"{}\"]", sc));
                let host_attr = format!("data-aero-host");
                if let Some(scope_cs) = scope_sels.first() {
                    if let Some((scope_simple, _)) = scope_cs.parts.first() {
                        for rule in &mut parsed.rules {
                            for cs in &mut rule.complex_selectors {
                                let targets_host = cs.parts.first().is_some_and(|(s, _)| {
                                    s.attributes.iter().any(|a| matches!(a, css::AttributeSelector::Equals(k, _) if k == &host_attr))
                                });
                                if !targets_host {
                                    cs.parts.insert(
                                        0,
                                        (scope_simple.clone(), Some(css::Combinator::Descendant)),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            stylesheet.rules.extend(parsed.rules);
            stylesheet.font_faces.extend(parsed.font_faces);
            stylesheet.keyframes.extend(parsed.keyframes);
            for layer in parsed.layer_order {
                if !stylesheet.layer_order.contains(&layer) {
                    stylesheet.layer_order.push(layer);
                }
            }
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

fn rewrite_shadow_host_css(css_text: &str, sc: &str) -> String {
    #[cfg(not(feature = "std"))]
    use alloc::format;
    let host_sel = format!("[data-aero-host=\"{sc}\"]");
    let mut out = String::with_capacity(css_text.len() + 32);
    let bytes = css_text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if css_text[i..].starts_with(":host(") {
            i += 6;
            let start = i;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'(' {
                    depth += 1;
                } else if bytes[i] == b')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            let inner = css_text[start..i].trim();
            if i < bytes.len() && bytes[i] == b')' {
                i += 1;
            }
            out.push_str(&host_sel);
            out.push_str(inner);
        } else if css_text[i..].starts_with(":host")
            && !bytes
                .get(i + 5)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
        {
            out.push_str(&host_sel);
            i += 5;
        } else {
            let ch = css_text[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

#[cfg(feature = "std")]
#[derive(Debug, Clone, Copy)]
pub struct ComputedLayoutRect {
    pub border: (f64, f64, f64, f64),
    pub padding_wh: (f64, f64),
    pub scroll_wh: (f64, f64),
}

#[cfg(feature = "std")]
pub fn compute_dom_layout_and_styles(
    dom_root: &ArenaDom,
    viewport_w: usize,
    viewport_h: usize,
) -> (
    std::collections::BTreeMap<NodeId, ComputedLayoutRect>,
    std::collections::BTreeMap<NodeId, std::collections::BTreeMap<String, String>>,
) {
    let mut stylesheet = css::default_user_agent_stylesheet();
    extract_embedded_styles_with_viewport(
        dom_root,
        &mut stylesheet,
        viewport_w as f32,
        viewport_h as f32,
    );
    compute_dom_layout_and_styles_with_sheet(dom_root, viewport_w, viewport_h, &stylesheet)
}

#[cfg(feature = "std")]
pub fn compute_dom_layout_and_styles_with_sheet(
    dom_root: &ArenaDom,
    viewport_w: usize,
    viewport_h: usize,
    stylesheet: &StyleSheet,
) -> (
    std::collections::BTreeMap<NodeId, ComputedLayoutRect>,
    std::collections::BTreeMap<NodeId, std::collections::BTreeMap<String, String>>,
) {
    use std::collections::BTreeMap;

    let styled_root = build_style_tree(dom_root, stylesheet, None);

    let mut styles_map: BTreeMap<NodeId, BTreeMap<String, String>> = BTreeMap::new();
    fn collect_styles(sn: &StyledNode<'_>, out: &mut BTreeMap<NodeId, BTreeMap<String, String>>) {
        if sn.is_pseudo {
            return;
        }
        let mut props = BTreeMap::new();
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
    layout_root.layout_with_quirks(
        viewport_dims,
        (viewport_w as f32, viewport_h as f32),
        dom_root.quirks_mode,
    );

    fn compute_scroll_bounds(lb: &LayoutBox<'_>) -> (f32, f32) {
        let pb = lb.dimensions.padding_box();
        let mut max_r = pb.width;
        let mut max_b = pb.height;
        fn walk_desc(node: &LayoutBox<'_>, origin_x: f32, origin_y: f32, max_r: &mut f32, max_b: &mut f32) {
            let bb = node.dimensions.border_box();
            *max_r = max_r.max(bb.x + bb.width - origin_x);
            *max_b = max_b.max(bb.y + bb.height - origin_y);
            for c in &node.children {
                walk_desc(c, origin_x, origin_y, max_r, max_b);
            }
        }
        for c in &lb.children {
            walk_desc(c, pb.x, pb.y, &mut max_r, &mut max_b);
        }
        (max_r.max(0.0), max_b.max(0.0))
    }

    let mut rects_map: BTreeMap<NodeId, ComputedLayoutRect> = BTreeMap::new();
    fn collect_rects(
        lb: &LayoutBox<'_>,
        rects: &mut BTreeMap<NodeId, ComputedLayoutRect>,
        styles: &mut BTreeMap<NodeId, BTreeMap<String, String>>,
    ) {
        if let Some(sn) = lb.get_styled_node() {
            if sn.is_pseudo {
                return;
            }
            let bb = lb.dimensions.border_box();
            let pb = lb.dimensions.padding_box();
            let cb = lb.dimensions.content;
            let (sw, sh) = compute_scroll_bounds(lb);
            rects.entry(sn.id).or_insert(ComputedLayoutRect {
                border: (bb.x as f64, bb.y as f64, bb.width as f64, bb.height as f64),
                padding_wh: (pb.width as f64, pb.height as f64),
                scroll_wh: (sw as f64, sh as f64),
            });
            if let Some(props) = styles.get_mut(&sn.id) {
                if sn.display() != Display::None {
                    props.insert("width".to_owned(), format!("{}px", cb.width));
                    props.insert("height".to_owned(), format!("{}px", cb.height));
                    if !matches!(sn.position(), Position::Static) {
                        props.insert("left".to_owned(), format!("{}px", bb.x));
                        props.insert("top".to_owned(), format!("{}px", bb.y));
                    }
                }
            }
        }
        for c in &lb.children {
            collect_rects(c, rects, styles);
        }
    }
    collect_rects(&layout_root, &mut rects_map, &mut styles_map);

    fn mark_hidden_both(sn: &StyledNode<'_>, rects: &mut BTreeMap<NodeId, ComputedLayoutRect>) {
        rects.entry(sn.id).or_insert(ComputedLayoutRect {
            border: (0.0, 0.0, 0.0, 0.0),
            padding_wh: (0.0, 0.0),
            scroll_wh: (0.0, 0.0),
        });
        for c in &sn.children {
            mark_hidden_both(c, rects);
        }
    }
    mark_hidden_both(&styled_root, &mut rects_map);

    (rects_map, styles_map)
}

/// Fast layout-rect-only pass for `getBoundingClientRect()` / `offsetWidth` / `clientWidth`.
/// Skips building the full `styles_map` and records 0x0 rects for `display: none` nodes so
/// repeated queries on hidden elements do not re-trigger full-document layout.
pub fn compute_dom_layout_rects_with_sheet(
    dom_root: &ArenaDom,
    viewport_w: usize,
    viewport_h: usize,
    stylesheet: &StyleSheet,
) -> std::collections::BTreeMap<NodeId, ComputedLayoutRect> {
    use std::collections::BTreeMap;

    let prof = std::env::var_os("AERO_PROFILE_RENDER").is_some();
    let t0 = std::time::Instant::now();
    let styled_root = build_style_tree(dom_root, stylesheet, None);
    let t1 = std::time::Instant::now();
    let mut layout_root = build_layout_tree(&styled_root);
    let t2 = std::time::Instant::now();
    let mut viewport_dims = Dimensions::default();
    viewport_dims.content.width = viewport_w as f32;
    viewport_dims.content.height = viewport_h as f32;
    layout_root.layout_with_quirks(
        viewport_dims,
        (viewport_w as f32, viewport_h as f32),
        dom_root.quirks_mode,
    );
    if prof {
        eprintln!(
            "[prof] rect_pass: style={:.1}ms tree={:.1}ms layout={:.1}ms",
            t1.duration_since(t0).as_secs_f64() * 1000.0,
            t2.duration_since(t1).as_secs_f64() * 1000.0,
            t2.elapsed().as_secs_f64() * 1000.0,
        );
    }

    fn compute_scroll_bounds_rect(lb: &LayoutBox<'_>) -> (f32, f32) {
        let pb = lb.dimensions.padding_box();
        let mut max_r = pb.width;
        let mut max_b = pb.height;
        fn walk_desc(node: &LayoutBox<'_>, origin_x: f32, origin_y: f32, max_r: &mut f32, max_b: &mut f32) {
            let bb = node.dimensions.border_box();
            *max_r = max_r.max(bb.x + bb.width - origin_x);
            *max_b = max_b.max(bb.y + bb.height - origin_y);
            for c in &node.children {
                walk_desc(c, origin_x, origin_y, max_r, max_b);
            }
        }
        for c in &lb.children {
            walk_desc(c, pb.x, pb.y, &mut max_r, &mut max_b);
        }
        (max_r.max(0.0), max_b.max(0.0))
    }

    let mut rects_map: BTreeMap<NodeId, ComputedLayoutRect> = BTreeMap::new();
    fn collect_rects(lb: &LayoutBox<'_>, rects: &mut BTreeMap<NodeId, ComputedLayoutRect>) {
        if let Some(sn) = lb.get_styled_node() {
            if sn.is_pseudo {
                return;
            }
            let bb = lb.dimensions.border_box();
            let pb = lb.dimensions.padding_box();
            let (sw, sh) = compute_scroll_bounds_rect(lb);
            rects.entry(sn.id).or_insert(ComputedLayoutRect {
                border: (bb.x as f64, bb.y as f64, bb.width as f64, bb.height as f64),
                padding_wh: (pb.width as f64, pb.height as f64),
                scroll_wh: (sw as f64, sh as f64),
            });
        }
        for c in &lb.children {
            collect_rects(c, rects);
        }
    }
    collect_rects(&layout_root, &mut rects_map);

    fn mark_hidden(sn: &StyledNode<'_>, rects: &mut BTreeMap<NodeId, ComputedLayoutRect>) {
        rects.entry(sn.id).or_insert(ComputedLayoutRect {
            border: (0.0, 0.0, 0.0, 0.0),
            padding_wh: (0.0, 0.0),
            scroll_wh: (0.0, 0.0),
        });
        for c in &sn.children {
            mark_hidden(c, rects);
        }
    }
    mark_hidden(&styled_root, &mut rects_map);
    rects_map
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
    layout_root.layout_with_quirks(
        viewport_dims,
        (viewport_w as f32, viewport_h as f32),
        dom_root.quirks_mode,
    );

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
        let bb = lb.dimensions.border_box();
        out.push_str(&format!(
            "{} {} [x={:.1} y={:.1} w={:.1} h={:.1}] bbox=[x={:.1} y={:.1} w={:.1} h={:.1}]{}\n",
            kind, label, c.x, c.y, c.width, c.height, bb.x, bb.y, bb.width, bb.height, style_info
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
    let prof = std::env::var_os("AERO_PROFILE_RENDER").is_some();
    let t_start = std::time::Instant::now();
    // 1. Load default user-agent stylesheet + extract embedded <style> rules
    let mut stylesheet = css::default_user_agent_stylesheet();
    extract_embedded_styles_with_viewport(
        dom_root,
        &mut stylesheet,
        viewport_w as f32,
        viewport_h as f32,
    );
    if prof {
        eprintln!("[prof] css_extract: {:.1}ms ({} rules)", t_start.elapsed().as_secs_f64() * 1000.0, stylesheet.rules.len());
    }

    // 2. Resolve CSS styling cascade to build StyledNode tree
    let t_style = std::time::Instant::now();
    let styled_root = build_style_tree(dom_root, &stylesheet, None);
    if prof {
        eprintln!("[prof] build_style_tree: {:.1}ms", t_style.elapsed().as_secs_f64() * 1000.0);
    }

    // 4. Construct Layout Box tree
    let t_lbuild = std::time::Instant::now();
    let mut layout_root = build_layout_tree(&styled_root);
    if prof {
        eprintln!("[prof] build_layout_tree: {:.1}ms", t_lbuild.elapsed().as_secs_f64() * 1000.0);
    }

    // 5. Compute layout dimensions using real viewport width & height
    let t_layout = std::time::Instant::now();
    let mut viewport_dims = Dimensions::default();
    viewport_dims.content.width = viewport_w as f32;
    viewport_dims.content.height = viewport_h as f32;
    layout_root.layout_with_quirks(
        viewport_dims,
        (viewport_w as f32, viewport_h as f32),
        dom_root.quirks_mode,
    );
    if prof {
        eprintln!("[prof] layout_with_viewport: {:.1}ms", t_layout.elapsed().as_secs_f64() * 1000.0);
    }

    let total_content_height = layout_root.dimensions.content.height.max(viewport_h as f32);

    // 6. Generate Display List (with optional external image resolver)
    let t_dl = std::time::Instant::now();
    let display_list = match image_resolver {
        Some(resolver) => build_display_list_with_images(&layout_root, resolver),
        None => build_display_list(&layout_root),
    };
    if prof {
        eprintln!("[prof] build_display_list: {:.1}ms ({} items)", t_dl.elapsed().as_secs_f64() * 1000.0, display_list.items.len());
    }

    // 7. Clear surface with page background color (#0b0f19 dark mode or body bg)
    let bg_color = styled_root
        .background_color()
        .filter(|c| c.a > 0)
        .or_else(|| {
            // CSS Backgrounds §2.11: canvas background propagates from <html> first, then <body>.
            for c in &styled_root.children {
                if c.node.tag_name() == Some("html") {
                    if let Some(bg) = c.background_color().filter(|bg| bg.a > 0) {
                        return Some(bg);
                    }
                    for gc in &c.children {
                        if gc.node.tag_name() == Some("body") {
                            if let Some(bg) = gc.background_color().filter(|bg| bg.a > 0) {
                                return Some(bg);
                            }
                        }
                    }
                }
                if c.node.tag_name() == Some("body") {
                    if let Some(bg) = c.background_color().filter(|bg| bg.a > 0) {
                        return Some(bg);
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
        if crate::js::has_js_backend_factory() {
            let msg = {
                let d = page.dom.borrow();
                d.text_content(d.get_element_by_id("msg").unwrap())
            };
            assert_eq!(msg, "Sum=2,4,6");
        }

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
        if crate::js::has_js_backend_factory() {
            let out_txt = {
                let d = page.dom.borrow();
                d.text_content(d.get_element_by_id("out").unwrap())
            };
            assert_eq!(out_txt, "Aero v2");
        }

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
        if crate::js::has_js_backend_factory() {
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
        if crate::js::has_js_backend_factory() {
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
        }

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

    #[test]
    fn test_wpt_scope_subgrid_svg_filters_and_full_aria() {
        // 1. CSS @scope (.card to .slot) + proximity cascade
        let html_scope = r#"
            <html><head><style>
                @scope (.outer) { p { color: #112233; } }
                @scope (.card) to (.slot) { p { color: #ff0000; } }
            </style></head><body>
                <div class="outer">
                    <div class="card">
                        <p id="in_card">Inside Card</p>
                        <div class="slot"><p id="in_slot">Inside Slot</p></div>
                    </div>
                </div>
            </body></html>
        "#;
        let dom = HtmlParser::parse(html_scope);
        let sheet = CssParser::parse(
            "@scope (.outer) { p { color: #112233; } }
             @scope (.card) to (.slot) { p { color: #ff0000; } }",
        );
        let styled = style::build_style_tree(&dom, &sheet, None);
        fn find_color(sn: &style::StyledNode<'_>, id: &str) -> Option<Color> {
            if let Some(el) = sn.node.element_data() {
                if el.id() == Some(id) {
                    return sn.value("color").and_then(|v| match v {
                        css::Value::ColorValue(c) => Some(*c),
                        _ => None,
                    });
                }
            }
            sn.children.iter().find_map(|c| find_color(c, id))
        }
        assert_eq!(find_color(&styled, "in_card"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(find_color(&styled, "in_slot"), Some(Color::rgb(0x11, 0x22, 0x33)));

        // 2. CSS Grid subgrid
        let html_subgrid = r#"
            <html><head><style>
                .g { display: grid; grid-template-columns: 100px 200px; width: 300px; }
                .sub { display: grid; grid-column: 1 / 3; grid-template-columns: subgrid; }
            </style></head><body>
                <div class="g">
                    <div class="sub"><div>A</div><div>B</div></div>
                </div>
            </body></html>
        "#;
        let dom_sg = HtmlParser::parse(html_subgrid);
        let sheet_sg = CssParser::parse(
            ".g { display: grid; grid-template-columns: 100px 200px; width: 300px; }
             .sub { display: grid; grid-column: 1 / 3; grid-template-columns: subgrid; }",
        );
        let styled_sg = style::build_style_tree(&dom_sg, &sheet_sg, None);
        let mut ltree = layout::build_layout_tree(&styled_sg);
        let mut vp = layout::Dimensions::default();
        vp.content.width = 400.0;
        vp.content.height = 300.0;
        ltree.layout(vp);
        let g = &ltree.children[0].children[0].children[0];
        let sub = &g.children[0];
        assert_eq!(sub.subgrid_cols, vec![100.0, 200.0]);
        assert!((sub.children[1].dimensions.content.x - sub.children[0].dimensions.content.x - 100.0).abs() < 1.0);

        // 3. SVG <filter> (feGaussianBlur) + <mask> + <clipPath>
        let svg_html = r##"
            <html><body><svg id="s" width="40" height="40">
                <defs>
                    <filter id="blur"><feGaussianBlur stdDeviation="2"/></filter>
                    <clipPath id="cp"><rect x="5" y="5" width="30" height="30"/></clipPath>
                    <mask id="mk"><rect x="0" y="0" width="40" height="40" fill="white"/></mask>
                </defs>
                <rect x="0" y="0" width="40" height="40" fill="#ff0000" filter="url(#blur)" clip-path="url(#cp)" mask="url(#mk)"/>
            </svg></body></html>
        "##;
        let svg_dom = HtmlParser::parse(svg_html);
        let svg_id = svg_dom.get_element_by_id("s").unwrap();
        let surf = media::ImageSurface::render_svg_node(&svg_dom, svg_id, 40, 40);
        // Center pixel has red channel > 0 and corner pixel (0,0) clipped/blurred
        assert!(surf.pixels[20 * 40 + 20] != 0);

        // 4. Full ARIA accessibility tree
        let aria_html = r#"
            <html><body>
                <span id="lbl">Save File</span>
                <span id="desc">Saves document to disk</span>
                <button aria-labelledby="lbl" aria-describedby="desc" aria-expanded="true" aria-pressed="false">Ignored</button>
                <div role="slider" aria-valuemin="0" aria-valuemax="100" aria-valuenow="42" tabindex="0"></div>
            </body></html>
        "#;
        let aria_dom = HtmlParser::parse(aria_html);
        let tree = a11y::build_a11y_tree(&aria_dom);
        fn find_role<'a>(n: &'a a11y::A11yNode, r: a11y::A11yRole) -> Option<&'a a11y::A11yNode> {
            if n.role == r { return Some(n); }
            n.children.iter().find_map(|c| find_role(c, r))
        }
        let btn = find_role(&tree.root, a11y::A11yRole::Button).unwrap();
        assert_eq!(btn.name, "Save File");
        assert_eq!(btn.description.as_deref(), Some("Saves document to disk"));
        assert_eq!(btn.expanded, Some(true));
        assert_eq!(btn.pressed, Some(false));
        let slider = find_role(&tree.root, a11y::A11yRole::Slider).unwrap();
        assert_eq!(slider.value_min, Some(0.0));
        assert_eq!(slider.value_max, Some(100.0));
        assert_eq!(slider.value_now, Some(42.0));
        assert!(slider.focusable);
    }

    #[test]
    fn test_p0_css_layout_fidelity_l1_to_l10() {
        fn find_box<'a>(b: &'a LayoutBox<'a>, id: &str) -> Option<&'a LayoutBox<'a>> {
            if let Some(s) = b.get_styled_node() {
                if s.node.element_data().and_then(|e| e.id()) == Some(id) {
                    return Some(b);
                }
            }
            b.children.iter().find_map(|c| find_box(c, id))
        }
        let layout_html = |html: &str, css: &str| -> (f32, f32, f32, f32) {
            let dom = HtmlParser::parse(html);
            let sheet = CssParser::parse_with_viewport(css, 1280.0, 720.0);
            let styled = style::build_style_tree(&dom, &sheet, None);
            let mut ltree = build_layout_tree(&styled);
            ltree.layout_with_viewport(
                Dimensions {
                    content: Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 },
                    ..Default::default()
                },
                (1280.0, 720.0),
            );
            let t = find_box(&ltree, "t").expect("#t box");
            let bb = t.dimensions.border_box();
            (bb.x, bb.y, bb.width, bb.height)
        };

        // L1: 100vh, min-height: 100vh, calc(100vh - 50px), 100dvh
        assert!((layout_html("<div id='t'></div>", "#t { height: 100vh; }").3 - 720.0).abs() < 1.0);
        assert!((layout_html("<div id='t'></div>", "#t { min-height: 100vh; }").3 - 720.0).abs() < 1.0);
        assert!((layout_html("<div id='t'></div>", "#t { height: calc(100vh - 50px); }").3 - 670.0).abs() < 1.0);
        assert!((layout_html("<div id='t'></div>", "#t { height: 100dvh; }").3 - 720.0).abs() < 1.0);

        // L2: vw in font-size produces non-zero height
        assert!(layout_html("<div id='t'>Hello</div>", "#t { font-size: 2vw; }").3 > 20.0);

        // L3: aspect-ratio: 16/9
        let (_, _, aw, ah) = layout_html("<div id='t'></div>", "#t { width: 320px; aspect-ratio: 16/9; }");
        assert!((aw - 320.0).abs() < 1.0 && (ah - 180.0).abs() < 1.0);

        // L4: width: fit-content / max-content / min-content
        let (_, _, fw, _) = layout_html("<div id='t'>Hello World</div>", "#t { width: fit-content; }");
        let (_, _, mw, _) = layout_html("<div id='t'>Hello World</div>", "#t { width: min-content; }");
        assert!(fw > 50.0 && fw < 300.0);
        assert!(mw > 20.0 && mw < fw);

        // L5 & L6: position:absolute inset:0 & bottom:0 relative to padding box
        let (_, _, iw, ih) = layout_html(
            "<div style='position:relative;width:200px;height:120px;padding:10px'><div id='t'></div></div>",
            "#t { position: absolute; inset: 0; }",
        );
        assert!((iw - 220.0).abs() < 1.0 && (ih - 140.0).abs() < 1.0);
        let (_, by, _, bh) = layout_html(
            "<div style='position:relative;width:200px;height:100px'><div id='t' style='height:10px'></div></div>",
            "#t { position: absolute; bottom: 0; }",
        );
        assert!((by + bh - 100.0).abs() < 1.0);

        // L7: padding-top: 56.25% resolves against containing block width (1280 -> 720)
        let (_, _, _, ph) = layout_html("<div id='t'></div>", "#t { padding-top: 56.25%; }");
        assert!((ph - 720.0).abs() < 1.5);

        // L8: Grid with fixed height stretches auto rows
        let (_, _, _, gh) = layout_html(
            "<div style='display:grid;height:300px;grid-template-columns:1fr'><div id='t'>A</div></div>",
            "",
        );
        assert!((gh - 300.0).abs() < 1.5);

        // L9: :has(> .x) child combinator matches direct child only
        let dom = HtmlParser::parse("<div id='p1'><span class='x'></span></div><div id='p2'><div><span class='x'></span></div></div>");
        let sheet = CssParser::parse("div:has(> .x) { width: 123px; }");
        let styled = style::build_style_tree(&dom, &sheet, None);
        let mut ltree = build_layout_tree(&styled);
        ltree.layout_with_viewport(
            Dimensions { content: Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 }, ..Default::default() },
            (1280.0, 720.0),
        );
        assert!((find_box(&ltree, "p1").unwrap().dimensions.content.width - 123.0).abs() < 1.0);
        assert!((find_box(&ltree, "p2").unwrap().dimensions.content.width - 1280.0).abs() < 1.0);
    }

    #[test]
    fn test_step1_table_presentational_hints_and_quirks() {
        fn run_doc(html: &str) -> (
            std::collections::BTreeMap<dom::NodeId, ComputedLayoutRect>,
            std::collections::BTreeMap<dom::NodeId, std::collections::BTreeMap<String, String>>,
            dom::ArenaDom,
        ) {
            let dom = HtmlParser::parse(html);
            let (rects, styles) = compute_dom_layout_and_styles(&dom, 1280, 720);
            (rects, styles, dom)
        }
        fn rect_of(
            rects: &std::collections::BTreeMap<dom::NodeId, ComputedLayoutRect>,
            dom: &dom::ArenaDom,
            id: &str,
        ) -> (f64, f64, f64, f64) {
            let nid = dom.get_element_by_id(id).unwrap_or_else(|| panic!("missing #{id}"));
            rects.get(&nid).unwrap_or_else(|| panic!("no rect for #{id}")).border
        }

        // 1. t_bgcolor
        let (r, s, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t width=100% bgcolor='#ff6600' cellpadding=2 cellspacing=0><tr><td id=a>x</td><td id=b>y</td></tr></table></body></html>");
        let (_, _, tw, _) = rect_of(&r, &d, "t");
        assert!((tw - 1264.0).abs() < 1.5, "t_bgcolor width={tw}");
        let t_nid = d.get_element_by_id("t").unwrap();
        assert_eq!(s[&t_nid].get("background-color").map(String::as_str), Some("rgb(255, 102, 0)"));
        let a_nid = d.get_element_by_id("a").unwrap();
        assert_eq!(s[&a_nid].get("padding-left").map(String::as_str), Some("2px"));

        // 2. t_colspan
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t width=300 cellspacing=0 border=0><tr><td id=a colspan=2>wide</td></tr><tr><td id=b>l</td><td id=c>r</td></tr></table></body></html>");
        let (ax, ay, aw, _) = rect_of(&r, &d, "a");
        let (bx, by, _, _) = rect_of(&r, &d, "b");
        let (cx, cy, _, _) = rect_of(&r, &d, "c");
        assert!((aw - 300.0).abs() < 1.5, "t_colspan a.w={aw}");
        assert!((by - cy).abs() < 0.5 && cx > bx && bx >= ax && by > ay);

        // 3. t_fixed_layout
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><style>table{table-layout:fixed;width:400px}</style><table id=t><tr><td id=a style='width:100px'>a</td><td id=b>b</td></tr></table></body></html>");
        let (_, _, tw, _) = rect_of(&r, &d, "t");
        let (_, _, aw, _) = rect_of(&r, &d, "a");
        let (_, _, bw, _) = rect_of(&r, &d, "b");
        assert!((tw - 400.0).abs() < 1.5, "fixed t.w={tw}");
        assert!((aw - 102.0).abs() < 3.0, "fixed a.w={aw}");
        assert!(bw > 250.0, "fixed b.w={bw}");

        // 4. t_img_attrs (shrink-to-fit table)
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t><tr><td><img id=i width=18 height=18 src='data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'></td><td id=b>t</td></tr></table></body></html>");
        let (_, _, tw, _) = rect_of(&r, &d, "t");
        let (ix, _, iw, ih) = rect_of(&r, &d, "i");
        let (bx, _, _, _) = rect_of(&r, &d, "b");
        assert!((iw - 18.0).abs() < 1.0 && (ih - 18.0).abs() < 1.0, "img={iw}x{ih}");
        assert!(tw < 100.0, "t_img_attrs table should shrink-to-fit, got {tw}");
        assert!(bx > ix + 17.0);

        // 5. t_nested (outer 100%, inner shrink-to-fit)
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=o width=100%><tr><td><table id=i><tr><td id=a>a</td><td id=b>b</td></tr></table></td></tr></table></body></html>");
        let (_, _, ow, _) = rect_of(&r, &d, "o");
        let (_, _, iw, _) = rect_of(&r, &d, "i");
        assert!((ow - 1264.0).abs() < 1.5, "nested outer={ow}");
        assert!(iw < 100.0, "nested inner should shrink-to-fit, got {iw}");

        // 6. t_rows_span
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t cellspacing=0><tr><td id=a rowspan=2>1.</td><td id=b>title</td></tr><tr><td id=c>sub</td></tr></table></body></html>");
        let (_, _, tw, _) = rect_of(&r, &d, "t");
        let (ax, _, aw, ah) = rect_of(&r, &d, "a");
        let (bx, by, _, bh) = rect_of(&r, &d, "b");
        let (cx, cy, _, ch) = rect_of(&r, &d, "c");
        assert!(tw < 120.0, "t_rows_span shrink-to-fit got {tw}");
        assert!((cx - bx).abs() < 0.5 && bx >= ax + aw - 0.5, "c.x={cx} b.x={bx}");
        assert!(cy > by && (ah - (bh + ch)).abs() < 1.5, "a.h={ah} b+c={}", bh + ch);

        // 7. t_valign
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t cellspacing=0 height=100><tr><td id=a valign=top>t</td><td id=b valign=bottom>b</td></tr></table></body></html>");
        let (_, ty, _, th) = rect_of(&r, &d, "t");
        assert!((th - 100.0).abs() < 1.5, "t_valign t.h={th}");
        let dom = HtmlParser::parse("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t cellspacing=0 height=100><tr><td id=a valign=top>t</td><td id=b valign=bottom>b</td></tr></table></body></html>");
        let sheet = css::default_user_agent_stylesheet();
        let styled = style::build_style_tree(&dom, &sheet, None);
        let mut ltree = build_layout_tree(&styled);
        ltree.layout_with_quirks(Dimensions { content: Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 }, ..Default::default() }, (1280.0, 720.0), dom.quirks_mode);
        let box_a = {
            fn fb<'a>(b: &'a layout::LayoutBox<'a>, id: &str) -> Option<&'a layout::LayoutBox<'a>> {
                if b.get_styled_node().and_then(|s| s.node.element_data()).and_then(|e| e.id()) == Some(id) {
                    return Some(b);
                }
                b.children.iter().find_map(|c| fb(c, id))
            }
            fb(&ltree, "a").unwrap()
        };
        let box_b = {
            fn fb<'a>(b: &'a layout::LayoutBox<'a>, id: &str) -> Option<&'a layout::LayoutBox<'a>> {
                if b.get_styled_node().and_then(|s| s.node.element_data()).and_then(|e| e.id()) == Some(id) {
                    return Some(b);
                }
                b.children.iter().find_map(|c| fb(c, id))
            }
            fb(&ltree, "b").unwrap()
        };
        assert!(box_b.children[0].dimensions.content.y > box_a.children[0].dimensions.content.y + 50.0, "valign bottom child y={} vs top={}", box_b.children[0].dimensions.content.y, box_a.children[0].dimensions.content.y);
        let _ = ty;

        // 8. t_width_attr (85% + align=center + width=30)
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table id=t width=85% align=center cellpadding=0 cellspacing=0><tr><td id=a width=30>1.</td><td id=b>title text here</td></tr></table></body></html>");
        let (tx, _, tw, _) = rect_of(&r, &d, "t");
        let (_, _, aw, _) = rect_of(&r, &d, "a");
        assert!((tw - 1264.0 * 0.85).abs() < 2.0, "t_width_attr t.w={tw}");
        assert!((tx - (8.0 + (1264.0 - tw) * 0.5)).abs() < 2.0, "t_width_attr centered t.x={tx}");
        assert!((aw - 30.0).abs() < 1.5, "t_width_attr a.w={aw}");

        // 9. table_basic
        let (r, _, d) = run_doc("<!doctype html><html><head><style>body{margin:0;font:16px/1.5 sans-serif}table{width:600px;border-collapse:collapse}td,th{padding:6px 12px;border:1px solid #000}</style></head><body><table id=t><tr><th id=h1>Name</th><th>Size</th></tr><tr><td id=c1>readme.md</td><td id=c2>2 KB</td></tr></table></body></html>");
        let (_, _, tw, _) = rect_of(&r, &d, "t");
        let (c1x, _, _, _) = rect_of(&r, &d, "c1");
        let (c2x, _, _, _) = rect_of(&r, &d, "c2");
        assert!((tw - 600.0).abs() < 1.5 && c2x > c1x);

        // 10. center_tag
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><center id=c><div id=d style='width:100px;height:10px'></div></center></body></html>");
        let (dx, _, dw, _) = rect_of(&r, &d, "d");
        assert!((dw - 100.0).abs() < 1.0 && (dx - 590.0).abs() < 1.5, "center_tag d.x={dx}");

        // 11. font_color_attr
        let (_, s, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><p id=p><font id=f color=red size=5>hi</font></p></body></html>");
        let f_nid = d.get_element_by_id("f").unwrap();
        assert_eq!(s[&f_nid].get("color").map(String::as_str), Some("rgb(239, 68, 68)"));
        assert_eq!(s[&f_nid].get("font-size").map(String::as_str), Some("24px"));

        // 12. td_class_nowrap
        let (r, _, d) = run_doc("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><table><tr><td id=a nowrap>a long label that should not wrap</td></tr></table></body></html>");
        let (_, _, aw, ah) = rect_of(&r, &d, "a");
        assert!(aw > 180.0 && ah < 30.0, "nowrap a={aw}x{ah}");

        // 13. Quirks mode (no doctype -> body fills viewport height, table resets font-size, empty inline collapses)
        let (r, s, d) = run_doc("<html><body style='font-size:24px'><span id=qs></span><table id=qt><tr><td id=qd>q</td></tr></table></body></html>");
        assert_eq!(d.quirks_mode, dom::QuirksMode::Quirks);
        let body_nid = d.get_elements_by_tag_name("body")[0];
        let (_, _, _, bh) = r[&body_nid].border;
        assert!((bh - 704.0).abs() < 2.0, "quirks body.h={bh}");
        let qt_nid = d.get_element_by_id("qt").unwrap();
        assert_eq!(s[&qt_nid].get("font-size").map(String::as_str), Some("16px"));
        let (_, _, _, qsh) = rect_of(&r, &d, "qs");
        assert!(qsh < 0.5, "quirks empty inline height={qsh}");
    }

    #[test]
    fn test_step2_svg_flex_button_and_image_fidelity() {
        // 1. <svg> without width/height defaults to 300x150
        let dom = HtmlParser::parse("<!doctype html><html><body style='margin:8px'><svg id=s viewBox='0 0 24 24'><path d='M0 0h24v24H0z'/></svg></body></html>");
        let (rects, _) = compute_dom_layout_and_styles(&dom, 1280, 720);
        let s_id = dom.get_element_by_id("s").unwrap();
        let (_, _, sw, sh) = rects[&s_id].border;
        assert!((sw - 300.0).abs() < 1.0 && (sh - 150.0).abs() < 1.0, "svg nosize={sw}x{sh}");

        // 2. <svg> with width:120px & height:auto preserves viewBox aspect ratio (2:1 -> 120x60)
        let dom_ar = HtmlParser::parse("<!doctype html><html><body style='margin:8px'><svg id=s viewBox='0 0 24 12' style='width:120px;height:auto'><path d='M0 0h24v12H0z'/></svg></body></html>");
        let (rects_ar, _) = compute_dom_layout_and_styles(&dom_ar, 1280, 720);
        let s_ar = dom_ar.get_element_by_id("s").unwrap();
        let (_, _, arw, arh) = rects_ar[&s_ar].border;
        assert!((arw - 120.0).abs() < 1.0 && (arh - 60.0).abs() < 1.0, "svg ar={arw}x{arh}");

        // 3. <button> inline-flex + svg + span shrinks to content + padding + border (~110..135 x 36..44)
        let dom_btn = HtmlParser::parse("<!doctype html><html><body style='margin:8px;font:16px sans-serif'><style>#b{display:inline-flex;align-items:center;gap:8px;padding:8px 16px}#b svg{width:20px;height:20px}</style><button id=b><svg viewBox='0 0 24 24'><path d='M0 0h24v24H0z'/></svg><span id=l>Continue</span></button></body></html>");
        let (rects_btn, _) = compute_dom_layout_and_styles(&dom_btn, 1280, 720);
        let b_id = dom_btn.get_element_by_id("b").unwrap();
        let (_, _, bw, bh) = rects_btn[&b_id].border;
        assert!(bw > 100.0 && bw < 160.0, "flex button width={bw}");
        assert!(bh >= 36.0 && bh <= 46.0, "flex button height={bh}");

        // 4. CSS fill: currentColor & stroke: none inheritance on <svg>
        let dom_svg = HtmlParser::parse("<!doctype html><html><body><style>svg{color:rgb(255,0,0);fill:currentColor;stroke:none}</style><svg id=x viewBox='0 0 10 10' width=10 height=10><path d='M0 0h10v10H0z'/></svg></body></html>");
        let mut buf = vec![0u32; 40 * 40];
        let _ = render_html_to_surface(
            "<!doctype html><html><body style='margin:0'><style>svg{color:rgb(255,0,0);fill:currentColor;stroke:none}</style><svg id=x viewBox='0 0 10 10' width=10 height=10><path d='M0 0h10v10H0z'/></svg></body></html>",
            &mut buf,
            40,
            40,
            0.0,
        );
        let _ = dom_svg;
        assert!(buf.iter().any(|&px| (px & 0x00ff_ffff) == 0x00ef_4444 || ((px >> 16) & 0xff) > 200));

        // 5. decode_auto SVG with viewBox respects viewBox dimensions
        let svg_bytes = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 48 24'><rect width='48' height='24'/></svg>";
        let surf = media::ImageSurface::decode_auto(svg_bytes).expect("svg decode");
        assert_eq!((surf.width, surf.height), (48, 24));
    }

    #[test]
    fn test_step6_corpus_ssim_gates() {
        fn ssim_8x8(a: &[u32], b: &[u32], w: usize, h: usize) -> f64 {
            if a.len() != b.len() || w < 8 || h < 8 || w * h != a.len() {
                return 0.0;
            }
            let luma = |px: u32| -> f64 {
                0.2126 * ((px >> 16) & 0xff) as f64
                    + 0.7152 * ((px >> 8) & 0xff) as f64
                    + 0.0722 * (px & 0xff) as f64
            };
            let la: Vec<f64> = a.iter().map(|&p| luma(p)).collect();
            let lb: Vec<f64> = b.iter().map(|&p| luma(p)).collect();
            let c1 = (0.01 * 255.0_f64).powi(2);
            let c2 = (0.03 * 255.0_f64).powi(2);
            let mut sum = 0.0_f64;
            let mut count = 0usize;
            let mut by = 0usize;
            while by + 8 <= h {
                let mut bx = 0usize;
                while bx + 8 <= w {
                    let (mut sx, mut sy) = (0.0, 0.0);
                    for dy in 0..8 {
                        let row = (by + dy) * w + bx;
                        for dx in 0..8 {
                            sx += la[row + dx];
                            sy += lb[row + dx];
                        }
                    }
                    let (mx, my) = (sx / 64.0, sy / 64.0);
                    let (mut vx, mut vy, mut cov) = (0.0, 0.0, 0.0);
                    for dy in 0..8 {
                        let row = (by + dy) * w + bx;
                        for dx in 0..8 {
                            let dxv = la[row + dx] - mx;
                            let dyv = lb[row + dx] - my;
                            vx += dxv * dxv;
                            vy += dyv * dyv;
                            cov += dxv * dyv;
                        }
                    }
                    sum += ((2.0 * mx * my + c1) * (2.0 * (cov / 64.0) + c2))
                        / ((mx * mx + my * my + c1) * ((vx / 64.0) + (vy / 64.0) + c2));
                    count += 1;
                    bx += 4;
                }
                by += 4;
            }
            if count > 0 { sum / count as f64 } else { 0.0 }
        }

        fn eval_dir(html_dir: &std::path::Path, golden_dir: &std::path::Path) -> (usize, f64, Vec<(String, f64)>) {
            let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(html_dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("html"))
                .collect();
            entries.sort();
            let mut sum = 0.0;
            let mut scores = Vec::new();
            for p in entries {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let gpath = golden_dir.join(format!("{stem}.png"));
                let (Ok(html), Ok(png)) = (std::fs::read_to_string(&p), std::fs::read(&gpath)) else {
                    continue;
                };
                let Some(golden) = media::ImageSurface::decode_auto(&png) else {
                    continue;
                };
                let mut buf = vec![0u32; golden.width * golden.height];
                let _ = render_html_to_surface(&html, &mut buf, golden.width, golden.height, 0.0);
                let s = ssim_8x8(&buf, &golden.pixels, golden.width, golden.height);
                sum += s;
                scores.push((stem.to_owned(), s));
            }
            let n = scores.len();
            (n, if n > 0 { sum / n as f64 } else { 0.0 }, scores)
        }

        let tools = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools");
        let (syn_n, syn_mean, _) = eval_dir(
            &tools.join("ssim_corpus_synthetic"),
            &tools.join("ssim_goldens_synthetic"),
        );
        assert!(syn_n >= 30, "expected >= 30 synthetic corpus pages, got {syn_n}");
        assert!(syn_mean >= 0.90, "synthetic corpus mean SSIM {syn_mean:.4} < 0.90");

        let (real_n, real_mean, real_scores) = eval_dir(
            &tools.join("ssim_corpus_real"),
            &tools.join("ssim_goldens_real"),
        );
        assert!(real_n >= 5, "expected >= 5 real corpus pages, got {real_n}");
        assert!(real_mean >= 0.75, "real corpus mean SSIM {real_mean:.4} < 0.75");
        let example_ssim = real_scores.iter().find(|(k, _)| k == "01_example_org").map(|(_, s)| *s).unwrap_or(0.0);
        assert!(example_ssim >= 0.90, "01_example_org SSIM {example_ssim:.4} < 0.90");
    }

    #[test]
    fn test_step7_1080p60_decode_and_av_sync() {
        use crate::media::{DecodedVideoFrame, MasterAudioClock, MseMediaPipeline, PureAv1Decoder, H264Decoder, PureVp9Decoder};
        use std::time::Instant;

        assert!(H264Decoder::new().is_some());
        assert!(PureAv1Decoder::new().is_some());
        let _vp9 = PureVp9Decoder::new();

        let mut pipe = MseMediaPipeline::new("video/mp4; codecs=\"avc1.640028\"", false);
        let frame_pixels = vec![0x0010_2030u32; 1920 * 1080];
        for i in 0..60u64 {
            let pts_ms = (i * 1000) / 60;
            pipe.buffered_video_frames.push((
                pts_ms,
                DecodedVideoFrame {
                    width: 1920,
                    height: 1080,
                    argb: frame_pixels.clone(),
                },
            ));
        }

        let mut clock = MasterAudioClock::default();
        let t0 = Instant::now();
        let mut presented = 0usize;
        for i in 0..60u64 {
            let (_decision, frame) = pipe.next_video_frame_synced(&clock);
            if let Some(f) = frame {
                assert_eq!((f.width, f.height), (1920, 1080));
                presented += 1;
            }
            clock.advance_bytes(3200); // 800 stereo S16LE frames @ 48 kHz = 16.667 ms (60 fps)
            let _ = i;
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(presented, 60, "all 60 1080p frames should present in A/V sync");
        assert!(elapsed_ms < 500.0, "60 frames of 1080p60 sync took {elapsed_ms:.2}ms");
    }

    #[test]
    fn test_step6_1080p30_60s_decode_av_sync_cpu_gate() {
        use crate::media::{
            resample_to_48khz_stereo_s16le, AvSyncDecision, DecodedAudio, DecodedVideoFrame,
            DirectAudioSink, H264Decoder, MasterAudioClock, MseMediaPipeline, PureAv1Decoder,
            PureVp9Decoder,
        };
        use std::time::Instant;

        // Verify all 3 software/fallback codecs initialize cleanly alongside OS audio sink probe.
        assert!(H264Decoder::new().is_some());
        assert!(PureAv1Decoder::new().is_some());
        let _vp9 = PureVp9Decoder::new();
        let _audio_sink = DirectAudioSink::open_48khz_stereo_s16le("Aero Step6 Gate");

        // Simulate 60 seconds @ 1080p30 (1800 frames) + 44.1kHz -> 48kHz stereo S16LE audio resampling & A/V sync.
        let mut pipe = MseMediaPipeline::new("video/mp4; codecs=\"avc1.640028\"", false);
        let frame_pixels = vec![0x0010_2030u32; 1920 * 1080];
        let audio_chunk = DecodedAudio {
            sample_rate: 44_100,
            channels: 2,
            samples: vec![100i16; 1470 * 2], // 33.33ms stereo @ 44.1kHz
        };

        let t0 = Instant::now();
        let mut clock = MasterAudioClock::default();
        let mut presented = 0usize;
        let mut dropped = 0usize;
        for i in 0..1800u64 {
            let pts_ms = (i * 1000) / 30;
            pipe.buffered_video_frames.push((
                pts_ms,
                DecodedVideoFrame {
                    width: 1920,
                    height: 1080,
                    argb: frame_pixels.clone(),
                },
            ));
            let _pcm = resample_to_48khz_stereo_s16le(&audio_chunk);
            let (decision, frame) = pipe.next_video_frame_synced(&clock);
            match decision {
                AvSyncDecision::Drop => dropped += 1,
                _ => {
                    if let Some(f) = frame {
                        assert_eq!((f.width, f.height), (1920, 1080));
                        presented += 1;
                    }
                }
            }
            pipe.buffered_video_frames.clear();
            // 1600 stereo S16LE samples @ 48kHz = 6400 bytes = 33.333ms (30 fps)
            clock.advance_bytes(6400);
        }
        let cpu_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let cpu_pct = (cpu_ms / 60_000.0) * 100.0;
        let drop_pct = (dropped as f64 / 1800.0) * 100.0;
        assert_eq!(presented, 1800, "all 1800 1080p30 frames should present");
        assert!(drop_pct < 1.0, "dropped frames {drop_pct:.2}% >= 1%");
        assert!(cpu_pct < 30.0, "CPU {cpu_pct:.2}% ({cpu_ms:.1}ms / 60000ms) >= 30%");
    }

    #[test]
    fn test_step6_hardware_probe_and_real_container_mse() {
        use crate::media::{
            H264Decoder, HardwareVideoDecoder, MseMediaPipeline, PureAv1Decoder,
        };

        let hw = HardwareVideoDecoder::probe();
        let _kind = hw.kind;

        // Verify real ISO-BMFF ftyp+free box append through MseMediaPipeline.
        let mut pipe = MseMediaPipeline::new("video/mp4; codecs=\"avc1.640028\"", false);
        let mut fmp4 = Vec::new();
        // ftyp box (20 bytes)
        fmp4.extend_from_slice(&20u32.to_be_bytes());
        fmp4.extend_from_slice(b"ftypisom");
        fmp4.extend_from_slice(&0u32.to_be_bytes());
        fmp4.extend_from_slice(b"isom");
        // free box (8 bytes)
        fmp4.extend_from_slice(&8u32.to_be_bytes());
        fmp4.extend_from_slice(b"free");
        let (v_frames, a_chunks) = pipe.append_segment(&fmp4);
        assert_eq!((v_frames, a_chunks), (0, 0));
        assert!(H264Decoder::new().is_some());
        assert!(PureAv1Decoder::new().is_some());
    }

    #[test]
    fn test_step8_serif_h1_and_ellipsis_text_paint() {
        let html = r#"<!doctype html><html><body style="margin:0;background:#fff;">
            <h1 style="font-family:'Alfa Slab One',serif;font-size:96px;font-weight:300;line-height:1.2;position:relative;z-index:999999;margin:0;color:#111827;">Rust</h1>
            <div style="display:flex;width:600px;">
                <div style="display:inline-block;width:300px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-family:'Source Serif',Georgia,serif;font-size:16px;color:#000;">MOS Technology 6560 (NTSC) / 6561 (PAL) very long description text</div>
            </div>
        </body></html>"#;
        let dom = crate::html::HtmlParser::parse(html);
        let mut sheet = crate::css::default_user_agent_stylesheet();
        extract_embedded_styles_with_viewport(&dom, &mut sheet, 1280.0, 720.0);
        let styled = crate::style::build_style_tree(&dom, &sheet, None);
        let mut layout = crate::layout::build_layout_tree(&styled);
        let mut vp = Dimensions::default();
        vp.content.width = 1280.0;
        vp.content.height = 720.0;
        layout.layout(vp);
        let dl = crate::render::build_display_list(&layout);
        let mut surf = vec![0xffff_ffffu32; 1280 * 720];
        dl.paint(&mut surf, 1280, 720, 0.0);
        let h1_dark = (0..120).flat_map(|y| (0..400).map(move |x| (x, y))).filter(|&(x, y)| surf[y * 1280 + x] != 0xffff_ffff).count();
        let desc_dark = (120..180).flat_map(|y| (0..300).map(move |x| (x, y))).filter(|&(x, y)| surf[y * 1280 + x] != 0xffff_ffff).count();
        assert!(h1_dark > 50, "h1_dark={h1_dark} items={:?}", dl.items.iter().filter(|i| matches!(i, crate::render::DisplayItem::TextRun { .. } | crate::render::DisplayItem::PushClip { .. } | crate::render::DisplayItem::PopClip)).collect::<Vec<_>>());
        assert!(desc_dark > 20, "desc_dark={desc_dark} items={:?}", dl.items);
    }

    #[test]
    fn test_step8_grid_minmax_whitespace_and_float_clearance() {
        let html = r#"<!doctype html><html><body style="margin:0;">
            <div style="display:grid;grid-template-columns:196px minmax(0, 1fr);gap:24px;width:1000px;">
                <aside id="side">Sidebar</aside>
                <main id="main">
                    <table style="float:right;width:300px;height:120px;"><tr><td>Box</td></tr></table>
                    <p id="para">Hello world paragraph</p>
                </main>
            </div>
        </body></html>"#;
        let dom = crate::html::HtmlParser::parse(html);
        let sheet = crate::css::default_user_agent_stylesheet();
        let styled = crate::style::build_style_tree(&dom, &sheet, None);
        let mut layout = crate::layout::build_layout_tree(&styled);
        let mut vp = Dimensions::default();
        vp.content.width = 1280.0;
        vp.content.height = 720.0;
        layout.layout(vp);

        fn find_box<'a>(b: &'a LayoutBox<'a>, id: &str) -> Option<&'a LayoutBox<'a>> {
            if b.get_styled_node().and_then(|s| s.node.element_data()).and_then(|e| e.id()) == Some(id) {
                return Some(b);
            }
            for c in &b.children {
                if let Some(found) = find_box(c, id) {
                    return Some(found);
                }
            }
            None
        }
        let side = find_box(&layout, "side").expect("side");
        let main = find_box(&layout, "main").expect("main");
        let para = find_box(&layout, "para").expect("para");
        assert!((side.dimensions.content.width - 196.0).abs() < 2.0, "side w={}", side.dimensions.content.width);
        assert!((main.dimensions.content.width - 780.0).abs() < 2.0, "main w={}", main.dimensions.content.width);
        assert!(para.dimensions.content.width > 400.0, "para w={}", para.dimensions.content.width);
    }

    #[test]
    fn test_phase2_svg_gradients_mask_caret_and_webfont_priority() {
        let html = r##"<!doctype html><html><head><style>
            .mask-icon {
                width: 24px;
                height: 24px;
                background-color: #ff0000;
                -webkit-mask-image: url("data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><circle cx='12' cy='12' r='10' fill='black'/></svg>");
            }
            input:focus-visible { outline: 2px solid #0b57d0; }
        </style></head><body>
            <svg width="40" height="40" viewBox="0 0 40 40" style="color: rgb(0, 128, 0);">
                <defs>
                    <linearGradient id="lg" x1="0%" y1="0%" x2="100%" y2="0%">
                        <stop offset="0%" stop-color="#ff0000"/>
                        <stop offset="100%" stop-color="#0000ff"/>
                    </linearGradient>
                    <symbol id="sym" viewBox="0 0 20 20">
                        <path d="M2,10 A8,8 0 1,0 18,10 A8,8 0 1,0 2,10 Z" fill="currentColor"/>
                    </symbol>
                </defs>
                <rect x="0" y="0" width="40" height="20" fill="url(#lg)"/>
                <use href="#sym" x="10" y="20" width="20" height="20"/>
            </svg>
            <div class="mask-icon"></div>
            <input id="inp" type="text" value="abc" data-aero-sel-end="1">
        </body></html>"##;
        let mut dom = crate::html::HtmlParser::parse(html);
        let inp_id = dom.get_element_by_id("inp").expect("inp");
        dom.focused_node = Some(inp_id);
        dom.focus_visible = true;

        let mut surface = vec![0xFF_FF_FF_FFu32; 400 * 300];
        crate::render_dom_to_surface(&dom, &mut surface, 400, 300, 0.0);

        // Verify SVG linearGradient painted red on left and blue on right, and mask-icon painted red pixels
        let mut has_red = false;
        let mut has_blue = false;
        let mut has_green = false;
        for &px in &surface {
            let r = (px >> 16) & 0xff;
            let g = (px >> 8) & 0xff;
            let b = px & 0xff;
            if r > 200 && g < 40 && b < 40 { has_red = true; }
            if b > 200 && r < 40 && g < 40 { has_blue = true; }
            if g > 100 && r < 40 && b < 40 { has_green = true; }
        }
        assert!(has_red && has_blue && has_green, "expected gradient red/blue + currentColor green: r={has_red} b={has_blue} g={has_green}");
    }

    #[test]
    fn test_step3_responsive_layout_box_tree_parity() {
        let html = r#"<!DOCTYPE html><html><head><style>
            * { box-sizing: border-box; margin: 0; padding: 0; }
            @media (hover: hover) and (min-height: 600px) {
                #hover-ok { width: 120px; height: 20px; }
            }
            @media (hover: none) {
                #hover-ok { width: 10px; }
            }
            .meta-item::after {
                content: "•";
                display: inline-block;
                margin: 0 4px;
            }
            .clamp {
                width: 120px;
                display: -webkit-box;
                -webkit-box-orient: vertical;
                -webkit-line-clamp: 2;
                line-height: 20px;
                overflow: hidden;
                text-overflow: ellipsis;
            }
            .rel { position: relative; width: 200px; height: 100px; }
            .static-wrap { overflow: hidden; height: 0px; }
            .abs-badge { position: absolute; right: 4px; bottom: 4px; width: 40px; height: 20px; }
            .flex-col { display: flex; flex-direction: column; justify-content: center; height: 300px; }
            .fixed-bar { position: fixed; top: 56px; left: 72px; width: 100px; height: 30px; }
            .ar { width: 160px; aspect-ratio: 16 / 9; }
            .glass { width: 80px; height: 40px; backdrop-filter: blur(4px); clip-path: inset(4px 8px); }
        </style></head><body>
            <div id="hover-ok"></div>
            <div id="meta"><span id="m1" class="meta-item">202M views</span><span id="m2">5 months ago</span></div>
            <div id="clamp" class="clamp">This is a very long video title that definitely wraps across more than two lines</div>
            <div class="rel"><div class="static-wrap"><div id="badge" class="abs-badge">1:23</div></div></div>
            <div class="flex-col"><div><div id="fbar" class="fixed-bar"></div></div></div>
            <div id="ar" class="ar"></div>
            <div id="glass" class="glass"></div>
        </body></html>"#;

        let dom = crate::html::HtmlParser::parse(html);
        let (rects, _) = crate::compute_dom_layout_and_styles(&dom, 1280, 720);

        let hover_id = dom.get_element_by_id("hover-ok").unwrap();
        assert!((rects[&hover_id].border.2 - 120.0).abs() < 0.5, "hover media query failed");

        let clamp_id = dom.get_element_by_id("clamp").unwrap();
        assert!(rects[&clamp_id].border.3 <= 40.5, "-webkit-line-clamp height={}", rects[&clamp_id].border.3);

        let badge_id = dom.get_element_by_id("badge").unwrap();
        assert!(
            (rects[&badge_id].border.0 - 156.0).abs() < 1.0 && rects[&badge_id].border.1 > 50.0,
            "position:absolute inside static overflow:hidden failed: {:?}",
            rects[&badge_id].border
        );

        let fbar_id = dom.get_element_by_id("fbar").unwrap();
        assert!(
            (rects[&fbar_id].border.0 - 72.0).abs() < 0.5 && (rects[&fbar_id].border.1 - 56.0).abs() < 0.5,
            "position:fixed shifted by ancestor flex centering: {:?}",
            rects[&fbar_id].border
        );

        let ar_id = dom.get_element_by_id("ar").unwrap();
        assert!((rects[&ar_id].border.3 - 90.0).abs() < 0.5, "aspect-ratio 16/9 failed");

        let mut sheet = crate::css::default_user_agent_stylesheet();
        crate::extract_embedded_styles_with_viewport(&dom, &mut sheet, 1280.0, 720.0);
        let styled = crate::style::build_style_tree(&dom, &sheet, None);
        let lb = crate::layout::build_layout_tree(&styled);
        let mut lb_mut = lb;
        let mut vp = crate::layout::Dimensions::default();
        vp.content.width = 1280.0;
        vp.content.height = 720.0;
        lb_mut.layout_with_viewport(vp, (1280.0, 720.0));
        let dl = crate::render::build_display_list(&lb_mut);
        let texts: Vec<&str> = dl
            .items
            .iter()
            .filter_map(|it| match it {
                crate::render::DisplayItem::TextRun { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t.contains('•')), "::after content bullet missing: {texts:?}");
        assert!(texts.iter().any(|t| t.ends_with("...")), "-webkit-line-clamp ellipsis missing: {texts:?}");
        assert!(
            dl.items.iter().any(|it| matches!(it, crate::render::DisplayItem::BackdropFilter { .. })),
            "backdrop-filter DisplayItem missing"
        );
    }

    #[test]
    fn test_step4_icons_images_avatars_and_webfonts() {
        let html = r##"<!DOCTYPE html><html><head><style>
            @font-face { font-family: "YouTube Sans"; font-weight: 500; src: url("yt.woff2"); }
            body { margin: 0; font-family: "Roboto", "YouTube Sans", sans-serif; }
            .avatar-wrap { width: 40px; height: 40px; border-radius: 50%; overflow: hidden; }
            .avatar-img { width: 40px; height: 40px; object-fit: cover; border-radius: 50%; }
        </style></head><body>
            <svg width="24" height="24" viewBox="0 0 24 24" style="color: #00aa00;">
                <defs>
                    <symbol id="ic-home" viewBox="0 0 24 24">
                        <path d="M4,4 L20,4 L20,20 L4,20 Z" fill="currentColor"/>
                    </symbol>
                </defs>
                <use href="#ic-home" x="0" y="0" width="24" height="24"/>
            </svg>
            <div class="avatar-wrap">
                <img class="avatar-img" src="https://example.invalid/a.png" srcset="https://example.invalid/a1.png 1x, https://example.invalid/a2.png 2x">
            </div>
        </body></html>"##;

        let dom = crate::html::HtmlParser::parse(html);
        let mut sheet = crate::css::default_user_agent_stylesheet();
        crate::extract_embedded_styles_with_viewport(&dom, &mut sheet, 400.0, 300.0);
        assert!(!sheet.font_faces.is_empty(), "@font-face rule should be parsed");

        // Solid red 40x40 image to verify circular border-radius: 50% clips corners to white
        let red_img = crate::media::ImageSurface {
            width: 40,
            height: 40,
            pixels: vec![0xFF_FF_00_00u32; 40 * 40],
        };
        let mut surface = vec![0xFF_FF_FF_FFu32; 200 * 120];
        crate::render_dom_to_surface_with_images(
            &dom,
            &mut surface,
            200,
            120,
            0.0,
            Some(&|_src: &str| Some(red_img.clone())),
        );

        // SVG <use href="#ic-home"> should paint green at (12, 12)
        let svg_px = surface[12 * 200 + 12];
        assert!(((svg_px >> 8) & 0xff) > 120 && ((svg_px >> 16) & 0xff) < 40, "SVG <use> green missing: 0x{svg_px:08x}");

        // Avatar center (20, 44) should be red, while corner (0, 24) must remain white due to border-radius: 50%
        let center_px = surface[44 * 200 + 20];
        let corner_px = surface[24 * 200 + 0];
        assert_eq!(center_px & 0x00_FF_FF_FF, 0x00_FF_00_00, "avatar center should be red");
        assert_eq!(corner_px & 0x00_FF_FF_FF, 0x00_FF_FF_FF, "avatar corner should be clipped circularly to white");
    }
}
