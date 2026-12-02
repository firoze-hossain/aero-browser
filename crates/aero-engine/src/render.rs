//! # Aero Display List & Software Rasterizer
//!
//! Converts layout box trees into hardware-independent display lists, then rasterizes
//! rectangles, rounded corners, borders, gradients, and typography directly to 32-bit pixel buffers.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec, vec::Vec};

use crate::css::{Color, Value};
use crate::font::render_text_clipped;
use crate::layout::{LayoutBox, Rect};
use crate::media::ImageSurface;

/// Callback type for resolving external image URLs (`http://`, `https://`, etc.) during display list construction.
pub type ImageResolver<'a> = &'a dyn Fn(&str) -> Option<ImageSurface>;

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
    /// Soft Gaussian box-shadow (`aero-gfx`).
    BoxShadow {
        rect: Rect,
        dx: f32,
        dy: f32,
        blur: f32,
        spread: f32,
        radius: f32,
        color: Color,
    },
    /// Radial or Conic gradient fill (`aero-gfx`).
    GradientRect {
        rect: Rect,
        kind: aero_gfx::GradientKind,
    },
    /// Post-process CSS `filter` region (`aero-gfx`).
    ApplyFilter {
        rect: Rect,
        ops: Vec<aero_gfx::FilterOp>,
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

/// Interactive hit target recorded during display list construction.
#[derive(Debug, Clone, PartialEq)]
pub enum HitAction {
    Link(String),
    Input {
        name: String,
        input_type: String,
        value: String,
    },
    SubmitButton {
        form_action: Option<String>,
    },
}

/// Interactive bounding box in document coordinates.
#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
}

/// Ordered list of display commands for a page frame.
#[derive(Debug, Clone, Default)]
pub struct DisplayList {
    pub items: Vec<DisplayItem>,
    pub hit_regions: Vec<HitRegion>,
}

impl DisplayList {
    pub fn new() -> Self {
        DisplayList {
            items: Vec::new(),
            hit_regions: Vec::new(),
        }
    }

    pub fn push(&mut self, item: DisplayItem) {
        self.items.push(item);
    }

