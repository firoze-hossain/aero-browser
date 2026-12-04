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
    pub box_type: BoxType<'a>,
    pub children: Vec<LayoutBox<'a>>,
}

impl<'a> LayoutBox<'a> {
    pub fn new(box_type: BoxType<'a>) -> Self {
        LayoutBox {
            dimensions: Dimensions::default(),
            box_type,
            children: Vec::new(),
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
    pub fn translate_x(&mut self, dx: f32) {
        self.dimensions.content.x += dx;
        for child in &mut self.children {
            child.translate_x(dx);
        }
    }

    /// Recursively translates this box and all its children along the Y axis.
    pub fn translate_y(&mut self, dy: f32) {
        self.dimensions.content.y += dy;
        for child in &mut self.children {
            child.translate_y(dy);
        }
    }

    /// Recursively computes layout geometry based on the containing block dimensions.
    pub fn layout(&mut self, containing_block: Dimensions) {
        let vw = containing_block.content.width.max(1.0);
        let vh = containing_block.content.height.max(1.0);
        self.layout_with_viewport(containing_block, (vw, vh));
    }

    /// Runs layout with explicit `QuirksMode` (applying quirks box-sizing on `table`/`input`).
    pub fn layout_with_quirks(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
        quirks: crate::dom::QuirksMode,
    ) {
        self.layout_with_viewport(containing_block, viewport);
        if quirks == crate::dom::QuirksMode::Quirks {
            self.apply_quirks_box_sizing();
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
        match self.box_type {
            BoxType::BlockNode(_) | BoxType::AnonymousBlock => {
                self.layout_block_with_viewport(containing_block, viewport)
            }
            BoxType::InlineNode(_) => self.layout_inline_with_viewport(containing_block, viewport),
            BoxType::FlexNode(_) => self.layout_flex_with_viewport(containing_block, viewport),
            BoxType::GridNode(_) => self.layout_grid_with_viewport(containing_block, viewport),
            BoxType::TableNode(_) => self.layout_table_with_viewport(containing_block, viewport),
            BoxType::TableRowNode(_) => self.layout_block_with_viewport(containing_block, viewport),
            BoxType::TableCellNode(_) => {
                self.layout_block_with_viewport(containing_block, viewport)
            }
        }
        self.apply_positioning(containing_block, viewport);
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
                let anchor_x = if is_fixed {
                    0.0
                } else {
                    containing_block.content.x
                };
                let anchor_y = if is_fixed {
                    0.0
                } else {
                    containing_block.content.y
                };
                let anchor_w = if is_fixed {
                    viewport.0.max(1.0)
                } else {
                    containing_block.content.width
                };
                let anchor_h = if is_fixed {
                    viewport.1.max(1.0)
                } else if containing_block.content.height > 0.0 {
                    containing_block.content.height
                } else {
                    self.dimensions.content.height
                };

                // Stretch width/height when both opposite inset edges (`left`+`right` / `top`+`bottom`) are specified
                if style.value("width").is_none() {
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
                if style.value("height").is_none() {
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

        self.dimensions.margin = EdgeSizes {
            top: resolve_side("margin-top", "margin"),
            right: resolve_side("margin-right", "margin"),
            bottom: resolve_side("margin-bottom", "margin"),
            left: resolve_side("margin-left", "margin"),
        };
    }

    fn layout_block_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.calculate_block_width_with_viewport(containing_block, viewport);
        self.calculate_block_position(containing_block);
        self.layout_block_children_with_viewport(viewport);
        self.calculate_block_height();
    }

    fn layout_flex_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        #[cfg(feature = "std")]
        {
            crate::taffy_layout::layout_container_with_taffy(
                self,
                containing_block,
                viewport,
                false,
            );
        }
        #[cfg(not(feature = "std"))]
        {
            self.calculate_block_width_with_viewport(containing_block, viewport);
            self.calculate_block_position(containing_block);

            let style = self.get_styled_node();
            let direction = style
                .map(|s| s.lookup("flex-direction", "row"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_lowercase())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "row".to_owned());
            let is_row = direction == "row" || direction == "row-reverse";
            let is_reverse = direction == "row-reverse" || direction == "column-reverse";

            let justify = style
                .map(|s| s.lookup("justify-content", "flex-start"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_lowercase())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "flex-start".to_owned());
            let align_items = style
                .map(|s| s.lookup("align-items", "stretch"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_lowercase())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "stretch".to_owned());
            let flex_wrap = style
                .map(|s| s.lookup("flex-wrap", "nowrap"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.to_lowercase())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "nowrap".to_owned());

            let col_gap = style
                .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let row_gap = style
                .and_then(|s| s.value("row-gap").or_else(|| s.value("gap")))
                .map(|v| v.to_px())
                .unwrap_or(0.0);

            // Sort children indices by CSS `order`
            let mut order_indices: Vec<usize> = (0..self.children.len()).collect();
            order_indices.sort_by_key(|&i| {
                self.children[i]
                    .get_styled_node()
                    .and_then(|s| s.value("order"))
                    .map(|v| v.to_px() as i32)
                    .unwrap_or(0)
            });
            if is_reverse {
                order_indices.reverse();
            }

            let is_inline_flex = style.is_some_and(|s| s.display() == Display::InlineFlex);
            let has_explicit_w = style.and_then(|s| s.value("width")).is_some_and(|v| {
            !matches!(v, Value::Keyword(k) if matches!(k.trim().to_ascii_lowercase().as_str(), "auto" | "fit-content" | "max-content" | "min-content"))
        });

            // First pass: measure intrinsic sizes of flex items (critical: auto-width items shrink-wrap, not expand to 100%)
            let container_w = self.dimensions.content.width;
            let container_h = style
                .and_then(|s| s.value("height"))
                .map(|v| v.to_px())
                .unwrap_or(0.0);

            for &idx in &order_indices {
                let mut item_cb = self.dimensions;
                item_cb.content.x = self.dimensions.content.x;
                item_cb.content.y = self.dimensions.content.y;
                let item_style = self.children[idx].get_styled_node();
                let item_basis = item_style
                    .and_then(|s| s.value("flex-basis"))
                    .filter(|v| !matches!(v, Value::Keyword(k) if k == "auto"));
                let item_explicit_w = item_style.and_then(|s| s.value("width")).filter(|v| {
                !matches!(v, Value::Keyword(k) if matches!(k.trim().to_ascii_lowercase().as_str(), "auto" | "fit-content" | "max-content" | "min-content"))
            });
                if is_row {
                    if let Some(basis_v) = item_basis {
                        let bw =
                            basis_v.to_px_with_context(16.0, viewport.0, viewport.1, container_w);
                        item_cb.content.width = bw.max(0.0);
                        self.children[idx].layout_with_viewport(item_cb, viewport);
                    } else if item_explicit_w.is_some() {
                        item_cb.content.width = container_w;
                        self.children[idx].layout_with_viewport(item_cb, viewport);
                    } else {
                        // Shrink-to-fit intrinsic width for auto-width flex items
                        let est_w = self.children[idx]
                            .estimate_intrinsic_width_with_viewport(container_w, viewport)
                            .min(container_w);
                        item_cb.content.width = est_w.max(0.0);
                        self.children[idx].layout_shrink_wrap_with_viewport(item_cb, viewport);
                    }
                } else {
                    self.children[idx].layout_with_viewport(item_cb, viewport);
                }
            }

            if is_row {
                // Partition into flex lines if wrapping
                let mut lines: Vec<Vec<usize>> = Vec::new();
                let mut current_line: Vec<usize> = Vec::new();
                let mut line_w = 0.0f32;

                for &idx in &order_indices {
                    let item_w = self.children[idx].dimensions.margin_box().width;
                    let gap = if current_line.is_empty() {
                        0.0
                    } else {
                        col_gap
                    };
                    if flex_wrap == "wrap"
                        && !current_line.is_empty()
                        && line_w + gap + item_w > container_w
                    {
                        lines.push(current_line);
                        current_line = vec![idx];
                        line_w = item_w;
                    } else {
                        line_w += gap + item_w;
                        current_line.push(idx);
                    }
                }
                if !current_line.is_empty() {
                    lines.push(current_line);
                }

                if is_inline_flex && !has_explicit_w && lines.len() <= 1 {
                    let total_gap = if order_indices.len() > 1 {
                        col_gap * (order_indices.len() - 1) as f32
                    } else {
                        0.0
                    };
                    let used: f32 = order_indices
                        .iter()
                        .map(|&i| self.children[i].dimensions.margin_box().width)
                        .sum();
                    self.dimensions.content.width = (used + total_gap).min(container_w);
                }
                let effective_w = self.dimensions.content.width;

                let mut cur_y = self.dimensions.content.y;
                let min_h_px = style
                    .and_then(|s| s.value("min-height"))
                    .filter(|v| !matches!(v, Value::Length(_, Unit::Percent)))
                    .map(|v| v.to_px())
                    .unwrap_or(0.0);
                let box_pad_border_v = self.dimensions.padding.top
                    + self.dimensions.padding.bottom
                    + self.dimensions.border.top
                    + self.dimensions.border.bottom;
                let is_border_box = style.is_some_and(|s| {
                matches!(s.value("box-sizing"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box"))
            });
                let eff_container_h = if container_h > 0.0 {
                    if is_border_box {
                        (container_h - box_pad_border_v).max(0.0)
                    } else {
                        container_h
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
                let single_line = lines.len() == 1;
                for line in lines {
                    let n = line.len();
                    let total_gap = if n > 1 { col_gap * (n - 1) as f32 } else { 0.0 };
                    let used_w: f32 = line
                        .iter()
                        .map(|&i| self.children[i].dimensions.margin_box().width)
                        .sum();
                    let free_space = effective_w - used_w - total_gap;

                    // Flex-shrink when overflowing and nowrap
                    if free_space < -0.5 {
                        let overflow = -free_space;
                        let total_shrink_weight: f32 = line
                            .iter()
                            .map(|&i| {
                                let shrink = self.children[i]
                                    .get_styled_node()
                                    .and_then(|s| s.value("flex-shrink"))
                                    .map(|v| v.to_px().max(0.0))
                                    .unwrap_or(1.0);
                                let bw = self.children[i].dimensions.margin_box().width.max(1.0);
                                shrink * bw
                            })
                            .sum();
                        if total_shrink_weight > 0.0 {
                            for &idx in &line {
                                let shrink = self.children[idx]
                                    .get_styled_node()
                                    .and_then(|s| s.value("flex-shrink"))
                                    .map(|v| v.to_px().max(0.0))
                                    .unwrap_or(1.0);
                                let mb_w =
                                    self.children[idx].dimensions.margin_box().width.max(1.0);
                                let reduce = overflow * ((shrink * mb_w) / total_shrink_weight);
                                let target_mb_w = (mb_w - reduce).max(0.0);
                                let mut cb = self.dimensions;
                                cb.content.width = target_mb_w;
                                self.children[idx].layout_shrink_wrap_with_viewport(cb, viewport);
                            }
                        }
                    } else {
                        let total_grow: f32 = line
                            .iter()
                            .map(|&i| {
                                self.children[i]
                                    .get_styled_node()
                                    .and_then(|s| s.value("flex-grow"))
                                    .map(|v| v.to_px().max(0.0))
                                    .unwrap_or(0.0)
                            })
                            .sum();

                        if total_grow > 0.0 && free_space > 0.0 {
                            for &idx in &line {
                                let grow = self.children[idx]
                                    .get_styled_node()
                                    .and_then(|s| s.value("flex-grow"))
                                    .map(|v| v.to_px().max(0.0))
                                    .unwrap_or(0.0);
                                if grow > 0.0 {
                                    let extra = free_space * (grow / total_grow);
                                    let new_mb_w =
                                        self.children[idx].dimensions.margin_box().width + extra;
                                    let mut cb = self.dimensions;
                                    cb.content.width = new_mb_w;
                                    self.children[idx].layout_with_viewport(cb, viewport);
                                }
                            }
                        }
                    }

                    let final_used_w: f32 = line
                        .iter()
                        .map(|&i| self.children[i].dimensions.margin_box().width)
                        .sum();
                    let mut remaining = (effective_w - final_used_w - total_gap).max(0.0);

                    // Count auto margins (e.g. `margin-left: auto` in navbars)
                    let auto_margin_count: usize = line
                        .iter()
                        .map(|&i| {
                            let s = self.children[i].get_styled_node();
                            let ml = s
                                .and_then(|st| st.value("margin-left"))
                                .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                            let mr = s
                                .and_then(|st| st.value("margin-right"))
                                .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                            usize::from(ml) + usize::from(mr)
                        })
                        .sum();
                    let per_auto_margin = if auto_margin_count > 0 && remaining > 0.0 {
                        let per = remaining / auto_margin_count as f32;
                        remaining = 0.0;
                        per
                    } else {
                        0.0
                    };

                    let (mut cur_x, between_extra) = if auto_margin_count > 0 {
                        (self.dimensions.content.x, col_gap)
                    } else {
                        match justify.as_str() {
                            "flex-end" | "end" => (self.dimensions.content.x + remaining, col_gap),
                            "center" => (self.dimensions.content.x + remaining / 2.0, col_gap),
                            "space-between" if n > 1 => (
                                self.dimensions.content.x,
                                col_gap + remaining / (n - 1) as f32,
                            ),
                            "space-around" => {
                                let pad = remaining / (n as f32 * 2.0);
                                (self.dimensions.content.x + pad, col_gap + pad * 2.0)
                            }
                            "space-evenly" => {
                                let pad = remaining / (n as f32 + 1.0);
                                (self.dimensions.content.x + pad, col_gap + pad)
                            }
                            _ => (self.dimensions.content.x, col_gap),
                        }
                    };

                    let raw_line_h = line
                        .iter()
                        .map(|&i| self.children[i].dimensions.margin_box().height)
                        .fold(0.0f32, f32::max);
                    let line_h = if single_line && eff_container_h > raw_line_h {
                        eff_container_h
                    } else {
                        raw_line_h
                    };

                    for &idx in &line {
                        let s_opt = self.children[idx].get_styled_node();
                        let ml_auto = s_opt
                            .and_then(|st| st.value("margin-left"))
                            .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                        let mr_auto = s_opt
                            .and_then(|st| st.value("margin-right"))
                            .is_some_and(|v| matches!(v, Value::Keyword(k) if k == "auto"));
                        if ml_auto {
                            cur_x += per_auto_margin;
                        }
                        let mb = self.children[idx].dimensions.margin_box();
                        let target_x = cur_x
                            + self.children[idx].dimensions.margin.left
                            + self.children[idx].dimensions.border.left
                            + self.children[idx].dimensions.padding.left;
                        let item_align = s_opt
                            .and_then(|st| st.value("align-self"))
                            .and_then(|v| {
                                if let Value::Keyword(k) = v {
                                    Some(k.to_lowercase())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_else(|| align_items.clone());
                        let align_offset_y = match item_align.as_str() {
                            "center" => (line_h - mb.height) / 2.0,
                            "flex-end" | "end" => line_h - mb.height,
                            _ => 0.0,
                        };
                        if item_align == "stretch"
                            && s_opt.and_then(|st| st.value("height")).is_none()
                            && mb.height < line_h
                        {
                            let extra_h = line_h - mb.height;
                            self.children[idx].dimensions.content.height += extra_h;
                        }
                        let target_y = cur_y
                            + align_offset_y
                            + self.children[idx].dimensions.margin.top
                            + self.children[idx].dimensions.border.top
                            + self.children[idx].dimensions.padding.top;
                        let dx = target_x - self.children[idx].dimensions.content.x;
                        let dy = target_y - self.children[idx].dimensions.content.y;
                        self.children[idx].translate_x(dx);
                        self.children[idx].translate_y(dy);
                        cur_x += mb.width + between_extra;
                        if mr_auto {
                            cur_x += per_auto_margin;
                        }
                    }
                    cur_y += line_h + row_gap;
                }
                let computed_h = (cur_y
                    - self.dimensions.content.y
                    - if lines_nonempty(&order_indices) {
                        row_gap
                    } else {
                        0.0
                    })
                .max(0.0);
                self.dimensions.content.height = if container_h > 0.0 {
                    container_h
                } else {
                    computed_h
                };
            } else {
                // Column flex direction
                let min_h_px = style
                    .and_then(|s| s.value("min-height"))
                    .filter(|v| !matches!(v, Value::Length(_, Unit::Percent)))
                    .map(|v| v.to_px())
                    .unwrap_or(0.0);
                let box_pad_border_v = self.dimensions.padding.top
                    + self.dimensions.padding.bottom
                    + self.dimensions.border.top
                    + self.dimensions.border.bottom;
                let is_border_box = style.is_some_and(|s| {
                matches!(s.value("box-sizing"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("border-box"))
            });
                let eff_col_h = if container_h > 0.0 {
                    if is_border_box {
                        (container_h - box_pad_border_v).max(0.0)
                    } else {
                        container_h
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

                let items_h: f32 = order_indices
                    .iter()
                    .map(|&i| self.children[i].dimensions.margin_box().height)
                    .sum();
                let total_gaps = if order_indices.len() > 1 {
                    row_gap * (order_indices.len() - 1) as f32
                } else {
                    0.0
                };
                let free_y = (eff_col_h - items_h - total_gaps).max(0.0);
                let (mut cur_y, between_y) = match justify.as_str() {
                    "flex-end" | "end" => (self.dimensions.content.y + free_y, row_gap),
                    "center" => (self.dimensions.content.y + free_y / 2.0, row_gap),
                    "space-between" if order_indices.len() > 1 => (
                        self.dimensions.content.y,
                        row_gap + free_y / (order_indices.len() - 1) as f32,
                    ),
                    _ => (self.dimensions.content.y, row_gap),
                };
                for &idx in &order_indices {
                    let s_opt = self.children[idx].get_styled_node();
                    let item_align = s_opt
                        .and_then(|st| st.value("align-self"))
                        .and_then(|v| {
                            if let Value::Keyword(k) = v {
                                Some(k.to_lowercase())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| align_items.clone());
                    let item_has_explicit_w = s_opt.is_some_and(|st| {
                    st.value("width").is_some_and(|v| {
                        !matches!(v, Value::Keyword(k) if matches!(k.trim().to_ascii_lowercase().as_str(), "auto" | "fit-content" | "max-content" | "min-content"))
                    })
                });
                    if item_align == "stretch" && !item_has_explicit_w {
                        let h_edges = self.children[idx].dimensions.margin.left
                            + self.children[idx].dimensions.margin.right
                            + self.children[idx].dimensions.border.left
                            + self.children[idx].dimensions.border.right
                            + self.children[idx].dimensions.padding.left
                            + self.children[idx].dimensions.padding.right;
                        let stretched_w = (container_w - h_edges).max(0.0);
                        if stretched_w > self.children[idx].dimensions.content.width {
                            self.children[idx].dimensions.content.width = stretched_w;
                        }
                    }
                    let mb = self.children[idx].dimensions.margin_box();
                    let target_y = cur_y
                        + self.children[idx].dimensions.margin.top
                        + self.children[idx].dimensions.border.top
                        + self.children[idx].dimensions.padding.top;
                    let align_offset_x = match item_align.as_str() {
                        "center" => (container_w - mb.width).max(0.0) / 2.0,
                        "flex-end" | "end" => (container_w - mb.width).max(0.0),
                        _ => 0.0,
                    };
                    let target_x = self.dimensions.content.x
                        + align_offset_x
                        + self.children[idx].dimensions.margin.left
                        + self.children[idx].dimensions.border.left
                        + self.children[idx].dimensions.padding.left;
                    let dx = target_x - self.children[idx].dimensions.content.x;
                    let dy = target_y - self.children[idx].dimensions.content.y;
                    self.children[idx].translate_x(dx);
                    self.children[idx].translate_y(dy);
                    cur_y += mb.height + between_y;
                }
                let computed_h = (cur_y
                    - self.dimensions.content.y
                    - if !order_indices.is_empty() {
                        between_y
                    } else {
                        0.0
                    })
                .max(0.0);
                self.dimensions.content.height = if container_h > 0.0 {
                    container_h
                } else {
                    computed_h
                };
            }

            self.calculate_block_height();
        }
    }

    fn layout_grid_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        {
            self.calculate_block_width_with_viewport(containing_block, viewport);
            self.calculate_block_position(containing_block);

            let style = self.get_styled_node();
            let container_w = self.dimensions.content.width;
            let col_gap = style
                .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
                .map(|v| v.to_px())
                .unwrap_or(0.0);
            let row_gap = style
                .and_then(|s| s.value("row-gap").or_else(|| s.value("gap")))
                .map(|v| v.to_px())
                .unwrap_or(0.0);

            let cols_spec = style
                .and_then(|s| s.value("grid-template-columns"))
                .and_then(|v| {
                    if let Value::Keyword(k) = v {
                        Some(k.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "1fr".to_owned());
            let col_widths = resolve_grid_tracks(&cols_spec, container_w, col_gap, viewport);
            let num_cols = col_widths.len().max(1);

            let mut cur_y = self.dimensions.content.y;
            let mut cur_x = self.dimensions.content.x;
            let mut col = 0usize;
            let mut row_h = 0.0f32;
            for child in &mut self.children {
                let span = parse_grid_col_span(child.get_styled_node(), num_cols);
                if col > 0 && col + span > num_cols {
                    cur_y += row_h + row_gap;
                    cur_x = self.dimensions.content.x;
                    col = 0;
                    row_h = 0.0;
                }
                let end_col = (col + span).min(num_cols);
                let mut cell_w = 0.0f32;
                for &w in &col_widths[col..end_col] {
                    cell_w += w;
                }
                if end_col > col + 1 {
                    cell_w += col_gap * (end_col - col - 1) as f32;
                }
                let mut cell_cb = self.dimensions;
                cell_cb.content.x = cur_x;
                cell_cb.content.y = cur_y;
                cell_cb.content.width = cell_w;
                child.layout_with_viewport(cell_cb, viewport);
                row_h = row_h.max(child.dimensions.margin_box().height);
                cur_x += cell_w + col_gap;
                col = end_col;
                if col >= num_cols {
                    cur_y += row_h + row_gap;
                    cur_x = self.dimensions.content.x;
                    col = 0;
                    row_h = 0.0;
                }
            }
            if col > 0 {
                cur_y += row_h + row_gap;
            }
            self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(0.0);
            self.calculate_block_height();
        }
    }

    fn layout_table_with_viewport(&mut self, containing_block: Dimensions, viewport: (f32, f32)) {
        self.calculate_block_width_with_viewport(containing_block, viewport);
        self.calculate_block_position(containing_block);

        let mut max_cols = 1usize;
        for row in &self.children {
            max_cols = max_cols.max(row.children.len());
        }
        let mut explicit_col_w: Vec<Option<f32>> = vec![None; max_cols];
        for row in &self.children {
            for (cidx, cell) in row.children.iter().enumerate().take(max_cols) {
                if explicit_col_w[cidx].is_none() {
                    let s = cell.get_styled_node();
                    let css_w = s
                        .and_then(|st| st.value("width"))
                        .filter(
                            |v| !matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("auto")),
                        )
                        .map(|v| {
                            v.to_px_with_context(
                                16.0,
                                viewport.0,
                                viewport.1,
                                self.dimensions.content.width,
                            )
                        });
                    let attr_w = s
                        .and_then(|st| st.node.element_data())
                        .and_then(|e| e.get_attr("width"))
                        .and_then(|raw| raw.trim().trim_end_matches("px").parse::<f32>().ok());
                    if let Some(w) = css_w.or(attr_w) {
                        if w > 0.0 {
                            explicit_col_w[cidx] = Some(w);
                        }
                    }
                }
            }
        }
        let fixed_sum: f32 = explicit_col_w.iter().flatten().sum();
        let auto_count = explicit_col_w.iter().filter(|w| w.is_none()).count();
        let auto_w = if auto_count > 0 {
            ((self.dimensions.content.width - fixed_sum) / auto_count as f32).max(20.0)
        } else {
            20.0
        };
        let col_widths: Vec<f32> = explicit_col_w
            .into_iter()
            .map(|o| o.unwrap_or(auto_w))
            .collect();

        let mut cur_y = self.dimensions.content.y;
        for row in &mut self.children {
            let mut cur_x = self.dimensions.content.x;
            let mut row_h = 0.0f32;
            for (cidx, cell) in row.children.iter_mut().enumerate() {
                let cw = col_widths.get(cidx).copied().unwrap_or(auto_w);
                let mut cell_cb = self.dimensions;
                cell_cb.content.x = cur_x;
                cell_cb.content.y = cur_y;
                cell_cb.content.width = cw;
                cell.layout_with_viewport(cell_cb, viewport);
                row_h = row_h.max(cell.dimensions.margin_box().height);
                cur_x += cw;
            }
            for cell in &mut row.children {
                let non_c_h = cell.dimensions.margin.top
                    + cell.dimensions.margin.bottom
                    + cell.dimensions.border.top
                    + cell.dimensions.border.bottom
                    + cell.dimensions.padding.top
                    + cell.dimensions.padding.bottom;
                let target_c_h = (row_h - non_c_h).max(0.0);
                if cell.dimensions.content.height < target_c_h {
                    cell.dimensions.content.height = target_c_h;
                }
            }
            row.dimensions.content.x = self.dimensions.content.x;
            row.dimensions.content.y = cur_y;
            row.dimensions.content.width = self.dimensions.content.width;
            row.dimensions.content.height = row_h;
            cur_y += row_h;
        }
        self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(0.0);
        self.calculate_block_height();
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
            if let NodeType::Text(ref text) = s.node.node_type {
                let font_size = s.value("font-size").map(|v| v.to_px()).unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => {
                        matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder")
                    }
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                let nowrap = matches!(s.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"));
                if text.trim().is_empty() && text != " " {
                    self.dimensions.content.width = 0.0;
                    self.dimensions.content.height = 0.0;
                    return;
                }
                let avail_w = containing_block.content.width.max(40.0);
                let single = crate::font::measure_text_styled(text, font_size, bold);
                let (tw, th) = if !nowrap && single.0 > avail_w {
                    crate::font::measure_text_wrapped_styled(text, font_size, avail_w, bold)
                } else {
                    single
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
                    let css_h = s.value("height").map(|v| v.to_px());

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
                                (240.0, 16.0)
                            }
                        }
                        "select" => (180.0, 16.0),
                        "textarea" => (280.0, 80.0),
                        "svg" => (24.0, 24.0),
                        _ => (300.0, 150.0),
                    };
                    self.dimensions.content.width =
                        css_w.filter(|&w| w > 0.0).or(attr_w).unwrap_or(def_w);
                    self.dimensions.content.height =
                        css_h.filter(|&h| h > 0.0).or(attr_h).unwrap_or(def_h);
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
                let eh = (h.to_px()
                    - if is_border_box {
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
                }
            }
        }
        if explicit_width > 0.0 {
            self.dimensions.content.width = explicit_width;
        }

        let avail_child_w = if explicit_width > 0.0 {
            explicit_width
        } else {
            (containing_block.content.width
                - self.dimensions.margin.left
                - self.dimensions.margin.right
                - self.dimensions.border.left
                - self.dimensions.border.right
                - self.dimensions.padding.left
                - self.dimensions.padding.right)
                .max(40.0)
        };

        let has_block_children = self.children.iter().any(|c| {
            matches!(
                c.box_type,
                BoxType::BlockNode(_) | BoxType::FlexNode(_) | BoxType::GridNode(_)
            )
        });
        if has_block_children {
            let mut cur_y = self.dimensions.content.y;
            let mut max_w = explicit_width;
            for child in &mut self.children {
                let mut child_cb = self.dimensions;
                child_cb.content.x = self.dimensions.content.x;
                child_cb.content.y = cur_y;
                child_cb.content.width = avail_child_w;
                child.layout_with_viewport(child_cb, viewport);

                let mb = child.dimensions.margin_box();
                cur_y += mb.height;
                max_w = max_w.max(mb.width);
            }
            self.dimensions.content.width = max_w.max(self.dimensions.content.width);
            self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(30.0);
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
        if self.dimensions.content.height == 0.0 {
            self.dimensions.content.height =
                (cur_y + max_row_h - self.dimensions.content.y).max(16.0);
        }
    }

    pub(crate) fn calculate_block_width_with_viewport(
        &mut self,
        containing_block: Dimensions,
        viewport: (f32, f32),
    ) {
        let style = self.get_styled_node();

        let auto = Value::Keyword("auto".to_owned());
        let zero = Value::Length(0.0, Unit::Px);

        let width = style.and_then(|s| s.value("width")).unwrap_or(&auto);

        let mut margin_left = style
            .and_then(|s| s.value("margin-left"))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px();

        let mut margin_right = style
            .and_then(|s| s.value("margin-right"))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px();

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
            .to_px();

        let padding_right = style
            .and_then(|s| s.value("padding-right"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px();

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
                    16.0,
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
                ) =>
            {
                let max_avail = (containing_block.content.width - total_non_content).max(0.0);
                self.estimate_intrinsic_width_with_viewport(max_avail, viewport)
                    .min(max_avail)
            }
            _ => (containing_block.content.width - total_non_content).max(0.0),
        };

        if let Some(min_val) = style.and_then(|s| s.value("min-width")) {
            let min_w = min_val.to_px_with_context(
                16.0,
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
                16.0,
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

    pub(crate) fn calculate_block_position(&mut self, containing_block: Dimensions) {
        let style = self.get_styled_node();
        let zero = Value::Length(0.0, Unit::Px);

        let margin_top = style
            .and_then(|s| s.value("margin-top"))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px();
        let margin_bottom = style
            .and_then(|s| s.value("margin-bottom"))
            .or_else(|| style.and_then(|s| s.value("margin")))
            .unwrap_or(&zero)
            .to_px();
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
            .to_px();
        let padding_bottom = style
            .and_then(|s| s.value("padding-bottom"))
            .or_else(|| style.and_then(|s| s.value("padding")))
            .unwrap_or(&zero)
            .to_px();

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
                _ => (max_h - ch).max(0.0), // baseline approximation for mixed inline heights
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

    fn layout_block_children_with_viewport(&mut self, viewport: (f32, f32)) {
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

        for idx in 0..self.children.len() {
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
                let child_cb = self.dimensions;
                self.children[idx].layout_with_viewport(child_cb, viewport);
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
                } else {
                    self.children[idx].layout_shrink_wrap_with_viewport(child_cb, viewport);
                }
                let mb = self.children[idx].dimensions.margin_box();
                left_cur_x += mb.width;
                if cur_x < left_cur_x {
                    cur_x = left_cur_x;
                }
                float_left_bottom = float_left_bottom.max(cur_y + mb.height);
                continue;
            }

            if is_float_right {
                let mut child_cb = self.dimensions;
                child_cb.content.x = start_x;
                child_cb.content.y = cur_y;
                if has_explicit_w {
                    self.children[idx].layout_with_viewport(child_cb, viewport);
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
                continue;
            }

            let line_left = if cur_y < float_left_bottom {
                left_cur_x
            } else {
                start_x
            };
            let line_right = if cur_y < float_right_bottom {
                right_cur_x.max(line_left + 40.0)
            } else {
                start_x + avail_w
            };
            let line_avail_w = (line_right - line_left).max(40.0);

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
                continue;
            }

            let is_inline_flow = matches!(self.children[idx].box_type, BoxType::InlineNode(_));

            if is_inline_flow {
                let mut child_cb = self.dimensions;
                child_cb.content.x = cur_x;
                child_cb.content.y = cur_y;
                child_cb.content.width = line_avail_w;
                self.children[idx].layout_with_viewport(child_cb, viewport);

                let mb = self.children[idx].dimensions.margin_box();
                row_h = row_h.max(mb.height);

                if cur_x + mb.width > line_right && cur_x > line_left {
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
                        right_cur_x.max(next_left + 40.0)
                    } else {
                        start_x + avail_w
                    };
                    cur_x = next_left;
                    row_h = mb.height;
                    let mut child_cb = self.dimensions;
                    child_cb.content.x = cur_x;
                    child_cb.content.y = cur_y;
                    child_cb.content.width = (next_right - next_left).max(40.0);
                    self.children[idx].layout_with_viewport(child_cb, viewport);
                }
                row_indices.push(idx);
                cur_x += self.children[idx].dimensions.margin_box().width;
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
                let eff_left = if cur_y < float_left_bottom {
                    left_cur_x
                } else {
                    start_x
                };
                let eff_right = if cur_y < float_right_bottom {
                    right_cur_x.max(eff_left + 40.0)
                } else {
                    start_x + avail_w
                };
                let mut child_cb = self.dimensions;
                child_cb.content.x = eff_left;
                child_cb.content.y = cur_y;
                child_cb.content.width = (eff_right - eff_left).max(40.0);
                self.children[idx].layout_with_viewport(child_cb, viewport);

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
        }

        if !row_indices.is_empty() || row_h > 0.0 {
            let line_left = if cur_y < float_left_bottom {
                left_cur_x
            } else {
                start_x
            };
            let line_right = if cur_y < float_right_bottom {
                right_cur_x.max(line_left + 40.0)
            } else {
                start_x + avail_w
            };
            Self::align_inline_row(
                &mut self.children,
                &row_indices,
                line_left,
                (line_right - line_left).max(40.0),
                cur_x,
                &text_align,
            );
            cur_y += row_h;
        }

        let end_y = cur_y.max(float_left_bottom).max(float_right_bottom);
        self.dimensions.content.height = (end_y - self.dimensions.content.y).max(0.0);
    }

    pub(crate) fn calculate_block_height(&mut self) {
        if let Some(style) = self.get_styled_node() {
            if let Some(h_val) = style.value("height") {
                if !matches!(h_val, Value::Length(_, Unit::Percent)) {
                    let h = h_val.to_px();
                    if h > 0.0 {
                        self.dimensions.content.height = h;
                    }
                }
            } else if self.dimensions.content.height == 0.0 {
                if let Some(tag) = style.node.tag_name() {
                    match tag {
                        "h1" => self.dimensions.content.height = 42.0,
                        "h2" => self.dimensions.content.height = 32.0,
                        "h3" => self.dimensions.content.height = 26.0,
                        "p" | "a" | "span" | "li" => self.dimensions.content.height = 22.0,
                        "button" => self.dimensions.content.height = 36.0,
                        _ => {}
                    }
                } else if style.node.is_text() {
                    self.dimensions.content.height = 20.0;
                }
            }
            if let Some(min_h) = style.value("min-height") {
                if !matches!(min_h, Value::Length(_, Unit::Percent)) {
                    let mh = min_h.to_px();
                    if self.dimensions.content.height < mh {
                        self.dimensions.content.height = mh;
                    }
                }
            }
            if let Some(max_h) = style.value("max-height") {
                if !matches!(max_h, Value::Length(_, Unit::Percent)) {
                    let mh = max_h.to_px();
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
                if !matches!(w, Value::Keyword(k) if k == "auto") {
                    return w.to_px_with_context(16.0, viewport.0, viewport.1, max_w) + pad_border;
                }
            }
            if let NodeType::Text(ref text) = s.node.node_type {
                let fs = s.value("font-size").map(|v| v.to_px()).unwrap_or(16.0);
                let bold = s.value("font-weight").is_some_and(|v| match v {
                    Value::Keyword(k) => {
                        matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder")
                    }
                    Value::Number(n) => *n >= 600.0,
                    _ => false,
                });
                return crate::font::measure_text_styled(text, fs, bold).0 + pad_border;
            }
            if let Some(tag) = s.node.tag_name() {
                if matches!(tag, "img" | "svg" | "input" | "select" | "textarea") {
                    let attr_w = s
                        .node
                        .element_data()
                        .and_then(|e| e.get_attr("width"))
                        .and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let def = match tag {
                        "svg" => 24.0,
                        "input" | "select" => 220.0,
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

        let is_flex = matches!(self.box_type, BoxType::FlexNode(_));
        let is_col_flex = is_flex
            && style.is_some_and(|s| {
                matches!(s.value("flex-direction"), Some(Value::Keyword(k)) if k.starts_with("column"))
            });
        let all_inline = self
            .children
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
            let sum: f32 = self
                .children
                .iter()
                .map(|c| c.estimate_intrinsic_width_with_viewport(max_w, viewport))
                .sum();
            let gaps = if self.children.len() > 1 {
                gap * (self.children.len() - 1) as f32
            } else {
                0.0
            };
            sum + gaps
        } else {
            self.children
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
fn lines_nonempty(indices: &[usize]) -> bool {
    !indices.is_empty()
}

#[cfg_attr(feature = "std", allow(dead_code))]
fn resolve_grid_tracks(spec: &str, total_w: f32, gap: f32, viewport: (f32, f32)) -> Vec<f32> {
    let mut tokens: Vec<String> = Vec::new();
    let trimmed = spec.trim();

    // Expand `repeat(N | auto-fit | auto-fill, track)` with balanced parens (e.g. `minmax(240px, 1fr)`)
    if let Some(rep_start) = trimmed.find("repeat(") {
        let rest = &trimmed[rep_start + 7..];
        let mut pdepth = 1usize;
        let mut rep_end = None;
        for (i, ch) in rest.char_indices() {
            if ch == '(' {
                pdepth += 1;
            } else if ch == ')' {
                pdepth -= 1;
                if pdepth == 0 {
                    rep_end = Some(i);
                    break;
                }
            }
        }
        if let Some(end_idx) = rep_end {
            let inner = &rest[..end_idx];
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
                    tokens.push(track.to_owned());
                }
            }
        }
    }
    if tokens.is_empty() {
        for part in trimmed.split_whitespace() {
            tokens.push(part.to_owned());
        }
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
    let mut parsed: Vec<(f32, bool)> = Vec::new(); // (value, is_fr)

    for tok in &tokens {
        let eff_tok = if let Some(mm) = tok
            .strip_prefix("minmax(")
            .and_then(|s| s.strip_suffix(')'))
        {
            mm.split(',').nth(1).map(|s| s.trim()).unwrap_or("1fr")
        } else {
            tok.as_str()
        };
        if let Some(fr) = eff_tok.strip_suffix("fr") {
            let v = fr.trim().parse::<f32>().unwrap_or(1.0).max(0.1);
            fr_sum += v;
            parsed.push((v, true));
        } else if eff_tok == "auto" {
            fr_sum += 1.0;
            parsed.push((1.0, true));
        } else {
            let v = crate::css::CssParser::parse_value_from_str(eff_tok)
                .to_px_with_context(16.0, viewport.0, viewport.1, avail);
            fixed_sum += v;
            parsed.push((v, false));
        }
    }

    let fr_avail = (avail - fixed_sum).max(0.0);
    parsed
        .into_iter()
        .map(|(v, is_fr)| {
            if is_fr {
                if fr_sum > 0.0 {
                    fr_avail * (v / fr_sum)
                } else {
                    0.0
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
