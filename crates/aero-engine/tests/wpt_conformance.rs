//! WPT (Web Platform Tests) Conformance Suite for CSS Cascade/@layer/@scope/@container,
//! Grid/Subgrid, Flexbox/Table/BFC, RTL/Writing-Modes, SVG Filters/Masks, and ARIA A11y Tree.

use aero_engine::a11y::{build_a11y_tree, A11yRole};
use aero_engine::style::build_style_tree;
use aero_engine::{build_layout_tree, Color, CssParser, HtmlParser, ImageSurface, Value};

fn find_box_by_id<'a>(lb: &'a aero_engine::LayoutBox<'a>, id: &str) -> Option<&'a aero_engine::LayoutBox<'a>> {
    use aero_engine::layout::BoxType;
    let sn_opt = match lb.box_type {
        BoxType::BlockNode(sn)
        | BoxType::InlineNode(sn)
        | BoxType::FlexNode(sn)
        | BoxType::GridNode(sn)
        | BoxType::TableNode(sn)
        | BoxType::TableRowNode(sn)
        | BoxType::TableCellNode(sn) => Some(sn),
        BoxType::AnonymousBlock => None,
    };
    if let Some(sn) = sn_opt {
        if let aero_engine::NodeType::Element(ref el) = sn.node.node_type {
            if el.id() == Some(id) {
                return Some(lb);
            }
        }
    }
    for ch in &lb.children {
        if let Some(found) = find_box_by_id(ch, id) {
            return Some(found);
        }
    }
    None
}

fn find_styled_by_id<'a>(sn: &'a aero_engine::style::StyledNode<'a>, id: &str) -> Option<&'a aero_engine::style::StyledNode<'a>> {
    if let aero_engine::NodeType::Element(ref el) = sn.node.node_type {
        if el.id() == Some(id) {
            return Some(sn);
        }
    }
    for ch in &sn.children {
        if let Some(found) = find_styled_by_id(ch, id) {
            return Some(found);
        }
    }
    None
}