    /// Finds the topmost interactive hit action at document coordinate `(x, y_doc)`.
    pub fn hit_test_action(&self, x: f32, y_doc: f32) -> Option<&HitAction> {
        for hr in self.hit_regions.iter().rev() {
            if hr.rect.contains(x, y_doc) {
                return Some(&hr.action);
            }
        }
        None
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
                | DisplayItem::BoxShadow { rect, .. }
                | DisplayItem::GradientRect { rect, .. }
                | DisplayItem::ApplyFilter { rect, .. }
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
                    if let Some((cx0, cy0, cx1, cy1)) = active_clip {
                        if rx + rw > cx0 && rx < cx1 && ry + rh > cy0 && ry < cy1 {
                            img.blit_scaled(surface, surface_w, surface_h, rx, ry, rw, rh);
                        }
                    } else {
                        img.blit_scaled(surface, surface_w, surface_h, rx, ry, rw, rh);
                    }
                }
                DisplayItem::GradientRect { rect, kind } => {
                    let rx = round_i32(rect.x).max(0) as usize;
                    let ry = round_i32(rect.y - scroll_y).max(0) as usize;
                    let rw = round_i32(rect.width).max(0) as usize;
                    let rh = round_i32(rect.height).max(0) as usize;
                    let x1 = (rx + rw).min(surface_w);
                    let y1 = (ry + rh).min(surface_h);
                    for py in ry..y1 {
                        let row = py * surface_w;
                        for px in rx..x1 {
                            let c = aero_gfx::sample_gradient(
                                kind,
                                (px - rx) as f32 + 0.5,
                                (py - ry) as f32 + 0.5,
                                rect.width,
                                rect.height,
                            );
                            surface[row + px] = aero_gfx::blend_pixel_mode(
                                surface[row + px],
                                c,
                                1.0,
                                aero_gfx::BlendMode::Normal,
                            );
                        }
                    }
                }
                DisplayItem::ApplyFilter { rect, ops } => {
                    let rx = round_i32(rect.x).max(0) as usize;
                    let ry = round_i32(rect.y - scroll_y).max(0) as usize;
                    let rw = round_i32(rect.width).max(0) as usize;
                    let rh = round_i32(rect.height).max(0) as usize;
                    let x1 = (rx + rw).min(surface_w);
                    let y1 = (ry + rh).min(surface_h);
                    let cw = x1.saturating_sub(rx);
                    let ch = y1.saturating_sub(ry);
                    if cw > 0 && ch > 0 {
                        let mut region = vec![0u32; cw * ch];
                        for row in 0..ch {
                            let s_off = (ry + row) * surface_w + rx;
                            region[row * cw..(row + 1) * cw]
                                .copy_from_slice(&surface[s_off..s_off + cw]);
                        }
                        aero_gfx::apply_filters_rgba(&mut region, cw, ch, ops);
                        for row in 0..ch {
                            let s_off = (ry + row) * surface_w + rx;
                            surface[s_off..s_off + cw]
                                .copy_from_slice(&region[row * cw..(row + 1) * cw]);
                        }
                    }
                }
                DisplayItem::BoxShadow {
                    rect,
                    dx,
                    dy,
                    blur,
                    spread,
                    radius,
                    color,
                } => {
                    aero_gfx::render_box_shadow(
                        surface,
                        surface_w,
                        surface_h,
                        rect.x,
                        rect.y - scroll_y,
                        rect.width,
                        rect.height,
                        *dx,
                        *dy,
                        *blur,
                        *spread,
                        *radius,
                        aero_gfx::Rgba8::new(color.r, color.g, color.b, color.a),
                    );
                }
                DisplayItem::SolidColor { rect, color } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    let (rx, ry, rw, rh) = apply_clip(rx, ry, rw, rh, active_clip);
                    fill_rect(surface, surface_w, surface_h, rx, ry, rw, rh, *color);
                }
                DisplayItem::RoundedRect {
                    rect,
                    color,
                    tl,
                    tr,
                    br,
                    bl,
                } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);

                    fill_rounded_rect_clipped(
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
                        active_clip,
                    );
                }
                DisplayItem::Border {
                    rect,
                    color,
                    top,
                    right,
                    bottom,
                    left,
                    tl,
                    tr,
                    br,
                    bl,
                } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);

                    if *tl > 0.0 || *tr > 0.0 || *br > 0.0 || *bl > 0.0 {
                        draw_rounded_border_clipped(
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
                            active_clip,
                        );
                    } else {
                        if *top > 0.0 {
                            let (ax, ay, aw, ah) = apply_clip(rx, ry, rw, *top as i32, active_clip);
                            fill_rect(surface, surface_w, surface_h, ax, ay, aw, ah, *color);
                        }
                        if *bottom > 0.0 {
                            let (ax, ay, aw, ah) = apply_clip(
                                rx,
                                ry + rh - (*bottom as i32),
                                rw,
                                *bottom as i32,
                                active_clip,
                            );
                            fill_rect(surface, surface_w, surface_h, ax, ay, aw, ah, *color);
                        }
                        if *left > 0.0 {
                            let (ax, ay, aw, ah) =
                                apply_clip(rx, ry, *left as i32, rh, active_clip);
                            fill_rect(surface, surface_w, surface_h, ax, ay, aw, ah, *color);
                        }
                        if *right > 0.0 {
                            let (ax, ay, aw, ah) = apply_clip(
                                rx + rw - (*right as i32),
                                ry,
                                *right as i32,
                                rh,
                                active_clip,
                            );
                            fill_rect(surface, surface_w, surface_h, ax, ay, aw, ah, *color);
                        }
                    }
                }
                DisplayItem::TextRun {
                    text,
                    x,
                    y,
                    color,
                    font_size,
                    bold,
                } => {
                    let px = round_i32(*x);
                    let py = round_i32(*y - scroll_y);

                    render_text_clipped(
                        surface,
                        surface_w,
                        surface_h,
                        px,
                        py,
                        text,
                        *color,
                        *font_size,
                        *bold,
                        active_clip,
                    );
                }
                DisplayItem::LinearGradient {
                    rect,
                    top_color,
                    bottom_color,
                } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    let (ax, ay, aw, ah) = apply_clip(rx, ry, rw, rh, active_clip);
                    fill_gradient(
                        surface,
                        surface_w,
                        surface_h,
                        ax,
                        ay,
                        aw,
                        ah,
                        *top_color,
                        *bottom_color,
                    );
                }
            }
        }
    }
}

/// Generates a display list from the computed layout box tree.
pub fn build_display_list(layout_root: &LayoutBox) -> DisplayList {
    let mut list = DisplayList::new();
    render_layout_box(&mut list, layout_root, None);
    list
}

/// Generates a display list with an external image resolver for `<img src="https://...">` and CSS `url(...)`.
pub fn build_display_list_with_images(
    layout_root: &LayoutBox,
    image_resolver: ImageResolver<'_>,
) -> DisplayList {
    let mut list = DisplayList::new();
    render_layout_box(&mut list, layout_root, Some(image_resolver));
    list
}

