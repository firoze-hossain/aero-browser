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

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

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
        Rect { x, y, width, height }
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
        match self.box_type {
            BoxType::BlockNode(_) | BoxType::AnonymousBlock => self.layout_block(containing_block),
            BoxType::InlineNode(_) => self.layout_inline(containing_block),
            BoxType::FlexNode(_) => self.layout_flex(containing_block),
            BoxType::GridNode(_) => self.layout_grid(containing_block),
            BoxType::TableNode(_) => self.layout_table(containing_block),
            BoxType::TableRowNode(_) => self.layout_block(containing_block),
            BoxType::TableCellNode(_) => self.layout_block(containing_block),
        }
        self.apply_positioning(containing_block);
    }

    fn apply_positioning(&mut self, containing_block: Dimensions) {
        let style = match self.get_styled_node() {
            Some(s) => s,
            None => return,
        };
        match style.position() {
            Position::Static => {}
            Position::Relative | Position::Sticky => {
                let dx = style
                    .value("left")
                    .map(|v| v.to_px())
                    .or_else(|| style.value("right").map(|v| -v.to_px()))
                    .unwrap_or(0.0);
                let dy = style
                    .value("top")
                    .map(|v| v.to_px())
                    .or_else(|| style.value("bottom").map(|v| -v.to_px()))
                    .unwrap_or(0.0);
                if dx != 0.0 {
                    self.translate_x(dx);
                }
                if dy != 0.0 {
                    self.translate_y(dy);
                }
            }
            Position::Absolute | Position::Fixed => {
                let target_x = if let Some(l) = style.value("left") {
                    containing_block.content.x + l.to_px() + self.dimensions.margin.left + self.dimensions.border.left + self.dimensions.padding.left
                } else if let Some(r) = style.value("right") {
                    containing_block.content.x + containing_block.content.width - r.to_px() - self.dimensions.border_box().width + self.dimensions.border.left + self.dimensions.padding.left
                } else {
                    self.dimensions.content.x
                };
                let target_y = if let Some(t) = style.value("top") {
                    containing_block.content.y + t.to_px() + self.dimensions.margin.top + self.dimensions.border.top + self.dimensions.padding.top
                } else if let Some(b) = style.value("bottom") {
                    containing_block.content.y + containing_block.content.height.max(600.0) - b.to_px() - self.dimensions.border_box().height + self.dimensions.border.top + self.dimensions.padding.top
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
                    Value::Length(pct, Unit::Percent) => containing_block.content.width * (*pct / 100.0),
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
            top: style.and_then(|s| s.value("border-top-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px(),
            right: style.and_then(|s| s.value("border-right-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px(),
            bottom: style.and_then(|s| s.value("border-bottom-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px(),
            left: style.and_then(|s| s.value("border-left-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px(),
        };

        self.dimensions.margin = EdgeSizes {
            top: resolve_side("margin-top", "margin"),
            right: resolve_side("margin-right", "margin"),
            bottom: resolve_side("margin-bottom", "margin"),
            left: resolve_side("margin-left", "margin"),
        };
    }

    fn layout_block(&mut self, containing_block: Dimensions) {
        self.calculate_block_width(containing_block);
        self.calculate_block_position(containing_block);
        self.layout_block_children();
        self.calculate_block_height();
    }

    fn layout_flex(&mut self, containing_block: Dimensions) {
        self.calculate_block_width(containing_block);
        self.calculate_block_position(containing_block);

        let style = self.get_styled_node();
        let direction = style
            .map(|s| s.lookup("flex-direction", "row"))
            .and_then(|v| if let Value::Keyword(k) = v { Some(k.to_lowercase()) } else { None })
            .unwrap_or_else(|| "row".to_owned());
        let is_row = direction == "row" || direction == "row-reverse";
        let is_reverse = direction == "row-reverse" || direction == "column-reverse";

        let justify = style
            .map(|s| s.lookup("justify-content", "flex-start"))
            .and_then(|v| if let Value::Keyword(k) = v { Some(k.to_lowercase()) } else { None })
            .unwrap_or_else(|| "flex-start".to_owned());
        let align_items = style
            .map(|s| s.lookup("align-items", "stretch"))
            .and_then(|v| if let Value::Keyword(k) = v { Some(k.to_lowercase()) } else { None })
            .unwrap_or_else(|| "stretch".to_owned());
        let flex_wrap = style
            .map(|s| s.lookup("flex-wrap", "nowrap"))
            .and_then(|v| if let Value::Keyword(k) = v { Some(k.to_lowercase()) } else { None })
            .unwrap_or_else(|| "nowrap".to_owned());

        let col_gap = style.and_then(|s| s.value("column-gap").or_else(|| s.value("gap"))).map(|v| v.to_px()).unwrap_or(0.0);
        let row_gap = style.and_then(|s| s.value("row-gap").or_else(|| s.value("gap"))).map(|v| v.to_px()).unwrap_or(0.0);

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

        // First pass: measure intrinsic sizes of flex items
        let container_w = self.dimensions.content.width;
        let container_h = style.and_then(|s| s.value("height")).map(|v| v.to_px()).unwrap_or(0.0);

        for &idx in &order_indices {
            let mut item_cb = self.dimensions;
            item_cb.content.x = self.dimensions.content.x;
            item_cb.content.y = self.dimensions.content.y;
            if is_row {
                // Allow flex items to shrink-wrap if width is auto
                let has_explicit_w = self.children[idx].get_styled_node().and_then(|s| s.value("width")).is_some();
                if !has_explicit_w && matches!(self.children[idx].box_type, BoxType::BlockNode(_)) {
                    // Measure intrinsic width for auto-width flex items
                    item_cb.content.width = container_w;
                }
            }
            self.children[idx].layout(item_cb);
        }

        if is_row {
            // Partition into flex lines if wrapping
            let mut lines: Vec<Vec<usize>> = Vec::new();
            let mut current_line: Vec<usize> = Vec::new();
            let mut line_w = 0.0f32;

            for &idx in &order_indices {
                let item_w = self.children[idx].dimensions.margin_box().width;
                let gap = if current_line.is_empty() { 0.0 } else { col_gap };
                if flex_wrap == "wrap" && !current_line.is_empty() && line_w + gap + item_w > container_w {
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

            let mut cur_y = self.dimensions.content.y;
            for line in lines {
                let n = line.len();
                let total_gap = if n > 1 { col_gap * (n - 1) as f32 } else { 0.0 };
                let used_w: f32 = line.iter().map(|&i| self.children[i].dimensions.margin_box().width).sum();
                let free_space = (container_w - used_w - total_gap).max(0.0);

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
                            let new_w = self.children[idx].dimensions.content.width + extra;
                            let mut cb = self.dimensions;
                            cb.content.width = new_w
                                + self.children[idx].dimensions.padding.left
                                + self.children[idx].dimensions.padding.right
                                + self.children[idx].dimensions.border.left
                                + self.children[idx].dimensions.border.right
                                + self.children[idx].dimensions.margin.left
                                + self.children[idx].dimensions.margin.right;
                            self.children[idx].layout(cb);
                        }
                    }
                }

                let final_used_w: f32 = line.iter().map(|&i| self.children[i].dimensions.margin_box().width).sum();
                let remaining = (container_w - final_used_w - total_gap).max(0.0);

                let (mut cur_x, between_extra) = if total_grow > 0.0 {
                    (self.dimensions.content.x, col_gap)
                } else {
                    match justify.as_str() {
                        "flex-end" | "end" => (self.dimensions.content.x + remaining, col_gap),
                        "center" => (self.dimensions.content.x + remaining / 2.0, col_gap),
                        "space-between" if n > 1 => (self.dimensions.content.x, col_gap + remaining / (n - 1) as f32),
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

                let line_h = line
                    .iter()
                    .map(|&i| self.children[i].dimensions.margin_box().height)
                    .fold(0.0f32, f32::max);

                for &idx in &line {
                    let mb = self.children[idx].dimensions.margin_box();
                    let target_x = cur_x + self.children[idx].dimensions.margin.left + self.children[idx].dimensions.border.left + self.children[idx].dimensions.padding.left;
                    let align_offset_y = match align_items.as_str() {
                        "center" => (line_h - mb.height) / 2.0,
                        "flex-end" | "end" => line_h - mb.height,
                        _ => 0.0,
                    };
                    let target_y = cur_y + align_offset_y + self.children[idx].dimensions.margin.top + self.children[idx].dimensions.border.top + self.children[idx].dimensions.padding.top;
                    let dx = target_x - self.children[idx].dimensions.content.x;
                    let dy = target_y - self.children[idx].dimensions.content.y;
                    self.children[idx].translate_x(dx);
                    self.children[idx].translate_y(dy);
                    cur_x += mb.width + between_extra;
                }
                cur_y += line_h + row_gap;
            }
            let computed_h = (cur_y - self.dimensions.content.y - if lines_nonempty(&order_indices) { row_gap } else { 0.0 }).max(0.0);
            self.dimensions.content.height = if container_h > 0.0 { container_h } else { computed_h };
        } else {
            // Column flex direction
            let mut cur_y = self.dimensions.content.y;
            for &idx in &order_indices {
                let mb = self.children[idx].dimensions.margin_box();
                let target_y = cur_y + self.children[idx].dimensions.margin.top + self.children[idx].dimensions.border.top + self.children[idx].dimensions.padding.top;
                let align_offset_x = match align_items.as_str() {
                    "center" => (container_w - mb.width).max(0.0) / 2.0,
                    "flex-end" | "end" => (container_w - mb.width).max(0.0),
                    _ => 0.0,
                };
                let target_x = self.dimensions.content.x + align_offset_x + self.children[idx].dimensions.margin.left + self.children[idx].dimensions.border.left + self.children[idx].dimensions.padding.left;
                let dx = target_x - self.children[idx].dimensions.content.x;
                let dy = target_y - self.children[idx].dimensions.content.y;
                self.children[idx].translate_x(dx);
                self.children[idx].translate_y(dy);
                cur_y += mb.height + row_gap;
            }
            let computed_h = (cur_y - self.dimensions.content.y - if !order_indices.is_empty() { row_gap } else { 0.0 }).max(0.0);
            self.dimensions.content.height = if container_h > 0.0 { container_h } else { computed_h };
        }

        self.calculate_block_height();
    }

    fn layout_grid(&mut self, containing_block: Dimensions) {
        self.calculate_block_width(containing_block);
        self.calculate_block_position(containing_block);

        let style = self.get_styled_node();
        let container_w = self.dimensions.content.width;
        let col_gap = style.and_then(|s| s.value("column-gap").or_else(|| s.value("gap"))).map(|v| v.to_px()).unwrap_or(0.0);
        let row_gap = style.and_then(|s| s.value("row-gap").or_else(|| s.value("gap"))).map(|v| v.to_px()).unwrap_or(0.0);

        let cols_spec = style
            .and_then(|s| s.value("grid-template-columns"))
            .and_then(|v| if let Value::Keyword(k) = v { Some(k.clone()) } else { None })
            .unwrap_or_else(|| "1fr".to_owned());
        let col_widths = resolve_grid_tracks(&cols_spec, container_w, col_gap);
        let num_cols = col_widths.len().max(1);

        let mut cur_y = self.dimensions.content.y;
        let mut idx = 0;
        while idx < self.children.len() {
            let mut cur_x = self.dimensions.content.x;
            let mut row_h = 0.0f32;
            for col in 0..num_cols {
                if idx >= self.children.len() {
                    break;
                }
                let cell_w = col_widths[col];
                let mut cell_cb = self.dimensions;
                cell_cb.content.x = cur_x;
                cell_cb.content.y = cur_y;
                cell_cb.content.width = cell_w;
                self.children[idx].layout(cell_cb);
                row_h = row_h.max(self.children[idx].dimensions.margin_box().height);
                cur_x += cell_w + col_gap;
                idx += 1;
            }
            cur_y += row_h + row_gap;
        }
        self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(0.0);
        self.calculate_block_height();
    }

    fn layout_table(&mut self, containing_block: Dimensions) {
        self.calculate_block_width(containing_block);
        self.calculate_block_position(containing_block);

        let mut max_cols = 1usize;
        for row in &self.children {
            max_cols = max_cols.max(row.children.len());
        }
        let col_w = (self.dimensions.content.width / max_cols as f32).max(20.0);

        let mut cur_y = self.dimensions.content.y;
        for row in &mut self.children {
            let mut cur_x = self.dimensions.content.x;
            let mut row_h = 0.0f32;
            for cell in &mut row.children {
                let mut cell_cb = self.dimensions;
                cell_cb.content.x = cur_x;
                cell_cb.content.y = cur_y;
                cell_cb.content.width = col_w;
                cell.layout(cell_cb);
                row_h = row_h.max(cell.dimensions.margin_box().height);
                cur_x += col_w;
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

    fn layout_inline(&mut self, containing_block: Dimensions) {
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
                let font_size = s.value("font-size").map(|v| v.to_px()).unwrap_or(15.0);
                let trimmed = text.trim();
                let avail_w = containing_block.content.width.max(40.0);
                let (tw, th) = if trimmed.chars().count() as f32 * crate::font::font_cell_size(font_size).0 > avail_w {
                    crate::font::measure_text_wrapped(trimmed, font_size, avail_w)
                } else {
                    crate::font::measure_text(trimmed, font_size)
                };
                self.dimensions.content.width = tw;
                self.dimensions.content.height = th;
                let is_center = s.lookup("text-align", "left") == Value::Keyword("center".to_owned());
                if is_center && containing_block.content.width > tw {
                    let offset_x = (containing_block.content.width - tw) / 2.0;
                    self.dimensions.content.x = containing_block.content.x + offset_x;
                }
                return;
            }

            // Replaced element intrinsic sizing (<img>, <video>, <canvas>, <svg>, <input>, <textarea>)
            if let Some(tag) = s.node.tag_name() {
                if matches!(tag, "img" | "video" | "canvas" | "svg" | "input" | "textarea" | "select") {
                    let attr_w = s.node.element_data().and_then(|e| e.get_attr("width")).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let attr_h = s.node.element_data().and_then(|e| e.get_attr("height")).and_then(|v| v.trim_end_matches("px").parse::<f32>().ok());
                    let css_w = s.value("width").map(|v| v.to_px_with_context(16.0, 1280.0, 720.0, containing_block.content.width));
                    let css_h = s.value("height").map(|v| v.to_px());

                    let (def_w, def_h) = match tag {
                        "input" | "select" => (220.0, 22.0),
                        "textarea" => (280.0, 80.0),
                        _ => (300.0, 150.0),
                    };
                    self.dimensions.content.width = css_w.or(attr_w).unwrap_or(def_w);
                    self.dimensions.content.height = css_h.or(attr_h).unwrap_or(def_h);
                    return;
                }
            }
        }

        let is_border_box = style.map_or(true, |s| {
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
                explicit_width = match w {
                    Value::Length(pct, Unit::Percent) => {
                        ((containing_block.content.width * (*pct / 100.0)) - total_non_content).max(0.0)
                    }
                    _ => (w.to_px() - total_non_content).max(0.0),
                };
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

        let has_block_children = self
            .children
            .iter()
            .any(|c| matches!(c.box_type, BoxType::BlockNode(_) | BoxType::FlexNode(_) | BoxType::GridNode(_)));
        if has_block_children {
            let mut cur_y = self.dimensions.content.y;
            let mut max_w = explicit_width;
            for child in &mut self.children {
                let mut child_cb = self.dimensions;
                child_cb.content.x = self.dimensions.content.x;
                child_cb.content.y = cur_y;
                child_cb.content.width = avail_child_w;
                child.layout(child_cb);

                let mb = child.dimensions.margin_box();
                cur_y += mb.height + 6.0;
                max_w = max_w.max(mb.width);
            }
            self.dimensions.content.width = max_w.max(self.dimensions.content.width);
            self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(30.0);
            return;
        }

        // Layout inline children horizontally with wrapping
        let mut cur_x = self.dimensions.content.x;
        let mut cur_y = self.dimensions.content.y;
        let mut max_row_h: f32 = 20.0;
        let mut max_w: f32 = 0.0;

        let container_right = self.dimensions.content.x + avail_child_w;

        for child in &mut self.children {
            let mut child_cb = self.dimensions;
            child_cb.content.x = cur_x;
            child_cb.content.y = cur_y;
            child_cb.content.width = avail_child_w;
            child.layout(child_cb);

            let mb = child.dimensions.margin_box();
            max_row_h = max_row_h.max(mb.height);

            if cur_x + mb.width > container_right && cur_x > self.dimensions.content.x {
                cur_x = self.dimensions.content.x;
                cur_y += max_row_h;
                max_row_h = mb.height;
                child.dimensions.content.x = cur_x;
                child.dimensions.content.y = cur_y;
            }

            cur_x += mb.width;
            max_w = max_w.max(cur_x - self.dimensions.content.x);
        }

        if explicit_width > 0.0 {
            self.dimensions.content.width = explicit_width;
        } else {
            self.dimensions.content.width = max_w.max(20.0);
        }
        if self.dimensions.content.height == 0.0 {
            self.dimensions.content.height = (cur_y + max_row_h - self.dimensions.content.y).max(20.0);
        }
    }

    fn calculate_block_width(&mut self, containing_block: Dimensions) {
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

        let total_non_content = margin_left + margin_right + border_left + border_right + padding_left + padding_right;

        let mut content_width = match width {
            Value::Length(px, Unit::Px) => *px,
            Value::Length(pct, Unit::Percent) => {
                (containing_block.content.width * (pct / 100.0) - total_non_content).max(0.0)
            }
            Value::Length(_, _) => width.to_px_with_context(16.0, 1280.0, 720.0, containing_block.content.width),
            _ => (containing_block.content.width - total_non_content).max(0.0),
        };

        if let Some(min_val) = style.and_then(|s| s.value("min-width")) {
            let min_w = min_val.to_px_with_context(16.0, 1280.0, 720.0, containing_block.content.width);
            if content_width < min_w {
                content_width = min_w;
            }
        }
        if let Some(max_val) = style.and_then(|s| s.value("max-width")) {
            let max_w = max_val.to_px_with_context(16.0, 1280.0, 720.0, containing_block.content.width);
            if max_w > 0.0 && content_width > max_w {
                content_width = max_w;
            }
        }

        let underflow = containing_block.content.width - (content_width + total_non_content);
        if underflow > 0.0 {
            let has_auto_margin = style.map_or(false, |s| {
                matches!(s.lookup("margin", "0"), Value::Keyword(ref k) if k == "auto" || k.contains("auto"))
                    || s.lookup("margin-left", "") == Value::Keyword("auto".to_owned())
            });
            if has_auto_margin {
                margin_left += underflow / 2.0;
                margin_right += underflow / 2.0;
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

    fn calculate_block_position(&mut self, containing_block: Dimensions) {
        let style = self.get_styled_node();
        let zero = Value::Length(0.0, Unit::Px);

        let margin_top = style.and_then(|s| s.value("margin-top")).or_else(|| style.and_then(|s| s.value("margin"))).unwrap_or(&zero).to_px();
        let margin_bottom = style.and_then(|s| s.value("margin-bottom")).or_else(|| style.and_then(|s| s.value("margin"))).unwrap_or(&zero).to_px();
        let border_top = style.and_then(|s| s.value("border-top-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px();
        let border_bottom = style.and_then(|s| s.value("border-bottom-width")).or_else(|| style.and_then(|s| s.value("border-width"))).unwrap_or(&zero).to_px();
        let padding_top = style.and_then(|s| s.value("padding-top")).or_else(|| style.and_then(|s| s.value("padding"))).unwrap_or(&zero).to_px();
        let padding_bottom = style.and_then(|s| s.value("padding-bottom")).or_else(|| style.and_then(|s| s.value("padding"))).unwrap_or(&zero).to_px();

        self.dimensions.margin.top = margin_top;
        self.dimensions.margin.bottom = margin_bottom;
        self.dimensions.border.top = border_top;
        self.dimensions.border.bottom = border_bottom;
        self.dimensions.padding.top = padding_top;
        self.dimensions.padding.bottom = padding_bottom;

        self.dimensions.content.x = containing_block.content.x + self.dimensions.margin.left + self.dimensions.border.left + self.dimensions.padding.left;
        self.dimensions.content.y = containing_block.content.y + self.dimensions.margin.top + self.dimensions.border.top + self.dimensions.padding.top;
    }

    fn layout_block_children(&mut self) {
        let mut cur_y = self.dimensions.content.y;
        let mut cur_x = self.dimensions.content.x;
        let mut right_cur_x = self.dimensions.content.x + self.dimensions.content.width;
        let mut row_h: f32 = 0.0;

        for child in &mut self.children {
            let is_out_of_flow = child.get_styled_node().map_or(false, |s| {
                matches!(s.position(), Position::Absolute | Position::Fixed)
            });
            if is_out_of_flow {
                let child_cb = self.dimensions;
                child.layout(child_cb);
                continue;
            }

            let is_float_right = child.get_styled_node().map_or(false, |s| {
                s.lookup("float", "none") == Value::Keyword("right".to_owned())
            });

            if is_float_right {
                let mut child_cb = self.dimensions;
                child_cb.content.x = self.dimensions.content.x;
                child_cb.content.y = cur_y;
                child.layout(child_cb);

                let mb = child.dimensions.margin_box();
                let right_x = right_cur_x - mb.width - child.dimensions.margin.right;
                let delta_x = right_x
                    - (child.dimensions.content.x
                        - child.dimensions.padding.left
                        - child.dimensions.border.left
                        - child.dimensions.margin.left);
                if delta_x > 0.0 {
                    child.translate_x(delta_x);
                }
                right_cur_x = right_x - child.dimensions.margin.left;
                row_h = row_h.max(mb.height);
                continue;
            }

            let is_inline_flow = matches!(child.box_type, BoxType::InlineNode(_));

            if is_inline_flow {
                let mut child_cb = self.dimensions;
                child_cb.content.x = cur_x;
                child_cb.content.y = cur_y;
                child.layout(child_cb);

                let mb = child.dimensions.margin_box();
                row_h = row_h.max(mb.height);

                if cur_x + mb.width > self.dimensions.content.x + self.dimensions.content.width
                    && cur_x > self.dimensions.content.x
                {
                    cur_x = self.dimensions.content.x;
                    cur_y += row_h;
                    right_cur_x = self.dimensions.content.x + self.dimensions.content.width;
                    row_h = mb.height;
                    let mut child_cb = self.dimensions;
                    child_cb.content.x = cur_x;
                    child_cb.content.y = cur_y;
                    child.layout(child_cb);
                }
                cur_x += mb.width;
            } else {
                if row_h > 0.0 {
                    cur_y += row_h + 8.0;
                    right_cur_x = self.dimensions.content.x + self.dimensions.content.width;
                    row_h = 0.0;
                    cur_x = self.dimensions.content.x;
                }
                let mut child_cb = self.dimensions;
                child_cb.content.y = cur_y;
                child.layout(child_cb);

                cur_y += child.dimensions.margin_box().height;
            }
        }

        if row_h > 0.0 {
            cur_y += row_h;
        }

        self.dimensions.content.height = (cur_y - self.dimensions.content.y).max(0.0);
    }

    fn calculate_block_height(&mut self) {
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
                        "hr" => self.dimensions.content.height = 2.0,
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
}

fn lines_nonempty(indices: &[usize]) -> bool {
    !indices.is_empty()
}

fn resolve_grid_tracks(spec: &str, total_w: f32, gap: f32) -> Vec<f32> {
    let mut tokens: Vec<String> = Vec::new();
    let trimmed = spec.trim();

    // Expand `repeat(N, track)`
    if let Some(rep_start) = trimmed.find("repeat(") {
        if let Some(rep_end) = trimmed[rep_start..].find(')') {
            let inner = &trimmed[rep_start + 7..rep_start + rep_end];
            if let Some(comma) = inner.find(',') {
                let count = inner[..comma].trim().parse::<usize>().unwrap_or(1).min(24);
                let track = inner[comma + 1..].trim();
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
        if let Some(fr) = tok.strip_suffix("fr") {
            let v = fr.trim().parse::<f32>().unwrap_or(1.0).max(0.1);
            fr_sum += v;
            parsed.push((v, true));
        } else if tok == "auto" {
            fr_sum += 1.0;
            parsed.push((1.0, true));
        } else {
            let v = crate::css::CssParser::parse_value_from_str(tok)
                .to_px_with_context(16.0, 1280.0, 720.0, avail);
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

/// Builds the layout box tree from a styled node tree.
pub fn build_layout_tree<'a>(root: &'a StyledNode<'a>) -> LayoutBox<'a> {
    let box_type = match root.display() {
        Display::Block => BoxType::BlockNode(root),
        Display::Inline | Display::InlineBlock => BoxType::InlineNode(root),
        Display::Flex | Display::InlineFlex => BoxType::FlexNode(root),
        Display::Grid | Display::InlineGrid => BoxType::GridNode(root),
        Display::Table => BoxType::TableNode(root),
        Display::TableRow => BoxType::TableRowNode(root),
        Display::TableCell => BoxType::TableCellNode(root),
        Display::None => return LayoutBox::new(BoxType::AnonymousBlock),
    };

    let mut root_box = LayoutBox::new(box_type);
    for child in &root.children {
        if child.display() != Display::None {
            root_box.children.push(build_layout_tree(child));
        }
    }
    root_box
}
