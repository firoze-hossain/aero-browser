//! # Aero Layout Engine & Box Model
//!
//! Pure-Rust, `no_std + alloc` hierarchical layout engine supporting:
//! - CSS Box Model (margin, border, padding, content, `box-sizing: border-box | content-box`)
//! - Block & Inline formatting contexts with word-level line wrapping
//! - **Flexbox** (`flex-direction`, `justify-content`, `align-items`, `flex-wrap`, `flex-grow`, `flex-shrink`, `gap`, `order`)
//! - **CSS Grid** (`grid-template-columns`, `grid-template-rows`, `fr`/`px`/`%`/`repeat()`, `gap`)
//! - **Table** layout (`table`, `table-row`, `table-cell`)
//! - **Positioning** (`static`, `relative`, `absolute`, `fixed`, `sticky` with `top`/`right`/`bottom`/`left`)
//! - Replaced elements (`<img>`, `<video>`, `<canvas>`, `<svg>`, `<input>`, `<textarea>`)
//! - Hit testing with stacking order awareness

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, string::String, vec, vec::Vec};

use crate::css::{Unit, Value};
use crate::dom::NodeType;
use crate::style::{Display, Position, StyledNode};

/// 2D rectangle in browser screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Checks if a point `(px, py)` is inside this rectangle.
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }

    pub fn expanded_by(&self, edge: EdgeSizes) -> Rect {
        Rect {
            x: self.x - edge.left,
            y: self.y - edge.top,
            width: self.width + edge.left + edge.right,
            height: self.height + edge.top + edge.bottom,
        }
    }
}

/// Quad-edge sizes for margins, borders, and padding.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EdgeSizes {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl EdgeSizes {
    pub const fn all(val: f32) -> Self {
        EdgeSizes {
            top: val,
            right: val,
            bottom: val,
            left: val,
        }
    }
}

/// Standard CSS Box Model dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Dimensions {
    pub content: Rect,
    pub padding: EdgeSizes,
    pub border: EdgeSizes,
    pub margin: EdgeSizes,
}

impl Dimensions {
    pub fn padding_box(&self) -> Rect {
        self.content.expanded_by(self.padding)
    }

    pub fn border_box(&self) -> Rect {
        self.padding_box().expanded_by(self.border)
    }

    pub fn margin_box(&self) -> Rect {
        self.border_box().expanded_by(self.margin)
    }
}

/// Classification of layout boxes.
#[derive(Debug, Clone)]
pub enum BoxType<'a> {
    BlockNode(&'a StyledNode<'a>),
    InlineNode(&'a StyledNode<'a>),
    FlexNode(&'a StyledNode<'a>),
    GridNode(&'a StyledNode<'a>),
    TableNode(&'a StyledNode<'a>),
    TableRowNode(&'a StyledNode<'a>),
    TableCellNode(&'a StyledNode<'a>),
    AnonymousBlock,
}

/// A node in the visual layout box tree.
#[derive(Debug, Clone)]
pub struct LayoutBox<'a> {
    pub dimensions: Dimensions,
    pub positioned_cb: Dimensions,
    pub box_type: BoxType<'a>,
    pub children: Vec<LayoutBox<'a>>,
    pub subgrid_cols: Vec<f32>,
    pub subgrid_rows: Vec<f32>,
    pub fragment_text: Option<String>,
    pub forced_width: Option<f32>,
    pub forced_height: Option<f32>,
}

impl<'a> LayoutBox<'a> {
    pub fn new(box_type: BoxType<'a>) -> Self {
        LayoutBox {
            dimensions: Dimensions::default(),
            positioned_cb: Dimensions::default(),
            box_type,
            children: Vec::new(),
            subgrid_cols: Vec::new(),
            subgrid_rows: Vec::new(),
            fragment_text: None,
            forced_width: None,
            forced_height: None,
        }
    }

    pub fn get_styled_node(&self) -> Option<&'a StyledNode<'a>> {
        match self.box_type {
            BoxType::BlockNode(node)
            | BoxType::InlineNode(node)
            | BoxType::FlexNode(node)
            | BoxType::GridNode(node)
            | BoxType::TableNode(node)
            | BoxType::TableRowNode(node)
            | BoxType::TableCellNode(node) => Some(node),
            BoxType::AnonymousBlock => None,
        }
    }

    /// Recursively translates this box and all its children along the X axis.
    fn estimate_min_intrinsic_width_with_viewport(&self, viewport: (f32, f32)) -> f32 {
        if let Some(s) = self.get_styled_node() {
            if let Some(text) = s.text_str() {
                let fs = s
                    .value("font-size")
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                    .unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder"),
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                let fam = crate::font::classify_font_family(s.value("font-family"));
                return text
                    .split_whitespace()
                    .map(|w| crate::font::measure_text_family(w, fs, bold, fam).0)
                    .fold(0.0f32, f32::max);
            }
        }
        self.children
            .iter()
            .map(|c| c.estimate_min_intrinsic_width_with_viewport(viewport))
            .fold(0.0f32, f32::max)
    }

    pub fn translate_x(&mut self, dx: f32) {
        self.dimensions.content.x += dx;
        for child in &mut self.children {
            if !child
                .get_styled_node()
                .is_some_and(|s| s.position() == Position::Fixed)
            {
                child.translate_x(dx);
            }
        }
    }

    /// Recursively translates this box and all its children along the Y axis.
    pub fn translate_y(&mut self, dy: f32) {
        self.dimensions.content.y += dy;
        for child in &mut self.children {
            if !child
                .get_styled_node()
                .is_some_and(|s| s.position() == Position::Fixed)
            {
                child.translate_y(dy);
            }
        }
    }

    /// Recursively computes layout geometry based on the containing block dimensions.
    pub fn layout(&mut self, containing_block: Dimensions) {
        let vw = containing_block.content.width.max(1.0);
        let vh = containing_block.content.height.max(1.0);
        self.layout_with_viewport(containing_block, (vw, vh));
    }

    /// Runs layout with explicit `QuirksMode` (applying quirks box-sizing on `table`/`input` and `body` viewport fill).
    pub fn layout_with_quirks(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
        quirks: crate::dom::QuirksMode,
    ) {
        self.layout_with_viewport(containing_block, viewport);
        if quirks == crate::dom::QuirksMode::Quirks {
            self.apply_quirks_box_sizing();
            self.apply_quirks_line_height();
            self.apply_quirks_body_height(viewport.1);
        }
    }