fn render_layout_box(
    list: &mut DisplayList,
    layout_box: &LayoutBox,
    image_resolver: Option<ImageResolver<'_>>,
) {
    let styled = layout_box.get_styled_node();
    if styled.is_some_and(|s| {
        if s.visibility_hidden() {
            return true;
        }
        if let Some(Value::Keyword(cp)) = s.value("clip-path") {
            let cpl = cp.to_ascii_lowercase();
            if cpl.contains("inset(50%") || cpl.contains("rect(0") {
                return true;
            }
        }
        if let Some(Value::Keyword(cl)) = s.value("clip") {
            if cl.replace(' ', "").to_ascii_lowercase().contains("rect(0") {
                return true;
            }
        }
        if matches!(
            s.position(),
            crate::style::Position::Absolute | crate::style::Position::Fixed
        ) && matches!(s.overflow(), crate::style::Overflow::Hidden)
            && s.value("width").is_some_and(|v| v.to_px() <= 1.5)
            && s.value("height").is_some_and(|v| v.to_px() <= 1.5)
        {
            return true;
        }
        if s.opacity() <= 0.0 {
            let is_inline_ssr_reveal = !matches!(
                s.position(),
                crate::style::Position::Absolute | crate::style::Position::Fixed
            ) && s
                .node
                .element_data()
                .and_then(|e| e.get_attr("style"))
                .is_some_and(|st| st.contains("opacity"));
            return !is_inline_ssr_reveal;
        }
        false
    }) {
        return;
    }

    // Record interactive hit region for links, inputs, textareas, and buttons
    if let Some(s) = styled {
        if let Some(elem) = s.node.element_data() {
            let bbox = layout_box.dimensions.border_box();
            if bbox.width > 0.0 && bbox.height > 0.0 {
                if elem.tag_name == "a" {
                    if let Some(href) = elem.href() {
                        if !href.is_empty() && href != "#" {
                            list.hit_regions.push(HitRegion {
                                rect: bbox,
                                action: HitAction::Link(href.to_owned()),
                            });
                        }
                    }
                } else if elem.tag_name == "input"
                    || elem.tag_name == "textarea"
                    || elem.tag_name == "select"
                {
                    let itype = elem.get_attr("type").unwrap_or("text").to_ascii_lowercase();
                    if matches!(itype.as_str(), "submit" | "button") {
                        list.hit_regions.push(HitRegion {
                            rect: bbox,
                            action: HitAction::SubmitButton { form_action: None },
                        });
                    } else if itype != "hidden" {
                        list.hit_regions.push(HitRegion {
                            rect: bbox,
                            action: HitAction::Input {
                                name: elem
                                    .get_attr("name")
                                    .or_else(|| elem.id())
                                    .unwrap_or("")
                                    .to_owned(),
                                input_type: itype,
                                value: elem.get_attr("value").unwrap_or("").to_owned(),
                            },
                        });
                    }
                } else if elem.tag_name == "button" {
                    list.hit_regions.push(HitRegion {
                        rect: bbox,
                        action: HitAction::SubmitButton { form_action: None },
                    });
                }
            }
        }
    }

    let clips = styled.is_some_and(|s| {
        matches!(
            s.overflow(),
            crate::style::Overflow::Hidden
                | crate::style::Overflow::Scroll
                | crate::style::Overflow::Auto
        )
    });

    render_background(list, layout_box, image_resolver);
    render_borders(list, layout_box);

    if clips {
        list.push(DisplayItem::PushClip {
            rect: layout_box.dimensions.padding_box(),
        });
    }

    render_content(list, layout_box, image_resolver);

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
            render_layout_box(list, &layout_box.children[idx], image_resolver);
        }
    } else {
        for child in &layout_box.children {
            render_layout_box(list, child, image_resolver);
        }
    }

    if clips {
        let is_scrollable = styled.is_some_and(|s| {
            matches!(
                s.overflow(),
                crate::style::Overflow::Scroll | crate::style::Overflow::Auto
            )
        });
        if is_scrollable {
            let pbox = layout_box.dimensions.padding_box();
            let children_bottom = layout_box
                .children
                .iter()
                .map(|c| c.dimensions.margin_box().y + c.dimensions.margin_box().height)
                .fold(pbox.y, f32::max);
            let content_h = (children_bottom - pbox.y).max(pbox.height);
            if pbox.height > 12.0
                && (content_h > pbox.height + 1.0
                    || styled
                        .is_some_and(|s| matches!(s.overflow(), crate::style::Overflow::Scroll)))
            {
                let ratio = (pbox.height / content_h).clamp(0.15, 1.0);
                let thumb_h = (pbox.height * ratio).max(12.0);
                list.push(DisplayItem::SolidColor {
                    rect: Rect::new(pbox.x + pbox.width - 5.0, pbox.y + 2.0, 4.0, thumb_h - 4.0),
                    color: Color::rgba(148, 163, 184, 160),
                });
            }
        }
        list.push(DisplayItem::PopClip);
    }

    if let Some(s) = styled {
        if let Some(Value::Keyword(flt)) = s.value("filter") {
            let ops = parse_css_filter(flt);
            if !ops.is_empty() {
                list.push(DisplayItem::ApplyFilter {
                    rect: layout_box.dimensions.border_box(),
                    ops,
                });
            }
        }
    }
}

