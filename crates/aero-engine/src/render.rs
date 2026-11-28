//! # Aero Display List & Software Rasterizer
//!
//! Converts layout box trees into hardware-independent display lists, then rasterizes
//! rectangles, rounded corners, borders, gradients, and typography directly to 32-bit pixel buffers.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    string::{String, ToString},
    vec::Vec,
    borrow::ToOwned,
    format,
};

use crate::css::{Color, Value};
use crate::font::{blend_pixel, render_text};
use crate::layout::{BoxType, LayoutBox, Rect};
use crate::style::StyledNode;

#[inline(always)]
fn round_i32(v: f32) -> i32 {
    if v >= 0.0 {
        (v + 0.5) as i32
    } else {
        (v - 0.5) as i32
    }
}

/// Atomic drawing operation in a browser frame.
#[derive(Debug, Clone)]
pub enum DisplayItem {
    /// Solid filled rectangle.
    SolidColor { rect: Rect, color: Color },
    /// Rounded corner rectangle (e.g. buttons, card elements).
    RoundedRect {
        rect: Rect,
        color: Color,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
    },
    /// Outlined border rectangle.
    Border {
        rect: Rect,
        color: Color,
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
    },
    /// Rendered text run.
    TextRun {
        text: String,
        x: f32,
        y: f32,
        color: Color,
        font_size: f32,
        bold: bool,
    },
    /// Linear vertical gradient fill.
    LinearGradient {
        rect: Rect,
        top_color: Color,
        bottom_color: Color,
    },
    /// Image / Video / Canvas surface blit.
    Image {
        rect: Rect,
        surface: crate::media::ImageSurface,
    },
    /// Push a clipping rectangle onto the rasterizer stack.
    PushClip { rect: Rect },
    /// Pop the top clipping rectangle.
    PopClip,
}

/// Ordered list of display commands for a page frame.
#[derive(Debug, Clone, Default)]
pub struct DisplayList {
    pub items: Vec<DisplayItem>,
}

impl DisplayList {
    pub fn new() -> Self {
        DisplayList { items: Vec::new() }
    }

    pub fn push(&mut self, item: DisplayItem) {
        self.items.push(item);
    }

    /// Rasterizes all display items into the target 32-bit XRGB pixel surface with viewport culling.
    pub fn paint(&self, surface: &mut [u32], surface_w: usize, surface_h: usize, scroll_y: f32) {
        let mut clip_stack: Vec<(i32, i32, i32, i32)> = Vec::new();
        let sh_f = surface_h as f32;
        for item in &self.items {
            // Fast viewport culling for off-screen primitives
            let visible = match item {
                DisplayItem::SolidColor { rect, .. }
                | DisplayItem::RoundedRect { rect, .. }
                | DisplayItem::Border { rect, .. }
                | DisplayItem::LinearGradient { rect, .. }
                | DisplayItem::Image { rect, .. } => {
                    let sy = rect.y - scroll_y;
                    sy + rect.height >= 0.0 && sy <= sh_f
                }
                DisplayItem::TextRun { y, font_size, .. } => {
                    let sy = *y - scroll_y;
                    sy + (*font_size * 1.5).max(20.0) >= 0.0 && sy <= sh_f
                }
                DisplayItem::PushClip { .. } | DisplayItem::PopClip => true,
            };
            if !visible {
                continue;
            }
            let active_clip = clip_stack.last().copied();
            match item {
                DisplayItem::PushClip { rect } => {
                    let cx0 = round_i32(rect.x).max(0);
                    let cy0 = round_i32(rect.y - scroll_y).max(0);
                    let cx1 = round_i32(rect.x + rect.width).min(surface_w as i32);
                    let cy1 = round_i32((rect.y - scroll_y) + rect.height).min(surface_h as i32);
                    let next = if let Some((px0, py0, px1, py1)) = active_clip {
                        (cx0.max(px0), cy0.max(py0), cx1.min(px1), cy1.min(py1))
                    } else {
                        (cx0, cy0, cx1, cy1)
                    };
                    clip_stack.push(next);
                }
                DisplayItem::PopClip => {
                    clip_stack.pop();
                }
                DisplayItem::Image { rect, surface: img } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    img.blit_scaled(surface, surface_w, surface_h, rx, ry, rw, rh);
                }
                DisplayItem::SolidColor { rect, color } => {
                    let rx = round_i32(rect.x).max(0);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    let (rx, ry, rw, rh) = apply_clip(rx, ry, rw, rh, active_clip);
                    fill_rect(surface, surface_w, surface_h, rx, ry, rw, rh, *color);
                }
                DisplayItem::RoundedRect { rect, color, tl, tr, br, bl } => {
                    let rx = round_i32(rect.x).max(0);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);

                    fill_rounded_rect(
                        surface,
                        surface_w,
                        surface_h,
                        rx,
                        ry,
                        rw,
                        rh,
                        *tl as i32,
                        *tr as i32,
                        *br as i32,
                        *bl as i32,
                        *color,
                    );
                }
                DisplayItem::Border { rect, color, top, right, bottom, left, tl, tr, br, bl } => {
                    let rx = round_i32(rect.x).max(0);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);

                    if *tl > 0.0 || *tr > 0.0 || *br > 0.0 || *bl > 0.0 {
                        draw_rounded_border(
                            surface,
                            surface_w,
                            surface_h,
                            rx,
                            ry,
                            rw,
                            rh,
                            *top as i32,
                            *right as i32,
                            *bottom as i32,
                            *left as i32,
                            *tl as i32,
                            *tr as i32,
                            *br as i32,
                            *bl as i32,
                            *color,
                        );
                    } else {
                        if *top > 0.0 {
                            fill_rect(surface, surface_w, surface_h, rx, ry, rw, *top as i32, *color);
                        }
                        if *bottom > 0.0 {
                            fill_rect(surface, surface_w, surface_h, rx, ry + rh - (*bottom as i32), rw, *bottom as i32, *color);
                        }
                        if *left > 0.0 {
                            fill_rect(surface, surface_w, surface_h, rx, ry, *left as i32, rh, *color);
                        }
                        if *right > 0.0 {
                            fill_rect(surface, surface_w, surface_h, rx + rw - (*right as i32), ry, *right as i32, rh, *color);
                        }
                    }
                }
                DisplayItem::TextRun { text, x, y, color, font_size, bold } => {
                    let px = round_i32(*x);
                    let py = round_i32(*y - scroll_y);

                    render_text(surface, surface_w, surface_h, px, py, text, *color, *font_size, *bold);
                }
                DisplayItem::LinearGradient { rect, top_color, bottom_color } => {
                    let rx = round_i32(rect.x).max(0);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);