    fn apply_quirks_line_height(&mut self) {
        if matches!(self.box_type, BoxType::InlineNode(_)) {
            if let Some(s) = self.get_styled_node() {
                let is_text = s.text_str().is_some();
                let is_replaced = s.node.tag_name().is_some_and(|t| {
                    matches!(
                        t.to_ascii_lowercase().as_str(),
                        "img" | "svg" | "canvas" | "video" | "input" | "button" | "select" | "textarea"
                    )
                });
                let has_explicit_h = s
                    .value("height")
                    .is_some_and(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")));
                if !is_text
                    && !is_replaced
                    && !has_explicit_h
                    && self.children.iter().all(|c| c.dimensions.content.height <= 0.0)
                    && self.dimensions.padding.top + self.dimensions.padding.bottom == 0.0
                    && self.dimensions.border.top + self.dimensions.border.bottom == 0.0
                {
                    self.dimensions.content.height = 0.0;
                }
            }
        }
        for child in &mut self.children {
            child.apply_quirks_line_height();
        }
    }

    fn apply_quirks_body_height(&mut self, viewport_h: f32) {
        if let Some(s) = self.get_styled_node() {
            if s.node.tag_name().is_some_and(|t| t.eq_ignore_ascii_case("body")) {
                let has_explicit_h = s
                    .value("height")
                    .is_some_and(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")));
                if !has_explicit_h {
                    let non_c_h = self.dimensions.margin.top
                        + self.dimensions.margin.bottom
                        + self.dimensions.border.top
                        + self.dimensions.border.bottom
                        + self.dimensions.padding.top
                        + self.dimensions.padding.bottom;
                    let min_h = (viewport_h - non_c_h).max(0.0);
                    if self.dimensions.content.height < min_h {
                        self.dimensions.content.height = min_h;
                    }
                }
                return;
            }
        }
        for child in &mut self.children {
            child.apply_quirks_body_height(viewport_h);
        }
    }

    fn apply_quirks_box_sizing(&mut self) {
        if let Some(s) = self.get_styled_node() {
            if matches!(s.node.tag_name(), Some("table" | "input" | "select")) {
                let pad_border_w = self.dimensions.padding.left
                    + self.dimensions.padding.right
                    + self.dimensions.border.left
                    + self.dimensions.border.right;
                if self.dimensions.content.width > pad_border_w {
                    self.dimensions.content.width =
                        (self.dimensions.content.width - pad_border_w).max(0.0);
                }
            }
        }
        for child in &mut self.children {
            child.apply_quirks_box_sizing();
        }
    }

    /// Recursively computes layout geometry using an explicit `(viewport_w, viewport_h)`
    /// for viewport-relative CSS units (`vw`, `vh`, `vmin`, `vmax`).
    pub fn layout_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        let eff_cb = if self
            .get_styled_node()
            .is_some_and(|s| s.position() == Position::Absolute)
            && (self.positioned_cb.content.width > 0.0 || self.positioned_cb.content.height > 0.0)
        {
            self.positioned_cb
        } else {
            containing_block
        };
        match self.box_type {
            BoxType::BlockNode(_) | BoxType::AnonymousBlock => {
                self.layout_block_with_viewport(eff_cb, viewport)
            }
            BoxType::InlineNode(_) => self.layout_inline_with_viewport(eff_cb, viewport),
            BoxType::FlexNode(_) => self.layout_flex_with_viewport(eff_cb, viewport),
            BoxType::GridNode(_) => self.layout_grid_with_viewport(eff_cb, viewport),
            BoxType::TableNode(_) => self.layout_table_with_viewport(eff_cb, viewport),
            BoxType::TableRowNode(_) => self.layout_block_with_viewport(eff_cb, viewport),
            BoxType::TableCellNode(_) => self.layout_block_with_viewport(eff_cb, viewport),
        }
        self.apply_positioning(eff_cb, viewport);
        self.apply_transform_translation(viewport);
    }

    fn apply_transform_translation(&mut self, viewport: (f32, f32)) {
        let Some(style) = self.get_styled_node() else {
            return;
        };
        let Some(Value::Keyword(raw)) = style.value("transform") else {
            return;
        };
        let t = raw.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            return;
        }
        let bb = self.dimensions.border_box();
        let parse_len = |tok: &str, basis: f32| -> f32 {
            let s = tok.trim();
            if let Some(pct) = s.strip_suffix('%') {
                pct.trim().parse::<f32>().unwrap_or(0.0) * 0.01 * basis
            } else {
                crate::css::CssParser::try_parse_length(s)
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, basis))
                    .unwrap_or(0.0)
            }
        };
        let mut tx = 0.0f32;
        let mut ty = 0.0f32;
        let mut rest = t;
        while let Some(open) = rest.find('(') {
            let fname = rest[..open]
                .trim()
                .rsplit(|c: char| c.is_whitespace() || c == ')')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let after = &rest[open + 1..];
            let Some(close) = after.find(')') else {
                break;
            };
            let args: Vec<&str> = after[..close].split(',').collect();
            match fname.as_str() {
                "translate" | "translate3d" => {
                    if let Some(a0) = args.first() {
                        tx += parse_len(a0, bb.width);
                    }
                    if let Some(a1) = args.get(1) {
                        ty += parse_len(a1, bb.height);
                    }
                }
                "translatex" => {
                    if let Some(a0) = args.first() {
                        tx += parse_len(a0, bb.width);
                    }
                }
                "translatey" => {
                    if let Some(a0) = args.first() {
                        ty += parse_len(a0, bb.height);
                    }
                }
                "matrix" if args.len() >= 6 => {
                    tx += args[4].trim().parse::<f32>().unwrap_or(0.0);
                    ty += args[5].trim().parse::<f32>().unwrap_or(0.0);
                }
                _ => {}
            }
            rest = &after[close + 1..];
        }
        if tx.abs() > 0.01 {
            self.translate_x(tx);
        }
        if ty.abs() > 0.01 {
            self.translate_y(ty);
        }
    }

    fn apply_positioning(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        let style = match self.get_styled_node() {
            Some(s) => s,
            None => return,
        };
        match style.position() {
            Position::Static => {}
            Position::Sticky => {
                // Keep natural flow Y for dynamic sticky clamping in DisplayList::paint;
                // apply horizontal relative offset if present.
                let dx = style
                    .value("left")
                    .map(|v| {
                        v.to_px_with_context(
                            16.0,
                            viewport.0,
                            viewport.1,
                            containing_block.content.width,
                        )
                    })
                    .or_else(|| {
                        style.value("right").map(|v| {
                            -v.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                containing_block.content.width,
                            )
                        })
                    })
                    .unwrap_or(0.0);
                if dx != 0.0 {
                    self.translate_x(dx);
                }
            }
            Position::Relative => {
                let dx = style
                    .value("left")
                    .map(|v| {
                        v.to_px_with_context(
                            16.0,
                            viewport.0,
                            viewport.1,
                            containing_block.content.width,
                        )
                    })
                    .or_else(|| {
                        style.value("right").map(|v| {
                            -v.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                containing_block.content.width,
                            )
                        })
                    })
                    .unwrap_or(0.0);
                let dy = style
                    .value("top")
                    .map(|v| {
                        v.to_px_with_context(
                            16.0,
                            viewport.0,
                            viewport.1,
                            containing_block.content.height,
                        )
                    })
                    .or_else(|| {
                        style.value("bottom").map(|v| {
                            -v.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                containing_block.content.height,
                            )
                        })
                    })
                    .unwrap_or(0.0);
                if dx != 0.0 {
                    self.translate_x(dx);
                }
                if dy != 0.0 {
                    self.translate_y(dy);
                }
            }
            Position::Absolute | Position::Fixed => {
                let is_fixed = style.position() == Position::Fixed;
                let pb = containing_block.padding_box();
                let anchor_x = if is_fixed { 0.0 } else { pb.x };
                let anchor_y = if is_fixed { 0.0 } else { pb.y };
                let anchor_w = if is_fixed { viewport.0.max(1.0) } else { pb.width };
                let anchor_h = if is_fixed {
                    viewport.1.max(1.0)
                } else if pb.height > 0.0 {
                    pb.height
                } else {
                    self.dimensions.content.height
                };

                // Stretch width/height when both opposite inset edges (`left`+`right` / `top`+`bottom`) are specified
                let is_auto_w = style.value("width").is_none_or(|v| {
                    matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                });
                if is_auto_w {
                    if let (Some(l), Some(r)) = (style.value("left"), style.value("right")) {
                        let lp = l.to_px_with_context(16.0, viewport.0, viewport.1, anchor_w);
                        let rp = r.to_px_with_context(16.0, viewport.0, viewport.1, anchor_w);
                        let span = (anchor_w
                            - lp
                            - rp
                            - self.dimensions.margin.left
                            - self.dimensions.margin.right
                            - self.dimensions.border.left
                            - self.dimensions.border.right
                            - self.dimensions.padding.left
                            - self.dimensions.padding.right)
                            .max(0.0);
                        self.dimensions.content.width = span;
                    }
                }
                let is_auto_h = style.value("height").is_none_or(|v| {
                    matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                });
                if is_auto_h {
                    if let (Some(t), Some(b)) = (style.value("top"), style.value("bottom")) {
                        let tp = t.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h);
                        let bp = b.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h);
                        let span = (anchor_h
                            - tp
                            - bp
                            - self.dimensions.margin.top
                            - self.dimensions.margin.bottom
                            - self.dimensions.border.top
                            - self.dimensions.border.bottom
                            - self.dimensions.padding.top
                            - self.dimensions.padding.bottom)
                            .max(0.0);
                        if span > 0.0 {
                            self.dimensions.content.height = span;
                        }
                    }
                } else if let Some(Value::Length(pct, Unit::Percent)) = style.value("height") {
                    if pb.height > 0.0 {
                        let resolved = (pb.height * (*pct / 100.0)).max(0.0);
                        if resolved > 0.0 {
                            self.dimensions.content.height = resolved;
                        }
                    }
                }

                let target_x = if let Some(l) = style.value("left") {
                    anchor_x
                        + l.to_px_with_context(16.0, viewport.0, viewport.1, anchor_w)
                        + self.dimensions.margin.left
                        + self.dimensions.border.left
                        + self.dimensions.padding.left
                } else if let Some(r) = style.value("right") {
                    anchor_x + anchor_w
                        - r.to_px_with_context(16.0, viewport.0, viewport.1, anchor_w)
                        - self.dimensions.border_box().width
                        + self.dimensions.border.left
                        + self.dimensions.padding.left
                } else {
                    self.dimensions.content.x
                };
                let target_y = if let Some(t) = style.value("top") {
                    anchor_y
                        + t.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h)
                        + self.dimensions.margin.top
                        + self.dimensions.border.top
                        + self.dimensions.padding.top
                } else if let Some(b) = style.value("bottom") {
                    anchor_y + anchor_h
                        - b.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h)
                        - self.dimensions.border_box().height
                        + self.dimensions.border.top
                        + self.dimensions.padding.top
                } else {
                    self.dimensions.content.y
                };
                let dx = target_x - self.dimensions.content.x;
                let dy = target_y - self.dimensions.content.y;
                if dx != 0.0 {
                    self.translate_x(dx);
                }
                if dy != 0.0 {
                    self.translate_y(dy);
                }
            }
        }
    }

    fn populate_box_edges(&mut self, containing_block: Dimensions) {
        let style = self.get_styled_node();
        let zero = Value::Length(0.0, Unit::Px);

        let resolve_side = |prop: &str, shorthand: &str| -> f32 {
            style
                .and_then(|s| s.value(prop))
                .or_else(|| style.and_then(|s| s.value(shorthand)))
                .map(|v| match v {
                    Value::Length(pct, Unit::Percent) => {
                        containing_block.content.width * (*pct / 100.0)
                    }
                    _ => v.to_px(),
                })
                .unwrap_or(0.0)
        };

        self.dimensions.padding = EdgeSizes {
            top: resolve_side("padding-top", "padding"),
            right: resolve_side("padding-right", "padding"),
            bottom: resolve_side("padding-bottom", "padding"),
            left: resolve_side("padding-left", "padding"),
        };

        self.dimensions.border = EdgeSizes {
            top: style
                .and_then(|s| s.value("border-top-width"))
                .or_else(|| style.and_then(|s| s.value("border-width")))
                .unwrap_or(&zero)
                .to_px(),
            right: style
                .and_then(|s| s.value("border-right-width"))
                .or_else(|| style.and_then(|s| s.value("border-width")))
                .unwrap_or(&zero)
                .to_px(),
            bottom: style
                .and_then(|s| s.value("border-bottom-width"))
                .or_else(|| style.and_then(|s| s.value("border-width")))
                .unwrap_or(&zero)
                .to_px(),
            left: style
                .and_then(|s| s.value("border-left-width"))
                .or_else(|| style.and_then(|s| s.value("border-width")))
                .unwrap_or(&zero)
                .to_px(),
        };

        let resolve_margin = |prop: &str, logical: &str| -> f32 {
            style
                .and_then(|s| s.value(prop))
                .or_else(|| style.and_then(|s| s.value(logical)))
                .or_else(|| style.and_then(|s| s.value("margin")))
                .map(|v| match v {
                    Value::Length(pct, Unit::Percent) => {
                        containing_block.content.width * (*pct / 100.0)
                    }
                    _ => v.to_px(),
                })
                .unwrap_or(0.0)
        };

        self.dimensions.margin = EdgeSizes {
            top: resolve_margin("margin-top", "margin-block-start"),
            right: resolve_margin("margin-right", "margin-inline-end"),
            bottom: resolve_margin("margin-bottom", "margin-block-end"),
            left: resolve_margin("margin-left", "margin-inline-start"),
        };
    }

    fn layout_block_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.calculate_block_width_with_viewport(containing_block, viewport);
        self.calculate_block_position_with_viewport(containing_block, viewport);
        let mut explicit_pct_h: Option<f32> = None;
        if let Some(style) = self.get_styled_node() {
            if let Some(Value::Length(pct, Unit::Percent)) = style.value("height") {
                let basis = if style.position() == Position::Fixed {
                    viewport.1.max(0.0)
                } else {
                    containing_block.content.height
                };
                if basis > 0.0 {
                    let resolved = (basis * (*pct / 100.0)).max(0.0);
                    if resolved > 0.0 {
                        self.dimensions.content.height = resolved;
                        explicit_pct_h = Some(resolved);
                    }
                }
            }
            if matches!(style.position(), Position::Absolute | Position::Fixed) {
                let is_auto_h = style.value("height").is_none_or(|v| {
                    matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                });
                let anchor_h = if style.position() == Position::Fixed {
                    viewport.1.max(1.0)
                } else {
                    containing_block.padding_box().height
                };
                if is_auto_h && anchor_h > 0.0 {
                    if let (Some(t), Some(b)) = (style.value("top"), style.value("bottom")) {
                        let tp = t.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h);
                        let bp = b.to_px_with_context(16.0, viewport.0, viewport.1, anchor_h);
                        let span = (anchor_h
                            - tp
                            - bp
                            - self.dimensions.margin.top
                            - self.dimensions.margin.bottom
                            - self.dimensions.border.top
                            - self.dimensions.border.bottom
                            - self.dimensions.padding.top
                            - self.dimensions.padding.bottom)
                            .max(0.0);
                        if span > 0.0 {
                            self.dimensions.content.height = span;
                            explicit_pct_h = Some(span);
                        }
                    }
                }
            }
        }
        let child_pos_cb = if self
            .get_styled_node()
            .is_some_and(|s| !matches!(s.position(), Position::Static))
        {
            self.dimensions
        } else if self.positioned_cb.content.width > 0.0 || self.positioned_cb.content.height > 0.0
        {
            self.positioned_cb
        } else {
            containing_block
        };
        for c in &mut self.children {
            c.positioned_cb = child_pos_cb;
        }
        let abs_children = self.layout_block_children_with_viewport(viewport);
        self.calculate_block_height_with_viewport(viewport);
        if let Some(h) = explicit_pct_h {
            self.dimensions.content.height = h;
        }
        let final_pos_cb = if self
            .get_styled_node()
            .is_some_and(|s| !matches!(s.position(), Position::Static))
        {
            self.dimensions
        } else {
            child_pos_cb
        };
        for abs_idx in abs_children {
            self.children[abs_idx].positioned_cb = final_pos_cb;
            self.children[abs_idx].layout_with_viewport(final_pos_cb, viewport);
        }
    }

    fn layout_flex_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.calculate_block_width_with_viewport(containing_block, viewport);
        self.calculate_block_position_with_viewport(containing_block, viewport);

        let style = self.get_styled_node();
        let kw_prop = |prop: &str, default: &str| -> String {
            style
                .map(|s| s.lookup(prop, default))
                .and_then(|v| match v {
                    Value::Keyword(k) => Some(k.to_ascii_lowercase()),
                    _ => None,
                })
                .unwrap_or_else(|| default.to_owned())
        };
        let direction = kw_prop("flex-direction", "row");
        let writing_mode = kw_prop("writing-mode", "horizontal-tb");
        let is_vert_wm = writing_mode.starts_with("vertical-");
        let is_row_dir = direction == "row" || direction == "row-reverse";
        let is_row = is_row_dir ^ is_vert_wm;
        let is_dir_reverse = direction == "row-reverse" || direction == "column-reverse";
        let is_rtl = kw_prop("direction", "ltr") == "rtl";
        let is_vert_rl = writing_mode == "vertical-rl";
        let main_reverse = if is_vert_wm {
            if is_row_dir {
                is_dir_reverse ^ is_rtl
            } else {
                is_dir_reverse ^ is_vert_rl
            }
        } else if is_row_dir {
            is_dir_reverse ^ is_rtl
        } else {
            is_dir_reverse
        };

        let justify = kw_prop("justify-content", "flex-start");
        let align_items = kw_prop("align-items", "stretch");
        let align_content = kw_prop("align-content", "normal");
        let flex_wrap = kw_prop("flex-wrap", "nowrap");
        let is_wrap = flex_wrap == "wrap" || flex_wrap == "wrap-reverse";
        let cross_reverse_base = if is_vert_wm {
            if is_row_dir {
                is_vert_rl
            } else {
                is_rtl
            }
        } else if !is_row_dir {
            is_rtl
        } else {
            false
        };
        let wrap_reverse = (flex_wrap == "wrap-reverse") ^ cross_reverse_base;

        let container_w = self.dimensions.content.width;
        let container_h_opt = style
            .and_then(|s| s.value("height"))
            .filter(|v| {
                !matches!(
                    v,
                    Value::Keyword(k)
                        if matches!(
                            k.trim().to_ascii_lowercase().as_str(),
                            "auto" | "fit-content" | "max-content" | "min-content"
                        )
                ) && !(containing_block.content.height <= 0.0
                    && matches!(v, Value::Length(_, Unit::Percent)))
            })
            .map(|v| {
                v.to_px_with_context(
                    16.0,
                    viewport.0,
                    viewport.1,
                    containing_block.content.height,
                )
            });
        let forced_h = self.forced_height.take();
        let container_h_opt = forced_h.or(container_h_opt);
        let container_h = container_h_opt.unwrap_or(0.0);
        let box_pad_border_v = self.dimensions.padding.top
            + self.dimensions.padding.bottom
            + self.dimensions.border.top
            + self.dimensions.border.bottom;
        let is_border_box = style.is_some_and(|s| {
            matches!(s.value("box-sizing"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box"))
        });
        let min_h_px = style
            .and_then(|s| s.value("min-height"))
            .filter(|v| !matches!(v, Value::Length(_, Unit::Percent)))
            .map(|v| v.to_px())
            .unwrap_or(0.0);
        let eff_container_h = if let Some(fh) = forced_h {
            fh.max(0.0)
        } else if let Some(ch) = container_h_opt {
            if is_border_box {
                (ch - box_pad_border_v).max(0.0)
            } else {
                ch.max(0.0)
            }
        } else if min_h_px > 0.0 {
            if is_border_box {
                (min_h_px - box_pad_border_v).max(0.0)
            } else {
                min_h_px
            }
        } else {
            0.0
        };

        let col_gap = style
            .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
            .map(|v| {
                v.to_px_with_context(16.0, viewport.0, viewport.1, container_w)
                    .max(0.0)
            })
            .unwrap_or(0.0);
        let row_gap = style
            .and_then(|s| s.value("row-gap").or_else(|| s.value("gap")))
            .map(|v| {
                v.to_px_with_context(16.0, viewport.0, viewport.1, eff_container_h)
                    .max(0.0)
            })
            .unwrap_or(0.0);
        let main_gap = if is_row { col_gap } else { row_gap };
        let cross_gap = if is_row { row_gap } else { col_gap };

        let child_pos_cb = if style.is_some_and(|s| !matches!(s.position(), Position::Static)) {
            self.dimensions
        } else if self.positioned_cb.content.width > 0.0 || self.positioned_cb.content.height > 0.0
        {
            self.positioned_cb
        } else {
            containing_block
        };
        for c in &mut self.children {
            c.positioned_cb = child_pos_cb;
        }

        // Partition in-flow vs out-of-flow (absolute/fixed) children; sort in-flow by CSS `order`.
        let mut order_indices: Vec<usize> = Vec::new();
        let mut abs_indices: Vec<usize> = Vec::new();
        for (i, ch) in self.children.iter().enumerate() {
            if ch
                .get_styled_node()
                .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
            {
                abs_indices.push(i);
            } else {
                order_indices.push(i);
            }
        }
        order_indices.sort_by_key(|&i| {
            self.children[i]
                .get_styled_node()
                .and_then(|s| s.value("order"))
                .map(|v| v.to_px() as i32)
                .unwrap_or(0)
        });

        let is_inline_flex = style.is_some_and(|s| s.display() == Display::InlineFlex);
        let has_explicit_w = style.and_then(|s| s.value("width")).is_some_and(|v| {
            !matches!(v, Value::Keyword(k) if matches!(k.trim().to_ascii_lowercase().as_str(), "auto" | "fit-content" | "max-content" | "min-content"))
        });

        let container_main = if is_row { container_w } else { eff_container_h };

        // §9.2 Compute flex base size, hypothetical main size, and min/max bounds for each in-flow item.
        #[derive(Clone, Copy)]
        struct FlexItemInfo {
            idx: usize,
            flex_base: f32,
            hypo_main: f32,
            min_main: f32,
            max_main: f32,
            main_edges: f32,
            grow: f32,
            shrink: f32,
            target_main: f32,
            frozen: bool,
        }

        let is_definite_kw = |v: &Value| -> bool {
            !matches!(
                v,
                Value::Keyword(k)
                    if matches!(
                        k.trim().to_ascii_lowercase().as_str(),
                        "auto"
                            | "none"
                            | "content"
                            | "fit-content"
                            | "max-content"
                            | "min-content"
                            | "initial"
                            | "inherit"
                            | "unset"
                    )
            )
        };

        let mut items: Vec<FlexItemInfo> = Vec::with_capacity(order_indices.len());
        for &idx in &order_indices {
            let mut item_cb = self.dimensions;
            item_cb.content.x = self.dimensions.content.x;
            item_cb.content.y = self.dimensions.content.y;
            item_cb.content.width = container_w;
            item_cb.content.height = eff_container_h;

            let s_opt = self.children[idx].get_styled_node();
            let item_border_box = s_opt.is_some_and(|s| {
                matches!(s.value("box-sizing"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box"))
            });
            let main_prop = if is_row { "width" } else { "height" };
            let min_prop = if is_row { "min-width" } else { "min-height" };
            let max_prop = if is_row { "max-width" } else { "max-height" };

            let flex_basis_val = s_opt
                .and_then(|s| s.value("flex-basis"))
                .filter(|v| is_definite_kw(v));
            let explicit_main_val = s_opt
                .and_then(|s| s.value(main_prop))
                .filter(|v| is_definite_kw(v));

            // Initial layout to populate edges and intrinsic content size
            if is_row {
                if let Some(bv) = flex_basis_val {
                    let bw = bv
                        .to_px_with_context(16.0, viewport.0, viewport.1, container_w)
                        .max(0.0);
                    item_cb.content.width = bw;
                    self.children[idx].layout_with_viewport(item_cb, viewport);
                } else if explicit_main_val.is_some() {
                    self.children[idx].layout_with_viewport(item_cb, viewport);
                } else {
                    let est_w = self.children[idx]
                        .estimate_intrinsic_width_with_viewport(container_w, viewport)
                        .min(container_w);
                    item_cb.content.width = est_w.max(0.0);
                    self.children[idx].layout_shrink_wrap_with_viewport(item_cb, viewport);
                }
            } else {
                self.children[idx].layout_with_viewport(item_cb, viewport);
            }

            let d = self.children[idx].dimensions;
            let main_pb = if is_row {
                d.padding.left + d.padding.right + d.border.left + d.border.right
            } else {
                d.padding.top + d.padding.bottom + d.border.top + d.border.bottom
            };
            let main_edges = main_pb
                + if is_row {
                    d.margin.left + d.margin.right
                } else {
                    d.margin.top + d.margin.bottom
                };

            let resolve_main_len = |v: &Value| -> f32 {
                let px = v.to_px_with_context(16.0, viewport.0, viewport.1, container_main);
                if item_border_box {
                    (px - main_pb).max(0.0)
                } else {
                    px.max(0.0)
                }
            };

            let flex_base = if let Some(bv) = flex_basis_val {
                if matches!(bv, Value::Length(_, Unit::Percent))
                    && !is_row
                    && container_h_opt.is_none()
                {
                    d.content.height
                } else {
                    resolve_main_len(bv)
                }
            } else if let Some(ev) = explicit_main_val {
                if matches!(ev, Value::Length(_, Unit::Percent))
                    && !is_row
                    && container_h_opt.is_none()
                {
                    d.content.height
                } else {
                    resolve_main_len(ev)
                }
            } else if is_row {
                d.content.width
            } else {
                d.content.height
            };

            let min_main = s_opt
                .and_then(|s| s.value(min_prop))
                .filter(|v| is_definite_kw(v))
                .map(resolve_main_len)
                .unwrap_or(0.0);
            let max_main = s_opt
                .and_then(|s| s.value(max_prop))
                .filter(|v| is_definite_kw(v))
                .map(resolve_main_len)
                .unwrap_or(f32::INFINITY)
                .max(min_main);

            let hypo_main = flex_base.clamp(min_main, max_main);
            let grow = s_opt
                .and_then(|s| s.value("flex-grow"))
                .map(|v| v.to_px().max(0.0))
                .unwrap_or(0.0);
            let shrink = s_opt
                .and_then(|s| s.value("flex-shrink"))
                .map(|v| v.to_px().max(0.0))
                .unwrap_or(1.0);

            items.push(FlexItemInfo {
                idx,
                flex_base,
                hypo_main,
                min_main,
                max_main,
                main_edges,
                grow,
                shrink,
                target_main: hypo_main,
                frozen: false,
            });
        }

        // §9.3 Partition items into flex lines
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut cur_line: Vec<usize> = Vec::new();
        let mut line_main_used = 0.0f32;
        for (ii, item) in items.iter().enumerate() {
            let outer = item.hypo_main + item.main_edges;
            let gap = if cur_line.is_empty() { 0.0 } else { main_gap };
            if is_wrap
                && !cur_line.is_empty()
                && container_main > 0.0
                && line_main_used + gap + outer > container_main + 0.5
            {
                lines.push(cur_line);
                cur_line = vec![ii];
                line_main_used = outer;
            } else {
                line_main_used += gap + outer;
                cur_line.push(ii);
            }
        }
        if !cur_line.is_empty() {
            lines.push(cur_line);
        }

        // Inline-flex auto width shrink-wrapping for single-line row containers
        if is_row && is_inline_flex && !has_explicit_w && lines.len() <= 1 {
            let total_gap = if items.len() > 1 {
                main_gap * (items.len() - 1) as f32
            } else {
                0.0
            };
            let used: f32 = items.iter().map(|it| it.hypo_main + it.main_edges).sum();
            self.dimensions.content.width = (used + total_gap).min(container_w);
        }
        let effective_main = if is_row {
            self.dimensions.content.width
        } else {
            eff_container_h
        };

        // §9.7 Resolve flexible lengths (freeze loop) per line, then re-layout items at target_main
        for line in &lines {
            let n = line.len();
            let total_gap = if n > 1 {
                main_gap * (n - 1) as f32
            } else {
                0.0
            };
            let avail_main = (effective_main - total_gap).max(0.0);
            let sum_hypo: f32 = line
                .iter()
                .map(|&ii| items[ii].hypo_main + items[ii].main_edges)
                .sum();
            let growing = sum_hypo < avail_main;

            // Only resolve flex factors if container has definite main size (or row)
            if is_row || container_h_opt.is_some() || min_h_px > 0.0 {
                for &ii in line {
                    let it = &mut items[ii];
                    let ff = if growing { it.grow } else { it.shrink };
                    if ff == 0.0
                        || (growing && it.flex_base > it.hypo_main)
                        || (!growing && it.flex_base < it.hypo_main)
                    {
                        it.target_main = it.hypo_main;
                        it.frozen = true;
                    }
                }
                let initial_free = avail_main
                    - line
                        .iter()
                        .map(|&ii| {
                            if items[ii].frozen {
                                items[ii].target_main + items[ii].main_edges
                            } else {
                                items[ii].flex_base + items[ii].main_edges
                            }
                        })
                        .sum::<f32>();

                for _ in 0..16 {
                    let unfrozen: Vec<usize> = line
                        .iter()
                        .copied()
                        .filter(|&ii| !items[ii].frozen)
                        .collect();
                    if unfrozen.is_empty() {
                        break;
                    }
                    let mut rem_free = avail_main
                        - line
                            .iter()
                            .map(|&ii| {
                                if items[ii].frozen {
                                    items[ii].target_main + items[ii].main_edges
                                } else {
                                    items[ii].flex_base + items[ii].main_edges
                                }
                            })
                            .sum::<f32>();

                    let sum_ff: f32 = unfrozen
                        .iter()
                        .map(|&ii| {
                            if growing {
                                items[ii].grow
                            } else {
                                items[ii].shrink
                            }
                        })
                        .sum();
                    if sum_ff < 1.0 && sum_ff > 0.0 {
                        let prod = initial_free * sum_ff;
                        if prod.abs() < rem_free.abs() {
                            rem_free = prod;
                        }
                    }

                    if growing {
                        let total_g: f32 = unfrozen.iter().map(|&ii| items[ii].grow).sum();
                        for &ii in &unfrozen {
                            let share = if total_g > 0.0 && rem_free > 0.0 {
                                rem_free * (items[ii].grow / total_g)
                            } else {
                                0.0
                            };
                            items[ii].target_main = items[ii].flex_base + share;
                        }
                    } else {
                        let total_sw: f32 = unfrozen
                            .iter()
                            .map(|&ii| items[ii].shrink * items[ii].flex_base.max(1.0))
                            .sum();
                        for &ii in &unfrozen {
                            let sw = items[ii].shrink * items[ii].flex_base.max(1.0);
                            let share = if total_sw > 0.0 && rem_free < 0.0 {
                                (-rem_free) * (sw / total_sw)
                            } else {
                                0.0
                            };
                            items[ii].target_main = (items[ii].flex_base - share).max(0.0);
                        }
                    }

                    let mut total_violation = 0.0f32;
                    let mut min_violated = Vec::new();
                    let mut max_violated = Vec::new();
                    for &ii in &unfrozen {
                        let unclamped = items[ii].target_main;
                        let clamped = unclamped.clamp(items[ii].min_main, items[ii].max_main);
                        let diff = clamped - unclamped;
                        total_violation += diff;
                        if diff > 0.001 {
                            min_violated.push(ii);
                        } else if diff < -0.001 {
                            max_violated.push(ii);
                        }
                        items[ii].target_main = clamped;
                    }
                    if total_violation.abs() < 0.01 {
                        for &ii in &unfrozen {
                            items[ii].frozen = true;
                        }
                        break;
                    } else if total_violation > 0.0 {
                        for ii in min_violated {
                            items[ii].frozen = true;
                        }
                    } else {
                        for ii in max_violated {
                            items[ii].frozen = true;
                        }
                    }
                }
            }

            // Re-layout items at their resolved target_main
            for &ii in line {
                let it = items[ii];
                let idx = it.idx;
                let cur_main = if is_row {
                    self.children[idx].dimensions.content.width
                } else {
                    self.children[idx].dimensions.content.height
                };
                if (cur_main - it.target_main).abs() > 0.5 {
                    if is_row {
                        let mut cb = self.dimensions;
                        cb.content.width = it.target_main + it.main_edges;
                        self.children[idx].forced_width = Some(it.target_main);
                        self.children[idx].layout_with_viewport(cb, viewport);
                        self.children[idx].dimensions.content.width = it.target_main;
                    } else {
                        self.children[idx].dimensions.content.height = it.target_main;
                    }
                }
            }
        }

        // §9.4 Cross-size determination & align-content line distribution
        let mut line_cross_sizes: Vec<f32> = lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|&ii| {
                        let mb = self.children[items[ii].idx].dimensions.margin_box();
                        if is_row {
                            mb.height
                        } else {
                            mb.width
                        }
                    })
                    .fold(0.0f32, f32::max)
            })
            .collect();

        let is_inline_flex = style.is_some_and(|s| s.display() == Display::InlineFlex);
        let has_auto_w = style.is_none_or(|s| {
            s.value("width").is_none_or(|v| {
                matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
            })
        });
        let container_w = if is_inline_flex && has_auto_w && !lines.is_empty() {
            let max_line_main = lines
                .iter()
                .map(|line| {
                    let g = if line.len() > 1 {
                        main_gap * (line.len() - 1) as f32
                    } else {
                        0.0
                    };
                    line.iter()
                        .map(|&ii| items[ii].target_main + items[ii].main_edges)
                        .sum::<f32>()
                        + g
                })
                .fold(0.0f32, f32::max);
            let shrunk = if is_row {
                max_line_main.min(self.dimensions.content.width)
            } else {
                let cgaps = if lines.len() > 1 {
                    cross_gap * (lines.len() - 1) as f32
                } else {
                    0.0
                };
                line_cross_sizes.iter().sum::<f32>() + cgaps
            };
            self.dimensions.content.width = shrunk;
            shrunk
        } else {
            self.dimensions.content.width
        };

        let container_cross = if is_row { eff_container_h } else { container_w };
        let has_definite_cross = if is_row {
            container_h_opt.is_some() || min_h_px > 0.0
        } else {
            true
        };
        let total_cross_gaps = if lines.len() > 1 {
            cross_gap * (lines.len() - 1) as f32
        } else {
            0.0
        };
        let sum_line_cross: f32 = line_cross_sizes.iter().sum();
        let free_cross = if has_definite_cross {
            (container_cross - sum_line_cross - total_cross_gaps).max(0.0)
        } else {
            0.0
        };

        if has_definite_cross && lines.len() == 1 && line_cross_sizes[0] < container_cross {
            if matches!(align_content.as_str(), "normal" | "stretch") {
                line_cross_sizes[0] = container_cross;
            }
        } else if has_definite_cross
            && !lines.is_empty()
            && free_cross > 0.0
            && matches!(align_content.as_str(), "normal" | "stretch")
        {
            let extra = free_cross / lines.len() as f32;
            for lc in &mut line_cross_sizes {
                *lc += extra;
            }
        }

        let cross_remaining =
            if has_definite_cross && !matches!(align_content.as_str(), "normal" | "stretch") {
                free_cross
            } else {
                0.0
            };
        let num_lines = lines.len();
        let cross_origin = if is_row {
            self.dimensions.content.y
        } else {
            self.dimensions.content.x
        };
        let (mut cur_cross, line_between_gap) = {
            let eff_ac = if wrap_reverse {
                match align_content.as_str() {
                    "flex-start" | "start" => "flex-end",
                    "flex-end" | "end" => "flex-start",
                    other => other,
                }
            } else {
                align_content.as_str()
            };
            match eff_ac {
                "flex-end" | "end" => (cross_origin + cross_remaining, cross_gap),
                "center" => (cross_origin + cross_remaining / 2.0, cross_gap),
                "space-between" if num_lines > 1 => (
                    cross_origin,
                    cross_gap + cross_remaining / (num_lines - 1) as f32,
                ),
                "space-around" if num_lines > 0 => {
                    let pad = cross_remaining / (num_lines as f32 * 2.0);
                    (cross_origin + pad, cross_gap + pad * 2.0)
                }
                "space-evenly" if num_lines > 0 => {
                    let pad = cross_remaining / (num_lines as f32 + 1.0);
                    (cross_origin + pad, cross_gap + pad)
                }
                _ => (cross_origin, cross_gap),
            }
        };

        // Iterate lines (reversed if `wrap-reverse`)
        let line_order: Vec<usize> = if wrap_reverse {
            (0..num_lines).rev().collect()
        } else {
            (0..num_lines).collect()
        };

        let main_origin = if is_row {
            self.dimensions.content.x
        } else {
            self.dimensions.content.y
        };

        for &li in &line_order {
            let line = &lines[li];
            let line_cross = line_cross_sizes[li];
            let n = line.len();
            let total_gap = if n > 1 {
                main_gap * (n - 1) as f32
            } else {
                0.0
            };
            let used_main: f32 = line
                .iter()
                .map(|&ii| {
                    let mb = self.children[items[ii].idx].dimensions.margin_box();
                    if is_row {
                        mb.width
                    } else {
                        mb.height
                    }
                })
                .sum();
            let mut remaining = (effective_main - used_main - total_gap).max(0.0);

            // Main-axis auto margins
            let (m_start_prop, m_end_prop, c_start_prop, c_end_prop) = if is_row {
                ("margin-left", "margin-right", "margin-top", "margin-bottom")
            } else {
                ("margin-top", "margin-bottom", "margin-left", "margin-right")
            };
            let auto_main_count: usize = line
                .iter()
                .map(|&ii| {
                    let s = self.children[items[ii].idx].get_styled_node();
                    let a = s
                        .and_then(|st| st.value(m_start_prop))
                        .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                    let b = s
                        .and_then(|st| st.value(m_end_prop))
                        .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                    usize::from(a) + usize::from(b)
                })
                .sum();
            let per_auto_main = if auto_main_count > 0 && remaining > 0.0 {
                let per = remaining / auto_main_count as f32;
                remaining = 0.0;
                per
            } else {
                0.0
            };

            let (mut cur_main, between_main) = if auto_main_count > 0 {
                (main_origin, main_gap)
            } else {
                let eff_justify = if main_reverse {
                    match justify.as_str() {
                        "flex-start" | "start" => "flex-end",
                        "flex-end" | "end" => "flex-start",
                        other => other,
                    }
                } else {
                    justify.as_str()
                };
                match eff_justify {
                    "flex-end" | "end" | "right" => (main_origin + remaining, main_gap),
                    "center" => (main_origin + remaining / 2.0, main_gap),
                    "space-between" if n > 1 => {
                        (main_origin, main_gap + remaining / (n - 1) as f32)
                    }
                    "space-around" if n > 0 => {
                        let pad = remaining / (n as f32 * 2.0);
                        (main_origin + pad, main_gap + pad * 2.0)
                    }
                    "space-evenly" if n > 0 => {
                        let pad = remaining / (n as f32 + 1.0);
                        (main_origin + pad, main_gap + pad)
                    }
                    _ => (main_origin, main_gap),
                }
            };

            // Compute max baseline on this line for `align-items/self: baseline`
            let max_baseline: f32 = line
                .iter()
                .filter_map(|&ii| {
                    let s_opt = self.children[items[ii].idx].get_styled_node();
                    let item_align = s_opt
                        .and_then(|st| st.value("align-self"))
                        .and_then(|v| {
                            if let Value::Keyword(k) = v {
                                Some(k.to_ascii_lowercase())
                            } else {
                                None
                            }
                        })
                        .filter(|k| k != "auto")
                        .unwrap_or_else(|| align_items.clone());
                    if item_align == "baseline" {
                        let d = self.children[items[ii].idx].dimensions;
                        Some(
                            d.margin.top
                                + d.border.top
                                + d.padding.top
                                + d.content.height.min(20.0),
                        )
                    } else {
                        None
                    }
                })
                .fold(0.0f32, f32::max);

            let item_order: Vec<usize> = if main_reverse {
                line.iter().copied().rev().collect()
            } else {
                line.clone()
            };

            for ii in item_order {
                let idx = items[ii].idx;
                let s_opt = self.children[idx].get_styled_node();
                let ms_auto = s_opt
                    .and_then(|st| st.value(m_start_prop))
                    .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                let me_auto = s_opt
                    .and_then(|st| st.value(m_end_prop))
                    .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                let cs_auto = s_opt
                    .and_then(|st| st.value(c_start_prop))
                    .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                let ce_auto = s_opt
                    .and_then(|st| st.value(c_end_prop))
                    .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));

                if ms_auto {
                    cur_main += per_auto_main;
                }

                let mut item_align = s_opt
                    .and_then(|st| st.value("align-self"))
                    .and_then(|v| {
                        if let Value::Keyword(k) = v {
                            Some(k.to_ascii_lowercase())
                        } else {
                            None
                        }
                    })
                    .filter(|k| k != "auto")
                    .unwrap_or_else(|| align_items.clone());
                if wrap_reverse {
                    item_align = match item_align.as_str() {
                        "flex-start" | "start" => "flex-end".to_owned(),
                        "flex-end" | "end" => "flex-start".to_owned(),
                        _ => item_align,
                    };
                }

                let cross_prop = if is_row { "height" } else { "width" };
                let has_explicit_cross = s_opt
                    .and_then(|st| st.value(cross_prop))
                    .is_some_and(is_definite_kw);
                let mb = self.children[idx].dimensions.margin_box();
                let item_cross = if is_row { mb.height } else { mb.width };

                if !cs_auto
                    && !ce_auto
                    && item_align == "stretch"
                    && !has_explicit_cross
                    && item_cross < line_cross
                {
                    let extra_c = line_cross - item_cross;
                    if is_row {
                        self.children[idx].dimensions.content.height += extra_c;
                        if extra_c > 0.5
                            && matches!(
                                self.children[idx].box_type,
                                BoxType::FlexNode(_) | BoxType::GridNode(_)
                            )
                        {
                            let mut cb = self.dimensions;
                            cb.content.width = self.children[idx].dimensions.margin_box().width;
                            cb.content.height = self.children[idx].dimensions.margin_box().height;
                            let saved_w = self.children[idx].dimensions.content.width;
                            let saved_h = self.children[idx].dimensions.content.height;
                            self.children[idx].forced_width = Some(saved_w);
                            self.children[idx].forced_height = Some(saved_h);
                            self.children[idx].layout_with_viewport(cb, viewport);
                            self.children[idx].dimensions.content.width = saved_w;
                            self.children[idx].dimensions.content.height = saved_h;
                        }
                    } else {
                        self.children[idx].dimensions.content.width += extra_c;
                    }
                }

                let mb_after = self.children[idx].dimensions.margin_box();
                let item_cross_after = if is_row {
                    mb_after.height
                } else {
                    mb_after.width
                };
                let cross_free = (line_cross - item_cross_after).max(0.0);
                let align_offset_cross = if cs_auto && ce_auto {
                    cross_free / 2.0
                } else if cs_auto {
                    cross_free
                } else if ce_auto {
                    0.0
                } else {
                    match item_align.as_str() {
                        "center" => cross_free / 2.0,
                        "flex-end" | "end" => cross_free,
                        "baseline" => {
                            let d = self.children[idx].dimensions;
                            let base = d.margin.top
                                + d.border.top
                                + d.padding.top
                                + d.content.height.min(20.0);
                            (max_baseline - base).max(0.0)
                        }
                        _ => 0.0,
                    }
                };

                let d = self.children[idx].dimensions;
                let (target_x, target_y) = if is_row {
                    (
                        cur_main + d.margin.left + d.border.left + d.padding.left,
                        cur_cross
                            + align_offset_cross
                            + d.margin.top
                            + d.border.top
                            + d.padding.top,
                    )
                } else {
                    (
                        cur_cross
                            + align_offset_cross
                            + d.margin.left
                            + d.border.left
                            + d.padding.left,
                        cur_main + d.margin.top + d.border.top + d.padding.top,
                    )
                };
                let dx = target_x - d.content.x;
                let dy = target_y - d.content.y;
                self.children[idx].translate_x(dx);
                self.children[idx].translate_y(dy);

                let item_main_mb = if is_row {
                    mb_after.width
                } else {
                    mb_after.height
                };
                cur_main += item_main_mb + between_main;
                if me_auto {
                    cur_main += per_auto_main;
                }
            }
            cur_cross += line_cross + line_between_gap;
        }

        if is_row {
            let computed_h = if !lines.is_empty() {
                (cur_cross - self.dimensions.content.y - line_between_gap).max(0.0)
            } else {
                0.0
            };
            self.dimensions.content.height = if container_h > 0.0 {
                eff_container_h
            } else {
                computed_h
            };
        } else {
            let computed_h = lines
                .iter()
                .map(|line| {
                    let g = if line.len() > 1 {
                        row_gap * (line.len() - 1) as f32
                    } else {
                        0.0
                    };
                    line.iter()
                        .map(|&ii| self.children[items[ii].idx].dimensions.margin_box().height)
                        .sum::<f32>()
                        + g
                })
                .fold(0.0f32, f32::max);
            self.dimensions.content.height = if container_h > 0.0 {
                eff_container_h
            } else {
                computed_h
            };
        }

        self.calculate_block_height_with_viewport(viewport);

        // Lay out out-of-flow (`position: absolute | fixed`) children with flex static position
        for abs_idx in abs_indices {
            let child_cb = self.dimensions;
            self.children[abs_idx].layout_with_viewport(child_cb, viewport);

            let s_opt = self.children[abs_idx].get_styled_node();
            let has_inset_h = s_opt.is_some_and(|s| {
                s.value("left")
                    .is_some_and(|v| !matches!(v, Value::Keyword(k) if k == "auto"))
                    || s.value("right")
                        .is_some_and(|v| !matches!(v, Value::Keyword(k) if k == "auto"))
            });
            let has_inset_v = s_opt.is_some_and(|s| {
                s.value("top")
                    .is_some_and(|v| !matches!(v, Value::Keyword(k) if k == "auto"))
                    || s.value("bottom")
                        .is_some_and(|v| !matches!(v, Value::Keyword(k) if k == "auto"))
            });

            if !has_inset_h || !has_inset_v {
                let d = self.children[abs_idx].dimensions;
                let mb = d.margin_box();
                let cw = self.dimensions.content.width;
                let ch = self.dimensions.content.height;
                let item_align = s_opt
                    .and_then(|st| st.value("align-self"))
                    .and_then(|v| {
                        if let Value::Keyword(k) = v {
                            Some(k.to_ascii_lowercase())
                        } else {
                            None
                        }
                    })
                    .filter(|k| k != "auto")
                    .unwrap_or_else(|| align_items.clone());

                let static_offset = |kw: &str, avail: f32, size: f32, rev: bool| -> f32 {
                    let eff = if rev {
                        match kw {
                            "flex-start" | "start" | "space-between" => "flex-end",
                            "flex-end" | "end" => "flex-start",
                            other => other,
                        }
                    } else {
                        kw
                    };
                    match eff {
                        "flex-end" | "end" | "right" => (avail - size).max(0.0),
                        "center" | "space-around" | "space-evenly" => {
                            ((avail - size) / 2.0).max(0.0)
                        }
                        _ => 0.0,
                    }
                };

                let (off_x, off_y) = if is_row {
                    (
                        static_offset(&justify, cw, mb.width, main_reverse),
                        static_offset(&item_align, ch, mb.height, wrap_reverse),
                    )
                } else {
                    (
                        static_offset(&item_align, cw, mb.width, wrap_reverse),
                        static_offset(&justify, ch, mb.height, main_reverse),
                    )
                };

                if !has_inset_h {
                    let target_x = self.dimensions.content.x
                        + off_x
                        + d.margin.left
                        + d.border.left
                        + d.padding.left;
                    let dx = target_x - d.content.x;
                    self.children[abs_idx].translate_x(dx);
                }
                if !has_inset_v {
                    let target_y = self.dimensions.content.y
                        + off_y
                        + d.margin.top
                        + d.border.top
                        + d.padding.top;
                    let dy = target_y - d.content.y;
                    self.children[abs_idx].translate_y(dy);
                }
            }
        }
    }

    fn layout_grid_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.calculate_block_width_with_viewport(containing_block, viewport);
        self.calculate_block_position_with_viewport(containing_block, viewport);

        let style = self.get_styled_node();
        let child_pos_cb = if style.is_some_and(|s| !matches!(s.position(), Position::Static)) {
            self.dimensions
        } else if self.positioned_cb.content.width > 0.0 || self.positioned_cb.content.height > 0.0
        {
            self.positioned_cb
        } else {
            containing_block
        };
        for c in &mut self.children {
            c.positioned_cb = child_pos_cb;
        }
        let container_w = self.dimensions.content.width;
        let container_h_opt = style
            .and_then(|s| s.value("height"))
            .filter(|v| {
                !matches!(
                    v,
                    Value::Keyword(k)
                        if matches!(
                            k.trim().to_ascii_lowercase().as_str(),
                            "auto" | "fit-content" | "max-content" | "min-content"
                        )
                ) && !(containing_block.content.height <= 0.0
                    && matches!(v, Value::Length(_, Unit::Percent)))
            })
            .map(|v| {
                v.to_px_with_context(
                    16.0,
                    viewport.0,
                    viewport.1,
                    containing_block.content.height,
                )
            });
        let col_gap = style
            .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
            .map(|v| {
                v.to_px_with_context(16.0, viewport.0, viewport.1, container_w)
                    .max(0.0)
            })
            .unwrap_or(0.0);
        let row_gap = style
            .and_then(|s| s.value("row-gap").or_else(|| s.value("gap")))
            .map(|v| {
                v.to_px_with_context(16.0, viewport.0, viewport.1, container_h_opt.unwrap_or(0.0))
                    .max(0.0)
            })
            .unwrap_or(0.0);

        let areas_spec = style
            .and_then(|s| s.value("grid-template-areas"))
            .and_then(|v| match v {
                Value::Keyword(k) => Some(k.clone()),
                _ => None,
            });
        let named_areas = areas_spec
            .as_deref()
            .map(parse_grid_areas)
            .unwrap_or_default();
        let area_cols = named_areas.iter().map(|a| a.col_end).max().unwrap_or(0);

        let cols_spec = style
            .and_then(|s| s.value("grid-template-columns"))
            .and_then(|v| match v {
                Value::Keyword(k) => Some(k.clone()),
                _ => None,
            });
        let col_widths = if cols_spec
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("subgrid"))
            && !self.subgrid_cols.is_empty()
        {
            self.subgrid_cols.clone()
        } else if let Some(ref sp) = cols_spec {
            resolve_grid_tracks(sp, container_w, col_gap, viewport)
        } else if area_cols > 1 {
            let total_g = col_gap * (area_cols - 1) as f32;
            let w = (container_w - total_g).max(0.0) / area_cols as f32;
            vec![w; area_cols]
        } else {
            vec![container_w]
        };
        let num_cols = col_widths.len().max(1);

        let rows_spec = style
            .and_then(|s| s.value("grid-template-rows"))
            .and_then(|v| match v {
                Value::Keyword(k) => Some(k.clone()),
                _ => None,
            });
        let explicit_rows = if rows_spec
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("subgrid"))
            && !self.subgrid_rows.is_empty()
        {
            self.subgrid_rows.clone()
        } else {
            rows_spec
                .as_deref()
                .map(|sp| resolve_grid_tracks(sp, container_h_opt.unwrap_or(0.0), row_gap, viewport))
                .unwrap_or_default()
        };

        let justify_items = style
            .map(|s| s.lookup("justify-items", "stretch"))
            .and_then(|v| {
                if let Value::Keyword(k) = v {
                    Some(k.to_ascii_lowercase())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "stretch".to_owned());
        let align_items = style
            .map(|s| s.lookup("align-items", "stretch"))
            .and_then(|v| {
                if let Value::Keyword(k) = v {
                    Some(k.to_ascii_lowercase())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "stretch".to_owned());

        // Partition in-flow vs abspos children
        let mut in_flow: Vec<usize> = Vec::new();
        let mut abs_children: Vec<usize> = Vec::new();
        for (i, ch) in self.children.iter().enumerate() {
            if ch
                .get_styled_node()
                .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
            {
                abs_children.push(i);
            } else {
                in_flow.push(i);
            }
        }

        // Grid placement using a 2D occupancy grid
        let mut occupied: Vec<Vec<bool>> = Vec::new();
        let mut placements: Vec<(usize, usize, usize, usize, usize)> = Vec::new(); // (child_idx, r0, r1, c0, c1)
        let mut cursor_r = 0usize;
        let mut cursor_c = 0usize;

        let ensure_rows = |occ: &mut Vec<Vec<bool>>, target: usize, cols: usize| {
            while occ.len() < target {
                occ.push(vec![false; cols]);
            }
        };
        let fits = |occ: &[Vec<bool>], r0: usize, r1: usize, c0: usize, c1: usize| -> bool {
            for r in r0..r1 {
                if let Some(row) = occ.get(r) {
                    for c in c0..c1 {
                        if row.get(c).copied().unwrap_or(false) {
                            return false;
                        }
                    }
                }
            }
            true
        };

        for &idx in &in_flow {
            let s_opt = self.children[idx].get_styled_node();
            let area_match = s_opt
                .and_then(|s| s.value("grid-area"))
                .and_then(|v| match v {
                    Value::Keyword(k) => named_areas
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(k.trim())),
                    _ => None,
                });

            let (mut r0, mut r1, mut c0, mut c1) = if let Some(a) = area_match {
                (
                    Some(a.row_start),
                    Some(a.row_end),
                    Some(a.col_start),
                    Some(a.col_end),
                )
            } else {
                let (cs, ce, cspan) = parse_grid_line_range(
                    s_opt.and_then(|s| s.value("grid-column")),
                    s_opt.and_then(|s| s.value("grid-column-start")),
                    s_opt.and_then(|s| s.value("grid-column-end")),
                    num_cols,
                );
                let (rs, re, rspan) = parse_grid_line_range(
                    s_opt.and_then(|s| s.value("grid-row")),
                    s_opt.and_then(|s| s.value("grid-row-start")),
                    s_opt.and_then(|s| s.value("grid-row-end")),
                    64,
                );
                let c0 = cs.map(|s| s.min(num_cols.saturating_sub(1)));
                let c1 = match (c0, ce) {
                    (Some(s), Some(e)) => Some(e.clamp(s + 1, num_cols)),
                    (Some(s), None) => Some((s + cspan).min(num_cols)),
                    (None, Some(e)) => Some(e.clamp(1, num_cols)),
                    (None, None) => None,
                };
                let r0 = rs;
                let r1 = match (r0, re) {
                    (Some(s), Some(e)) => Some(e.max(s + 1)),
                    (Some(s), None) => Some(s + rspan),
                    (None, Some(e)) => Some(e.max(1)),
                    (None, None) => None,
                };
                (r0, r1, c0, c1)
            };

            let cspan = match (c0, c1) {
                (Some(s), Some(e)) => (e - s).max(1),
                _ => parse_grid_col_span(s_opt, num_cols),
            };
            let rspan = match (r0, r1) {
                (Some(s), Some(e)) => (e - s).max(1),
                _ => 1,
            };

            if r0.is_none() || c0.is_none() {
                if let Some(cs) = c0 {
                    let mut rr = 0usize;
                    while !fits(&occupied, rr, rr + rspan, cs, (cs + cspan).min(num_cols)) {
                        rr += 1;
                    }
                    r0 = Some(rr);
                    r1 = Some(rr + rspan);
                    c1 = Some((cs + cspan).min(num_cols));
                } else {
                    loop {
                        if cursor_c + cspan > num_cols {
                            cursor_r += 1;
                            cursor_c = 0;
                        }
                        if fits(
                            &occupied,
                            cursor_r,
                            cursor_r + rspan,
                            cursor_c,
                            cursor_c + cspan,
                        ) {
                            r0 = Some(cursor_r);
                            r1 = Some(cursor_r + rspan);
                            c0 = Some(cursor_c);
                            c1 = Some(cursor_c + cspan);
                            cursor_c += cspan;
                            break;
                        }
                        cursor_c += 1;
                    }
                }
            }

            let fr0 = r0.unwrap_or(0);
            let fr1 = r1.unwrap_or(fr0 + 1).max(fr0 + 1);
            let fc0 = c0.unwrap_or(0).min(num_cols - 1);
            let fc1 = c1.unwrap_or(fc0 + 1).clamp(fc0 + 1, num_cols);
            ensure_rows(&mut occupied, fr1, num_cols);
            for row in occupied.iter_mut().take(fr1).skip(fr0) {
                for cell in row.iter_mut().take(fc1).skip(fc0) {
                    *cell = true;
                }
            }
            placements.push((idx, fr0, fr1, fc0, fc1));
        }

        let num_rows = occupied.len().max(explicit_rows.len()).max(1);
        let mut row_heights = vec![0.0f32; num_rows];
        for (i, &rh) in explicit_rows.iter().enumerate().take(num_rows) {
            row_heights[i] = rh;
        }

        // First pass: layout each item at its cell width, accumulate auto row heights
        for &(idx, r0, r1, c0, c1) in &placements {
            let mut cell_w = col_widths[c0..c1].iter().sum::<f32>();
            if c1 > c0 + 1 {
                cell_w += col_gap * (c1 - c0 - 1) as f32;
            }
            let mut cell_cb = self.dimensions;
            cell_cb.content.x = self.dimensions.content.x;
            cell_cb.content.y = self.dimensions.content.y;
            cell_cb.content.width = cell_w;
            self.children[idx].subgrid_cols = col_widths[c0..c1].to_vec();
            self.children[idx].subgrid_rows = row_heights[r0..r1].to_vec();
            self.children[idx].layout_with_viewport(cell_cb, viewport);

            if r1 == r0 + 1 && explicit_rows.get(r0).copied().unwrap_or(0.0) <= 0.0 {
                row_heights[r0] =
                    row_heights[r0].max(self.children[idx].dimensions.margin_box().height);
            }
        }

        // Distribute remaining definite container height across auto rows when align-content is normal/stretch
        let align_content = style
            .map(|s| s.lookup("align-content", "normal"))
            .and_then(|v| match v {
                Value::Keyword(k) => Some(k.to_ascii_lowercase()),
                _ => None,
            })
            .unwrap_or_else(|| "normal".to_owned());
        if let Some(ch) = container_h_opt {
            if matches!(align_content.as_str(), "normal" | "stretch") {
                let gaps_total = if num_rows > 1 {
                    row_gap * (num_rows - 1) as f32
                } else {
                    0.0
                };
                let used_h: f32 = row_heights.iter().sum::<f32>() + gaps_total;
                let extra = (ch - used_h).max(0.0);
                if extra > 0.0 {
                    let auto_rows: Vec<usize> = (0..num_rows)
                        .filter(|&r| explicit_rows.get(r).copied().unwrap_or(0.0) <= 0.0)
                        .collect();
                    if !auto_rows.is_empty() {
                        let add = extra / (auto_rows.len() as f32);
                        for r in auto_rows {
                            row_heights[r] += add;
                        }
                    }
                }
            }
        }

        // Precompute track offsets
        let mut col_x = Vec::with_capacity(num_cols);
        let mut cx = self.dimensions.content.x;
        for &w in &col_widths {
            col_x.push(cx);
            cx += w + col_gap;
        }
        let mut row_y = Vec::with_capacity(num_rows);
        let mut cy = self.dimensions.content.y;
        for &h in &row_heights {
            row_y.push(cy);
            cy += h + row_gap;
        }

        // Second pass: position and align items within their grid area
        for &(idx, r0, r1, c0, c1) in &placements {
            let area_x = col_x[c0];
            let area_y = row_y[r0];
            let area_w = col_widths[c0..c1].iter().sum::<f32>()
                + if c1 > c0 + 1 {
                    col_gap * (c1 - c0 - 1) as f32
                } else {
                    0.0
                };
            let area_h = row_heights[r0..r1].iter().sum::<f32>()
                + if r1 > r0 + 1 {
                    row_gap * (r1 - r0 - 1) as f32
                } else {
                    0.0
                };

            let s_opt = self.children[idx].get_styled_node();
            let j_self = s_opt
                .and_then(|s| s.value("justify-self"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_ascii_lowercase())
                    } else {
                        None
                    }
                })
                .filter(|k| k != "auto")
                .unwrap_or_else(|| justify_items.clone());
            let a_self = s_opt
                .and_then(|s| s.value("align-self"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_ascii_lowercase())
                    } else {
                        None
                    }
                })
                .filter(|k| k != "auto")
                .unwrap_or_else(|| align_items.clone());

            let mb = self.children[idx].dimensions.margin_box();
            let off_x = match j_self.as_str() {
                "center" => ((area_w - mb.width) / 2.0).max(0.0),
                "end" | "flex-end" | "right" => (area_w - mb.width).max(0.0),
                _ => 0.0,
            };
            let off_y = match a_self.as_str() {
                "center" => ((area_h - mb.height) / 2.0).max(0.0),
                "end" | "flex-end" => (area_h - mb.height).max(0.0),
                _ => 0.0,
            };
            if a_self == "stretch"
                && s_opt.and_then(|s| s.value("height")).is_none()
                && mb.height < area_h
            {
                self.children[idx].dimensions.content.height += area_h - mb.height;
            }

            let d = self.children[idx].dimensions;
            let target_x = area_x + off_x + d.margin.left + d.border.left + d.padding.left;
            let target_y = area_y + off_y + d.margin.top + d.border.top + d.padding.top;
            let dx = target_x - d.content.x;
            let dy = target_y - d.content.y;
            self.children[idx].translate_x(dx);
            self.children[idx].translate_y(dy);
        }

        let total_rows_h = if !row_heights.is_empty() {
            (cy - self.dimensions.content.y - row_gap).max(0.0)
        } else {
            0.0
        };
        self.dimensions.content.height = container_h_opt.unwrap_or(total_rows_h);
        self.calculate_block_height_with_viewport(viewport);

        for abs_idx in abs_children {
            let child_cb = self.dimensions;
            self.children[abs_idx].layout_with_viewport(child_cb, viewport);
        }
    }

    fn intrinsic_min_max_width(&self, viewport: (f32, f32)) -> (f32, f32) {
        if let Some(s) = self.get_styled_node() {
            if matches!(s.position(), Position::Absolute | Position::Fixed) {
                return (0.0, 0.0);
            }
            if let NodeType::Text(ref text) = s.node.node_type {
                if text.is_empty() {
                    return (0.0, 0.0);
                }
                let font_size = s
                    .value("font-size")
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                    .unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => {
                        matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder")
                    }
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                let nowrap = matches!(
                    s.value("white-space"),
                    Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap")
                );
                let fam = crate::font::classify_font_family(s.value("font-family"));
                let max_w = crate::font::measure_text_family(text, font_size, bold, fam).0;
                if nowrap {
                    return (max_w, max_w);
                }
                let min_w = text
                    .split_whitespace()
                    .map(|w| crate::font::measure_text_family(w, font_size, bold, fam).0)
                    .fold(0.0f32, f32::max);
                return (min_w, max_w);
            }
            if let Some(elem) = s.node.element_data() {
                let tag = elem.tag_name.to_ascii_lowercase();
                if matches!(tag.as_str(), "img" | "svg" | "canvas" | "video" | "input" | "button") {
                    let w_css = s
                        .value("width")
                        .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
                        .filter(|v| !matches!(v, Value::Length(_, Unit::Percent)))
                        .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 0.0));
                    let w_attr = elem
                        .get_attr("width")
                        .and_then(|r| r.trim().trim_end_matches("px").parse::<f32>().ok());
                    if let Some(w) = w_css.or(w_attr) {
                        let pad = s
                            .value("padding-left")
                            .or_else(|| s.value("padding"))
                            .map(|v| v.to_px())
                            .unwrap_or(0.0)
                            + s.value("padding-right")
                                .or_else(|| s.value("padding"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0)
                            + s.value("border-left-width")
                                .or_else(|| s.value("border-width"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0)
                            + s.value("border-right-width")
                                .or_else(|| s.value("border-width"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0);
                        return (w + pad, w + pad);
                    }
                } else {
                    let w_css = s
                        .value("width")
                        .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
                        .filter(|v| !matches!(v, Value::Length(_, Unit::Percent)))
                        .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 0.0));
                    if let Some(w) = w_css {
                        let ml = s
                            .value("margin-left")
                            .or_else(|| s.value("margin"))
                            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
                            .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 0.0))
                            .unwrap_or(0.0);
                        let mr = s
                            .value("margin-right")
                            .or_else(|| s.value("margin"))
                            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
                            .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 0.0))
                            .unwrap_or(0.0);
                        let pad = s
                            .value("padding-left")
                            .or_else(|| s.value("padding"))
                            .map(|v| v.to_px())
                            .unwrap_or(0.0)
                            + s.value("padding-right")
                                .or_else(|| s.value("padding"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0)
                            + s.value("border-left-width")
                                .or_else(|| s.value("border-width"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0)
                            + s.value("border-right-width")
                                .or_else(|| s.value("border-width"))
                                .map(|v| v.to_px())
                                .unwrap_or(0.0);
                        let total = (w + pad + ml + mr).max(0.0);
                        return (total, total);
                    }
                }
            }
        }

        let mut min_sum = 0.0f32;
        let mut max_sum = 0.0f32;
        match self.box_type {
            BoxType::TableNode(_) => {
                // Nested table intrinsic width: sum across columns
                let mut col_mins: Vec<f32> = Vec::new();
                let mut col_maxs: Vec<f32> = Vec::new();
                for row in &self.children {
                    if !matches!(row.box_type, BoxType::TableRowNode(_)) {
                        continue;
                    }
                    let mut cidx = 0usize;
                    for cell in &row.children {
                        let (cmin, cmax) = cell.intrinsic_min_max_width(viewport);
                        if cidx >= col_mins.len() {
                            col_mins.push(cmin);
                            col_maxs.push(cmax);
                        } else {
                            col_mins[cidx] = col_mins[cidx].max(cmin);
                            col_maxs[cidx] = col_maxs[cidx].max(cmax);
                        }
                        cidx += 1;
                    }
                }
                let sp = self
                    .get_styled_node()
                    .and_then(|s| s.value("border-spacing"))
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 0.0))
                    .unwrap_or(0.0);
                let total_sp = sp * (col_mins.len() + 1) as f32;
                min_sum = col_mins.iter().sum::<f32>() + total_sp;
                max_sum = col_maxs.iter().sum::<f32>() + total_sp;
            }
            BoxType::BlockNode(_) | BoxType::AnonymousBlock | BoxType::TableCellNode(_) => {
                let mut line_max = 0.0f32;
                for c in &self.children {
                    let (cmin, cmax) = c.intrinsic_min_max_width(viewport);
                    min_sum = min_sum.max(cmin);
                    if matches!(c.box_type, BoxType::InlineNode(_)) {
                        line_max += cmax;
                    } else {
                        max_sum = max_sum.max(line_max).max(cmax);
                        line_max = 0.0;
                    }
                }
                max_sum = max_sum.max(line_max);
            }
            _ => {
                for c in &self.children {
                    let (cmin, cmax) = c.intrinsic_min_max_width(viewport);
                    min_sum = min_sum.max(cmin);
                    max_sum += cmax;
                }
            }
        }

        if let Some(s) = self.get_styled_node() {
            let zero = Value::Length(0.0, Unit::Px);
            let pad_border = s
                .value("padding-left")
                .or_else(|| s.value("padding"))
                .unwrap_or(&zero)
                .to_px_with_context(16.0, viewport.0, viewport.1, 0.0)
                + s.value("padding-right")
                    .or_else(|| s.value("padding"))
                    .unwrap_or(&zero)
                    .to_px_with_context(16.0, viewport.0, viewport.1, 0.0)
                + s.value("border-left-width")
                    .or_else(|| s.value("border-width"))
                    .unwrap_or(&zero)
                    .to_px()
                + s.value("border-right-width")
                    .or_else(|| s.value("border-width"))
                    .unwrap_or(&zero)
                    .to_px();
            min_sum += pad_border;
            max_sum += pad_border;
        }
        (min_sum, max_sum.max(min_sum))
    }

    fn layout_table_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.populate_box_edges(containing_block);
        let style = self.get_styled_node();
        let zero = Value::Length(0.0, Unit::Px);

        let is_collapsed = style.is_some_and(|s| {
            matches!(s.value("border-collapse"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("collapse"))
        });
        let (h_spacing, v_spacing) = if is_collapsed {
            (0.0f32, 0.0f32)
        } else {
            let sp = style
                .and_then(|s| s.value("border-spacing"))
                .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width))
                .unwrap_or(2.0);
            (sp.max(0.0), sp.max(0.0))
        };

        let is_fixed_layout = style.is_some_and(|s| {
            matches!(s.value("table-layout"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("fixed"))
        });

        // Separate captions from table rows
        let mut caption_indices: Vec<usize> = Vec::new();
        let mut row_indices: Vec<usize> = Vec::new();
        for (i, ch) in self.children.iter().enumerate() {
            if matches!(ch.box_type, BoxType::TableRowNode(_)) {
                row_indices.push(i);
            } else if ch
                .get_styled_node()
                .and_then(|s| s.node.tag_name())
                .is_some_and(|t| t.eq_ignore_ascii_case("caption"))
            {
                caption_indices.push(i);
            } else {
                row_indices.push(i);
            }
        }
        let num_rows = row_indices.len();

        // Build CSS 2.1 cell placement grid honoring colspan & rowspan
        struct CellPlacement {
            row_pos: usize,
            cell_idx: usize,
            col_start: usize,
            colspan: usize,
            rowspan: usize,
        }
        let mut placements: Vec<CellPlacement> = Vec::new();
        let mut occupied: Vec<Vec<bool>> = vec![Vec::new(); num_rows];
        let mut num_cols = 0usize;

        for (r_pos, &row_child_idx) in row_indices.iter().enumerate() {
            let cell_count = self.children[row_child_idx].children.len();
            let mut cur_col = 0usize;
            for c_idx in 0..cell_count {
                while cur_col < occupied[r_pos].len() && occupied[r_pos][cur_col] {
                    cur_col += 1;
                }
                let elem = self.children[row_child_idx].children[c_idx]
                    .get_styled_node()
                    .and_then(|s| s.node.element_data());
                let colspan = elem
                    .and_then(|e| e.get_attr("colspan"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .filter(|&n| n >= 1)
                    .unwrap_or(1)
                    .min(1000);
                let raw_rowspan = elem
                    .and_then(|e| e.get_attr("rowspan"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(1);
                let rowspan = if raw_rowspan == 0 {
                    (num_rows - r_pos).max(1)
                } else {
                    raw_rowspan.min((num_rows - r_pos).max(1))
                };
                for r in r_pos..(r_pos + rowspan).min(num_rows) {
                    if occupied[r].len() < cur_col + colspan {
                        occupied[r].resize(cur_col + colspan, false);
                    }
                    for c in cur_col..(cur_col + colspan) {
                        occupied[r][c] = true;
                    }
                }
                num_cols = num_cols.max(cur_col + colspan);
                placements.push(CellPlacement {
                    row_pos: r_pos,
                    cell_idx: c_idx,
                    col_start: cur_col,
                    colspan,
                    rowspan,
                });
                cur_col += colspan;
            }
        }
        num_cols = num_cols.max(1);

        let total_h_spacing = h_spacing * (num_cols + 1) as f32;
        let total_v_spacing = v_spacing * (num_rows + 1) as f32;

        // Collect explicit column widths (<col> + cell CSS/attr widths) and intrinsic min/max widths
        let mut col_min: Vec<f32> = vec![0.0; num_cols];
        let mut col_max: Vec<f32> = vec![0.0; num_cols];
        let mut col_explicit_px: Vec<Option<f32>> = vec![None; num_cols];
        let mut col_explicit_pct: Vec<Option<f32>> = vec![None; num_cols];

        if let Some(st) = style {
            let mut col_cursor = 0usize;
            for child_sn in &st.children {
                if let Some(tag) = child_sn.node.tag_name() {
                    if tag.eq_ignore_ascii_case("col") && col_cursor < num_cols {
                        if let Some(w_val) = child_sn.value("width") {
                            match w_val {
                                Value::Length(pct, Unit::Percent) => {
                                    col_explicit_pct[col_cursor] = Some(*pct);
                                }
                                Value::Keyword(k) if k.eq_ignore_ascii_case("auto") => {}
                                _ => {
                                    let px = w_val.to_px_with_context(
                                        16.0,
                                        viewport.0,
                                        viewport.1,
                                        containing_block.content.width,
                                    );
                                    if px > 0.0 {
                                        col_explicit_px[col_cursor] = Some(px);
                                    }
                                }
                            }
                        }
                        col_cursor += 1;
                    } else if tag.eq_ignore_ascii_case("colgroup") {
                        for g_child in &child_sn.children {
                            if g_child.node.tag_name().is_some_and(|t| t.eq_ignore_ascii_case("col"))
                                && col_cursor < num_cols
                            {
                                if let Some(w_val) = g_child.value("width") {
                                    match w_val {
                                        Value::Length(pct, Unit::Percent) => {
                                            col_explicit_pct[col_cursor] = Some(*pct);
                                        }
                                        Value::Keyword(k) if k.eq_ignore_ascii_case("auto") => {}
                                        _ => {
                                            let px = w_val.to_px_with_context(
                                                16.0,
                                                viewport.0,
                                                viewport.1,
                                                containing_block.content.width,
                                            );
                                            if px > 0.0 {
                                                col_explicit_px[col_cursor] = Some(px);
                                            }
                                        }
                                    }
                                }
                                col_cursor += 1;
                            }
                        }
                    }
                }
            }
        }

        // First pass: single-column cells
        for p in &placements {
            if p.colspan != 1 {
                continue;
            }
            let cell = &self.children[row_indices[p.row_pos]].children[p.cell_idx];
            let (mut cmin, mut cmax) = cell.intrinsic_min_max_width(viewport);
            if let Some(cs) = cell.get_styled_node() {
                if let Some(w_val) = cs.value("width") {
                    match w_val {
                        Value::Length(pct, Unit::Percent) => {
                            if col_explicit_pct[p.col_start].is_none() {
                                col_explicit_pct[p.col_start] = Some(*pct);
                            }
                        }
                        Value::Keyword(k) if k.eq_ignore_ascii_case("auto") => {}
                        _ => {
                            let w_px = w_val.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                containing_block.content.width,
                            );
                            if w_px > 0.0 {
                                let cell_pad_border = cs
                                    .value("padding-left")
                                    .or_else(|| cs.value("padding"))
                                    .unwrap_or(&zero)
                                    .to_px()
                                    + cs.value("padding-right")
                                        .or_else(|| cs.value("padding"))
                                        .unwrap_or(&zero)
                                        .to_px()
                                    + cs.value("border-left-width")
                                        .or_else(|| cs.value("border-width"))
                                        .unwrap_or(&zero)
                                        .to_px()
                                    + cs.value("border-right-width")
                                        .or_else(|| cs.value("border-width"))
                                        .unwrap_or(&zero)
                                        .to_px();
                                let outer_w = w_px + cell_pad_border;
                                if col_explicit_px[p.col_start].is_none() {
                                    col_explicit_px[p.col_start] = Some(outer_w);
                                }
                                cmin = cmin.max(outer_w);
                                cmax = cmax.max(outer_w);
                            }
                        }
                    }
                }
            }
            col_min[p.col_start] = col_min[p.col_start].max(cmin);
            col_max[p.col_start] = col_max[p.col_start].max(cmax);
        }

        // Second pass: colspan > 1 cells distribute excess min/max width across spanned columns
        for p in &placements {
            if p.colspan <= 1 {
                continue;
            }
            let cell = &self.children[row_indices[p.row_pos]].children[p.cell_idx];
            let (cmin, cmax) = cell.intrinsic_min_max_width(viewport);
            let span_end = (p.col_start + p.colspan).min(num_cols);
            let span_len = (span_end - p.col_start).max(1) as f32;
            let cur_min: f32 = col_min[p.col_start..span_end].iter().sum::<f32>()
                + h_spacing * (span_len - 1.0);
            let cur_max: f32 = col_max[p.col_start..span_end].iter().sum::<f32>()
                + h_spacing * (span_len - 1.0);
            if cmin > cur_min {
                let extra = (cmin - cur_min) / span_len;
                for c in p.col_start..span_end {
                    col_min[c] += extra;
                    col_max[c] = col_max[c].max(col_min[c]);
                }
            }
            if cmax > cur_max {
                let extra = (cmax - cur_max) / span_len;
                for c in p.col_start..span_end {
                    col_max[c] += extra;
                }
            }
        }

        // Determine table border-box / content width
        let box_pad_border_h = self.dimensions.padding.left
            + self.dimensions.padding.right
            + self.dimensions.border.left
            + self.dimensions.border.right;
        let avail_border_box_w = (containing_block.content.width
            - self.dimensions.margin.left
            - self.dimensions.margin.right)
            .max(0.0);

        let explicit_table_w = style
            .and_then(|s| s.value("width"))
            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
            .map(|v| match v {
                Value::Length(pct, Unit::Percent) => {
                    containing_block.content.width * (*pct / 100.0)
                }
                _ => v.to_px_with_context(
                    16.0,
                    viewport.0,
                    viewport.1,
                    containing_block.content.width,
                ),
            });

        let total_min_w: f32 = col_min.iter().sum::<f32>() + total_h_spacing;
        let total_max_w: f32 = col_max.iter().sum::<f32>() + total_h_spacing;

        let mut table_content_w = if let Some(ew) = explicit_table_w {
            // In CSS 2.1, table `width` applies to border-box
            let inner = (ew - box_pad_border_h).max(0.0);
            if is_fixed_layout {
                inner
            } else {
                inner.max(total_min_w)
            }
        } else {
            // Auto table width: shrink-to-fit!
            let max_avail_inner = (avail_border_box_w - box_pad_border_h).max(0.0);
            total_max_w.min(max_avail_inner.max(total_min_w))
        };
        if let Some(mw_val) = style
            .and_then(|s| s.value("min-width"))
            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto") || k.eq_ignore_ascii_case("none")))
        {
            let mw = match mw_val {
                Value::Length(pct, Unit::Percent) => containing_block.content.width * (*pct / 100.0),
                _ => mw_val.to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width),
            };
            let min_inner = (mw - box_pad_border_h).max(0.0);
            table_content_w = table_content_w.max(min_inner);
        }
        if let Some(mx_val) = style
            .and_then(|s| s.value("max-width"))
            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto") || k.eq_ignore_ascii_case("none")))
        {
            let mx = match mx_val {
                Value::Length(pct, Unit::Percent) => containing_block.content.width * (*pct / 100.0),
                _ => mx_val.to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width),
            };
            let max_inner = (mx - box_pad_border_h).max(0.0);
            table_content_w = table_content_w.min(max_inner).max(total_min_w);
        }

        // Resolve percentage column widths against table_content_w
        let target_cols_w = (table_content_w - total_h_spacing).max(0.0);
        for c in 0..num_cols {
            if col_explicit_px[c].is_none() {
                if let Some(pct) = col_explicit_pct[c] {
                    let px = target_cols_w * (pct / 100.0);
                    col_explicit_px[c] = Some(px);
                    col_max[c] = col_max[c].max(px);
                }
            }
        }

        // Compute final column widths
        let mut col_widths: Vec<f32> = vec![0.0; num_cols];
        if is_fixed_layout && explicit_table_w.is_some() {
            let mut fixed_sum = 0.0f32;
            let mut auto_cols = 0usize;
            for c in 0..num_cols {
                if let Some(fw) = col_explicit_px[c] {
                    col_widths[c] = fw;
                    fixed_sum += fw;
                } else {
                    auto_cols += 1;
                }
            }
            if auto_cols > 0 {
                let rem = ((target_cols_w - fixed_sum) / auto_cols as f32).max(0.0);
                for c in 0..num_cols {
                    if col_explicit_px[c].is_none() {
                        col_widths[c] = rem;
                    }
                }
            } else if fixed_sum > 0.0 && (target_cols_w - fixed_sum).abs() > 0.5 {
                let scale = target_cols_w / fixed_sum;
                for w in &mut col_widths {
                    *w *= scale;
                }
            }
        } else {
            let sum_min: f32 = col_min.iter().sum();
            let sum_max: f32 = col_max.iter().sum();
            if target_cols_w <= sum_min + 0.01 {
                col_widths.copy_from_slice(&col_min);
            } else if target_cols_w <= sum_max + 0.01 {
                let span = (sum_max - sum_min).max(1.0);
                let frac = (target_cols_w - sum_min) / span;
                for c in 0..num_cols {
                    col_widths[c] = col_min[c] + (col_max[c] - col_min[c]) * frac;
                }
            } else {
                // Extra space beyond total max_content: give to auto (non-fixed-width) columns first
                col_widths.copy_from_slice(&col_max);
                let extra = target_cols_w - sum_max;
                let auto_max_sum: f32 = (0..num_cols)
                    .filter(|&c| col_explicit_px[c].is_none())
                    .map(|c| col_max[c].max(1.0))
                    .sum();
                if auto_max_sum > 0.0 {
                    for c in 0..num_cols {
                        if col_explicit_px[c].is_none() {
                            col_widths[c] += extra * (col_max[c].max(1.0) / auto_max_sum);
                        }
                    }
                } else if sum_max > 0.0 {
                    for c in 0..num_cols {
                        col_widths[c] += extra * (col_max[c] / sum_max);
                    }
                } else {
                    let each = extra / num_cols as f32;
                    for w in &mut col_widths {
                        *w += each;
                    }
                }
            }
        }

        // Re-center table if margin-left/right are `auto` (including `<table align="center">`)
        let is_ml_auto = style.is_some_and(|s| {
            matches!(s.value("margin-left").or_else(|| s.value("margin")), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("auto"))
        });
        let is_mr_auto = style.is_some_and(|s| {
            matches!(s.value("margin-right").or_else(|| s.value("margin")), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("auto"))
        });
        let total_border_box_w = table_content_w + box_pad_border_h;
        if is_ml_auto && is_mr_auto && total_border_box_w < containing_block.content.width {
            let side = (containing_block.content.width - total_border_box_w) * 0.5;
            self.dimensions.margin.left = side;
            self.dimensions.margin.right = side;
        } else if is_ml_auto && !is_mr_auto && total_border_box_w < containing_block.content.width {
            self.dimensions.margin.left =
                (containing_block.content.width - total_border_box_w - self.dimensions.margin.right).max(0.0);
        }

        self.dimensions.content.width = table_content_w;
        self.calculate_block_position_with_viewport(containing_block, viewport);

        // Layout any <caption> above the table grid
        let mut cur_y = self.dimensions.content.y;
        for &cap_idx in &caption_indices {
            let mut cap_cb = self.dimensions;
            cap_cb.content.x = self.dimensions.content.x;
            cap_cb.content.y = cur_y;
            cap_cb.content.width = table_content_w;
            self.children[cap_idx].layout_with_viewport(cap_cb, viewport);
            cur_y += self.children[cap_idx].dimensions.margin_box().height;
        }

        // Precompute column X offsets inside table content box
        let mut col_x: Vec<f32> = Vec::with_capacity(num_cols);
        let mut cx = self.dimensions.content.x + h_spacing;
        for &cw in &col_widths {
            col_x.push(cx);
            cx += cw + h_spacing;
        }

        // Layout cells and compute row heights
        let grid_start_y = cur_y;
        cur_y += v_spacing;
        let mut row_heights: Vec<f32> = vec![0.0; num_rows];

        for (r_pos, &row_child_idx) in row_indices.iter().enumerate() {
            if let Some(rs) = self.children[row_child_idx].get_styled_node() {
                if let Some(rh_val) = rs
                    .value("height")
                    .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
                {
                    let rh = rh_val.to_px_with_context(16.0, viewport.0, viewport.1, 0.0);
                    if rh > 0.0 {
                        row_heights[r_pos] = row_heights[r_pos].max(rh);
                    }
                }
            }
        }

        // Lay out all cells at provisional row Y=0 (we'll translate_y to final row Y after rowspan/height distribution)
        for p in &placements {
            let span_end = (p.col_start + p.colspan).min(num_cols);
            let cell_w: f32 = col_widths[p.col_start..span_end].iter().sum::<f32>()
                + h_spacing * ((span_end - p.col_start).saturating_sub(1) as f32);
            let mut cell_cb = self.dimensions;
            cell_cb.content.x = col_x[p.col_start];
            cell_cb.content.y = 0.0;
            cell_cb.content.width = cell_w;
            let cell = &mut self.children[row_indices[p.row_pos]].children[p.cell_idx];
            cell.layout_with_viewport(cell_cb, viewport);
            // Table cells use border-box for `width`, so ensure outer border-box matches `cell_w`
            let cell_non_c_w = cell.dimensions.padding.left
                + cell.dimensions.padding.right
                + cell.dimensions.border.left
                + cell.dimensions.border.right;
            cell.dimensions.content.width = (cell_w - cell_non_c_w).max(0.0);
            cell.dimensions.content.x = col_x[p.col_start]
                + cell.dimensions.border.left
                + cell.dimensions.padding.left;
            if p.rowspan == 1 {
                row_heights[p.row_pos] =
                    row_heights[p.row_pos].max(cell.dimensions.margin_box().height);
            }
        }

        // Distribute rowspan > 1 excess heights across spanned rows
        for p in &placements {
            if p.rowspan <= 1 {
                continue;
            }
            let r_end = (p.row_pos + p.rowspan).min(num_rows);
            let cell_h =
                self.children[row_indices[p.row_pos]].children[p.cell_idx].dimensions.margin_box().height;
            let cur_span_h: f32 = row_heights[p.row_pos..r_end].iter().sum::<f32>()
                + v_spacing * ((r_end - p.row_pos).saturating_sub(1) as f32);
            if cell_h > cur_span_h {
                let extra = (cell_h - cur_span_h) / (r_end - p.row_pos) as f32;
                for r in p.row_pos..r_end {
                    row_heights[r] += extra;
                }
            }
        }

        // Distribute explicit table `height` if larger than total row heights
        if let Some(eh_val) = style
            .and_then(|s| s.value("height"))
            .filter(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")))
        {
            let explicit_h = eh_val.to_px_with_context(
                16.0,
                viewport.0,
                viewport.1,
                containing_block.content.height,
            );
            let target_rows_h = (explicit_h
                - self.dimensions.padding.top
                - self.dimensions.padding.bottom
                - self.dimensions.border.top
                - self.dimensions.border.bottom
                - total_v_spacing)
                .max(0.0);
            let cur_rows_h: f32 = row_heights.iter().sum();
            if target_rows_h > cur_rows_h && num_rows > 0 {
                let extra = (target_rows_h - cur_rows_h) / num_rows as f32;
                for rh in &mut row_heights {
                    *rh += extra;
                }
            }
        }

        // Compute final row Y positions and position + vertically-align cells
        let mut row_y: Vec<f32> = Vec::with_capacity(num_rows);
        let mut ry = cur_y;
        for (r_pos, &rh) in row_heights.iter().enumerate() {
            row_y.push(ry);
            let row = &mut self.children[row_indices[r_pos]];
            row.dimensions.content.x = self.dimensions.content.x;
            row.dimensions.content.y = ry;
            row.dimensions.content.width = table_content_w;
            row.dimensions.content.height = rh;
            ry += rh + v_spacing;
        }

        for p in &placements {
            let r_end = (p.row_pos + p.rowspan).min(num_rows);
            let target_h: f32 = row_heights[p.row_pos..r_end].iter().sum::<f32>()
                + v_spacing * ((r_end - p.row_pos).saturating_sub(1) as f32);
            let cell = &mut self.children[row_indices[p.row_pos]].children[p.cell_idx];
            let base_y = row_y[p.row_pos];
            cell.translate_y(base_y);

            let non_c_h = cell.dimensions.margin.top
                + cell.dimensions.margin.bottom
                + cell.dimensions.border.top
                + cell.dimensions.border.bottom
                + cell.dimensions.padding.top
                + cell.dimensions.padding.bottom;
            let target_c_h = (target_h - non_c_h).max(0.0);
            let actual_c_h = cell.dimensions.content.height;
            if target_c_h > actual_c_h {
                let valign = cell
                    .get_styled_node()
                    .and_then(|s| s.value("vertical-align"))
                    .and_then(|v| match v {
                        Value::Keyword(k) => Some(k.to_ascii_lowercase()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "middle".to_owned());
                let shift = match valign.as_str() {
                    "top" => 0.0,
                    "bottom" => target_c_h - actual_c_h,
                    _ => (target_c_h - actual_c_h) * 0.5,
                };
                if shift > 0.01 {
                    for child in &mut cell.children {
                        child.translate_y(shift);
                    }
                }
                cell.dimensions.content.height = target_c_h;
            }
        }

        let total_grid_h = if num_rows > 0 {
            ry - grid_start_y
        } else {
            0.0
        };
        self.dimensions.content.height = (grid_start_y - self.dimensions.content.y) + total_grid_h;
        self.calculate_block_height_with_viewport(viewport);
    }

    fn layout_inline_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        let style = self.get_styled_node();
        self.populate_box_edges(containing_block);

        self.dimensions.content.x = containing_block.content.x
            + self.dimensions.margin.left
            + self.dimensions.border.left
            + self.dimensions.padding.left;
        self.dimensions.content.y = containing_block.content.y
            + self.dimensions.margin.top
            + self.dimensions.border.top
            + self.dimensions.padding.top;

        if let Some(s) = style {
            if let Some(raw_text) = s.text_str() {
                let text = self.fragment_text.as_deref().unwrap_or(raw_text);
                let font_size = s
                    .value("font-size")
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                    .unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => {
                        matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder")
                    }
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                let nowrap = matches!(s.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"));
                let preserve_nl = matches!(
                    s.value("white-space"),
                    Some(Value::Keyword(k)) if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "pre-line" | "break-spaces")
                );
                if text.is_empty() {
                    self.dimensions.content.width = 0.0;
                    self.dimensions.content.height = 0.0;
                    return;
                }
                let collapsed_buf;
                let text: &str = if preserve_nl {
                    text
                } else {
                    collapsed_buf = crate::font::collapse_html_whitespace(text);
                    &collapsed_buf
                };
                let avail_w = containing_block.content.width.max(1.0);
                let fam = crate::font::classify_font_family(s.value("font-family"));
                let single = crate::font::measure_text_family(text, font_size, bold, fam);
                let css_lh = s.explicit_line_height(font_size);
                let (tw, th) = if !nowrap && single.0 > avail_w {
                    let lines = crate::font::wrap_text_family(text, font_size, avail_w, bold, fam);
                    let max_w = lines
                        .iter()
                        .map(|l| crate::font::measure_text_family(l, font_size, bold, fam).0)
                        .fold(0.0f32, f32::max);
                    let lh = css_lh.unwrap_or_else(|| crate::font::font_cell_size(font_size).1);
                    (max_w, (lines.len().max(1) as f32) * lh)
                } else {
                    (single.0, css_lh.unwrap_or(single.1))
                };
                self.dimensions.content.width = tw;
                self.dimensions.content.height = th;
                return;
            }

            // Replaced element intrinsic sizing (<img>, <video>, <canvas>, <svg>, <input>, <textarea>)
            if let Some(tag) = s.node.tag_name() {
                if matches!(
                    tag,
                    "img" | "video" | "canvas" | "svg" | "input" | "textarea" | "select"
                ) {
                    let attr_w = s
                        .node
                        .element_data()
                        .and_then(|e| e.get_attr("width"))
                        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let attr_h = s
                        .node
                        .element_data()
                        .and_then(|e| e.get_attr("height"))
                        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let css_w = s.value("width").map(|v| {
                        v.to_px_with_context(
                            16.0,
                            viewport.0,
                            viewport.1,
                            containing_block.content.width,
                        )
                    });
                    let css_h = s.value("height").map(|v| {
                        v.to_px_with_context(
                            16.0,
                            viewport.0,
                            viewport.1,
                            containing_block.content.height,
                        )
                    });

                    let (def_w, def_h) = match tag {
                        "input" => {
                            let t = s
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("type"))
                                .unwrap_or("text");
                            if matches!(t, "checkbox" | "radio") {
                                (16.0, 16.0)
                            } else if matches!(t, "submit" | "button") {
                                let lbl = s
                                    .node
                                    .element_data()
                                    .and_then(|e| e.get_attr("value"))
                                    .unwrap_or("Submit");
                                let (lw, lh) = crate::font::measure_text(lbl, 14.0);
                                (lw + 24.0, (lh + 12.0).max(32.0))
                            } else {
                                (168.0, 21.0)
                            }
                        }
                        "select" => {
                            let fs = s
                                .value("font-size")
                                .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                                .unwrap_or(14.0);
                            let mut max_opt_w = 0.0f32;
                            for &cid in &s.node.children {
                                if let Some(opt) = s.arena.element_data(cid) {
                                    if opt.tag_name.eq_ignore_ascii_case("option") {
                                        let txt = s.arena.text_content(cid);
                                        let (tw, _) = crate::font::measure_text(txt.trim(), fs);
                                        max_opt_w = max_opt_w.max(tw);
                                    }
                                }
                            }
                            let w = if max_opt_w > 0.0 {
                                (max_opt_w + 26.0).clamp(60.0, 220.0)
                            } else {
                                140.0
                            };
                            (w, (fs + 4.0).max(16.0))
                        }
                        "textarea" => (280.0, 80.0),
                        "svg" => (300.0, 150.0),
                        "img" => {
                            let alt = s
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("alt"))
                                .map(str::trim)
                                .unwrap_or("");
                            let src = s
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("src"))
                                .map(str::trim)
                                .unwrap_or("");
                            let srcset = s
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("srcset"))
                                .map(str::trim)
                                .unwrap_or("");
                            if src.is_empty() && srcset.is_empty() && alt.is_empty() {
                                (0.0, 0.0)
                            } else if src.is_empty() && srcset.is_empty() && !alt.is_empty() {
                                let fs = s
                                    .value("font-size")
                                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                                    .unwrap_or(16.0);
                                let (tw, th) = crate::font::measure_text(alt, fs);
                                ((tw + 20.0).max(24.0), (th + 4.0).max(20.0))
                            } else {
                                (300.0, 150.0)
                            }
                        }
                        _ => (300.0, 150.0),
                    };
                    let mut ar = parse_aspect_ratio(s);
                    if ar.is_none() && tag == "svg" {
                        if let Some(vb) = s
                            .node
                            .element_data()
                            .and_then(|e| e.get_attr("viewbox").or_else(|| e.get_attr("viewBox")))
                        {
                            let nums: Vec<f32> = vb
                                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                .filter(|p| !p.is_empty())
                                .filter_map(|p| p.parse::<f32>().ok())
                                .collect();
                            if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                                ar = Some(nums[2] / nums[3]);
                            }
                        }
                    }
                    let mut final_w = css_w.filter(|&w| w > 0.0).or(attr_w);
                    let mut final_h = css_h.filter(|&h| h > 0.0).or(attr_h);
                    match (final_w, final_h, ar) {
                        (Some(w), None, Some(r)) if r > 0.0 => final_h = Some(w / r),
                        (None, Some(h), Some(r)) if r > 0.0 => final_w = Some(h * r),
                        _ => {}
                    }
                    let is_border_box_rep = s.lookup("box-sizing", "border-box")
                        == Value::Keyword("border-box".to_owned());
                    let pad_bdr_w = self.dimensions.padding.left
                        + self.dimensions.padding.right
                        + self.dimensions.border.left
                        + self.dimensions.border.right;
                    let pad_bdr_h = self.dimensions.padding.top
                        + self.dimensions.padding.bottom
                        + self.dimensions.border.top
                        + self.dimensions.border.bottom;
                    let cw = final_w.unwrap_or(def_w);
                    let ch = final_h.unwrap_or(def_h);
                    self.dimensions.content.width = if is_border_box_rep && css_w.is_some_and(|w| w > 0.0) {
                        (cw - pad_bdr_w).max(0.0)
                    } else {
                        cw
                    };
                    self.dimensions.content.height = if is_border_box_rep && css_h.is_some_and(|h| h > 0.0) {
                        (ch - pad_bdr_h).max(0.0)
                    } else {
                        ch
                    };
                    return;
                }
            }
        }

        let is_border_box = style.is_none_or(|s| {
            s.lookup("box-sizing", "border-box") == Value::Keyword("border-box".to_owned())
        });
        let total_non_content = if is_border_box {
            self.dimensions.padding.left
                + self.dimensions.padding.right
                + self.dimensions.border.left
                + self.dimensions.border.right
        } else {
            0.0
        };

        let mut explicit_width = 0.0f32;
        let mut has_explicit_height = false;
        if let Some(s) = style {
            if let Some(w) = s.value("width") {
                let raw_w = match w {
                    Value::Length(pct, Unit::Percent) => {
                        containing_block.content.width * (*pct / 100.0)
                    }
                    Value::Keyword(k)
                        if matches!(
                            k.trim().to_ascii_lowercase().as_str(),
                            "fit-content" | "max-content" | "min-content"
                        ) =>
                    {
                        0.0
                    }
                    _ => w.to_px_with_context(
                        16.0,
                        viewport.0,
                        viewport.1,
                        containing_block.content.width,
                    ),
                };
                if raw_w > 0.0 {
                    explicit_width = (raw_w - total_non_content).max(0.0);
                }
            }
            if let Some(h) = s.value("height") {
                let is_pct = matches!(h, Value::Length(_, Unit::Percent));
                if !is_pct || containing_block.content.height > 0.0 {
                    let eh = (h.to_px_with_context(
                        16.0,
                        viewport.0,
                        viewport.1,
                        containing_block.content.height,
                    ) - if is_border_box {
                            self.dimensions.padding.top
                                + self.dimensions.padding.bottom
                                + self.dimensions.border.top
                                + self.dimensions.border.bottom
                        } else {
                            0.0
                        })
                    .max(0.0);
                    if eh > 0.0 {
                        self.dimensions.content.height = eh;
                        has_explicit_height = true;
                    }
                }
            }
        }
        if explicit_width > 0.0 {
            self.dimensions.content.width = explicit_width;
        }

        let has_block_children = self.children.iter().any(|c| {
            let is_inline_level = c.get_styled_node().is_some_and(|s| {
                matches!(s.display(), Display::InlineFlex | Display::InlineGrid)
            });
            !is_inline_level
                && matches!(
                    c.box_type,
                    BoxType::BlockNode(_) | BoxType::FlexNode(_) | BoxType::GridNode(_)
                )
        });
        let avail_child_w = if explicit_width > 0.0 {
            explicit_width
        } else {
            let raw_avail = (containing_block.content.width
                - self.dimensions.margin.left
                - self.dimensions.margin.right
                - self.dimensions.border.left
                - self.dimensions.border.right
                - self.dimensions.padding.left
                - self.dimensions.padding.right)
                .max(0.0);
            let is_shrink_inline = style.is_some_and(|s| {
                s.display() == Display::InlineBlock
                    || (matches!(s.position(), Position::Absolute | Position::Fixed)
                        && !(s.value("left").is_some_and(|v| {
                            !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                        }) && s.value("right").is_some_and(|v| {
                            !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                        })))
            });
            if is_shrink_inline && has_block_children {
                let child_max = self
                    .children
                    .iter()
                    .filter(|c| {
                        !c.get_styled_node().is_some_and(|cs| {
                            matches!(cs.position(), Position::Absolute | Position::Fixed)
                        })
                    })
                    .map(|c| c.intrinsic_min_max_width(viewport).1)
                    .fold(0.0f32, f32::max);
                raw_avail.min(child_max)
            } else {
                raw_avail
            }
        };
        if has_block_children {
            let is_collapsible_ws = |b: &LayoutBox| -> bool {
                matches!(b.box_type, BoxType::InlineNode(_))
                    && b.get_styled_node().is_some_and(|s| {
                        matches!(s.node.node_type, NodeType::Text(ref t) if t.trim().is_empty())
                            && !matches!(
                                s.value("white-space"),
                                Some(Value::Keyword(ref k))
                                    if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "break-spaces")
                            )
                    })
            };
            let mut cur_y = self.dimensions.content.y;
            let mut max_w = explicit_width;
            let n_children = self.children.len();
            for idx in 0..n_children {
                if self.children[idx]
                    .get_styled_node()
                    .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
                {
                    let mut child_cb = self.dimensions;
                    child_cb.content.x = self.dimensions.content.x;
                    child_cb.content.y = cur_y;
                    child_cb.content.width = avail_child_w;
                    self.children[idx].layout_with_viewport(child_cb, viewport);
                    continue;
                }
                if is_collapsible_ws(&self.children[idx]) {
                    let prev_is_block_or_start = self.children[..idx]
                        .iter()
                        .rev()
                        .find(|c| {
                            !c.get_styled_node().is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
                                && !is_collapsible_ws(c)
                        })
                        .is_none_or(|c| !matches!(c.box_type, BoxType::InlineNode(_)));
                    let next_is_block_or_end = self.children[idx + 1..]
                        .iter()
                        .find(|c| {
                            !c.get_styled_node().is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
                                && !is_collapsible_ws(c)
                        })
                        .is_none_or(|c| !matches!(c.box_type, BoxType::InlineNode(_)));
                    if prev_is_block_or_start || next_is_block_or_end {
                        self.children[idx].dimensions.content.x = self.dimensions.content.x;
                        self.children[idx].dimensions.content.y = cur_y;
                        self.children[idx].dimensions.content.width = 0.0;
                        self.children[idx].dimensions.content.height = 0.0;
                        continue;
                    }
                }
                let mut child_cb = self.dimensions;
                child_cb.content.x = self.dimensions.content.x;
                child_cb.content.y = cur_y;
                child_cb.content.width = avail_child_w;
                self.children[idx].layout_with_viewport(child_cb, viewport);

                let mb = self.children[idx].dimensions.margin_box();
                cur_y += mb.height;
                max_w = max_w.max(mb.width);
            }
            self.dimensions.content.width = max_w.max(self.dimensions.content.width);
            if !has_explicit_height {
                self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(0.0);
            }
            return;
        }

        // Layout inline children horizontally with wrapping and line-level text-align
        let mut cur_x = self.dimensions.content.x;
        let mut cur_y = self.dimensions.content.y;
        let mut max_row_h: f32 = 0.0;
        let mut max_w: f32 = 0.0;
        let mut row_indices: Vec<usize> = Vec::new();
        let nowrap = style.is_some_and(|s| {
            matches!(s.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"))
        });
        let is_inline_block = style.is_some_and(|s| s.display() == Display::InlineBlock);
        let is_rtl = style.is_some_and(|s| {
            matches!(s.lookup("direction", "ltr"), Value::Keyword(ref k) if k.eq_ignore_ascii_case("rtl"))
        });
        let text_align = if is_inline_block {
            let raw_align = style
                .and_then(|s| match s.value("text-align") {
                    Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    if is_rtl {
                        "right".to_owned()
                    } else {
                        "left".to_owned()
                    }
                });
            match raw_align.as_str() {
                "start" => if is_rtl { "right" } else { "left" }.to_owned(),
                "end" => if is_rtl { "left" } else { "right" }.to_owned(),
                _ => raw_align,
            }
        } else if is_rtl {
            "right".to_owned()
        } else {
            "left".to_owned()
        };

        let container_right = self.dimensions.content.x + avail_child_w;

        let mut lines_to_align: Vec<(Vec<usize>, f32)> = Vec::new();
        for idx in 0..self.children.len() {
            let is_br = self.children[idx]
                .get_styled_node()
                .and_then(|s| s.node.tag_name())
                .is_some_and(|t| t.eq_ignore_ascii_case("br"));
            if is_br {
                lines_to_align.push((core::mem::take(&mut row_indices), cur_x));
                cur_x = self.dimensions.content.x;
                cur_y += max_row_h.max(16.0);
                max_row_h = 0.0;
                continue;
            }

            let mut child_cb = self.dimensions;
            child_cb.content.x = cur_x;
            child_cb.content.y = cur_y;
            child_cb.content.width = avail_child_w;
            self.children[idx].layout_with_viewport(child_cb, viewport);

            let mb = self.children[idx].dimensions.margin_box();
            if !nowrap && cur_x + mb.width > container_right && cur_x > self.dimensions.content.x {
                lines_to_align.push((core::mem::take(&mut row_indices), cur_x));
                let prev_x = cur_x;
                let prev_y = cur_y;
                cur_x = self.dimensions.content.x;
                cur_y += max_row_h.max(16.0);
                max_row_h = mb.height;
                self.children[idx].translate_x(cur_x - prev_x);
                self.children[idx].translate_y(cur_y - prev_y);
            } else {
                max_row_h = max_row_h.max(mb.height);
            }

            row_indices.push(idx);
            cur_x += mb.width;
            max_w = max_w.max(cur_x - self.dimensions.content.x);
        }
        if !row_indices.is_empty() {
            lines_to_align.push((row_indices, cur_x));
        }

        let align_w = if explicit_width > 0.0 {
            explicit_width
        } else {
            max_w
        };
        for (line_idxs, end_x) in &lines_to_align {
            Self::align_inline_row(
                &mut self.children,
                line_idxs,
                self.dimensions.content.x,
                align_w,
                *end_x,
                &text_align,
            );
        }

        if explicit_width > 0.0 {
            self.dimensions.content.width = explicit_width;
        } else {
            self.dimensions.content.width = max_w;
        }
        if !has_explicit_height {
            self.dimensions.content.height =
                (cur_y + max_row_h - self.dimensions.content.y).max(0.0);
        } else if style
            .and_then(|s| s.node.tag_name())
            .is_some_and(|t| t.eq_ignore_ascii_case("button"))
        {
            let content_h = (cur_y + max_row_h - self.dimensions.content.y).max(0.0);
            if content_h > 0.0 && self.dimensions.content.height > content_h + 0.5 {
                let dy = (self.dimensions.content.height - content_h) * 0.5;
                for c in &mut self.children {
                    c.translate_y(dy);
                }
            }
        }
    }

    pub(crate) fn calculate_block_width_with_viewport(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
    ) {
        let style = self.get_styled_node();
        let em_px = style
            .and_then(|s| s.value("font-size"))
            .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
            .unwrap_or(16.0);

        let auto = Value::Keyword("auto".to_owned());
        let zero = Value::Length(0.0, Unit::Px);

        let width = style.and_then(|s| s.value("width")).unwrap_or(&auto);

        let mut margin_left = style
            .and_then(|s| s.value("margin-left"))
            .or_else(|| style.and_then(|s| s.value("margin-inline-start")))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px_with_context(em_px, viewport.0, viewport.1, containing_block.content.width);

        let mut margin_right = style
            .and_then(|s| s.value("margin-right"))
            .or_else(|| style.and_then(|s| s.value("margin-inline-end")))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px_with_context(em_px, viewport.0, viewport.1, containing_block.content.width);

        let border_left = style
            .and_then(|s| s.value("border-left-width"))
            .or_else(|| style.and_then(|s| s.value("border-width")))
            .unwrap_or(&zero)
            .to_px();

        let border_right = style
            .and_then(|s| s.value("border-right-width"))
            .or_else(|| style.and_then(|s| s.value("border-width")))
            .unwrap_or(&zero)
            .to_px();

        let padding_left = style
            .and_then(|s| s.value("padding-left"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px_with_context(em_px, viewport.0, viewport.1, containing_block.content.width);

        let padding_right = style
            .and_then(|s| s.value("padding-right"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px_with_context(em_px, viewport.0, viewport.1, containing_block.content.width);

        let total_non_content =
            margin_left + margin_right + border_left + border_right + padding_left + padding_right;
        let box_non_content = border_left + border_right + padding_left + padding_right;
        let is_border_box = style.is_some_and(|s| {
            matches!(s.value("box-sizing"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box"))
        });

        let mut content_width = match width {
            Value::Length(px, Unit::Px) => {
                if is_border_box {
                    (*px - box_non_content).max(0.0)
                } else {
                    *px
                }
            }
            Value::Length(pct, Unit::Percent) => {
                let raw = containing_block.content.width * (pct / 100.0);
                if is_border_box {
                    (raw - box_non_content).max(0.0)
                } else {
                    raw.max(0.0)
                }
            }
            Value::Length(_, _) => {
                let raw = width.to_px_with_context(
                    em_px,
                    viewport.0,
                    viewport.1,
                    containing_block.content.width,
                );
                if is_border_box {
                    (raw - box_non_content).max(0.0)
                } else {
                    raw.max(0.0)
                }
            }
            Value::Keyword(k)
                if {
                    let kl = k.trim().to_ascii_lowercase();
                    kl.starts_with("calc(")
                        || kl.starts_with("min(")
                        || kl.starts_with("max(")
                        || kl.starts_with("clamp(")
                } =>
            {
                let raw = width.to_px_with_context(
                    16.0,
                    viewport.0,
                    viewport.1,
                    containing_block.content.width,
                );
                if raw > 0.0 {
                    if is_border_box {
                        (raw - box_non_content).max(0.0)
                    } else {
                        raw
                    }
                } else {
                    (containing_block.content.width - total_non_content).max(0.0)
                }
            }
            Value::Keyword(k)
                if matches!(
                    k.trim().to_ascii_lowercase().as_str(),
                    "fit-content" | "max-content" | "min-content"
                ) || k.trim().to_ascii_lowercase().starts_with("fit-content(") =>
            {
                let kl = k.trim().to_ascii_lowercase();
                let max_avail = (containing_block.content.width - total_non_content).max(0.0);
                let intrinsic_outer = self.estimate_intrinsic_width_with_viewport(max_avail, viewport);
                let intrinsic_content = (intrinsic_outer - box_non_content).max(0.0);
                if kl == "max-content" {
                    intrinsic_content
                } else if kl == "min-content" {
                    self.estimate_min_intrinsic_width_with_viewport(viewport)
                        .min(intrinsic_content)
                } else if let Some(inner) = kl
                    .strip_prefix("fit-content(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    let limit = crate::css::CssParser::try_parse_length(inner)
                        .map(|v| {
                            v.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                containing_block.content.width,
                            )
                        })
                        .unwrap_or(max_avail);
                    intrinsic_content.min(limit)
                } else {
                    intrinsic_content.min(max_avail)
                }
            }
            _ => {
                let mut replaced_w = None;
                if let Some(s) = style {
                    if let Some(tag) = s.node.tag_name() {
                        if matches!(tag, "img" | "svg" | "canvas" | "video") {
                            let attr_w = s
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("width"))
                                .and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
                            if let Some(w) = attr_w {
                                replaced_w = Some(w.max(0.0));
                            } else if tag == "svg" {
                                let vb_w = s
                                    .node
                                    .element_data()
                                    .and_then(|e| e.get_attr("viewbox").or_else(|| e.get_attr("viewBox")))
                                    .and_then(|vb| {
                                        let nums: Vec<f32> = vb
                                            .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                            .filter(|p| !p.is_empty())
                                            .filter_map(|p| p.parse::<f32>().ok())
                                            .collect();
                                        if nums.len() == 4 && nums[2] > 0.0 { Some(nums[2]) } else { None }
                                    });
                                replaced_w = Some(vb_w.unwrap_or(300.0));
                            }
                        }
                    }
                }
                replaced_w.unwrap_or_else(|| {
                    let is_abs_or_fixed = style
                        .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed));
                    let has_both_lr = style.is_some_and(|s| {
                        let has_l = s.value("left").is_some_and(|v| {
                            !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                        });
                        let has_r = s.value("right").is_some_and(|v| {
                            !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                        });
                        has_l && has_r
                    });
                    if is_abs_or_fixed && !has_both_lr && self.forced_width.is_none() {
                        let cb_w = if style.is_some_and(|s| s.position() == Position::Fixed) {
                            viewport.0.max(1.0)
                        } else {
                            containing_block.content.width
                        };
                        let max_avail = (cb_w - total_non_content).max(0.0);
                        let intrinsic_outer =
                            self.estimate_intrinsic_width_with_viewport(max_avail, viewport);
                        (intrinsic_outer - box_non_content).max(0.0).min(max_avail)
                    } else {
                        (containing_block.content.width - total_non_content).max(0.0)
                    }
                })
            }
        };

        if let Some(min_val) = style.and_then(|s| s.value("min-width")) {
            let min_w = min_val.to_px_with_context(
                em_px,
                viewport.0,
                viewport.1,
                containing_block.content.width,
            );
            if content_width < min_w {
                content_width = min_w;
            }
        }
        if let Some(max_val) = style.and_then(|s| s.value("max-width")) {
            let max_w = max_val.to_px_with_context(
                em_px,
                viewport.0,
                viewport.1,
                containing_block.content.width,
            );
            let adj_max = if is_border_box && max_w > 0.0 {
                (max_w - box_non_content).max(0.0)
            } else {
                max_w
            };
            if adj_max > 0.0 && content_width > adj_max {
                content_width = adj_max;
            }
        }

        if let Some(fw) = self.forced_width.take() {
            content_width = fw;
        }

        let underflow = containing_block.content.width - (content_width + total_non_content);
        if underflow > 0.0 {
            let ml_auto = style
                .and_then(|s| s.value("margin-left"))
                .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
            let mr_auto = style
                .and_then(|s| s.value("margin-right"))
                .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
            if ml_auto && mr_auto {
                margin_left += underflow / 2.0;
                margin_right += underflow / 2.0;
            } else if ml_auto {
                margin_left += underflow;
            } else if mr_auto {
                margin_right += underflow;
            }
        }

        self.dimensions.content.width = content_width;
        self.dimensions.padding.left = padding_left;
        self.dimensions.padding.right = padding_right;
        self.dimensions.border.left = border_left;
        self.dimensions.border.right = border_right;
        self.dimensions.margin.left = margin_left;
        self.dimensions.margin.right = margin_right;
    }

    pub(crate) fn calculate_block_position_with_viewport(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
    ) {
        let style = self.get_styled_node();
        let zero = Value::Length(0.0, Unit::Px);

        let margin_top = style
            .and_then(|s| s.value("margin-top"))
            .or_else(|| style.and_then(|s| s.value("margin-block-start")))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width);
        let margin_bottom = style
            .and_then(|s| s.value("margin-bottom"))
            .or_else(|| style.and_then(|s| s.value("margin-block-end")))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width);
        let border_top = style
            .and_then(|s| s.value("border-top-width"))
            .or_else(|| style.and_then(|s| s.value("border-width")))
            .unwrap_or(&zero)
            .to_px();
        let border_bottom = style
            .and_then(|s| s.value("border-bottom-width"))
            .or_else(|| style.and_then(|s| s.value("border-width")))
            .unwrap_or(&zero)
            .to_px();
        let padding_top = style
            .and_then(|s| s.value("padding-top"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width);
        let padding_bottom = style
            .and_then(|s| s.value("padding-bottom"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px_with_context(16.0, viewport.0, viewport.1, containing_block.content.width);

        self.dimensions.margin.top = margin_top;
        self.dimensions.margin.bottom = margin_bottom;
        self.dimensions.border.top = border_top;
        self.dimensions.border.bottom = border_bottom;
        self.dimensions.padding.top = padding_top;
        self.dimensions.padding.bottom = padding_bottom;

        self.dimensions.content.x = containing_block.content.x
            + self.dimensions.margin.left
            + self.dimensions.border.left
            + self.dimensions.padding.left;
        self.dimensions.content.y = containing_block.content.y
            + self.dimensions.margin.top
            + self.dimensions.border.top
            + self.dimensions.padding.top;
    }

    fn align_inline_row(
        children: &mut [LayoutBox<'a>],
        row_indices: &[usize],
        start_x: f32,
        avail_w: f32,
        end_x: f32,
        text_align: &str,
    ) {
        if row_indices.is_empty() {
            return;
        }
        // Vertical alignment (`baseline`, `middle`, `bottom`, `top`, `sub`, `super`)
        let max_h = row_indices
            .iter()
            .map(|&i| children[i].dimensions.margin_box().height)
            .fold(0.0f32, f32::max);
        let has_replaced_inline = row_indices.iter().any(|&i| {
            children[i]
                .get_styled_node()
                .and_then(|s| s.node.tag_name())
                .is_some_and(|t| matches!(t, "svg" | "img"))
        });
        for &i in row_indices {
            let ch = children[i].dimensions.margin_box().height;
            let valign = children[i]
                .get_styled_node()
                .and_then(|s| match s.value("vertical-align") {
                    Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
                    _ => None,
                })
                .unwrap_or_default();
            let dy = match valign.as_str() {
                "middle" => ((max_h - ch) * 0.5).max(0.0),
                "bottom" | "text-bottom" => (max_h - ch).max(0.0),
                "sub" => (max_h * 0.25).max(2.0),
                "super" => -(max_h * 0.2).max(2.0),
                "top" | "text-top" => 0.0,
                _ => {
                    if has_replaced_inline {
                        ((max_h - ch) * 0.5).max(0.0)
                    } else {
                        (max_h - ch).max(0.0)
                    }
                }
            };
            if dy.abs() > 0.5 {
                children[i].translate_y(dy);
            }
        }
        if avail_w <= 0.0 {
            return;
        }
        let row_w = (end_x - start_x).max(0.0);
        if row_w >= avail_w {
            return;
        }
        let shift = match text_align {
            "center" => (avail_w - row_w) / 2.0,
            "right" | "end" => avail_w - row_w,
            _ => 0.0,
        };
        if shift > 0.5 {
            for &i in row_indices {
                children[i].translate_x(shift);
            }
        }
    }

    fn collapse_vertical_margins(a: f32, b: f32) -> f32 {
        if a >= 0.0 && b >= 0.0 {
            a.max(b)
        } else if a < 0.0 && b < 0.0 {
            a.min(b)
        } else {
            a + b
        }
    }

    fn layout_block_children_with_viewport(&mut self, viewport: (f32, f32)) -> Vec<usize> {
        let mut abs_children = Vec::new();
        let mut cur_y = self.dimensions.content.y;
        let start_x = self.dimensions.content.x;
        let avail_w = self.dimensions.content.width;
        let mut left_cur_x = start_x;
        let mut cur_x = start_x;
        let mut right_cur_x = start_x + avail_w;
        let mut row_h: f32 = 0.0;
        let mut row_indices: Vec<usize> = Vec::new();
        let mut prev_block_margin_bottom: Option<f32> = None;
        let mut float_left_bottom: f32 = cur_y;
        let mut float_right_bottom: f32 = cur_y;
        let is_rtl = self.get_styled_node().is_some_and(|s| {
            matches!(s.lookup("direction", "ltr"), Value::Keyword(ref k) if k.eq_ignore_ascii_case("rtl"))
        });
        let raw_align = self
            .get_styled_node()
            .and_then(|s| match s.value("text-align") {
                Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
                _ => None,
            })
            .unwrap_or_else(|| {
                if is_rtl {
                    "right".to_owned()
                } else {
                    "left".to_owned()
                }
            });
        let text_align = match raw_align.as_str() {
            "start" => if is_rtl { "right" } else { "left" }.to_owned(),
            "end" => if is_rtl { "left" } else { "right" }.to_owned(),
            _ => raw_align,
        };

        let mut idx = 0usize;
        while idx < self.children.len() {
            if cur_y >= float_left_bottom {
                left_cur_x = start_x;
                if cur_x < left_cur_x {
                    cur_x = left_cur_x;
                }
            }
            if cur_y >= float_right_bottom {
                right_cur_x = start_x + avail_w;
            }
            let is_out_of_flow = self.children[idx]
                .get_styled_node()
                .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed));
            if is_out_of_flow {
                abs_children.push(idx);
                idx += 1;
                continue;
            }

            if let Some(clear_kw) =
                self.children[idx]
                    .get_styled_node()
                    .and_then(|s| match s.value("clear") {
                        Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
                        _ => None,
                    })
            {
                let clear_y = match clear_kw.as_str() {
                    "left" => float_left_bottom,
                    "right" => float_right_bottom,
                    "both" => float_left_bottom.max(float_right_bottom),
                    _ => cur_y,
                };
                if clear_y > cur_y {
                    cur_y = clear_y;
                    left_cur_x = start_x;
                    cur_x = start_x;
                    right_cur_x = start_x + avail_w;
                    row_h = 0.0;
                    prev_block_margin_bottom = None;
                }
            }

            let float_kw = self.children[idx]
                .get_styled_node()
                .and_then(|s| match s.value("float") {
                    Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
                    _ => None,
                })
                .unwrap_or_default();
            let is_float_right = float_kw == "right";
            let is_float_left = float_kw == "left";
            let has_explicit_w = self.children[idx]
                .get_styled_node()
                .and_then(|s| s.value("width"))
                .is_some_and(|v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")));

            if is_float_left {
                let mut child_cb = self.dimensions;
                child_cb.content.x = left_cur_x;
                child_cb.content.y = cur_y;
                if has_explicit_w {
                    self.children[idx].layout_with_viewport(child_cb, viewport);
                let is_center_parent = self
                    .get_styled_node()
                    .and_then(|s| s.node.tag_name())
                    .is_some_and(|t| t.eq_ignore_ascii_case("center"));
                if is_center_parent {
                    let mb = self.children[idx].dimensions.margin_box();
                    if mb.width < child_cb.content.width {
                        self.children[idx]
                            .translate_x((child_cb.content.width - mb.width) * 0.5);
                    }
                }
                } else {
                    self.children[idx].layout_shrink_wrap_with_viewport(child_cb, viewport);
                }
                let mb = self.children[idx].dimensions.margin_box();
                left_cur_x += mb.width;
                if cur_x < left_cur_x {
                    cur_x = left_cur_x;
                }
                float_left_bottom = float_left_bottom.max(cur_y + mb.height);
                idx += 1;
                continue;
            }

            if is_float_right {
                let mut child_cb = self.dimensions;
                child_cb.content.x = start_x;
                child_cb.content.y = cur_y;
                if has_explicit_w {
                    self.children[idx].layout_with_viewport(child_cb, viewport);
                let is_center_parent = self
                    .get_styled_node()
                    .and_then(|s| s.node.tag_name())
                    .is_some_and(|t| t.eq_ignore_ascii_case("center"));
                if is_center_parent {
                    let mb = self.children[idx].dimensions.margin_box();
                    if mb.width < child_cb.content.width {
                        self.children[idx]
                            .translate_x((child_cb.content.width - mb.width) * 0.5);
                    }
                }
                } else {
                    self.children[idx].layout_shrink_wrap_with_viewport(child_cb, viewport);
                }

                let mb = self.children[idx].dimensions.margin_box();
                let delta_x = (right_cur_x - mb.width) - mb.x;
                if delta_x.abs() > 0.01 {
                    self.children[idx].translate_x(delta_x);
                }
                right_cur_x -= mb.width;
                float_right_bottom = float_right_bottom.max(cur_y + mb.height);
                idx += 1;
                continue;
            }

            let line_left = if cur_y < float_left_bottom {
                left_cur_x
            } else {
                start_x
            };
            let line_right = if cur_y < float_right_bottom {
                right_cur_x.max(line_left + 1.0)
            } else {
                start_x + avail_w
            };
            let line_avail_w = (line_right - line_left).max(0.0);

            let is_br = self.children[idx]
                .get_styled_node()
                .and_then(|s| s.node.tag_name())
                .is_some_and(|t| t.eq_ignore_ascii_case("br"));
            if is_br {
                Self::align_inline_row(
                    &mut self.children,
                    &row_indices,
                    line_left,
                    line_avail_w,
                    cur_x,
                    &text_align,
                );
                row_indices.clear();
                cur_y += row_h.max(18.0);
                cur_x = if cur_y < float_left_bottom {
                    left_cur_x
                } else {
                    start_x
                };
                row_h = 0.0;
                idx += 1;
                continue;
            }

            let is_collapsible_ws = |b: &LayoutBox| -> bool {
                matches!(b.box_type, BoxType::InlineNode(_))
                    && b.get_styled_node().is_some_and(|s| {
                        matches!(s.node.node_type, NodeType::Text(ref t) if t.trim().is_empty())
                            && !matches!(
                                s.value("white-space"),
                                Some(Value::Keyword(ref k))
                                    if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "break-spaces")
                            )
                    })
            };
            if is_collapsible_ws(&self.children[idx]) {
                let next_is_block_or_end = self.children[idx + 1..]
                    .iter()
                    .find(|c| {
                        !c.get_styled_node().is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
                            && !is_collapsible_ws(c)
                    })
                    .is_none_or(|c| !matches!(c.box_type, BoxType::InlineNode(_)));
                if row_indices.is_empty() || next_is_block_or_end {
                    self.children[idx].dimensions.content.x = cur_x;
                    self.children[idx].dimensions.content.y = cur_y;
                    self.children[idx].dimensions.content.width = 0.0;
                    self.children[idx].dimensions.content.height = 0.0;
                    idx += 1;
                    continue;
                }
            }

            let is_inline_flow = matches!(self.children[idx].box_type, BoxType::InlineNode(_));

            if is_inline_flow {
                let mut child_cb = self.dimensions;
                child_cb.content.x = cur_x;
                child_cb.content.y = cur_y;
                child_cb.content.width = line_avail_w;
                self.children[idx].layout_with_viewport(child_cb, viewport);
                let is_center_parent = self
                    .get_styled_node()
                    .and_then(|s| s.node.tag_name())
                    .is_some_and(|t| t.eq_ignore_ascii_case("center"));
                if is_center_parent {
                    let mb = self.children[idx].dimensions.margin_box();
                    if mb.width < child_cb.content.width {
                        self.children[idx]
                            .translate_x((child_cb.content.width - mb.width) * 0.5);
                    }
                }

                let mb = self.children[idx].dimensions.margin_box();
                let mut fragmented = false;
                if cur_x + mb.width > line_right && cur_x > line_left {
                    let rem_w = (line_right - cur_x).max(0.0);
                    if rem_w >= 24.0 {
                        // Try splitting an inline Text box or single-Text inline element (<a>, <span>, <code>)
                        // across the remaining space on the current line and a continuation box on the next line.
                        let split_info = {
                            let b = &self.children[idx];
                            let text_st = if b.get_styled_node().is_some_and(|s| s.node.is_text()) {
                                b.get_styled_node().map(|s| (true, s, b.fragment_text.as_deref()))
                            } else if b.get_styled_node().is_some_and(|s| s.display() == Display::Inline)
                                && b.children.len() == 1
                                && b.children[0].get_styled_node().is_some_and(|s| s.node.is_text())
                            {
                                b.children[0].get_styled_node().map(|s| (false, s, b.children[0].fragment_text.as_deref()))
                            } else {
                                None
                            };
                            text_st.and_then(|(is_direct, st, frag_opt)| {
                                let nowrap = matches!(st.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"));
                                if nowrap { return None; }
                                let raw = match st.text_str() {
                                    Some(t) => frag_opt.unwrap_or(t),
                                    None => return None,
                                };
                                let norm = crate::font::collapse_html_whitespace(raw);
                                let font_size = st.value("font-size")
                                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                                    .unwrap_or(16.0);
                                let bold = st.value("font-weight").is_some_and(|v| match v {
                                    Value::Keyword(k) => matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder"),
                                    Value::Number(n) => *n >= 600.0,
                                    _ => false,
                                });
                                let fam = crate::font::classify_font_family(st.value("font-family"));
                                let lines = crate::font::wrap_text_family(&norm, font_size, rem_w, bold, fam);
                                if lines.len() >= 2 {
                                    let head = lines[0].clone();
                                    let head_w = crate::font::measure_text_family(&head, font_size, bold, fam).0;
                                    if !head.trim().is_empty() && head_w <= rem_w + 1.0 {
                                        let tail = lines[1..].join(" ");
                                        if !tail.trim().is_empty() {
                                            return Some((is_direct, head, tail));
                                        }
                                    }
                                }
                                None
                            })
                        };
                        if let Some((is_direct, head, tail)) = split_info {
                            let mut rest_box = self.children[idx].clone();
                            if is_direct {
                                self.children[idx].fragment_text = Some(head);
                                rest_box.fragment_text = Some(tail);
                            } else {
                                self.children[idx].children[0].fragment_text = Some(head);
                                rest_box.children[0].fragment_text = Some(tail);
                            }
                            let mut fit_cb = self.dimensions;
                            fit_cb.content.x = cur_x;
                            fit_cb.content.y = cur_y;
                            fit_cb.content.width = rem_w;
                            self.children[idx].layout_with_viewport(fit_cb, viewport);
                            self.children.insert(idx + 1, rest_box);
                            fragmented = true;
                        }
                    }
                }
                let mb = self.children[idx].dimensions.margin_box();

                if !fragmented && cur_x + mb.width > line_right && cur_x > line_left {
                    Self::align_inline_row(
                        &mut self.children,
                        &row_indices,
                        line_left,
                        line_avail_w,
                        cur_x,
                        &text_align,
                    );
                    row_indices.clear();
                    cur_y += row_h;
                    let next_left = if cur_y < float_left_bottom {
                        left_cur_x
                    } else {
                        start_x
                    };
                    let next_right = if cur_y < float_right_bottom {
                        right_cur_x.max(next_left + 1.0)
                    } else {
                        start_x + avail_w
                    };
                    cur_x = next_left;
                    let mut child_cb = self.dimensions;
                    child_cb.content.x = cur_x;
                    child_cb.content.y = cur_y;
                    child_cb.content.width = (next_right - next_left).max(0.0);
                    self.children[idx].layout_with_viewport(child_cb, viewport);
                    row_h = self.children[idx].dimensions.margin_box().height;
                let is_center_parent = self
                    .get_styled_node()
                    .and_then(|s| s.node.tag_name())
                    .is_some_and(|t| t.eq_ignore_ascii_case("center"));
                if is_center_parent {
                    let mb = self.children[idx].dimensions.margin_box();
                    if mb.width < child_cb.content.width {
                        self.children[idx]
                            .translate_x((child_cb.content.width - mb.width) * 0.5);
                    }
                }
                } else {
                    row_h = row_h.max(mb.height);
                }
                row_indices.push(idx);
                let mut advanced_multiline = false;
                if let Some(st) = self.children[idx].get_styled_node() {
                    if let Some(text) = st.text_str() {
                        let frag_text = self.children[idx].fragment_text.as_deref().unwrap_or(text);
                        let nowrap = matches!(st.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"));
                        if !nowrap && !frag_text.trim().is_empty() {
                            let font_size = st
                                .value("font-size")
                                .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                                .unwrap_or(16.0);
                            let bold = st.value("font-weight").is_some_and(|v| match v {
                                Value::Keyword(k) => matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder"),
                                Value::Number(n) => *n >= 600.0,
                                _ => false,
                            });
                            let preserve_nl = matches!(
                                st.value("white-space"),
                                Some(Value::Keyword(k)) if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "pre-line" | "break-spaces")
                            );
                            let collapsed_buf;
                            let norm_text: &str = if preserve_nl {
                                frag_text
                            } else {
                                collapsed_buf = crate::font::collapse_html_whitespace(frag_text);
                                &collapsed_buf
                            };
                            let avail_tw = self.children[idx].dimensions.content.width.max(1.0);
                            let fam = crate::font::classify_font_family(st.value("font-family"));
                            let single = crate::font::measure_text_family(norm_text, font_size, bold, fam);
                            if single.0 > avail_tw {
                                let lines = crate::font::wrap_text_family(norm_text, font_size, avail_tw, bold, fam);
                                if lines.len() > 1 {
                                    let lh = st.explicit_line_height(font_size)
                                        .unwrap_or_else(|| crate::font::font_cell_size(font_size).1);
                                    let last_w = lines.last()
                                        .map(|l| crate::font::measure_text_family(l, font_size, bold, fam).0)
                                        .unwrap_or(0.0);
                                    cur_y += (lines.len() - 1) as f32 * lh;
                                    cur_x = self.children[idx].dimensions.content.x + last_w;
                                    row_h = lh;
                                    row_indices.clear();
                                    advanced_multiline = true;
                                }
                            }
                        }
                    }
                }
                if !advanced_multiline {
                    cur_x += self.children[idx].dimensions.margin_box().width;
                }
                prev_block_margin_bottom = None;
            } else {
                if !row_indices.is_empty() || row_h > 0.0 {
                    Self::align_inline_row(
                        &mut self.children,
                        &row_indices,
                        line_left,
                        line_avail_w,
                        cur_x,
                        &text_align,
                    );
                    row_indices.clear();
                    cur_y += row_h;
                    right_cur_x = if cur_y < float_right_bottom {
                        right_cur_x
                    } else {
                        start_x + avail_w
                    };
                    row_h = 0.0;
                    cur_x = if cur_y < float_left_bottom {
                        left_cur_x
                    } else {
                        start_x
                    };
                    prev_block_margin_bottom = None;
                }
                let mut eff_left = if cur_y < float_left_bottom {
                    left_cur_x
                } else {
                    start_x
                };
                let mut eff_right = if cur_y < float_right_bottom {
                    right_cur_x
                } else {
                    start_x + avail_w
                };
                // If floats leave too little horizontal room (< 24px), clear below the float
                // instead of crushing the block to 1px wide.
                if eff_right - eff_left < 24.0
                    && (cur_y < float_left_bottom || cur_y < float_right_bottom)
                {
                    cur_y = cur_y.max(float_left_bottom).max(float_right_bottom);
                    eff_left = start_x;
                    eff_right = start_x + avail_w;
                }
                let mut child_cb = self.dimensions;
                child_cb.content.x = eff_left;
                child_cb.content.y = cur_y;
                child_cb.content.width = (eff_right - eff_left).max(0.0);
                self.children[idx].layout_with_viewport(child_cb, viewport);
                let is_center_parent = self
                    .get_styled_node()
                    .and_then(|s| s.node.tag_name())
                    .is_some_and(|t| t.eq_ignore_ascii_case("center"));
                if is_center_parent {
                    let mb = self.children[idx].dimensions.margin_box();
                    if mb.width < child_cb.content.width {
                        self.children[idx]
                            .translate_x((child_cb.content.width - mb.width) * 0.5);
                    }
                }

                let m_top = self.children[idx].dimensions.margin.top;
                if let Some(prev_mb) = prev_block_margin_bottom {
                    let collapsed = Self::collapse_vertical_margins(prev_mb, m_top);
                    let overlap = (prev_mb + m_top) - collapsed;
                    if overlap.abs() > 0.01 {
                        self.children[idx].translate_y(-overlap);
                        cur_y -= overlap;
                    }
                }
                cur_y += self.children[idx].dimensions.margin_box().height;
                prev_block_margin_bottom = Some(self.children[idx].dimensions.margin.bottom);
            }
            idx += 1;
        }

        if !row_indices.is_empty() || row_h > 0.0 {
            let line_left = if cur_y < float_left_bottom {
                left_cur_x
            } else {
                start_x
            };
            let line_right = if cur_y < float_right_bottom {
                right_cur_x.max(line_left + 1.0)
            } else {
                start_x + avail_w
            };
            Self::align_inline_row(
                &mut self.children,
                &row_indices,
                line_left,
                (line_right - line_left).max(0.0),
                cur_x,
                &text_align,
            );
            cur_y += row_h;
        }

        let end_y = cur_y.max(float_left_bottom).max(float_right_bottom);
        self.dimensions.content.height = (end_y - self.dimensions.content.y).max(0.0);
        abs_children
    }

    pub(crate) fn calculate_block_height_with_viewport(&mut self, viewport: (f32, f32)) {
        if let Some(style) = self.get_styled_node() {
            let has_explicit_h = style.value("height").is_some_and(|v| {
                !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto"))
                    && !matches!(v, Value::Length(_, Unit::Percent))
            });
            let is_border_box = matches!(
                style.value("box-sizing"),
                Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box")
            );
            let v_pad_border = self.dimensions.padding.top
                + self.dimensions.padding.bottom
                + self.dimensions.border.top
                + self.dimensions.border.bottom;
            if has_explicit_h {
                if let Some(h_val) = style.value("height") {
                    let h = h_val.to_px_with_context(16.0, viewport.0, viewport.1, 0.0);
                    if h > 0.0 {
                        self.dimensions.content.height = if is_border_box {
                            (h - v_pad_border).max(0.0)
                        } else {
                            h
                        };
                    }
                }
            } else if let Some(ar) = parse_aspect_ratio(style).or(style.pseudo_aspect_ratio) {
                if ar > 0.0 && self.dimensions.content.width > 0.0 {
                    let ar_h = self.dimensions.content.width / ar;
                    if self.dimensions.content.height < ar_h {
                        self.dimensions.content.height = ar_h;
                    }
                }
            } else if !has_explicit_h && self.dimensions.content.height == 0.0 {
                if let Some(tag) = style.node.tag_name() {
                    if matches!(tag, "img" | "svg" | "canvas" | "video") {
                        let attr_h = style
                            .node
                            .element_data()
                            .and_then(|e| e.get_attr("height"))
                            .and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
                        if let Some(h) = attr_h {
                            self.dimensions.content.height = h.max(0.0);
                        } else if tag == "svg" {
                            let vb_h = style
                                .node
                                .element_data()
                                .and_then(|e| e.get_attr("viewbox").or_else(|| e.get_attr("viewBox")))
                                .and_then(|vb| {
                                    let nums: Vec<f32> = vb
                                        .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                        .filter(|p| !p.is_empty())
                                        .filter_map(|p| p.parse::<f32>().ok())
                                        .collect();
                                    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                                        if self.dimensions.content.width > 0.0 {
                                            Some(self.dimensions.content.width * nums[3] / nums[2])
                                        } else {
                                            Some(nums[3])
                                        }
                                    } else {
                                        None
                                    }
                                });
                            self.dimensions.content.height = vb_h.unwrap_or(150.0);
                        }
                    } else {
                        match tag {
                            "h1" => self.dimensions.content.height = 42.0,
                            "h2" => self.dimensions.content.height = 32.0,
                            "h3" => self.dimensions.content.height = 26.0,
                            "p" | "a" | "span" | "li" => self.dimensions.content.height = 22.0,
                            "button" => self.dimensions.content.height = 36.0,
                            _ => {}
                        }
                    }
                } else if style.node.is_text() {
                    self.dimensions.content.height = 20.0;
                }
            }
            if !has_explicit_h {
                let clamp_n = style
                    .value("-webkit-line-clamp")
                    .or_else(|| style.value("line-clamp"))
                    .and_then(|v| match v {
                        Value::Number(n) if *n >= 1.0 => Some(*n),
                        Value::Keyword(k) => k.trim().parse::<f32>().ok().filter(|n| *n >= 1.0),
                        _ => None,
                    });
                if let Some(n) = clamp_n {
                    let fs = style
                        .value("font-size")
                        .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                        .unwrap_or(16.0);
                    let default_lh = crate::font::font_cell_size(fs).1;
                    let lh = style.explicit_line_height(fs).unwrap_or(default_lh);
                    let max_clamp_h = n * lh;
                    if self.dimensions.content.height > max_clamp_h {
                        self.dimensions.content.height = max_clamp_h;
                    }
                }
            }
            if let Some(min_h) = style.value("min-height") {
                if !matches!(min_h, Value::Length(_, Unit::Percent)) {
                    let raw_mh = min_h.to_px_with_context(16.0, viewport.0, viewport.1, 0.0);
                    let mh = if is_border_box {
                        (raw_mh - v_pad_border).max(0.0)
                    } else {
                        raw_mh
                    };
                    if self.dimensions.content.height < mh {
                        self.dimensions.content.height = mh;
                    }
                }
            }
            if let Some(max_h) = style.value("max-height") {
                if !matches!(max_h, Value::Length(_, Unit::Percent)) {
                    let raw_mh = max_h.to_px_with_context(16.0, viewport.0, viewport.1, 0.0);
                    let mh = if is_border_box {
                        (raw_mh - v_pad_border).max(0.0)
                    } else {
                        raw_mh
                    };
                    if mh > 0.0 && self.dimensions.content.height > mh {
                        self.dimensions.content.height = mh;
                    }
                }
            }
        }
    }

    /// Performs hit testing to locate which styled element exists under screen coordinate `(x, y)`.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&'a StyledNode<'a>> {
        if !self.dimensions.border_box().contains(x, y) {
            return None;
        }

        for child in self.children.iter().rev() {
            if let Some(found) = child.hit_test(x, y) {
                return Some(found);
            }
        }

        self.get_styled_node()
    }

    /// Estimates intrinsic shrink-to-fit width for `width: auto` flex/inline-block items.
    pub fn estimate_intrinsic_width(&self, max_w: f32) -> f32 {
        self.estimate_intrinsic_width_with_viewport(max_w, (max_w.max(1.0), 0.0))
    }

    fn estimate_intrinsic_width_with_viewport(&self, max_w: f32, viewport: (f32, f32)) -> f32 {
        let style = self.get_styled_node();
        let pad_border = style.map_or(0.0, |s| {
            let pl = s
                .value("padding-left")
                .or_else(|| s.value("padding"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let pr = s
                .value("padding-right")
                .or_else(|| s.value("padding"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let bl = s
                .value("border-left-width")
                .or_else(|| s.value("border-width"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let br = s
                .value("border-right-width")
                .or_else(|| s.value("border-width"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let ml = s
                .value("margin-left")
                .or_else(|| s.value("margin"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let mr = s
                .value("margin-right")
                .or_else(|| s.value("margin"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            pl + pr + bl + br + ml + mr
        });

        if let Some(s) = style {
            if let Some(w) = s.value("width") {
                let is_intrinsic_kw = matches!(
                    w,
                    Value::Keyword(k)
                        if matches!(
                            k.trim().to_ascii_lowercase().as_str(),
                            "auto" | "fit-content" | "max-content" | "min-content"
                        ) || k.trim().to_ascii_lowercase().starts_with("fit-content(")
                );
                if !is_intrinsic_kw {
                    return w.to_px_with_context(16.0, viewport.0, viewport.1, max_w) + pad_border;
                }
            }
            if let Some(text) = s.text_str() {
                let fs = s
                    .value("font-size")
                    .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                    .unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => {
                        matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder")
                    }
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                let fam = crate::font::classify_font_family(s.value("font-family"));
                return crate::font::measure_text_family(text, fs, bold, fam).0 + pad_border;
            }
            if let Some(tag) = s.node.tag_name() {
                if matches!(tag, "img" | "svg" | "input" | "select" | "textarea") {
                    let attr_w = s
                        .node
                        .element_data()
                        .and_then(|e| e.get_attr("width"))
                        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let def = match tag {
                        "svg" => 300.0,
                        "img" => {
                            let has_src = s.node.element_data().is_some_and(|e| {
                                e.get_attr("src").is_some_and(|v| !v.trim().is_empty())
                                    || e.get_attr("srcset").is_some_and(|v| !v.trim().is_empty())
                                    || e.get_attr("alt").is_some_and(|v| !v.trim().is_empty())
                            });
                            if has_src { 300.0 } else { 0.0 }
                        }
                        "input" => 168.0,
                        "select" => {
                            let fs = s
                                .value("font-size")
                                .map(|v| v.to_px_with_context(16.0, viewport.0, viewport.1, 16.0))
                                .unwrap_or(14.0);
                            let mut max_opt_w = 0.0f32;
                            for &cid in &s.node.children {
                                if let Some(opt) = s.arena.element_data(cid) {
                                    if opt.tag_name.eq_ignore_ascii_case("option") {
                                        let txt = s.arena.text_content(cid);
                                        let (tw, _) = crate::font::measure_text(txt.trim(), fs);
                                        max_opt_w = max_opt_w.max(tw);
                                    }
                                }
                            }
                            if max_opt_w > 0.0 {
                                (max_opt_w + 26.0).clamp(60.0, 220.0)
                            } else {
                                140.0
                            }
                        }
                        "textarea" => 280.0,
                        _ => 120.0,
                    };
                    return attr_w.unwrap_or(def) + pad_border;
                }
            }
        }

        if self.children.is_empty() {
            return pad_border;
        }

        let in_flow: Vec<&LayoutBox<'a>> = self
            .children
            .iter()
            .filter(|c| {
                !c.get_styled_node()
                    .is_some_and(|s| matches!(s.position(), Position::Absolute | Position::Fixed))
            })
            .collect();
        if in_flow.is_empty() {
            return pad_border;
        }

        let is_flex = matches!(self.box_type, BoxType::FlexNode(_));
        let is_col_flex = is_flex
            && style.is_some_and(|s| {
                matches!(s.value("flex-direction"), Some(Value::Keyword(k)) if k.starts_with("column"))
            });
        let all_inline = in_flow
            .iter()
            .all(|c| matches!(c.box_type, BoxType::InlineNode(_)));

        let inner_w = if (is_flex && !is_col_flex) || all_inline {
            let gap = if is_flex {
                style
                    .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
                    .map(|v| v.to_px())
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let sum: f32 = in_flow
                .iter()
                .map(|c| c.estimate_intrinsic_width_with_viewport(max_w, viewport))
                .sum();
            let gaps = if in_flow.len() > 1 {
                gap * (in_flow.len() - 1) as f32
            } else {
                0.0
            };
            sum + gaps
        } else {
            in_flow
                .iter()
                .map(|c| c.estimate_intrinsic_width_with_viewport(max_w, viewport))
                .fold(0.0f32, f32::max)
        };
        (inner_w + pad_border).min(max_w)
    }

    /// Lays out a box with shrink-to-fit semantics when its width is `auto`.
    pub fn layout_shrink_wrap(&mut self, containing_block: Dimensions) {
        let vw = containing_block.content.width.max(1.0);
        let vh = if containing_block.content.height > 0.0 {
            containing_block.content.height
        } else {
            720.0
        };
        self.layout_shrink_wrap_with_viewport(containing_block, (vw, vh));
    }

    fn layout_shrink_wrap_with_viewport(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
    ) {
        self.layout_with_viewport(containing_block, viewport);
        let style = self.get_styled_node();
        let has_explicit_w = style
            .and_then(|s| s.value("width"))
            .is_some_and(|v| !matches!(v, Value::Keyword(k) if k == "auto"));
        if !has_explicit_w
            && matches!(
                self.box_type,
                BoxType::BlockNode(_) | BoxType::FlexNode(_) | BoxType::GridNode(_)
            )
        {
            let max_child_right = self
                .children
                .iter()
                .map(|c| {
                    c.dimensions.margin_box().x + c.dimensions.margin_box().width
                        - self.dimensions.content.x
                })
                .fold(0.0f32, f32::max);
            if max_child_right > 0.0 && max_child_right < self.dimensions.content.width {
                self.dimensions.content.width = max_child_right;
            }
        }
    }
}

struct GridNamedArea {
    name: String,
    row_start: usize,
    row_end: usize,
    col_start: usize,
    col_end: usize,
}

fn parse_grid_areas(spec: &str) -> Vec<GridNamedArea> {
    let mut areas: Vec<GridNamedArea> = Vec::new();
    let mut row_idx = 0usize;
    let mut rest = spec;
    while let Some(q1) = rest.find('"').or_else(|| rest.find('\'')) {
        let quote = rest.as_bytes()[q1] as char;
        let after = &rest[q1 + 1..];
        let Some(q2) = after.find(quote) else {
            break;
        };
        let row_str = &after[..q2];
        for (col_idx, cell) in row_str.split_whitespace().enumerate() {
            if cell == "." || cell.is_empty() {
                continue;
            }
            if let Some(existing) = areas.iter_mut().find(|a| a.name == cell) {
                existing.row_start = existing.row_start.min(row_idx);
                existing.row_end = existing.row_end.max(row_idx + 1);
                existing.col_start = existing.col_start.min(col_idx);
                existing.col_end = existing.col_end.max(col_idx + 1);
            } else {
                areas.push(GridNamedArea {
                    name: cell.to_owned(),
                    row_start: row_idx,
                    row_end: row_idx + 1,
                    col_start: col_idx,
                    col_end: col_idx + 1,
                });
            }
        }
        row_idx += 1;
        rest = &after[q2 + 1..];
    }
    areas
}

fn parse_grid_line_token(raw: &str, max_lines: usize) -> (Option<usize>, Option<usize>) {
    let t = raw.trim().to_ascii_lowercase();
    if let Some(sp) = t.strip_prefix("span") {
        let n = sp.trim().parse::<usize>().unwrap_or(1).max(1);
        return (None, Some(n));
    }
    if let Ok(n) = t.parse::<i32>() {
        if n > 0 {
            return (Some((n as usize).saturating_sub(1)), None);
        } else if n < 0 {
            let from_end = (-n) as usize;
            let idx = (max_lines + 1).saturating_sub(from_end);
            return (Some(idx), None);
        }
    }
    (None, None)
}

fn parse_grid_line_range(
    shorthand: Option<&Value>,
    start_v: Option<&Value>,
    end_v: Option<&Value>,
    max_tracks: usize,
) -> (Option<usize>, Option<usize>, usize) {
    let mut start: Option<usize> = None;
    let mut end: Option<usize> = None;
    let mut span = 1usize;

    if let Some(Value::Keyword(k)) = shorthand {
        let parts: Vec<&str> = k.split('/').collect();
        if let Some(p0) = parts.first() {
            let (l, s) = parse_grid_line_token(p0, max_tracks);
            start = l;
            if let Some(sp) = s {
                span = sp;
            }
        }
        if let Some(p1) = parts.get(1) {
            let (l, s) = parse_grid_line_token(p1, max_tracks);
            end = l;
            if let Some(sp) = s {
                span = sp;
            }
        }
    }
    if let Some(Value::Keyword(k)) = start_v {
        let (l, s) = parse_grid_line_token(k, max_tracks);
        if l.is_some() {
            start = l;
        }
        if let Some(sp) = s {
            span = sp;
        }
    }
    if let Some(Value::Keyword(k)) = end_v {
        let (l, s) = parse_grid_line_token(k, max_tracks);
        if l.is_some() {
            end = l;
        }
        if let Some(sp) = s {
            span = sp;
        }
    }
    (start, end, span.max(1))
}

#[cfg_attr(feature = "std", allow(dead_code))]
fn parse_grid_col_span(style: Option<&StyledNode>, num_cols: usize) -> usize {
    let Some(s) = style else {
        return 1;
    };
    let val = s
        .value("grid-column")
        .or_else(|| s.value("grid-column-end"))
        .and_then(|v| match v {
            Value::Keyword(k) => Some(k.as_str()),
            _ => None,
        });
    let Some(raw) = val else {
        return 1;
    };
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("-1") {
        return num_cols;
    }
    if let Some(sp) = lower.find("span") {
        if let Ok(n) = lower[sp + 4..]
            .split_whitespace()
            .next()
            .unwrap_or("1")
            .parse::<usize>()
        {
            return n.clamp(1, num_cols);
        }
    }
    1
}

#[cfg_attr(feature = "std", allow(dead_code))]
fn split_top_level_ws(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut pdepth = 0usize;
    let mut bdepth = 0usize;
    for ch in input.chars() {
        match ch {
            '(' => {
                pdepth += 1;
                cur.push(ch);
            }
            ')' => {
                pdepth = pdepth.saturating_sub(1);
                cur.push(ch);
            }
            '[' => {
                bdepth += 1;
                cur.push(ch);
            }
            ']' => {
                bdepth = bdepth.saturating_sub(1);
                cur.push(ch);
            }
            c if c.is_ascii_whitespace() && pdepth == 0 && bdepth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn resolve_grid_tracks(spec: &str, total_w: f32, gap: f32, viewport: (f32, f32)) -> Vec<f32> {
    let mut tokens: Vec<String> = Vec::new();
    let trimmed = spec.trim();

    for part in split_top_level_ws(trimmed) {
        // Skip named grid lines like `[sidebar-start]`
        if part.starts_with('[') && part.ends_with(']') {
            continue;
        }
        if let Some(inner) = part.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
            if let Some(comma) = inner.find(',') {
                let count_str = inner[..comma].trim();
                let track = inner[comma + 1..].trim();
                let count = if count_str == "auto-fit" || count_str == "auto-fill" {
                    let min_track = if let Some(mm) = track
                        .strip_prefix("minmax(")
                        .and_then(|s| s.strip_suffix(')'))
                    {
                        mm.split(',').next().map(|s| s.trim()).unwrap_or("200px")
                    } else {
                        track
                    };
                    let min_px = crate::css::CssParser::parse_value_from_str(min_track)
                        .to_px_with_context(16.0, viewport.0, viewport.1, total_w)
                        .max(80.0);
                    (((total_w + gap) / (min_px + gap)).max(1.0) as usize).clamp(1, 12)
                } else {
                    count_str.parse::<usize>().unwrap_or(1).min(24)
                };
                for _ in 0..count {
                    for sub in split_top_level_ws(track) {
                        if !(sub.starts_with('[') && sub.ends_with(']')) {
                            tokens.push(sub);
                        }
                    }
                }
                continue;
            }
        }
        tokens.push(part);
    }
    if tokens.is_empty() {
        return vec![total_w];
    }

    let total_gap = if tokens.len() > 1 {
        gap * (tokens.len() - 1) as f32
    } else {
        0.0
    };
    let avail = (total_w - total_gap).max(0.0);

    let mut fixed_sum = 0.0f32;
    let mut fr_sum = 0.0f32;
    let mut parsed: Vec<(f32, f32, bool)> = Vec::new(); // (value_or_fr, min_px, is_fr)

    for tok in &tokens {
        let (min_px, eff_tok) = if let Some(mm) = tok
            .strip_prefix("minmax(")
            .and_then(|s| s.strip_suffix(')'))
        {
            let mut parts = mm.split(',');
            let min_s = parts.next().map(|s| s.trim()).unwrap_or("0");
            let max_s = parts.next().map(|s| s.trim()).unwrap_or("1fr");
            let m = if min_s == "auto" || min_s == "min-content" || min_s == "max-content" {
                0.0
            } else {
                crate::css::CssParser::parse_value_from_str(min_s)
                    .to_px_with_context(16.0, viewport.0, viewport.1, avail)
                    .max(0.0)
            };
            (m, max_s)
        } else {
            (0.0, tok.as_str())
        };
        if let Some(fr) = eff_tok.strip_suffix("fr") {
            let v = fr.trim().parse::<f32>().unwrap_or(1.0).max(0.01);
            fr_sum += v;
            parsed.push((v, min_px, true));
        } else if eff_tok == "auto" {
            fr_sum += 1.0;
            parsed.push((1.0, min_px, true));
        } else {
            let v = crate::css::CssParser::parse_value_from_str(eff_tok)
                .to_px_with_context(16.0, viewport.0, viewport.1, avail)
                .max(min_px);
            fixed_sum += v;
            parsed.push((v, min_px, false));
        }
    }

    let fr_avail = (avail - fixed_sum).max(0.0);
    parsed
        .into_iter()
        .map(|(v, min_px, is_fr)| {
            if is_fr {
                if fr_sum > 0.0 {
                    (fr_avail * (v / fr_sum)).max(min_px)
                } else {
                    min_px
                }
            } else {
                v
            }
        })
        .collect()
}

fn append_layout_children<'a>(
    child: &'a StyledNode<'a>,
    out: &mut Vec<LayoutBox<'a>>,
    skip_whitespace_text: bool,
) {
    if matches!(child.node.node_type, crate::dom::NodeType::Comment(_)) {
        return;
    }
    if skip_whitespace_text {
        if let crate::dom::NodeType::Text(ref t) = child.node.node_type {
            if t.trim().is_empty() {
                return;
            }
        }
    }
    match child.display() {
        Display::None => {}
        Display::Contents | Display::TableRowGroup => {
            for grand in &child.children {
                append_layout_children(grand, out, skip_whitespace_text);
            }
        }
        _ => out.push(build_layout_tree(child)),
    }
}

/// Immutable layout fragment node produced from constraint-space layout (`Phase 3.3`).
#[derive(Debug, Clone)]
pub struct FragmentNode {
    pub border_box: Rect,
    pub content_box: Rect,
    pub tag_name: Option<String>,
    pub children: Vec<FragmentNode>,
}

/// Converts a laid-out `LayoutBox` tree into an immutable `FragmentNode` tree.
pub fn build_fragment_tree(layout_box: &LayoutBox<'_>) -> FragmentNode {
    FragmentNode {
        border_box: layout_box.dimensions.border_box(),
        content_box: layout_box.dimensions.content,
        tag_name: layout_box
            .get_styled_node()
            .and_then(|s| s.node.tag_name().map(|t| t.to_owned())),
        children: layout_box
            .children
            .iter()
            .map(build_fragment_tree)
            .collect(),
    }
}

/// Builds the layout box tree from a styled node tree.
pub fn build_layout_tree<'a>(root: &'a StyledNode<'a>) -> LayoutBox<'a> {
    let box_type = match root.display() {
        Display::Block | Display::Contents | Display::TableRowGroup => BoxType::BlockNode(root),
        Display::Inline | Display::InlineBlock => BoxType::InlineNode(root),
        Display::Flex | Display::InlineFlex => BoxType::FlexNode(root),
        Display::Grid | Display::InlineGrid => BoxType::GridNode(root),
        Display::Table => BoxType::TableNode(root),
        Display::TableRow => BoxType::TableRowNode(root),
        Display::TableCell => BoxType::TableCellNode(root),
        Display::None => return LayoutBox::new(BoxType::AnonymousBlock),
    };

    let mut root_box = LayoutBox::new(box_type);
    if root
        .node
        .tag_name()
        .is_some_and(|t| t.eq_ignore_ascii_case("svg"))
    {
        return root_box;
    }
    let always_skip_ws = matches!(
        root.display(),
        Display::Flex
            | Display::InlineFlex
            | Display::Grid
            | Display::InlineGrid
            | Display::Table
            | Display::TableRow
    );
    let preserves_ws = matches!(
        root.value("white-space"),
        Some(Value::Keyword(k)) if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "break-spaces")
    );
    let is_inline_like = |s: &StyledNode<'_>| {
        matches!(s.display(), Display::Inline | Display::InlineBlock)
            && !matches!(&s.node.node_type, crate::dom::NodeType::Text(t) if t.trim().is_empty())
    };
    for (idx, child) in root.children.iter().enumerate() {
        let is_ws_text =
            matches!(&child.node.node_type, crate::dom::NodeType::Text(t) if t.trim().is_empty());
        let mut skip_child = false;
        if is_ws_text && !preserves_ws {
            if always_skip_ws {
                skip_child = true;
            } else if root.display() == Display::Block {
                let prev_inline = root.children[..idx]
                    .iter()
                    .rev()
                    .find(|c| {
                        c.display() != Display::None
                            && !matches!(&c.node.node_type, crate::dom::NodeType::Text(t) if t.trim().is_empty())
                    })
                    .is_some_and(is_inline_like);
                let next_inline = root.children[idx + 1..]
                    .iter()
                    .find(|c| {
                        c.display() != Display::None
                            && !matches!(&c.node.node_type, crate::dom::NodeType::Text(t) if t.trim().is_empty())
                    })
                    .is_some_and(is_inline_like);
                if !(prev_inline && next_inline) {
                    skip_child = true;
                }
            }
        }
        if !skip_child {
            append_layout_children(child, &mut root_box.children, always_skip_ws);
        }
    }
    root_box
}

fn parse_aspect_ratio(style: &StyledNode<'_>) -> Option<f32> {
    let val = style.value("aspect-ratio")?;
    match val {
        Value::Number(n) if *n > 0.0 => Some(*n),
        Value::Keyword(k) => {
            let mut s = k.trim().to_ascii_lowercase();
            if let Some(rest) = s.strip_prefix("auto ") {
                s = rest.trim().to_owned();
            }
            if s == "auto" {
                return None;
            }
            if let Some((w_s, h_s)) = s.split_once('/') {
                let w = w_s.trim().parse::<f32>().ok()?;
                let h = h_s.trim().parse::<f32>().ok()?;
                if w > 0.0 && h > 0.0 {
                    return Some(w / h);
                }
            } else if let Ok(r) = s.parse::<f32>() {
                if r > 0.0 {
                    return Some(r);
                }
            }
            None
        }
        _ => None,
    }
}