fn render_background(
    list: &mut DisplayList,
    layout_box: &LayoutBox,
    image_resolver: Option<ImageResolver<'_>>,
) {
    if let Some(styled) = layout_box.get_styled_node() {
        let border_box = layout_box.dimensions.border_box();
        let base_radius = styled
            .value("border-radius")
            .map(|v| v.to_px())
            .unwrap_or(0.0);

        if let Some(Value::Keyword(bs)) = styled.value("box-shadow") {
            let bs_trim = bs.trim();
            if !bs_trim.is_empty() && !bs_trim.eq_ignore_ascii_case("none") {
                let mut nums = Vec::new();
                for tok in bs_trim.split_whitespace() {
                    if let Some(px_s) = tok.strip_suffix("px") {
                        if let Ok(v) = px_s.parse::<f32>() {
                            nums.push(v);
                        }
                    } else if tok == "0" {
                        nums.push(0.0);
                    }
                }
                let dx = nums.first().copied().unwrap_or(0.0);
                let dy = nums.get(1).copied().unwrap_or(4.0);
                let blur = nums.get(2).copied().unwrap_or(8.0);
                let spread = nums.get(3).copied().unwrap_or(0.0);
                list.push(DisplayItem::BoxShadow {
                    rect: border_box,
                    dx,
                    dy,
                    blur,
                    spread,
                    radius: base_radius,
                    color: Color::rgba(0, 0, 0, 72),
                });
            }
        }

        let tl = styled
            .value("border-top-left-radius")
            .map(|v| v.to_px())
            .unwrap_or(base_radius);
        let tr = styled
            .value("border-top-right-radius")
            .map(|v| v.to_px())
            .unwrap_or(base_radius);
        let br = styled
            .value("border-bottom-right-radius")
            .map(|v| v.to_px())
            .unwrap_or(base_radius);
        let bl = styled
            .value("border-bottom-left-radius")
            .map(|v| v.to_px())
            .unwrap_or(base_radius);

        // Subtle drop shadow when box-shadow is present and non-none
        if let Some(Value::Keyword(bs)) = styled.value("box-shadow") {
            let bsl = bs.trim().to_ascii_lowercase();
            if bsl != "none" && !bsl.is_empty() && border_box.width > 4.0 && border_box.height > 4.0
            {
                let sh_rect = Rect::new(
                    border_box.x + 1.0,
                    border_box.y + 3.0,
                    border_box.width,
                    border_box.height,
                );
                list.push(DisplayItem::RoundedRect {
                    rect: sh_rect,
                    color: Color::rgba(15, 23, 42, 24),
                    tl,
                    tr,
                    br,
                    bl,
                });
            }
        }

        if let Some(bg_color) = styled.background_color() {
            if bg_color.a > 0 {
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

        // Background image: linear-gradient(...), radial-gradient(...), conic-gradient(...), or url(...)
        if let Some(Value::Keyword(bg_img)) = styled.value("background-image") {
            let lower = bg_img.to_ascii_lowercase();
            if let Some((top_c, bot_c)) = parse_linear_gradient(&lower) {
                list.push(DisplayItem::LinearGradient {
                    rect: border_box,
                    top_color: top_c,
                    bottom_color: bot_c,
                });
            } else if let Some(kind) = parse_radial_or_conic_gradient(&lower, border_box) {
                list.push(DisplayItem::GradientRect {
                    rect: border_box,
                    kind,
                });
            } else if let Some(url_str) = extract_css_url(bg_img) {
                if let Some(img) = resolve_image_source(url_str, image_resolver) {
                    list.push(DisplayItem::Image {
                        rect: border_box,
                        surface: img,
                    });
                }
            }
        }
    }
}

fn extract_css_url(val: &str) -> Option<&str> {
    let idx = val.to_ascii_lowercase().find("url(")?;
    let rest = &val[idx + 4..];
    let end = rest.find(')')?;
    let inner = rest[..end].trim();
    Some(inner.trim_matches(|c| c == '"' || c == '\''))
}

fn parse_radial_or_conic_gradient(val: &str, rect: Rect) -> Option<aero_gfx::GradientKind> {
    let is_radial = val.contains("radial-gradient(");
    let is_conic = val.contains("conic-gradient(");
    if !is_radial && !is_conic {
        return None;
    }
    let needle = if is_radial {
        "radial-gradient("
    } else {
        "conic-gradient("
    };
    let start = val.find(needle)? + needle.len();
    let rest = &val[start..];
    let end = rest.rfind(')')?;
    let inner = &rest[..end];
    let mut colors = Vec::new();
    for part in inner.split(',') {
        let tok = part.trim();
        if let Some(c) = Color::parse(tok) {
            colors.push(aero_gfx::Rgba8::new(c.r, c.g, c.b, c.a));
        }
    }
    if colors.len() < 2 {
        return None;
    }
    let n = (colors.len() - 1) as f32;
    let stops: Vec<aero_gfx::ColorStop> = colors
        .into_iter()
        .enumerate()
        .map(|(i, color)| aero_gfx::ColorStop {
            offset: i as f32 / n,
            color,
        })
        .collect();
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;
    if is_radial {
        Some(aero_gfx::GradientKind::Radial {
            cx,
            cy,
            radius: cx.max(cy).max(1.0),
            stops,
        })
    } else {
        Some(aero_gfx::GradientKind::Conic {
            cx,
            cy,
            start_deg: 0.0,
            stops,
        })
    }
}

fn parse_css_filter(val: &str) -> Vec<aero_gfx::FilterOp> {
    let mut ops = Vec::new();
    let lower = val.trim().to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].split_whitespace().last().unwrap_or("");
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else {
            break;
        };
        let arg = after[..close].trim();
        match name {
            "blur" => {
                if let Ok(px) = arg.trim_end_matches("px").parse::<f32>() {
                    ops.push(aero_gfx::FilterOp::Blur(px));
                }
            }
            "brightness" => {
                let v = if let Some(p) = arg.strip_suffix('%') {
                    p.parse::<f32>().ok().map(|x| x / 100.0)
                } else {
                    arg.parse::<f32>().ok()
                };
                if let Some(f) = v {
                    ops.push(aero_gfx::FilterOp::Brightness(f));
                }
            }
            "contrast" => {
                let v = if let Some(p) = arg.strip_suffix('%') {
                    p.parse::<f32>().ok().map(|x| x / 100.0)
                } else {
                    arg.parse::<f32>().ok()
                };
                if let Some(f) = v {
                    ops.push(aero_gfx::FilterOp::Contrast(f));
                }
            }
            "grayscale" => {
                let v = if let Some(p) = arg.strip_suffix('%') {
                    p.parse::<f32>().ok().map(|x| x / 100.0)
                } else {
                    arg.parse::<f32>().ok()
                };
                if let Some(f) = v {
                    ops.push(aero_gfx::FilterOp::Grayscale(f));
                }
            }
            _ => {}
        }
        rest = &after[close + 1..];
    }
    ops
}

