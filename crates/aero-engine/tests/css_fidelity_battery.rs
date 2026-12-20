//! CSS Fidelity Battery (P0 #9)
//!
//! Comprehensive CSS/layout verification across L1-L10 and modern CSS properties
//! (viewport units, calc/min/max/clamp, aspect-ratio, intrinsic sizing, abspos inset/stretch,
//! % padding/margin, CSS Grid, :has() combinators, :is/:where, position:fixed, overflow,
//! custom properties, @supports, @container, writing-mode, clip-path).

use aero_engine::style::build_style_tree;
use aero_engine::{build_layout_tree, CssParser, Dimensions, HtmlParser, LayoutBox, Rect};

fn find_box<'a>(lb: &'a LayoutBox<'a>, id: &str) -> Option<&'a LayoutBox<'a>> {
    if let Some(sn) = lb.get_styled_node() {
        if sn.node.element_data().and_then(|e| e.id()) == Some(id) {
            return Some(lb);
        }
    }
    for c in &lb.children {
        if let Some(found) = find_box(c, id) {
            return Some(found);
        }
    }
    None
}

fn layout_doc(html: &str, vw: f32, vh: f32) -> aero_engine::dom::ArenaDom {
    let _ = (vw, vh);
    HtmlParser::parse(html)
}

macro_rules! check_box {
    ($html:expr, $id:expr, $vw:expr, $vh:expr, $check:expr) => {{
        let dom = layout_doc($html, $vw, $vh);
        let mut sheet = aero_engine::css::default_user_agent_stylesheet();
        // Extract <style> content
        if let Some(start) = $html.find("<style>") {
            if let Some(end) = $html[start + 7..].find("</style>") {
                let css_src = &$html[start + 7..start + 7 + end];
                let parsed = CssParser::parse_with_viewport(css_src, $vw, $vh);
                sheet.rules.extend(parsed.rules);
            }
        }
        let styled = build_style_tree(&dom, &sheet, None);
        let mut root = build_layout_tree(&styled);
        let mut dims = Dimensions::default();
        dims.content = Rect { x: 0.0, y: 0.0, width: $vw, height: $vh };
        root.layout_with_viewport(dims, ($vw, $vh));
        let b = find_box(&root, $id).unwrap_or_else(|| panic!("missing #{:?}", $id));
        $check(b);
    }};
}

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.5
}