                    fill_gradient(surface, surface_w, surface_h, rx, ry, rw, rh, *top_color, *bottom_color);
                }
            }
        }
    }
}

/// Generates a display list from the computed layout box tree.
pub fn build_display_list(layout_root: &LayoutBox) -> DisplayList {
    let mut list = DisplayList::new();
    render_layout_box(&mut list, layout_root);
    list
}

fn render_layout_box(list: &mut DisplayList, layout_box: &LayoutBox) {
    let styled = layout_box.get_styled_node();
    if styled.map_or(false, |s| s.visibility_hidden() || s.opacity() <= 0.0) {
        return;
    }

    let clips = styled.map_or(false, |s| {
        matches!(
            s.overflow(),
            crate::style::Overflow::Hidden | crate::style::Overflow::Scroll | crate::style::Overflow::Auto
        )
    });

    render_background(list, layout_box);
    render_borders(list, layout_box);

    if clips {
        list.push(DisplayItem::PushClip {
            rect: layout_box.dimensions.padding_box(),
        });
    }

    render_content(list, layout_box);

    // Sort children by CSS z-index for proper stacking order
    if layout_box.children.len() > 1 {
        let mut indices: Vec<usize> = (0..layout_box.children.len()).collect();
        indices.sort_by_key(|&i| {
            layout_box.children[i]
                .get_styled_node()
                .map(|s| s.z_index())
                .unwrap_or(0)
        });
        for idx in indices {
            render_layout_box(list, &layout_box.children[idx]);
        }
    } else {
        for child in &layout_box.children {
            render_layout_box(list, child);
        }
    }

    if clips {
        list.push(DisplayItem::PopClip);
    }
}