fn parse_linear_gradient(val: &str) -> Option<(Color, Color)> {
    let idx = val.find("linear-gradient(")?;
    let rest = &val[idx + 16..];
    let mut depth = 1usize;
    let mut end = rest.len();
    for (i, ch) in rest.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                end = i;
                break;
            }
        }
    }
    let inner = &rest[..end];
    let mut colors = Vec::new();
    let mut cur = String::new();
    let mut pdepth = 0usize;
    for ch in inner.chars() {
        if ch == '(' {
            pdepth += 1;
            cur.push(ch);
        } else if ch == ')' && pdepth > 0 {
            pdepth -= 1;
            cur.push(ch);
        } else if ch == ',' && pdepth == 0 {
            if let Some(c) = parse_gradient_stop_color(cur.trim()) {
                colors.push(c);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if let Some(c) = parse_gradient_stop_color(cur.trim()) {
        colors.push(c);
    }
    if colors.len() >= 2 {
        Some((colors[0], *colors.last().unwrap()))
    } else {
        None
    }
}

fn parse_gradient_stop_color(stop: &str) -> Option<Color> {
    if let Some(c) = Color::parse(stop) {
        return Some(c);
    }
    let first_tok = stop.split_whitespace().next()?;
    Color::parse(first_tok)
}

fn resolve_image_source(
    src: &str,
    image_resolver: Option<ImageResolver<'_>>,
) -> Option<ImageSurface> {
    if let Some(data_uri) = crate::net::DataUri::parse(src) {
        return ImageSurface::decode_auto(&data_uri.data);
    }
    if let Some(resolver) = image_resolver {
        return resolver(src);
    }
    None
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

            let tl = styled
                .value("border-top-left-radius")
                .map(|v| v.to_px())
                .unwrap_or(base_radius);
            let tr = styled
                .value("border-top-right-radius")
                .map(|v| v.to_px())
                .unwrap_or(base_radius);
            let br = styled
                .value("border-bottom-right-radius")
                .map(|v| v.to_px())
                .unwrap_or(base_radius);
            let bl = styled
                .value("border-bottom-left-radius")
                .map(|v| v.to_px())
                .unwrap_or(base_radius);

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

fn render_content(
    list: &mut DisplayList,
    layout_box: &LayoutBox,
    image_resolver: Option<ImageResolver<'_>>,
) {
    if let Some(styled) = layout_box.get_styled_node() {
        let color = styled.color();
        let font_size = styled.value("font-size").map(|v| v.to_px()).unwrap_or(16.0);
        let bold = styled.value("font-weight").is_some_and(|v| match v {
            Value::Keyword(k) => matches!(k.to_ascii_lowercase().as_str(), "bold" | "bolder"),
            Value::Number(n) => *n >= 600.0,
            _ => false,
        });

        // If this node has direct text content
        if let crate::dom::NodeType::Text(ref raw_text) = styled.node.node_type {
            if raw_text.trim().is_empty() {
                return;
            }
            let transformed;
            let text: &str = match styled.value("text-transform") {
                Some(Value::Keyword(t)) if t.eq_ignore_ascii_case("uppercase") => {
                    transformed = raw_text.to_uppercase();
                    &transformed
                }
                Some(Value::Keyword(t)) if t.eq_ignore_ascii_case("lowercase") => {
                    transformed = raw_text.to_lowercase();
                    &transformed
                }
                _ => raw_text.as_str(),
            };
            let is_center = styled.lookup("text-align", "left")
                == crate::css::Value::Keyword("center".to_owned());
            let nowrap = matches!(styled.value("white-space"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("nowrap"));
            let ellipsis = matches!(styled.value("text-overflow"), Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("ellipsis"));
            let mut active_clip_right: Option<f32> = None;
            if ellipsis {
                let mut depth = 0usize;
                for item in list.items.iter().rev() {
                    match item {
                        DisplayItem::PopClip => depth += 1,
                        DisplayItem::PushClip { rect } => {
                            if depth == 0 {
                                active_clip_right = Some(rect.x + rect.width);
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                }
            }
            let avail_w = if let Some(cr) = active_clip_right {
                (cr - layout_box.dimensions.content.x).max(16.0)
            } else {
                (layout_box.dimensions.content.width + 1.5).max(40.0)
            };
            let lines = if nowrap {
                let mut s = text.to_owned();
                if ellipsis && crate::font::measure_text_styled(&s, font_size, bold).0 > avail_w {
                    while !s.is_empty()
                        && crate::font::measure_text_styled(&format!("{}...", s), font_size, bold).0
                            > avail_w
                    {
                        s.pop();
                    }
                    s.push_str("...");
                }
                vec![s]
            } else {
                crate::font::wrap_text_styled(text, font_size, avail_w, bold)
            };
            let (_, line_h) = crate::font::font_cell_size(font_size);

            for (line_idx, line) in lines.iter().enumerate() {
                let line_w = crate::font::measure_text_styled(line, font_size, bold).0;
                let text_x = if is_center {
                    layout_box.dimensions.content.x
                        + (layout_box.dimensions.content.width - line_w).max(0.0) / 2.0
                } else {
                    layout_box.dimensions.content.x
                };
                let text_y = layout_box.dimensions.content.y + (line_idx as f32 * line_h);

                if let Some(Value::Keyword(ts)) = styled.value("text-shadow") {
                    let ts_trim = ts.trim();
                    if !ts_trim.is_empty() && !ts_trim.eq_ignore_ascii_case("none") {
                        let mut nums = Vec::new();
                        for tok in ts_trim.split_whitespace() {
                            if let Some(px_s) = tok.strip_suffix("px") {
                                if let Ok(v) = px_s.parse::<f32>() {
                                    nums.push(v);
                                }
                            } else if tok == "0" {
                                nums.push(0.0);
                            }
                        }
                        let dx = nums.first().copied().unwrap_or(1.0);
                        let dy = nums.get(1).copied().unwrap_or(1.0);
                        list.push(DisplayItem::TextRun {
                            text: line.clone(),
                            x: text_x + dx,
                            y: text_y + dy,
                            color: Color::rgba(0, 0, 0, 110),
                            font_size,
                            bold,
                        });
                    }
                }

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
            } else if tag == "button" && layout_box.children.is_empty() {
                let btn_text = styled.node.text_content();
                if !btn_text.trim().is_empty() {
                    list.push(DisplayItem::TextRun {
                        text: btn_text.trim().to_owned(),
                        x: layout_box.dimensions.content.x + 8.0,
                        y: layout_box.dimensions.content.y + 8.0,
                        color,
                        font_size,
                        bold: true,
                    });
                }
            } else if tag == "input" || tag == "textarea" {
                if let Some(elem) = styled.node.element_data() {
                    let input_type = elem.get_attr("type").unwrap_or("text").to_ascii_lowercase();
                    if input_type == "hidden" {
                        return;
                    }
                    if input_type == "checkbox" || input_type == "radio" {
                        if elem.has_attr("checked") {
                            let bx = layout_box.dimensions.content;
                            list.push(DisplayItem::SolidColor {
                                rect: Rect::new(
                                    bx.x + 3.0,
                                    bx.y + 3.0,
                                    (bx.width - 6.0).max(4.0),
                                    (bx.height - 6.0).max(4.0),
                                ),
                                color: Color::CHROME_BLUE,
                            });
                        }
                        return;
                    }
                    let raw_val = elem.get_attr("value");
                    let is_submit = matches!(input_type.as_str(), "submit" | "button" | "reset");
                    let is_focused =
                        elem.has_attr("autofocus") || elem.has_attr("data-aero-focused");
                    if is_focused {
                        let bb = layout_box.dimensions.border_box();
                        let fc = Color::CHROME_BLUE;
                        list.push(DisplayItem::SolidColor {
                            rect: Rect::new(bb.x - 1.0, bb.y - 1.0, bb.width + 2.0, 2.0),
                            color: fc,
                        });
                        list.push(DisplayItem::SolidColor {
                            rect: Rect::new(
                                bb.x - 1.0,
                                bb.y + bb.height - 1.0,
                                bb.width + 2.0,
                                2.0,
                            ),
                            color: fc,
                        });
                        list.push(DisplayItem::SolidColor {
                            rect: Rect::new(bb.x - 1.0, bb.y - 1.0, 2.0, bb.height + 2.0),
                            color: fc,
                        });
                        list.push(DisplayItem::SolidColor {
                            rect: Rect::new(
                                bb.x + bb.width - 1.0,
                                bb.y - 1.0,
                                2.0,
                                bb.height + 2.0,
                            ),
                            color: fc,
                        });
                    }
                    let display_val = if input_type == "password" {
                        if let Some(v) = raw_val {
                            if !v.is_empty() {
                                "•".repeat(v.chars().count())
                            } else {
                                elem.get_attr("placeholder").unwrap_or("").to_owned()
                            }
                        } else {
                            elem.get_attr("placeholder").unwrap_or("").to_owned()
                        }
                    } else if input_type == "date" {
                        raw_val
                            .filter(|v| !v.is_empty())
                            .unwrap_or("YYYY-MM-DD")
                            .to_owned()
                    } else if input_type == "file" {
                        let chosen = raw_val
                            .filter(|v| !v.is_empty())
                            .unwrap_or("No file chosen");
                        format!("Choose File  {}", chosen)
                    } else {
                        raw_val
                            .filter(|v| !v.is_empty())
                            .or_else(|| elem.get_attr("placeholder"))
                            .unwrap_or(if is_submit { "Submit" } else { "" })
                            .to_owned()
                    };
                    if !display_val.is_empty() {
                        let has_val = raw_val.is_some_and(|v| !v.is_empty());
                        let text_col = if has_val || is_submit || input_type == "file" {
                            color
                        } else {
                            Color::TEXT_MUTED
                        };
                        let (tw, th) = crate::font::measure_text(&display_val, font_size);
                        let tx = if is_submit {
                            layout_box.dimensions.content.x
                                + (layout_box.dimensions.content.width - tw).max(0.0) * 0.5
                        } else {
                            layout_box.dimensions.content.x + 4.0
                        };
                        let ty = layout_box.dimensions.content.y
                            + (layout_box.dimensions.content.height - th).max(0.0) * 0.5;
                        // Render selection highlight if `data-aero-sel-start` / `data-aero-sel-end` are set
                        if let (Some(ss), Some(se)) = (
                            elem.get_attr("data-aero-sel-start")
                                .and_then(|v| v.parse::<usize>().ok()),
                            elem.get_attr("data-aero-sel-end")
                                .and_then(|v| v.parse::<usize>().ok()),
                        ) {
                            let char_count = display_val.chars().count();
                            let s0 = ss.min(se).min(char_count);
                            let s1 = ss.max(se).min(char_count);
                            if s1 > s0 {
                                let prefix: String = display_val.chars().take(s0).collect();
                                let selected: String =
                                    display_val.chars().skip(s0).take(s1 - s0).collect();
                                let x0 = tx + crate::font::measure_text(&prefix, font_size).0;
                                let sw = crate::font::measure_text(&selected, font_size).0.max(4.0);
                                list.push(DisplayItem::SolidColor {
                                    rect: Rect::new(x0, ty, sw, th.max(12.0)),
                                    color: Color::rgba(59, 130, 246, 96),
                                });
                            }
                        }
                        list.push(DisplayItem::TextRun {
                            text: display_val,
                            x: tx,
                            y: ty,
                            color: text_col,
                            font_size,
                            bold: is_submit || bold,
                        });
                        // Render IME composition preedit text with underline
                        if let Some(ime) = elem.get_attr("data-aero-ime-preedit") {
                            if !ime.is_empty() {
                                let (iw, _) = crate::font::measure_text(ime, font_size);
                                let ix = tx + tw + 1.0;
                                list.push(DisplayItem::TextRun {
                                    text: ime.to_owned(),
                                    x: ix,
                                    y: ty,
                                    color,
                                    font_size,
                                    bold: false,
                                });
                                list.push(DisplayItem::SolidColor {
                                    rect: Rect::new(ix, ty + th.max(12.0) - 1.0, iw.max(6.0), 1.5),
                                    color: Color::CHROME_BLUE,
                                });
                            }
                        }
                        if is_focused && !is_submit {
                            list.push(DisplayItem::SolidColor {
                                rect: Rect::new(tx + tw + 1.0, ty, 1.5, th.max(12.0)),
                                color,
                            });
                        }
                    }
                    if input_type == "date" {
                        let bx = layout_box.dimensions.content;
                        list.push(DisplayItem::TextRun {
                            text: "v".to_owned(),
                            x: (bx.x + bx.width - 14.0).max(bx.x + 2.0),
                            y: bx.y + (bx.height - 12.0).max(0.0) * 0.5,
                            color: Color::TEXT_MUTED,
                            font_size: 11.0,
                            bold: true,
                        });
                    }
                }
            } else if tag == "select" {
                let mut selected_label = String::new();
                for child in &styled.node.children {
                    if let Some(opt) = child.element_data() {
                        if opt.tag_name == "option"
                            && (opt.has_attr("selected") || selected_label.is_empty())
                        {
                            selected_label = child.text_content().trim().to_owned();
                            if opt.has_attr("selected") {
                                break;
                            }
                        }
                    }
                }
                let bx = layout_box.dimensions.content;
                if !selected_label.is_empty() {
                    let (_, th) = crate::font::measure_text(&selected_label, font_size);
                    list.push(DisplayItem::TextRun {
                        text: selected_label,
                        x: bx.x + 6.0,
                        y: bx.y + (bx.height - th).max(0.0) * 0.5,
                        color,
                        font_size,
                        bold,
                    });
                }
                list.push(DisplayItem::TextRun {
                    text: "v".to_owned(),
                    x: (bx.x + bx.width - 14.0).max(bx.x + 2.0),
                    y: bx.y + (bx.height - 12.0).max(0.0) * 0.5,
                    color: Color::TEXT_MUTED,
                    font_size: 11.0,
                    bold: true,
                });
            } else if tag == "svg" {
                let w = (layout_box.dimensions.content.width as usize).max(12);
                let h = (layout_box.dimensions.content.height as usize).max(12);
                let svg_surf = crate::media::ImageSurface::render_svg_node_with_color(
                    styled.node,
                    w,
                    h,
                    color,
                );
                list.push(DisplayItem::Image {
                    rect: layout_box.dimensions.content,
                    surface: svg_surf,
                });
            } else if tag == "img" {
                if let Some(elem) = styled.node.element_data() {
                    let src_opt = elem.src().or_else(|| {
                        elem.get_attr("srcset")
                            .and_then(|ss| ss.split(',').next())
                            .and_then(|first| first.split_whitespace().next())
                    });
                    if let Some(src) = src_opt {
                        if let Some(img) = resolve_image_source(src, image_resolver) {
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

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    surface: &mut [u32],
    sw: usize,
    sh: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Color,
) {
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

#[allow(clippy::too_many_arguments)]
fn is_inside_rounded_corners(
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    tl: i32,
    tr: i32,
    br: i32,
    bl: i32,
) -> bool {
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

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect_clipped(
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
    clip: Option<(i32, i32, i32, i32)>,
) {
    if w <= 0 || h <= 0 || color.a == 0 {
        return;
    }
    if tl <= 0 && tr <= 0 && br <= 0 && bl <= 0 {
        let (ax, ay, aw, ah) = apply_clip(x, y, w, h, clip);
        fill_rect(surface, sw, sh, ax, ay, aw, ah, color);
        return;
    }

    let max_r = (w / 2).min(h / 2);
    let tl = tl.min(max_r).max(0);
    let tr = tr.min(max_r).max(0);
    let br = br.min(max_r).max(0);
    let bl = bl.min(max_r).max(0);

    let (cx0, cy0, cx1, cy1) = clip.unwrap_or((0, 0, sw as i32, sh as i32));
    let x0 = cx0.max(0);
    let y0 = cy0.max(0);
    let x1 = cx1.min(sw as i32);
    let y1 = cy1.min(sh as i32);

    for cy in 0..h {
        let py = y + cy;
        if py < y0 || py >= y1 {
            continue;
        }

        for cx in 0..w {
            let px = x + cx;
            if px < x0 || px >= x1 {
                continue;
            }

            if is_inside_rounded_corners(cx, cy, w, h, tl, tr, br, bl) {
                let idx = py as usize * sw + px as usize;
                surface[idx] = blend_xrgb(surface[idx], color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_border_clipped(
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
    clip: Option<(i32, i32, i32, i32)>,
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

    let (cx0, cy0, cx1, cy1) = clip.unwrap_or((0, 0, sw as i32, sh as i32));
    let x0 = cx0.max(0);
    let y0 = cy0.max(0);
    let x1 = cx1.min(sw as i32);
    let y1 = cy1.min(sh as i32);

    for cy in 0..h {
        let py = y + cy;
        if py < y0 || py >= y1 {
            continue;
        }
        for cx in 0..w {
            let px = x + cx;
            if px < x0 || px >= x1 {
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
                && is_inside_rounded_corners(
                    cx - b_left,
                    cy - b_top,
                    inner_w,
                    inner_h,
                    tl_in,
                    tr_in,
                    br_in,
                    bl_in,
                );

            if !in_inner {
                let idx = py as usize * sw + px as usize;
                surface[idx] = blend_xrgb(surface[idx], color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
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