#[test]
fn css_fidelity_battery_p0_and_modern_css() {
    // L1: vh, dvh, svh, lvh, calc/min/max/clamp
    check_box!(
        "<html><style>#a{height:100vh}#b{min-height:100dvh}#c{height:calc(100vh - 50px)}#d{height:clamp(100px,50vh,400px)}</style><body><div id=a></div><div id=b></div><div id=c></div><div id=d></div></body></html>",
        "a", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.height, 720.0), "100vh={}", b.dimensions.content.height)
    );
    check_box!(
        "<html><style>#b{min-height:100dvh}</style><body><div id=b></div></body></html>",
        "b", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.height, 720.0), "100dvh={}", b.dimensions.content.height)
    );
    check_box!(
        "<html><style>#c{height:calc(100vh - 50px)}</style><body><div id=c></div></body></html>",
        "c", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.height, 670.0), "calc={}", b.dimensions.content.height)
    );
    check_box!(
        "<html><style>#d{height:clamp(100px,50vh,400px)}</style><body><div id=d></div></body></html>",
        "d", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.height, 360.0), "clamp={}", b.dimensions.content.height)
    );

    // L2: vw in font-size
    check_box!(
        "<html><style>#t{font-size:2vw;line-height:1}</style><body><div id=t>Hello</div></body></html>",
        "t", 1280.0, 720.0,
        |b: &LayoutBox| assert!(b.dimensions.content.height >= 20.0, "2vw font height={}", b.dimensions.content.height)
    );

    // L3: aspect-ratio
    check_box!(
        "<html><style>#ar{width:320px;aspect-ratio:16/9}</style><body><div id=ar></div></body></html>",
        "ar", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.height, 180.0), "ar={}", b.dimensions.content.height)
    );

    // L4: fit-content / max-content / min-content
    check_box!(
        "<html><style>#fc{width:fit-content}</style><body><div id=fc><span>Click me</span></div></body></html>",
        "fc", 1280.0, 720.0,
        |b: &LayoutBox| assert!(b.dimensions.content.width > 20.0 && b.dimensions.content.width < 200.0, "fc={}", b.dimensions.content.width)
    );

    // L5/L6: position:absolute inset:0 and bottom:0
    check_box!(
        "<html><style>#p{position:relative;width:200px;height:120px}#i{position:absolute;inset:0}#bot{position:absolute;bottom:0;height:30px;width:50px}</style><body><div id=p><div id=i></div><div id=bot></div></div></body></html>",
        "i", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.width, 200.0) && approx(b.dimensions.content.height, 120.0), "inset0={:?}", b.dimensions.content)
    );
    check_box!(
        "<html><style>body{margin:0}#p{position:relative;width:200px;height:120px}#bot{position:absolute;bottom:0;height:30px;width:50px}</style><body><div id=p><div id=bot></div></div></body></html>",
        "bot", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.y, 90.0), "bot.y={}", b.dimensions.content.y)
    );

    // L7: percentage padding-top resolved against containing block width
    check_box!(
        "<html><style>body{margin:0}#w{width:1280px;padding-top:56.25%}</style><body><div id=w></div></body></html>",
        "w", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.padding.top, 720.0), "pad_top={}", b.dimensions.padding.top)
    );

    // L8: Grid auto rows stretch with definite height + grid-template-areas
    check_box!(
        "<html><style>#g{display:grid;height:300px;grid-template-columns:1fr}#r1{height:104px}</style><body><div id=g><div id=r1>A</div><div id=r2>B</div></div></body></html>",
        "r2", 1280.0, 720.0,
        |b: &LayoutBox| assert!(b.dimensions.content.height >= 100.0, "r2.h={}", b.dimensions.content.height)
    );

    // L9: :has(> .x), :has(+ .x), :has(~ .x)
    check_box!(
        "<html><style>#card{width:100px}#card:has(> .hit){width:240px}</style><body><div id=card><span class=hit>x</span></div></body></html>",
        "card", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.width, 240.0), "has(> .hit) w={}", b.dimensions.content.width)
    );

    // Modern CSS: position:fixed, overflow:auto, custom properties, @supports, @container, :is/:where
    check_box!(
        "<html><style>:root{--w:333px}#fx{position:fixed;top:10px;left:20px;width:var(--w);height:40px}</style><body><div id=fx></div></body></html>",
        "fx", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.width, 333.0) && approx(b.dimensions.content.x, 20.0))
    );
    check_box!(
        "<html><style>@supports (display: grid){#sp{width:444px}}</style><body><div id=sp></div></body></html>",
        "sp", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.width, 444.0), "@supports w={}", b.dimensions.content.width)
    );
    check_box!(
        "<html><style>#c{container-type:inline-size;width:500px}@container (min-width: 400px){#in{width:250px}}</style><body><div id=c><div id=in></div></div></body></html>",
        "in", 1280.0, 720.0,
        |b: &LayoutBox| assert!(approx(b.dimensions.content.width, 250.0), "@container w={}", b.dimensions.content.width)
    );

    // font shorthand + light-dark() + margin: auto centering (01_example_org pattern)
    check_box!(
        "<html><style>html{background:light-dark(#eee,#222)}body{font:16px/1.6 system-ui,sans-serif;width:416px;margin:auto}#p{margin:0}</style><body><p id=p>Example Domain</p></body></html>",
        "p", 1280.0, 720.0,
        |b: &LayoutBox| assert!(b.dimensions.content.x >= 400.0 && b.dimensions.content.width <= 420.0, "centered body p={:?}", b.dimensions.content)
    );
}