#[test]
fn wpt_css_layer_scope_and_ancestor_container_queries() {
    let html = r#"
        <div id="wide" style="container-type: inline-size; container-name: card; width: 600px;">
            <div class="card">
                <p id="wide_p">Wide</p>
                <div class="slot"><p id="scoped_out">Out</p></div>
            </div>
        </div>
        <div id="narrow" style="container-type: inline-size; container-name: card; width: 300px;">
            <div class="card">
                <p id="narrow_p">Narrow</p>
            </div>
        </div>
    "#;
    let css = r#"
        @layer base, overrides;
        @layer overrides { p { color: #112233; } }
        @layer base { p { color: #ff0000; } }
        @scope (.card) to (.slot) {
            p { background-color: #00ff00; }
        }
        @container card (min-width: 500px) {
            #wide_p { font-size: 24px; }
            #narrow_p { font-size: 24px; }
        }
    "#;
    let dom = HtmlParser::parse(html);
    let sheet = CssParser::parse(css);
    let styled = build_style_tree(&dom, &sheet, None);

    // @layer overrides beats @layer base
    let wide_p = find_styled_by_id(&styled, "wide_p").unwrap();
    assert_eq!(wide_p.color(), Color::rgb(0x11, 0x22, 0x33));
    // @container (min-width: 500px) matches inside 600px container, NOT inside 300px container!
    assert_eq!(
        wide_p.value("font-size"),
        Some(&Value::Length(24.0, aero_engine::css::Unit::Px))
    );
    let narrow_p = find_styled_by_id(&styled, "narrow_p").unwrap();
    assert_ne!(
        narrow_p.value("font-size"),
        Some(&Value::Length(24.0, aero_engine::css::Unit::Px))
    );
    // @scope (.card) to (.slot) applies to #wide_p, excluded inside .slot (#scoped_out)
    assert_eq!(wide_p.background_color(), Some(Color::rgb(0x00, 0xff, 0x00)));
    let scoped_out = find_styled_by_id(&styled, "scoped_out").unwrap();
    assert_ne!(scoped_out.background_color(), Some(Color::rgb(0x00, 0xff, 0x00)));
}

#[test]
fn wpt_grid_subgrid_flexbox_table_and_rtl() {
    let html = r#"
        <div id="grid" style="display: grid; grid-template-columns: 120px 180px; width: 300px;">
            <div id="sub" style="display: grid; grid-column: 1 / 3; grid-template-columns: subgrid;">
                <div id="s1" style="height: 20px;">A</div>
                <div id="s2" style="height: 20px;">B</div>
            </div>
        </div>
        <div id="flex" style="display: flex; width: 300px; direction: rtl;">
            <div id="f1" style="flex: 1 0 0px; height: 20px;">1</div>
            <div id="f2" style="flex: 2 0 0px; height: 20px;">2</div>
        </div>
        <table id="tbl" style="width: 300px;">
            <tr><td id="c1">X</td><td id="c2">Y</td></tr>
        </table>
    "#;
    let dom = HtmlParser::parse(html);
    let sheet = CssParser::parse("");
    let styled = build_style_tree(&dom, &sheet, None);
    let mut layout = build_layout_tree(&styled);
    layout.layout(aero_engine::Dimensions {
        content: aero_engine::Rect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 },
        ..Default::default()
    });

    let s1 = find_box_by_id(&layout, "s1").unwrap();
    let s2 = find_box_by_id(&layout, "s2").unwrap();
    assert!((s1.dimensions.content.width - 120.0).abs() < 2.0);
    assert!((s2.dimensions.content.width - 180.0).abs() < 2.0);

    let f1 = find_box_by_id(&layout, "f1").unwrap();
    let f2 = find_box_by_id(&layout, "f2").unwrap();
    assert!((f1.dimensions.content.width - 100.0).abs() < 2.0);
    assert!((f2.dimensions.content.width - 200.0).abs() < 2.0);
    // In RTL flex row, f1 starts to the right of f2
    assert!(f1.dimensions.content.x > f2.dimensions.content.x);

    let c1 = find_box_by_id(&layout, "c1").unwrap();
    let c2 = find_box_by_id(&layout, "c2").unwrap();
    assert!(c2.dimensions.content.x > c1.dimensions.content.x);
}

#[test]
fn wpt_svg_filter_and_mask_rasterization() {
    let svg = r##"
        <svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">
            <defs>
                <filter id="blur"><feGaussianBlur stdDeviation="2"/></filter>
                <mask id="m"><rect x="0" y="0" width="32" height="64" fill="#ffffff"/></mask>
            </defs>
            <rect x="0" y="0" width="64" height="64" fill="#ff0000" filter="url(#blur)" mask="url(#m)"/>
        </svg>
    "##;
    let surface = ImageSurface::decode_auto(svg.as_bytes()).expect("SVG with filter and mask should rasterize");
    assert_eq!(surface.width, 64);
    assert_eq!(surface.height, 64);
    // Left half should have red pixels, far right should be masked out (alpha == 0)
    let left_px = surface.pixels[32 * 64 + 8];
    let right_px = surface.pixels[32 * 64 + 56];
    let left_r = (left_px >> 16) & 0xff;
    let right_a = (right_px >> 24) & 0xff;
    assert!(left_r > 100);
    assert_eq!(right_a, 0);
}

#[test]
fn wpt_full_aria_accessibility_tree() {
    let html = r#"
        <nav aria-label="Primary">
            <button id="b1" aria-expanded="true">Menu</button>
            <span id="desc">Opens navigation</span>
            <input id="cb" type="checkbox" aria-checked="true" aria-describedby="desc">
            <div aria-hidden="true">Hidden</div>
            <div role="status" aria-live="polite">Saved</div>
        </nav>
    "#;
    let dom = HtmlParser::parse(html);
    let tree = build_a11y_tree(&dom);
    fn collect<'a>(n: &'a aero_engine::a11y::A11yNode, out: &mut Vec<&'a aero_engine::a11y::A11yNode>) {
        out.push(n);
        for c in &n.children {
            collect(c, out);
        }
    }
    let mut nodes = Vec::new();
    collect(&tree.root, &mut nodes);
    assert!(nodes.iter().any(|n| n.role == A11yRole::Navigation && n.name == "Primary"));
    assert!(nodes.iter().any(|n| n.role == A11yRole::Button && n.expanded == Some(true)));
    assert!(nodes.iter().any(|n| n.role == A11yRole::CheckBox && n.checked == Some(true) && n.description.as_deref() == Some("Opens navigation")));
    assert!(nodes.iter().any(|n| n.role == A11yRole::Status && n.live.as_deref() == Some("polite")));
    assert!(!nodes.iter().any(|n| n.name == "Hidden"));
}