fn render_background(list: &mut DisplayList, layout_box: &LayoutBox) {
    if let Some(styled) = layout_box.get_styled_node() {
        if let Some(bg_color) = styled.background_color() {
            if bg_color.a == 0 {
                return;
            }
            let base_radius = styled
                .value("border-radius")
                .map(|v| v.to_px())
                .unwrap_or(0.0);

            let tl = styled.value("border-top-left-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let tr = styled.value("border-top-right-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let br = styled.value("border-bottom-right-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let bl = styled.value("border-bottom-left-radius").map(|v| v.to_px()).unwrap_or(base_radius);

            let border_box = layout_box.dimensions.border_box();
            if tl > 0.0 || tr > 0.0 || br > 0.0 || bl > 0.0 {
                list.push(DisplayItem::RoundedRect {
                    rect: border_box,
                    color: bg_color,
                    tl,
                    tr,
                    br,
                    bl,
                });
            } else {
                list.push(DisplayItem::SolidColor {
                    rect: border_box,
                    color: bg_color,
                });
            }
        }
    }
}

fn render_borders(list: &mut DisplayList, layout_box: &LayoutBox) {
    if let Some(styled) = layout_box.get_styled_node() {
        let border = layout_box.dimensions.border;
        if border.top > 0.0 || border.bottom > 0.0 || border.left > 0.0 || border.right > 0.0 {
            let border_color = styled
                .value("border-color")
                .or_else(|| styled.value("border-top-color"))
                .or_else(|| styled.value("border-bottom-color"))
                .or_else(|| styled.value("border-left-color"))
                .or_else(|| styled.value("border-right-color"))
                .and_then(|v| v.to_color())
                .unwrap_or(Color::BORDER_COLOR);

            let base_radius = styled
                .value("border-radius")
                .map(|v| v.to_px())
                .unwrap_or(0.0);

            let tl = styled.value("border-top-left-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let tr = styled.value("border-top-right-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let br = styled.value("border-bottom-right-radius").map(|v| v.to_px()).unwrap_or(base_radius);
            let bl = styled.value("border-bottom-left-radius").map(|v| v.to_px()).unwrap_or(base_radius);

            list.push(DisplayItem::Border {
                rect: layout_box.dimensions.border_box(),
                color: border_color,
                top: border.top,
                right: border.right,
                bottom: border.bottom,
                left: border.left,
                tl,
                tr,
                br,
                bl,
            });
        }
    }
}

fn render_content(list: &mut DisplayList, layout_box: &LayoutBox) {
    if let Some(styled) = layout_box.get_styled_node() {
        let color = styled.color();
        let font_size = styled
            .value("font-size")
            .map(|v| v.to_px())
            .unwrap_or(16.0);
        let bold = styled
            .value("font-weight")
            .map_or(false, |v| v == &Value::Keyword("bold".to_owned()));

        // If this node has direct text content
        if let crate::dom::NodeType::Text(ref text) = styled.node.node_type {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let is_center = styled.lookup("text-align", "left") == crate::css::Value::Keyword("center".to_owned());
                let avail_w = layout_box.dimensions.content.width.max(40.0);
                let lines = crate::font::wrap_text(trimmed, font_size, avail_w);
                let (_, line_h) = crate::font::font_cell_size(font_size);

                for (line_idx, line) in lines.iter().enumerate() {
                    let line_w = crate::font::measure_text(line, font_size).0;
                    let text_x = if is_center {
                        layout_box.dimensions.content.x + (layout_box.dimensions.content.width - line_w).max(0.0) / 2.0
                    } else {
                        layout_box.dimensions.content.x
                    };
                    let text_y = layout_box.dimensions.content.y + (line_idx as f32 * line_h);

                    list.push(DisplayItem::TextRun {
                        text: line.clone(),
                        x: text_x,
                        y: text_y,
                        color,
                        font_size,
                        bold,
                    });

                    // Render underline / line-through text decoration
                    if let Some(Value::Keyword(deco)) = styled.value("text-decoration") {
                        if deco.contains("underline") {
                            let (_, lh) = crate::font::font_cell_size(font_size);
                            list.push(DisplayItem::SolidColor {
                                rect: Rect::new(text_x, text_y + lh - 2.0, line_w, 1.0),
                                color,
                            });
                        } else if deco.contains("line-through") {
                            let (_, lh) = crate::font::font_cell_size(font_size);
                            list.push(DisplayItem::SolidColor {
                                rect: Rect::new(text_x, text_y + lh * 0.5, line_w, 1.0),
                                color,
                            });
                        }
                    }
                }
            }
        } else if let Some(tag) = styled.node.tag_name() {
            if tag == "hr" {
                list.push(DisplayItem::SolidColor {
                    rect: Rect::new(
                        layout_box.dimensions.content.x,
                        layout_box.dimensions.content.y,
                        layout_box.dimensions.content.width,
                        1.0,
                    ),
                    color: Color::BORDER_COLOR,
                });
            } else if tag == "button" {
                let btn_text = styled.node.text_content();
                if !btn_text.trim().is_empty() {
                    list.push(DisplayItem::TextRun {
                        text: btn_text.trim().to_owned(),
                        x: layout_box.dimensions.content.x + 8.0,
                        y: layout_box.dimensions.content.y + 8.0,
                        color: Color::WHITE,
                        font_size: 14.0,
                        bold: true,
                    });
                }
            } else if tag == "input" || tag == "textarea" {
                if let Some(elem) = styled.node.element_data() {
                    let val = elem
                        .get_attr("value")
                        .or_else(|| elem.get_attr("placeholder"))
                        .unwrap_or("");
                    if !val.is_empty() {
                        let text_col = if elem.has_attr("value") {
                            color
                        } else {
                            Color::TEXT_MUTED
                        };
                        list.push(DisplayItem::TextRun {
                            text: val.to_owned(),
                            x: layout_box.dimensions.content.x + 4.0,
                            y: layout_box.dimensions.content.y + 2.0,
                            color: text_col,
                            font_size: 14.0,
                            bold: false,
                        });
                    }
                }
            } else if tag == "svg" {
                let w = (layout_box.dimensions.content.width as usize).max(16);
                let h = (layout_box.dimensions.content.height as usize).max(16);
                let svg_surf = crate::media::ImageSurface::render_svg_node(styled.node, w, h);
                list.push(DisplayItem::Image {
                    rect: layout_box.dimensions.content,
                    surface: svg_surf,
                });
            } else if tag == "img" {
                if let Some(src) = styled.node.element_data().and_then(|e| e.src()) {
                    if let Some(data_uri) = crate::net::DataUri::parse(src) {
                        if let Some(img) = crate::media::ImageSurface::decode_auto(&data_uri.data) {
                            list.push(DisplayItem::Image {
                                rect: layout_box.dimensions.content,
                                surface: img,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn apply_clip(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    clip: Option<(i32, i32, i32, i32)>,
) -> (i32, i32, i32, i32) {
    if let Some((cx0, cy0, cx1, cy1)) = clip {
        let nx0 = x.max(cx0);
        let ny0 = y.max(cy0);
        let nx1 = (x + w).min(cx1);
        let ny1 = (y + h).min(cy1);
        (nx0, ny0, (nx1 - nx0).max(0), (ny1 - ny0).max(0))
    } else {
        (x, y, w, h)
    }
}

fn blend_xrgb(dst: u32, color: Color) -> u32 {
    if color.a == 255 {
        return color.to_xrgb();
    }
    let a = color.a as u32;
    let inv = 255 - a;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let r = (color.r as u32 * a + dr * inv) / 255;
    let g = (color.g as u32 * a + dg * inv) / 255;
    let b = (color.b as u32 * a + db * inv) / 255;
    (r << 16) | (g << 8) | b
}

fn fill_rect(surface: &mut [u32], sw: usize, sh: usize, x: i32, y: i32, w: i32, h: i32, color: Color) {
    if color.a == 0 {
        return;
    }
    let x0 = x.clamp(0, sw as i32) as usize;
    let y0 = y.clamp(0, sh as i32) as usize;
    let x1 = (x + w).clamp(0, sw as i32) as usize;
    let y1 = (y + h).clamp(0, sh as i32) as usize;

    if color.a == 255 {
        let xrgb = color.to_xrgb();
        for cy in y0..y1 {
            let row_start = cy * sw;
            for cx in x0..x1 {
                surface[row_start + cx] = xrgb;
            }
        }
    } else {
        for cy in y0..y1 {
            let row_start = cy * sw;
            for cx in x0..x1 {
                surface[row_start + cx] = blend_xrgb(surface[row_start + cx], color);
            }
        }
    }
}

fn is_inside_rounded_corners(cx: i32, cy: i32, w: i32, h: i32, tl: i32, tr: i32, br: i32, bl: i32) -> bool {
    if cx < 0 || cy < 0 || cx >= w || cy >= h {
        return false;
    }
    if tl > 0 && cx < tl && cy < tl {
        let dx = tl - cx - 1;
        let dy = tl - cy - 1;
        dx * dx + dy * dy <= tl * tl
    } else if tr > 0 && cx >= w - tr && cy < tr {
        let dx = cx - (w - tr);
        let dy = tr - cy - 1;
        dx * dx + dy * dy <= tr * tr
    } else if bl > 0 && cx < bl && cy >= h - bl {
        let dx = bl - cx - 1;
        let dy = cy - (h - bl);
        dx * dx + dy * dy <= bl * bl
    } else if br > 0 && cx >= w - br && cy >= h - br {
        let dx = cx - (w - br);
        let dy = cy - (h - br);
        dx * dx + dy * dy <= br * br
    } else {
        true
    }
}

fn fill_rounded_rect(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    tl: i32,
    tr: i32,
    br: i32,
    bl: i32,
    color: Color,
) {
    if w <= 0 || h <= 0 || color.a == 0 {
        return;
    }
    if tl <= 0 && tr <= 0 && br <= 0 && bl <= 0 {
        fill_rect(surface, sw, sh, x, y, w, h, color);
        return;
    }

    let max_r = (w / 2).min(h / 2);
    let tl = tl.min(max_r).max(0);
    let tr = tr.min(max_r).max(0);
    let br = br.min(max_r).max(0);
    let bl = bl.min(max_r).max(0);

    for cy in 0..h {
        let py = y + cy;
        if py < 0 || py >= sh as i32 {
            continue;
        }

        for cx in 0..w {
            let px = x + cx;
            if px < 0 || px >= sw as i32 {
                continue;
            }

            if is_inside_rounded_corners(cx, cy, w, h, tl, tr, br, bl) {
                let idx = py as usize * sw + px as usize;
                surface[idx] = blend_xrgb(surface[idx], color);
            }
        }
    }
}

fn draw_rounded_border(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    b_top: i32,
    b_right: i32,
    b_bottom: i32,
    b_left: i32,
    tl: i32,
    tr: i32,
    br: i32,
    bl: i32,
    color: Color,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    if b_top <= 0 && b_right <= 0 && b_bottom <= 0 && b_left <= 0 {
        return;
    }

    let max_r = (w / 2).min(h / 2);
    let tl_out = tl.min(max_r).max(0);
    let tr_out = tr.min(max_r).max(0);
    let br_out = br.min(max_r).max(0);
    let bl_out = bl.min(max_r).max(0);

    let inner_w = (w - b_left - b_right).max(0);
    let inner_h = (h - b_top - b_bottom).max(0);

    let tl_in = (tl_out - b_top.max(b_left)).max(0);
    let tr_in = (tr_out - b_top.max(b_right)).max(0);
    let br_in = (br_out - b_bottom.max(b_right)).max(0);
    let bl_in = (bl_out - b_bottom.max(b_left)).max(0);

    let xrgb = color.to_xrgb();

    for cy in 0..h {
        let py = y + cy;
        if py < 0 || py >= sh as i32 {
            continue;
        }
        for cx in 0..w {
            let px = x + cx;
            if px < 0 || px >= sw as i32 {
                continue;
            }

            if !is_inside_rounded_corners(cx, cy, w, h, tl_out, tr_out, br_out, bl_out) {
                continue;
            }

            let in_inner = inner_w > 0
                && inner_h > 0
                && cx >= b_left
                && cx < w - b_right
                && cy >= b_top
                && cy < h - b_bottom
                && is_inside_rounded_corners(cx - b_left, cy - b_top, inner_w, inner_h, tl_in, tr_in, br_in, bl_in);

            if !in_inner {
                surface[py as usize * sw + px as usize] = xrgb;
            }
        }
    }
}

fn draw_border(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    b_width: i32,
    r: i32,
    color: Color,
) {
    if b_width <= 0 {
        return;
    }
    // Top border
    fill_rect(surface, sw, sh, x, y, w, b_width, color);
    // Bottom border
    fill_rect(surface, sw, sh, x, y + h - b_width, w, b_width, color);
    // Left border
    fill_rect(surface, sw, sh, x, y, b_width, h, color);
    // Right border
    fill_rect(surface, sw, sh, x + w - b_width, y, b_width, h, color);
}

fn fill_gradient(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    top_color: Color,
    bottom_color: Color,
) {
    if h <= 0 {
        return;
    }

    for cy in 0..h {
        let py = y + cy;
        if py < 0 || py >= sh as i32 {
            continue;
        }

        let t = cy as f32 / h as f32;
        let r = ((top_color.r as f32 * (1.0 - t)) + (bottom_color.r as f32 * t)) as u8;
        let g = ((top_color.g as f32 * (1.0 - t)) + (bottom_color.g as f32 * t)) as u8;
        let b = ((top_color.b as f32 * (1.0 - t)) + (bottom_color.b as f32 * t)) as u8;
        let xrgb = Color::rgb(r, g, b).to_xrgb();

        let row_start = py as usize * sw;
        let x0 = x.clamp(0, sw as i32) as usize;
        let x1 = (x + w).clamp(0, sw as i32) as usize;
        for cx in x0..x1 {
            surface[row_start + cx] = xrgb;
        }
    }
}
