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
        family: crate::font::GenericFontFamily,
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
        inset: bool,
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
    /// Pin subsequent items to the viewport (for `position: fixed`).
    PushFixed,
    /// Restore normal scroll offset.
    PopFixed,
    /// Apply dynamic `position: sticky` clamping against `[container_min_y, container_max_y]`.
    PushSticky {
        natural_y: f32,
        elem_h: f32,
        container_min_y: f32,
        container_max_y: f32,
        top_inset: Option<f32>,
        bottom_inset: Option<f32>,
    },
    /// Restore parent scroll offset after a sticky subtree.
    PopSticky,
    /// Apply CSS `backdrop-filter` to the destination surface under `rect`.
    BackdropFilter {
        rect: Rect,
        ops: Vec<aero_gfx::FilterOp>,
    },
    /// Push a rounded-rectangle clip (for `border-radius` + `overflow: hidden` or rounded images).
    PushRoundedClip {
        rect: Rect,
        radii: [f32; 4],
    },
    /// Pop the active rounded-rectangle clip.
    PopRoundedClip,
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
    pub node_boxes: Vec<(usize, Rect)>,
    pub hit_fixed: Vec<bool>,
    pub node_fixed: Vec<bool>,
    fixed_depth: u32,
}

impl DisplayList {
    pub fn new() -> Self {
        DisplayList {
            items: Vec::new(),
            hit_regions: Vec::new(),
            node_boxes: Vec::new(),
            hit_fixed: Vec::new(),
            node_fixed: Vec::new(),
            fixed_depth: 0,
        }
    }

    pub fn push(&mut self, item: DisplayItem) {
        match item {
            DisplayItem::PushFixed => self.fixed_depth = self.fixed_depth.saturating_add(1),
            DisplayItem::PopFixed => self.fixed_depth = self.fixed_depth.saturating_sub(1),
            _ => {}
        }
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

    /// Finds the topmost interactive hit action at viewport coordinate `(x, y_vp)` accounting for `position: fixed`.
    pub fn hit_test_action_vp(&self, x: f32, y_vp: f32, scroll_y: f32) -> Option<&HitAction> {
        for (idx, hr) in self.hit_regions.iter().enumerate().rev() {
            let is_fixed = self.hit_fixed.get(idx).copied().unwrap_or(false);
            let test_y = if is_fixed { y_vp } else { y_vp + scroll_y };
            if hr.rect.contains(x, test_y) {
                return Some(&hr.action);
            }
        }
        None
    }

    /// Finds the topmost element `NodeId` at document coordinate `(x, y_doc)`.
    pub fn hit_test_node(&self, x: f32, y_doc: f32) -> Option<usize> {
        for &(nid, rect) in self.node_boxes.iter().rev() {
            if rect.width > 0.0 && rect.height > 0.0 && rect.contains(x, y_doc) {
                return Some(nid);
            }
        }
        None
    }

    /// Finds the topmost element `NodeId` at viewport coordinate `(x, y_vp)` accounting for `position: fixed`.
    pub fn hit_test_node_vp(&self, x: f32, y_vp: f32, scroll_y: f32) -> Option<usize> {
        for (idx, &(nid, rect)) in self.node_boxes.iter().enumerate().rev() {
            let is_fixed = self.node_fixed.get(idx).copied().unwrap_or(false);
            let test_y = if is_fixed { y_vp } else { y_vp + scroll_y };
            if rect.width > 0.0 && rect.height > 0.0 && rect.contains(x, test_y) {
                return Some(nid);
            }
        }
        None
    }

    /// Rasterizes all display items into the target 32-bit XRGB pixel surface with viewport culling.
    pub fn paint(&self, surface: &mut [u32], surface_w: usize, surface_h: usize, scroll_y: f32) {
        self.paint_internal(surface, surface_w, surface_h, surface_h, scroll_y, 0.0, 0);
    }

    /// Returns `true` when the display list contains `position: fixed` or `position: sticky` layers.
    pub fn has_fixed_or_sticky_layers(&self) -> bool {
        self.items
            .iter()
            .any(|i| matches!(i, DisplayItem::PushFixed | DisplayItem::PushSticky { .. }))
    }

    /// Computes the viewport `[y0, y1)` pixel band occupied by fixed/sticky overlay layers.
    pub fn fixed_sticky_band(&self, viewport_h: usize, scroll_y: f32) -> Option<(usize, usize)> {
        let mut scroll_stack: Vec<f32> = vec![scroll_y];
        let mut depth = 0usize;
        let sh_f = viewport_h as f32;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        for item in &self.items {
            let eff_scroll_y = *scroll_stack.last().unwrap_or(&scroll_y);
            match item {
                DisplayItem::PushFixed => {
                    depth += 1;
                    scroll_stack.push(0.0);
                }
                DisplayItem::PopFixed => {
                    depth = depth.saturating_sub(1);
                    if scroll_stack.len() > 1 {
                        scroll_stack.pop();
                    }
                }
                DisplayItem::PushSticky {
                    natural_y,
                    elem_h,
                    container_min_y,
                    container_max_y,
                    top_inset,
                    bottom_inset,
                } => {
                    depth += 1;
                    let parent_scroll = *scroll_stack.last().unwrap_or(&scroll_y);
                    let sticky_doc_y = if let Some(top) = top_inset {
                        let min_clamp = *natural_y;
                        let max_clamp = (*container_max_y - *elem_h).max(min_clamp);
                        (parent_scroll + *top).clamp(min_clamp, max_clamp)
                    } else if let Some(bot) = bottom_inset {
                        let min_clamp = *container_min_y;
                        let max_clamp = *natural_y;
                        (parent_scroll + sh_f - *bot - *elem_h).clamp(min_clamp, max_clamp)
                    } else {
                        *natural_y
                    };
                    scroll_stack.push(parent_scroll - (sticky_doc_y - *natural_y));
                }
                DisplayItem::PopSticky => {
                    depth = depth.saturating_sub(1);
                    if scroll_stack.len() > 1 {
                        scroll_stack.pop();
                    }
                }
                DisplayItem::SolidColor { rect, .. }
                | DisplayItem::RoundedRect { rect, .. }
                | DisplayItem::Border { rect, .. }
                | DisplayItem::LinearGradient { rect, .. }
                | DisplayItem::GradientRect { rect, .. }
                | DisplayItem::ApplyFilter { rect, .. }
                | DisplayItem::BackdropFilter { rect, .. }
                | DisplayItem::Image { rect, .. } => {
                    if depth > 0 {
                        let y0 = round_i32(rect.y - eff_scroll_y);
                        let y1 = round_i32(rect.y - eff_scroll_y + rect.height);
                        min_y = min_y.min(y0);
                        max_y = max_y.max(y1);
                    }
                }
                DisplayItem::BoxShadow {
                    rect,
                    dy,
                    blur,
                    spread,
                    ..
                } => {
                    if depth > 0 {
                        let pad = round_i32(*blur + *spread + dy.abs()) + 1;
                        let y0 = round_i32(rect.y - eff_scroll_y) - pad;
                        let y1 = round_i32(rect.y - eff_scroll_y + rect.height) + pad;
                        min_y = min_y.min(y0);
                        max_y = max_y.max(y1);
                    }
                }
                DisplayItem::TextRun { y, font_size, .. } => {
                    if depth > 0 {
                        let y0 = round_i32(*y - eff_scroll_y);
                        let y1 = y0 + round_i32((*font_size * 1.5).max(20.0));
                        min_y = min_y.min(y0);
                        max_y = max_y.max(y1);
                    }
                }
                DisplayItem::PushClip { .. }
                | DisplayItem::PopClip
                | DisplayItem::PushRoundedClip { .. }
                | DisplayItem::PopRoundedClip => {}
            }
        }
        let y0 = min_y.clamp(0, viewport_h as i32) as usize;
        let y1 = max_y.clamp(0, viewport_h as i32) as usize;
        (y1 > y0).then_some((y0, y1))
    }

    /// Rasterizes either non-fixed document flow items (`fixed_only == false`) or fixed/sticky items (`fixed_only == true`)
    /// into a sub-band shifted vertically by `y_shift`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_layer_band(
        &self,
        surface: &mut [u32],
        surface_w: usize,
        surface_h: usize,
        viewport_h: usize,
        scroll_y: f32,
        y_shift: f32,
        fixed_only: bool,
    ) {
        self.paint_internal(
            surface,
            surface_w,
            surface_h,
            viewport_h,
            scroll_y,
            y_shift,
            if fixed_only { 2 } else { 1 },
        );
    }

    // layer_mode: 0 = all, 1 = flow only, 2 = fixed/sticky only
    #[allow(clippy::too_many_arguments)]
    fn paint_internal(
        &self,
        surface: &mut [u32],
        surface_w: usize,
        surface_h: usize,
        viewport_h: usize,
        scroll_y: f32,
        y_shift: f32,
        layer_mode: u8,
    ) {
        let mut clip_stack: Vec<(i32, i32, i32, i32)> = Vec::new();
        let mut rounded_clip_stack: Vec<(Rect, [f32; 4])> = Vec::new();
        let mut scroll_stack: Vec<f32> = vec![scroll_y];
        let mut fixed_depth = 0usize;
        let sh_f = surface_h as f32;
        let vp_h_f = viewport_h as f32;
        for item in &self.items {
            let eff_scroll_y = *scroll_stack.last().unwrap_or(&scroll_y) + y_shift;
            // Fast viewport culling for off-screen primitives
            let visible = match item {
                DisplayItem::SolidColor { rect, .. }
                | DisplayItem::RoundedRect { rect, .. }
                | DisplayItem::Border { rect, .. }
                | DisplayItem::LinearGradient { rect, .. }
                | DisplayItem::BoxShadow { rect, .. }
                | DisplayItem::GradientRect { rect, .. }
                | DisplayItem::ApplyFilter { rect, .. }
                | DisplayItem::BackdropFilter { rect, .. }
                | DisplayItem::Image { rect, .. } => {
                    let sy = rect.y - eff_scroll_y;
                    sy + rect.height >= 0.0 && sy <= sh_f
                }
                DisplayItem::TextRun { y, font_size, .. } => {
                    let sy = *y - eff_scroll_y;
                    sy + (*font_size * 1.5).max(20.0) >= 0.0 && sy <= sh_f
                }
                DisplayItem::PushClip { .. }
                | DisplayItem::PopClip
                | DisplayItem::PushRoundedClip { .. }
                | DisplayItem::PopRoundedClip
                | DisplayItem::PushFixed
                | DisplayItem::PopFixed
                | DisplayItem::PushSticky { .. }
                | DisplayItem::PopSticky => true,
            };
            if !visible {
                continue;
            }
            let active_clip = clip_stack.last().copied();
            let skip_for_layer = match layer_mode {
                1 => fixed_depth > 0,
                2 => fixed_depth == 0,
                _ => false,
            };
            match item {
                DisplayItem::PushFixed => {
                    fixed_depth += 1;
                    scroll_stack.push(0.0);
                }
                DisplayItem::PopFixed => {
                    fixed_depth = fixed_depth.saturating_sub(1);
                    if scroll_stack.len() > 1 {
                        scroll_stack.pop();
                    }
                }
                DisplayItem::PushSticky {
                    natural_y,
                    elem_h,
                    container_min_y,
                    container_max_y,
                    top_inset,
                    bottom_inset,
                } => {
                    fixed_depth += 1;
                    let parent_scroll = *scroll_stack.last().unwrap_or(&scroll_y);
                    let sticky_doc_y = if let Some(top) = top_inset {
                        let min_clamp = *natural_y;
                        let max_clamp = (*container_max_y - *elem_h).max(min_clamp);
                        (parent_scroll + *top).clamp(min_clamp, max_clamp)
                    } else if let Some(bot) = bottom_inset {
                        let min_clamp = *container_min_y;
                        let max_clamp = *natural_y;
                        (parent_scroll + vp_h_f - *bot - *elem_h).clamp(min_clamp, max_clamp)
                    } else {
                        *natural_y
                    };
                    let delta = sticky_doc_y - *natural_y;
                    scroll_stack.push(parent_scroll - delta);
                }
                DisplayItem::PopSticky => {
                    fixed_depth = fixed_depth.saturating_sub(1);
                    if scroll_stack.len() > 1 {
                        scroll_stack.pop();
                    }
                }
                DisplayItem::PushClip { rect } => {
                    let cx0 = round_i32(rect.x).max(0);
                    let cy0 = round_i32(rect.y - eff_scroll_y).max(0);
                    let cx1 = round_i32(rect.x + rect.width).min(surface_w as i32);
                    let cy1 =
                        round_i32((rect.y - eff_scroll_y) + rect.height).min(surface_h as i32);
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
                DisplayItem::PushRoundedClip { rect, radii } => {
                    let srect = Rect::new(rect.x, rect.y - eff_scroll_y, rect.width, rect.height);
                    rounded_clip_stack.push((srect, *radii));
                }
                DisplayItem::PopRoundedClip => {
                    rounded_clip_stack.pop();
                }
                _ if skip_for_layer => {}
                DisplayItem::Image { rect, surface: img } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - eff_scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    let (ax, ay, aw, ah) = apply_clip(rx, ry, rw, rh, active_clip);
                    if aw > 0 && ah > 0 && img.width > 0 && img.height > 0 && rw > 0 && rh > 0 {
                        if active_clip.is_none() && rounded_clip_stack.is_empty() {
                            img.blit_scaled(surface, surface_w, surface_h, rx, ry, rw, rh);
                        } else {
                            let rclip = rounded_clip_stack.last().copied();
                            let x0 = ax.max(0) as usize;
                            let y0 = ay.max(0) as usize;
                            let x1 = ((ax + aw) as usize).min(surface_w);
                            let y1 = ((ay + ah) as usize).min(surface_h);
                            let iw = img.width as f32;
                            let ih = img.height as f32;
                            let rw_f = rw as f32;
                            let rh_f = rh as f32;
                            for py in y0..y1 {
                                let sy = (((py as i32 - ry) as f32 + 0.5) * ih / rh_f) as usize;
                                if sy >= img.height {
                                    continue;
                                }
                                for px in x0..x1 {
                                    if let Some((rrect, radii)) = rclip {
                                        if !point_in_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, rrect, radii) {
                                            continue;
                                        }
                                    }
                                    let sx = (((px as i32 - rx) as f32 + 0.5) * iw / rw_f) as usize;
                                    if sx >= img.width {
                                        continue;
                                    }
                                    let src = img.pixels[sy * img.width + sx];
                                    let sa = ((src >> 24) & 0xff) as u8;
                                    if sa == 255 {
                                        surface[py * surface_w + px] = src;
                                    } else if sa > 0 {
                                        let fg = aero_gfx::Rgba8::new(
                                            ((src >> 16) & 0xff) as u8,
                                            ((src >> 8) & 0xff) as u8,
                                            (src & 0xff) as u8,
                                            sa,
                                        );
                                        surface[py * surface_w + px] = aero_gfx::blend_pixel_mode(
                                            surface[py * surface_w + px],
                                            fg,
                                            1.0,
                                            aero_gfx::BlendMode::Normal,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                DisplayItem::GradientRect { rect, kind } => {
                    let rx = round_i32(rect.x).max(0) as usize;
                    let ry = round_i32(rect.y - eff_scroll_y).max(0) as usize;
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
                    let ry = round_i32(rect.y - eff_scroll_y).max(0) as usize;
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
                    inset,
                } => {
                    let gfx_col = aero_gfx::Rgba8::new(color.r, color.g, color.b, color.a);
                    if *inset {
                        aero_gfx::render_inset_box_shadow(
                            surface,
                            surface_w,
                            surface_h,
                            rect.x,
                            rect.y - eff_scroll_y,
                            rect.width,
                            rect.height,
                            *dx,
                            *dy,
                            *blur,
                            *spread,
                            *radius,
                            gfx_col,
                        );
                    } else {
                        aero_gfx::render_box_shadow(
                            surface,
                            surface_w,
                            surface_h,
                            rect.x,
                            rect.y - eff_scroll_y,
                            rect.width,
                            rect.height,
                            *dx,
                            *dy,
                            *blur,
                            *spread,
                            *radius,
                            gfx_col,
                        );
                    }
                }
                DisplayItem::SolidColor { rect, color } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - eff_scroll_y);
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
                    let ry = round_i32(rect.y - eff_scroll_y);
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
                    let ry = round_i32(rect.y - eff_scroll_y);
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
                    family,
                } => {
                    let px = round_i32(*x);
                    let py = round_i32(*y - eff_scroll_y);

                    crate::font::render_text_clipped_family(
                        surface,
                        surface_w,
                        surface_h,
                        px,
                        py,
                        text,
                        *color,
                        *font_size,
                        *bold,
                        *family,
                        active_clip,
                    );
                }
                DisplayItem::LinearGradient {
                    rect,
                    top_color,
                    bottom_color,
                } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - eff_scroll_y);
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
                DisplayItem::BackdropFilter { rect, ops } => {
                    let rx = round_i32(rect.x);
                    let ry = round_i32(rect.y - eff_scroll_y);
                    let rw = round_i32(rect.width).max(0);
                    let rh = round_i32(rect.height).max(0);
                    let (ax, ay, aw, ah) = apply_clip(rx, ry, rw, rh, active_clip);
                    if aw > 0 && ah > 0 && !ops.is_empty() {
                        let w_u = aw as usize;
                        let h_u = ah as usize;
                        let x0 = ax.max(0) as usize;
                        let y0 = ay.max(0) as usize;
                        let copy_w = w_u.min(surface_w.saturating_sub(x0));
                        let copy_h = h_u.min(surface_h.saturating_sub(y0));
                        if copy_w > 0 && copy_h > 0 {
                            let mut region = vec![0u32; copy_w * copy_h];
                            for row in 0..copy_h {
                                let src_off = (y0 + row) * surface_w + x0;
                                let dst_off = row * copy_w;
                                region[dst_off..dst_off + copy_w]
                                    .copy_from_slice(&surface[src_off..src_off + copy_w]);
                            }
                            aero_gfx::apply_filters_rgba(&mut region, copy_w, copy_h, ops);
                            for row in 0..copy_h {
                                let src_off = row * copy_w;
                                let dst_off = (y0 + row) * surface_w + x0;
                                surface[dst_off..dst_off + copy_w]
                                    .copy_from_slice(&region[src_off..src_off + copy_w]);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Generates a display list from the computed layout box tree.
pub fn build_display_list(layout_root: &LayoutBox) -> DisplayList {
    let mut list = DisplayList::new();
    let root_box = layout_root.dimensions.border_box();
    render_layout_box(
        &mut list,
        layout_root,
        None,
        (root_box.y, root_box.y + root_box.height),
    );
    list
}

/// Generates a display list with an external image resolver for `<img src="https://...">` and CSS `url(...)`.
pub fn build_display_list_with_images(
    layout_root: &LayoutBox,
    image_resolver: ImageResolver<'_>,
) -> DisplayList {
    let mut list = DisplayList::new();
    let root_box = layout_root.dimensions.border_box();
    render_layout_box(
        &mut list,
        layout_root,
        Some(image_resolver),
        (root_box.y, root_box.y + root_box.height),
    );
    list
}

fn parse_clip_box(styled: &crate::style::StyledNode<'_>, bbox: Rect) -> Option<Rect> {
    if let Some(Value::Keyword(cp)) = styled.value("clip-path") {
        let cpl = cp.trim().to_ascii_lowercase();
        if let Some(inner) = cpl.strip_prefix("inset(").and_then(|s| s.strip_suffix(')')) {
            let before_round = inner.split("round").next().unwrap_or(inner).trim();
            let parse_edge = |tok: &str, dim: f32| -> Option<f32> {
                let t = tok.trim();
                if let Some(pct) = t.strip_suffix('%') {
                    pct.parse::<f32>().ok().map(|v| (v / 100.0) * dim)
                } else if let Some(px) = t.strip_suffix("px") {
                    px.parse::<f32>().ok()
                } else if t == "0" {
                    Some(0.0)
                } else {
                    None
                }
            };
            let toks: Vec<&str> = before_round.split_whitespace().take(4).collect();
            if !toks.is_empty() {
                if let Some(top) = parse_edge(toks[0], bbox.height) {
                    let right = toks.get(1).and_then(|t| parse_edge(t, bbox.width)).unwrap_or_else(|| parse_edge(toks[0], bbox.width).unwrap_or(top));
                    let bottom = toks.get(2).and_then(|t| parse_edge(t, bbox.height)).unwrap_or(top);
                    let left = toks.get(3).and_then(|t| parse_edge(t, bbox.width)).unwrap_or(right);
                    return Some(Rect::new(
                        bbox.x + left,
                        bbox.y + top,
                        (bbox.width - left - right).max(0.0),
                        (bbox.height - top - bottom).max(0.0),
                    ));
                }
            }
        }
    }
    if let Some(Value::Keyword(cl)) = styled.value("clip") {
        let lower = cl.trim().to_ascii_lowercase();
        if let Some(inner) = lower
            .strip_prefix("rect(")
            .and_then(|s| s.strip_suffix(')'))
        {
            let nums: Vec<f32> = inner
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.trim_end_matches("px").parse::<f32>().ok())
                .collect();
            if nums.len() == 4 {
                return Some(Rect::new(
                    bbox.x + nums[3],
                    bbox.y + nums[0],
                    (nums[1] - nums[3]).max(0.0),
                    (nums[2] - nums[0]).max(0.0),
                ));
            }
        }
    }
    None
}

fn render_layout_box(
    list: &mut DisplayList,
    layout_box: &LayoutBox,
    image_resolver: Option<ImageResolver<'_>>,
    container_y_bounds: (f32, f32),
) {
    let styled = layout_box.get_styled_node();
    let bbox = layout_box.dimensions.border_box();
    let css_clip = styled.and_then(|s| parse_clip_box(s, bbox));
    if styled.is_some_and(|s| s.opacity() <= 0.0) {
        return;
    }
    let is_vis_hidden = styled.is_some_and(|s| s.visibility_hidden());
    if let Some(cr) = css_clip {
        if cr.width <= 0.0 || cr.height <= 0.0 {
            return;
        }
    }

    let pos_mode = styled
        .map(|s| s.position())
        .unwrap_or(crate::style::Position::Static);
    let is_fixed = pos_mode == crate::style::Position::Fixed;
    let is_elem_fixed = is_fixed || list.fixed_depth > 0;

    // Record interactive hit region for links, inputs, textareas, and buttons
    if !is_vis_hidden {
        if let Some(s) = styled {
        if let Some(elem) = s.node.element_data() {
            let bbox = layout_box.dimensions.border_box();
            list.node_boxes.push((s.id.0 as usize, bbox));
            list.node_fixed.push(is_elem_fixed);
            if bbox.width > 0.0 && bbox.height > 0.0 {
                if elem.tag_name == "a" {
                    if let Some(href) = elem.href() {
                        if !href.is_empty() && href != "#" {
                            list.hit_regions.push(HitRegion {
                                rect: bbox,
                                action: HitAction::Link(href.to_owned()),
                            });
                            list.hit_fixed.push(is_elem_fixed);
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
                        list.hit_fixed.push(is_elem_fixed);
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
                        list.hit_fixed.push(is_elem_fixed);
                    }
                } else if elem.tag_name == "button" {
                    list.hit_regions.push(HitRegion {
                        rect: bbox,
                        action: HitAction::SubmitButton { form_action: None },
                    });
                    list.hit_fixed.push(is_elem_fixed);
                }
            }
        }
        }
    }

    let is_sticky = pos_mode == crate::style::Position::Sticky;
    if is_fixed {
        list.push(DisplayItem::PushFixed);
    } else if is_sticky {
        let top_inset = styled.and_then(|s| s.value("top")).map(|v| v.to_px());
        let bottom_inset = styled.and_then(|s| s.value("bottom")).map(|v| v.to_px());
        list.push(DisplayItem::PushSticky {
            natural_y: bbox.y,
            elem_h: bbox.height,
            container_min_y: container_y_bounds.0,
            container_max_y: container_y_bounds.1,
            top_inset,
            bottom_inset,
        });
    }

    if let Some(cr) = css_clip {
        list.push(DisplayItem::PushClip { rect: cr });
    }

    // CSS Overflow §3.2: overflow on html/body propagates to the viewport rather than
    // clipping descendants to the (potentially 0-height) html/body border/padding box.
    let is_viewport_root = styled.is_some_and(|s| match &s.node.node_type {
        crate::dom::NodeType::Document => true,
        crate::dom::NodeType::Element(el) => matches!(el.tag_name.as_str(), "html" | "body"),
        _ => false,
    });
    let clips = !is_viewport_root
        && styled.is_some_and(|s| {
            matches!(
                s.overflow(),
                crate::style::Overflow::Hidden
                    | crate::style::Overflow::Scroll
                    | crate::style::Overflow::Auto
            )
        });

    if !is_vis_hidden {
        if let Some(s) = styled {
            if let Some(Value::Keyword(bf)) = s
                .value("backdrop-filter")
                .or_else(|| s.value("-webkit-backdrop-filter"))
            {
                let ops = parse_css_filter(bf);
                if !ops.is_empty() {
                    list.push(DisplayItem::BackdropFilter { rect: bbox, ops });
                }
            }
        }
        render_background(list, layout_box, image_resolver);
        render_borders(list, layout_box);
    }

    let mut pushed_rounded_clip = false;
    if clips {
        let pbox = layout_box.dimensions.padding_box();
        list.push(DisplayItem::PushClip { rect: pbox });
        if let Some(s) = styled {
            let radii = resolve_border_radii(s, pbox);
            if radii.iter().any(|&r| r > 0.5) {
                list.push(DisplayItem::PushRoundedClip { rect: pbox, radii });
                pushed_rounded_clip = true;
            }
        }
    }

    if !is_vis_hidden {
        render_content(list, layout_box, image_resolver);
    }

    let child_bounds = (bbox.y, bbox.y + bbox.height);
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
            render_layout_box(
                list,
                &layout_box.children[idx],
                image_resolver,
                child_bounds,
            );
        }
    } else {
        for child in &layout_box.children {
            render_layout_box(list, child, image_resolver, child_bounds);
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
        if pushed_rounded_clip {
            list.push(DisplayItem::PopRoundedClip);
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

    if css_clip.is_some() {
        if pushed_rounded_clip {
            list.push(DisplayItem::PopRoundedClip);
        }
        list.push(DisplayItem::PopClip);
    }
    if is_fixed {
        list.push(DisplayItem::PopFixed);
    } else if is_sticky {
        list.push(DisplayItem::PopSticky);
    }
}

fn render_background(
    list: &mut DisplayList,
    layout_box: &LayoutBox,
    image_resolver: Option<ImageResolver<'_>>,
) {
    if let Some(styled) = layout_box.get_styled_node() {
        let border_box = layout_box.dimensions.border_box();
        let radius_ref = border_box.width.min(border_box.height);
        let resolve_radius = |v: &Value| -> f32 {
            match v {
                Value::Length(pct, crate::css::Unit::Percent) => ((*pct / 100.0) * radius_ref).max(0.0),
                _ => v.to_px().max(0.0),
            }
        };
        let base_radius = styled
            .value("border-radius")
            .map(&resolve_radius)
            .unwrap_or(0.0);

        let current_color = styled.color();
        let parsed_shadows = match styled.value("box-shadow") {
            Some(Value::Keyword(bs)) => parse_box_shadows(bs, current_color),
            _ => Vec::new(),
        };

        // CSS Backgrounds & Borders Level 3 §7.1: outer shadows paint behind background,
        // with the first shadow in the list on top (reverse order).
        for sh in parsed_shadows.iter().rev() {
            if !sh.inset && sh.color.a > 0 {
                list.push(DisplayItem::BoxShadow {
                    rect: border_box,
                    dx: sh.dx,
                    dy: sh.dy,
                    blur: sh.blur,
                    spread: sh.spread,
                    radius: base_radius,
                    color: sh.color,
                    inset: false,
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

        let mask_url = styled
            .value("mask-image")
            .or_else(|| styled.value("-webkit-mask-image"))
            .or_else(|| styled.value("mask"))
            .and_then(|v| match v {
                Value::Keyword(s) | Value::Text(s) => extract_css_url(s),
                _ => None,
            });
        let mask_img = mask_url.and_then(|u| resolve_image_source(u, image_resolver));

        if let Some(mimg) = mask_img {
            let tint = styled
                .background_color()
                .filter(|c| c.a > 0)
                .unwrap_or_else(|| styled.color());
            let mut tinted_pixels = Vec::with_capacity(mimg.pixels.len());
            for &px in &mimg.pixels {
                let ma = (px >> 24) & 0xff;
                let a = ((ma * tint.a as u32) / 255) as u8;
                tinted_pixels.push(
                    ((a as u32) << 24)
                        | ((tint.r as u32) << 16)
                        | ((tint.g as u32) << 8)
                        | (tint.b as u32),
                );
            }
            let tinted = crate::media::ImageSurface {
                width: mimg.width,
                height: mimg.height,
                pixels: tinted_pixels,
            };
            list.push(DisplayItem::Image {
                rect: border_box,
                surface: tinted,
            });
        } else if let Some(bg_color) = styled.background_color() {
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
        // CSS Backgrounds §3.1: comma-separated layers paint back-to-front (last layer on bottom, first on top).
        if let Some(Value::Keyword(bg_img)) = styled.value("background-image") {
            let layers = split_top_level_tokens(bg_img, ',');
            for layer in layers.iter().rev() {
                let layer_trim = layer.trim();
                if layer_trim.is_empty() || layer_trim.eq_ignore_ascii_case("none") {
                    continue;
                }
                let lower = layer_trim.to_ascii_lowercase();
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
                } else if let Some(url_str) = extract_css_url(layer_trim) {
                    if let Some(img) = resolve_image_source(url_str, image_resolver) {
                        emit_background_image(list, styled, border_box, img);
                    }
                }
            }
        }

        // Inset shadows paint on top of the element's background (first shadow on top).
        for sh in parsed_shadows.iter().rev() {
            if sh.inset && sh.color.a > 0 {
                list.push(DisplayItem::BoxShadow {
                    rect: border_box,
                    dx: sh.dx,
                    dy: sh.dy,
                    blur: sh.blur,
                    spread: sh.spread,
                    radius: base_radius,
                    color: sh.color,
                    inset: true,
                });
            }
        }
    }
}

struct ParsedBoxShadow {
    dx: f32,
    dy: f32,
    blur: f32,
    spread: f32,
    color: Color,
    inset: bool,
}

fn split_top_level_tokens(s: &str, delim: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if (c == delim || (delim == ' ' && c.is_ascii_whitespace())) && depth == 0 => {
                let piece = s[start..i].trim();
                if !piece.is_empty() {
                    parts.push(piece.to_owned());
                }
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail.to_owned());
    }
    parts
}

fn parse_box_shadows(raw: &str, current_color: Color) -> Vec<ParsedBoxShadow> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for layer in split_top_level_tokens(trimmed, ',') {
        let mut inset = false;
        let mut lengths: Vec<f32> = Vec::new();
        let mut color: Option<Color> = None;
        for tok in split_top_level_tokens(&layer, ' ') {
            if tok.eq_ignore_ascii_case("inset") {
                inset = true;
            } else if tok.eq_ignore_ascii_case("currentcolor") {
                color = Some(current_color);
            } else if tok == "0"
                || tok
                    .strip_suffix("px")
                    .or_else(|| tok.strip_suffix("rem"))
                    .or_else(|| tok.strip_suffix("em"))
                    .is_some_and(|n| n.trim().parse::<f32>().is_ok())
            {
                let v = crate::css::CssParser::parse_value_from_str(&tok).to_px();
                lengths.push(v);
            } else if let Value::ColorValue(c) = crate::css::CssParser::parse_value_from_str(&tok) {
                color = Some(c);
            }
        }
        if lengths.len() >= 2 {
            out.push(ParsedBoxShadow {
                dx: lengths[0],
                dy: lengths[1],
                blur: lengths.get(2).copied().unwrap_or(0.0).max(0.0),
                spread: lengths.get(3).copied().unwrap_or(0.0),
                color: color.unwrap_or(current_color),
                inset,
            });
        }
    }
    out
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

            let border_box = layout_box.dimensions.border_box();
            let radius_ref = border_box.width.min(border_box.height);
            let resolve_radius = |v: &Value| -> f32 {
                match v {
                    Value::Length(pct, crate::css::Unit::Percent) => ((*pct / 100.0) * radius_ref).max(0.0),
                    _ => v.to_px().max(0.0),
                }
            };
            let base_radius = styled
                .value("border-radius")
                .map(&resolve_radius)
                .unwrap_or(0.0);

            let tl = styled
                .value("border-top-left-radius")
                .map(&resolve_radius)
                .unwrap_or(base_radius);
            let tr = styled
                .value("border-top-right-radius")
                .map(&resolve_radius)
                .unwrap_or(base_radius);
            let br = styled
                .value("border-bottom-right-radius")
                .map(&resolve_radius)
                .unwrap_or(base_radius);
            let bl = styled
                .value("border-bottom-left-radius")
                .map(&resolve_radius)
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

        // Paint CSS `outline` or default `:focus-visible` focus ring
        let outline_none = styled
            .value("outline-style")
            .is_some_and(|v| matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("none")))
            || styled
                .value("outline")
                .is_some_and(|v| matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("none") || k == "0"));
        let is_focus_vis = styled.arena.focus_visible && styled.arena.focused_node == Some(styled.id);
        let explicit_ow = styled
            .value("outline-width")
            .map(|v| v.to_px())
            .filter(|&w| w > 0.0);
        if !outline_none && (explicit_ow.is_some() || is_focus_vis) {
            let ow = explicit_ow.unwrap_or(2.0);
            let offset = styled
                .value("outline-offset")
                .map(|v| v.to_px())
                .unwrap_or(1.0);
            let ocol = match styled.value("outline-color") {
                Some(Value::ColorValue(c)) => *c,
                _ => Color::rgba(11, 87, 208, 255),
            };
            let bb = layout_box.dimensions.border_box();
            let pad = ow + offset;
            let ring_rect = crate::layout::Rect {
                x: bb.x - pad,
                y: bb.y - pad,
                width: bb.width + pad * 2.0,
                height: bb.height + pad * 2.0,
            };
            let r = styled
                .value("border-radius")
                .map(|v| (v.to_px() + pad).max(2.0))
                .unwrap_or(3.0);
            list.push(DisplayItem::Border {
                rect: ring_rect,
                color: ocol,
                top: ow,
                right: ow,
                bottom: ow,
                left: ow,
                tl: r,
                tr: r,
                br: r,
                bl: r,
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

        // If this node has direct text content (including ::before / ::after pseudo-element content)
        if let Some(node_text) = styled.text_str() {
            let raw_text = layout_box.fragment_text.as_deref().unwrap_or(node_text);
            if raw_text.trim().is_empty() {
                return;
            }
            let preserve_nl = matches!(
                styled.value("white-space"),
                Some(Value::Keyword(k)) if matches!(k.to_ascii_lowercase().as_str(), "pre" | "pre-wrap" | "pre-line" | "break-spaces")
            );
            let collapsed_buf;
            let norm_text: &str = if preserve_nl {
                raw_text
            } else {
                collapsed_buf = crate::font::collapse_html_whitespace(raw_text);
                &collapsed_buf
            };
            let transformed;
            let text: &str = match styled.value("text-transform") {
                Some(Value::Keyword(t)) if t.eq_ignore_ascii_case("uppercase") => {
                    transformed = norm_text.to_uppercase();
                    &transformed
                }
                Some(Value::Keyword(t)) if t.eq_ignore_ascii_case("lowercase") => {
                    transformed = norm_text.to_lowercase();
                    &transformed
                }
                _ => norm_text,
            };
            let is_rtl = matches!(
                styled.lookup("direction", "ltr"),
                Value::Keyword(ref k) if k.eq_ignore_ascii_case("rtl")
            );
            let align_kw = match styled.value("text-align") {
                Some(Value::Keyword(k)) => k.to_ascii_lowercase(),
                _ => {
                    if is_rtl {
                        "right".to_owned()
                    } else {
                        "left".to_owned()
                    }
                }
            };
            let is_center = align_kw == "center";
            let is_right = align_kw == "right"
                || (align_kw == "end" && !is_rtl)
                || (align_kw == "start" && is_rtl);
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
                (cr - layout_box.dimensions.content.x).max(1.0)
            } else {
                (layout_box.dimensions.content.width + 1.5).max(1.0)
            };
            let fam = crate::font::classify_font_family(styled.value("font-family"));
            let clamp_n = styled
                .value("-webkit-line-clamp")
                .or_else(|| styled.value("line-clamp"))
                .and_then(|v| match v {
                    Value::Number(n) if *n >= 1.0 => Some(*n as usize),
                    Value::Keyword(k) => k.trim().parse::<usize>().ok().filter(|n| *n >= 1),
                    _ => None,
                });
            let mut lines = if nowrap
                || (!text.contains('\n')
                    && crate::font::measure_text_family(text, font_size, bold, fam).0 <= avail_w)
            {
                let mut s = text.to_owned();
                if ellipsis && crate::font::measure_text_family(&s, font_size, bold, fam).0 > avail_w {
                    while !s.is_empty()
                        && crate::font::measure_text_family(&format!("{}...", s), font_size, bold, fam).0
                            > avail_w
                    {
                        s.pop();
                    }
                    s.push_str("...");
                }
                vec![s]
            } else {
                crate::font::wrap_text_family(text, font_size, avail_w, bold, fam)
            };
            if let Some(n) = clamp_n {
                if lines.len() > n {
                    lines.truncate(n);
                    if let Some(last) = lines.last_mut() {
                        while !last.is_empty()
                            && crate::font::measure_text_family(&format!("{}...", last), font_size, bold, fam).0
                                > avail_w
                        {
                            last.pop();
                        }
                        last.push_str("...");
                    }
                }
            }
            let default_lh = crate::font::font_cell_size(font_size).1;
            let line_h = styled.explicit_line_height(font_size).unwrap_or(default_lh);
            let half_leading = ((line_h - default_lh) * 0.5).max(0.0);

            for (line_idx, line) in lines.iter().enumerate() {
                let line_w = crate::font::measure_text_family(line, font_size, bold, fam).0;
                let text_x = if is_center {
                    layout_box.dimensions.content.x
                        + (layout_box.dimensions.content.width - line_w).max(0.0) / 2.0
                } else if is_right {
                    layout_box.dimensions.content.x
                        + (layout_box.dimensions.content.width - line_w).max(0.0)
                } else {
                    layout_box.dimensions.content.x
                };
                let text_y =
                    layout_box.dimensions.content.y + half_leading + (line_idx as f32 * line_h);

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
                            family: crate::font::classify_font_family(styled.value("font-family")),
                        });
                    }
                }

                let font_family = crate::font::classify_font_family(styled.value("font-family"));
                list.push(DisplayItem::TextRun {
                    text: line.clone(),
                    x: text_x,
                    y: text_y,
                    color,
                    font_size,
                    bold,
                    family: font_family,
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
                let b = layout_box.dimensions.border;
                if b.top == 0.0 && b.bottom == 0.0 {
                    list.push(DisplayItem::SolidColor {
                        rect: Rect::new(
                            layout_box.dimensions.content.x,
                            layout_box.dimensions.content.y,
                            layout_box.dimensions.content.width,
                            1.0,
                        ),
                        color: Color::BORDER_COLOR,
                    });
                }
            } else if tag == "li" {
                let hide_marker = styled
                    .value("list-style-type")
                    .or_else(|| styled.value("list-style"))
                    .is_some_and(
                        |v| matches!(v, Value::Keyword(k) if k.eq_ignore_ascii_case("none")),
                    );
                if !hide_marker {
                    let parent_node = styled
                        .node
                        .parent
                        .and_then(|pid| styled.arena.nodes.get(pid.0 as usize));
                    let is_ordered = parent_node
                        .and_then(|p| p.tag_name())
                        .is_some_and(|t| t == "ol");
                    if is_ordered {
                        let ordinal = parent_node
                            .map(|p| {
                                p.children
                                    .iter()
                                    .take_while(|&&cid| cid != styled.id)
                                    .filter(|&&cid| {
                                        styled
                                            .arena
                                            .nodes
                                            .get(cid.0 as usize)
                                            .and_then(|n| n.tag_name())
                                            .is_some_and(|t| t == "li")
                                    })
                                    .count()
                                    + 1
                            })
                            .unwrap_or(1);
                        let marker = format!("{ordinal}.");
                        let (mw, _) = crate::font::measure_text_styled(&marker, font_size, bold);
                        list.push(DisplayItem::TextRun {
                            text: marker,
                            x: layout_box.dimensions.content.x - mw - 8.0,
                            y: layout_box.dimensions.content.y,
                            color,
                            font_size,
                            bold,
                            family: crate::font::GenericFontFamily::Sans,
                        });
                    } else {
                        let r = (font_size * 0.16).clamp(2.0, 4.0);
                        let d = r * 2.0;
                        list.push(DisplayItem::RoundedRect {
                            rect: Rect::new(
                                layout_box.dimensions.content.x - 16.0 - r,
                                layout_box.dimensions.content.y + font_size * 0.48,
                                d,
                                d,
                            ),
                            color,
                            tl: r,
                            tr: r,
                            br: r,
                            bl: r,
                        });
                    }
                }
            } else if tag == "button" && layout_box.children.is_empty() {
                let btn_text = styled.arena.text_content(styled.id);
                if !btn_text.trim().is_empty() {
                    list.push(DisplayItem::TextRun {
                        text: btn_text.trim().to_owned(),
                        x: layout_box.dimensions.content.x + 8.0,
                        y: layout_box.dimensions.content.y + 8.0,
                        color,
                        font_size,
                        bold: true,
                        family: crate::font::GenericFontFamily::Sans,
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
                            family: crate::font::GenericFontFamily::Sans,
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
                                    family: crate::font::GenericFontFamily::Sans,
                                });
                                list.push(DisplayItem::SolidColor {
                                    rect: Rect::new(ix, ty + th.max(12.0) - 1.0, iw.max(6.0), 1.5),
                                    color: Color::CHROME_BLUE,
                                });
                            }
                        }
                    }
                    if (is_focused || styled.arena.focused_node == Some(styled.id))
                        && !is_submit
                        && !matches!(input_type.as_str(), "checkbox" | "radio" | "file")
                    {
                        let actual_val = raw_val.unwrap_or("");
                        let char_count = actual_val.chars().count();
                        let caret_pos = elem
                            .get_attr("data-aero-sel-end")
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(char_count)
                            .min(char_count);
                        let caret_prefix: String = if input_type == "password" {
                            "•".repeat(caret_pos)
                        } else {
                            actual_val.chars().take(caret_pos).collect()
                        };
                        let caret_x = layout_box.dimensions.content.x
                            + 4.0
                            + crate::font::measure_text(&caret_prefix, font_size).0;
                        let ch = font_size.max(14.0);
                        let caret_y = layout_box.dimensions.content.y
                            + (layout_box.dimensions.content.height - ch).max(0.0) * 0.5;
                        list.push(DisplayItem::SolidColor {
                            rect: Rect::new(caret_x, caret_y, 1.5, ch),
                            color,
                        });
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
                            family: crate::font::GenericFontFamily::Sans,
                        });
                    }
                }
            } else if tag == "select" {
                let mut selected_label = String::new();
                for &cid in &styled.node.children {
                    if let Some(opt) = styled.arena.element_data(cid) {
                        if opt.tag_name == "option"
                            && (opt.has_attr("selected") || selected_label.is_empty())
                        {
                            selected_label = styled.arena.text_content(cid).trim().to_owned();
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
                        family: crate::font::GenericFontFamily::Sans,
                    });
                }
                list.push(DisplayItem::TextRun {
                    text: "v".to_owned(),
                    x: (bx.x + bx.width - 14.0).max(bx.x + 2.0),
                    y: bx.y + (bx.height - 12.0).max(0.0) * 0.5,
                    color: Color::TEXT_MUTED,
                    font_size: 11.0,
                    bold: true,
                    family: crate::font::GenericFontFamily::Sans,
                });
            } else if tag == "svg" {
                let w = (layout_box.dimensions.content.width as usize).max(1);
                let h = (layout_box.dimensions.content.height as usize).max(1);
                let parse_css_paint = |prop: &str| -> Option<Option<Color>> {
                    match styled.value(prop)? {
                        Value::ColorValue(c) => Some(Some(*c)),
                        Value::Keyword(k) => {
                            let kl = k.trim().to_ascii_lowercase();
                            if kl == "none" || kl == "transparent" {
                                Some(None)
                            } else if kl == "currentcolor" {
                                Some(Some(color))
                            } else {
                                Color::parse(&kl).map(Some)
                            }
                        }
                        _ => None,
                    }
                };
                let css_fill = parse_css_paint("fill");
                let css_stroke = parse_css_paint("stroke");
                let css_sw = styled.value("stroke-width").map(|v| v.to_px()).filter(|&x| x > 0.0);
                let svg_surf = crate::media::ImageSurface::render_svg_node_with_css(
                    styled.arena,
                    styled.id,
                    w,
                    h,
                    color,
                    css_fill,
                    css_stroke,
                    css_sw,
                );
                list.push(DisplayItem::Image {
                    rect: layout_box.dimensions.content,
                    surface: svg_surf,
                });
            } else if tag == "video" {
                let mut rendered = false;
                if let Some(img) = resolve_image_source("__aero_mse_video__", image_resolver) {
                    emit_object_fit_image(list, styled, layout_box.dimensions.content, img);
                    rendered = true;
                } else if let Some(elem) = styled.node.element_data() {
                    if let Some(poster) = elem.get_attr("poster").map(str::trim).filter(|s| !s.is_empty()) {
                        if let Some(img) = resolve_image_source(poster, image_resolver) {
                            emit_object_fit_image(list, styled, layout_box.dimensions.content, img);
                            rendered = true;
                        }
                    }
                }
                if !rendered && layout_box.dimensions.content.width > 0.0 && layout_box.dimensions.content.height > 0.0 {
                    list.push(DisplayItem::SolidColor {
                        rect: layout_box.dimensions.content,
                        color: Color::rgb(15, 15, 15),
                    });
                }
            } else if tag == "img" {
                if let Some(elem) = styled.node.element_data() {
                    let is_lazy_offscreen = elem
                        .get_attr("loading")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("lazy"))
                        && layout_box.dimensions.content.y > 2000.0;
                    if !is_lazy_offscreen {
                        let src_opt = select_img_src_or_srcset(elem, layout_box.dimensions.content.width);
                        let mut rendered = false;
                        if let Some(src) = src_opt {
                            if let Some(img) = resolve_image_source(&src, image_resolver) {
                                emit_object_fit_image(list, styled, layout_box.dimensions.content, img);
                                rendered = true;
                            }
                        }
                        if !rendered {
                            if let Some(alt) = elem.get_attr("alt").map(str::trim).filter(|a| !a.is_empty()) {
                                let bx = layout_box.dimensions.content;
                                if bx.width >= 8.0 && bx.height >= 8.0 {
                                    list.push(DisplayItem::TextRun {
                                        text: alt.to_owned(),
                                        x: bx.x + 2.0,
                                        y: bx.y + 2.0,
                                        color,
                                        font_size,
                                        bold,
                                        family: crate::font::GenericFontFamily::Sans,
                                    });
                                }
                            }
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
        let a = ((top_color.a as f32 * (1.0 - t)) + (bottom_color.a as f32 * t)) as u8;
        if a == 0 {
            continue;
        }
        let r = ((top_color.r as f32 * (1.0 - t)) + (bottom_color.r as f32 * t)) as u8;
        let g = ((top_color.g as f32 * (1.0 - t)) + (bottom_color.g as f32 * t)) as u8;
        let b = ((top_color.b as f32 * (1.0 - t)) + (bottom_color.b as f32 * t)) as u8;

        let row_start = py as usize * sw;
        let x0 = x.clamp(0, sw as i32) as usize;
        let x1 = (x + w).clamp(0, sw as i32) as usize;
        if a == 255 {
            let xrgb = Color::rgb(r, g, b).to_xrgb();
            for cx in x0..x1 {
                surface[row_start + cx] = xrgb;
            }
        } else {
            let alpha = a as u32;
            let inv = 255 - alpha;
            for cx in x0..x1 {
                let dst = surface[row_start + cx];
                let dr = (dst >> 16) & 0xff;
                let dg = (dst >> 8) & 0xff;
                let db = dst & 0xff;
                let nr = (r as u32 * alpha + dr * inv) / 255;
                let ng = (g as u32 * alpha + dg * inv) / 255;
                let nb = (b as u32 * alpha + db * inv) / 255;
                surface[row_start + cx] = 0xff00_0000 | (nr << 16) | (ng << 8) | nb;
            }
        }
    }
}

fn select_img_src_or_srcset(elem: &crate::dom::ElementData, target_w: f32) -> Option<String> {
    if let Some(srcset) = elem.get_attr("srcset") {
        let desired_w = if target_w > 1.0 { target_w } else { 300.0 };
        let mut best: Option<(f32, String)> = None;
        for cand in srcset.split(',') {
            let parts: Vec<&str> = cand.split_whitespace().collect();
            let Some(&url) = parts.first() else { continue };
            if url.is_empty() {
                continue;
            }
            let score = if let Some(&desc) = parts.get(1) {
                if let Some(w_str) = desc.strip_suffix('w') {
                    let w = w_str.parse::<f32>().unwrap_or(desired_w);
                    (w - desired_w).abs()
                } else if let Some(x_str) = desc.strip_suffix('x') {
                    let x = x_str.parse::<f32>().unwrap_or(1.0);
                    (x - 1.0).abs() * 100.0
                } else {
                    0.0
                }
            } else {
                0.0
            };
            if best.as_ref().is_none_or(|(bs, _)| score < *bs) {
                best = Some((score, url.to_owned()));
            }
        }
        if let Some((_, url)) = best {
            return Some(url);
        }
    }
    elem.src().map(str::to_owned)
}

fn parse_pos_axis(tok: &str, box_dim: f32, img_dim: f32) -> f32 {
    let t = tok.trim().to_ascii_lowercase();
    match t.as_str() {
        "left" | "top" => 0.0,
        "center" => (box_dim - img_dim) * 0.5,
        "right" | "bottom" => box_dim - img_dim,
        _ => {
            if let Some(p) = t.strip_suffix('%') {
                let pct = p.parse::<f32>().unwrap_or(50.0) / 100.0;
                (box_dim - img_dim) * pct
            } else {
                t.trim_end_matches("px").parse::<f32>().unwrap_or(0.0)
            }
        }
    }
}

fn emit_object_fit_image(
    list: &mut DisplayList,
    styled: &crate::style::StyledNode<'_>,
    box_rect: Rect,
    img: ImageSurface,
) {
    let fit = styled
        .value("object-fit")
        .and_then(|v| match v {
            Value::Keyword(k) => Some(k.trim().to_ascii_lowercase()),
            _ => None,
        })
        .unwrap_or_else(|| "fill".to_owned());
    if fit == "fill" || img.width == 0 || img.height == 0 || box_rect.width <= 0.0 || box_rect.height <= 0.0 {
        list.push(DisplayItem::Image { rect: box_rect, surface: img });
        return;
    }
    let iw = img.width as f32;
    let ih = img.height as f32;
    let (dw, dh) = match fit.as_str() {
        "contain" => {
            let s = (box_rect.width / iw).min(box_rect.height / ih);
            (iw * s, ih * s)
        }
        "cover" => {
            let s = (box_rect.width / iw).max(box_rect.height / ih);
            (iw * s, ih * s)
        }
        "none" => (iw, ih),
        "scale-down" => {
            let s = (box_rect.width / iw).min(box_rect.height / ih).min(1.0);
            (iw * s, ih * s)
        }
        _ => (box_rect.width, box_rect.height),
    };
    let pos_str = styled
        .value("object-position")
        .and_then(|v| match v {
            Value::Keyword(k) => Some(k.as_str()),
            _ => None,
        })
        .unwrap_or("50% 50%");
    let toks: Vec<&str> = pos_str.split_whitespace().collect();
    let ox = parse_pos_axis(toks.first().copied().unwrap_or("50%"), box_rect.width, dw);
    let oy = parse_pos_axis(toks.get(1).copied().unwrap_or("50%"), box_rect.height, dh);
    let dst = Rect {
        x: box_rect.x + ox,
        y: box_rect.y + oy,
        width: dw,
        height: dh,
    };
    let radii = resolve_border_radii(styled, box_rect);
    let pushed_rounded_clip = radii.iter().any(|&r| r > 0.5);
    let needs_clip = dw > box_rect.width + 0.5 || dh > box_rect.height + 0.5;
    if needs_clip {
        list.push(DisplayItem::PushClip { rect: box_rect });
    }
    if pushed_rounded_clip {
        list.push(DisplayItem::PushRoundedClip {
            rect: box_rect,
            radii,
        });
    }
    list.push(DisplayItem::Image { rect: dst, surface: img });
    if pushed_rounded_clip {
        list.push(DisplayItem::PopRoundedClip);
    }
    if needs_clip {
        list.push(DisplayItem::PopClip);
    }
}

fn emit_background_image(
    list: &mut DisplayList,
    styled: &crate::style::StyledNode<'_>,
    box_rect: Rect,
    img: ImageSurface,
) {
    if img.width == 0 || img.height == 0 || box_rect.width <= 0.0 || box_rect.height <= 0.0 {
        return;
    }
    let iw = img.width as f32;
    let ih = img.height as f32;
    let bg_size = styled
        .value("background-size")
        .and_then(|v| match v {
            Value::Keyword(k) => Some(k.trim().to_ascii_lowercase()),
            Value::Length(px, crate::css::Unit::Px) => Some(format!("{px}px")),
            Value::Length(pct, crate::css::Unit::Percent) => Some(format!("{pct}%")),
            _ => None,
        })
        .unwrap_or_else(|| "auto".to_owned());

    let (dw, dh) = if bg_size == "cover" {
        let s = (box_rect.width / iw).max(box_rect.height / ih);
        (iw * s, ih * s)
    } else if bg_size == "contain" {
        let s = (box_rect.width / iw).min(box_rect.height / ih);
        (iw * s, ih * s)
    } else if bg_size == "auto" {
        (iw, ih)
    } else {
        let parts: Vec<&str> = bg_size.split_whitespace().collect();
        let parse_dim = |t: &str, basis: f32| -> Option<f32> {
            if t == "auto" {
                None
            } else if let Some(p) = t.strip_suffix('%') {
                p.parse::<f32>().ok().map(|v| basis * v / 100.0)
            } else {
                t.trim_end_matches("px").parse::<f32>().ok()
            }
        };
        let w_opt = parts.first().and_then(|t| parse_dim(t, box_rect.width));
        let h_opt = parts.get(1).and_then(|t| parse_dim(t, box_rect.height));
        match (w_opt, h_opt) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, w * (ih / iw)),
            (None, Some(h)) => (h * (iw / ih), h),
            (None, None) => (iw, ih),
        }
    };

    let bg_pos: String = styled
        .value("background-position")
        .and_then(|v| match v {
            Value::Keyword(k) => Some(k.clone()),
            Value::Length(px, crate::css::Unit::Px) => Some(format!("{px}px")),
            Value::Length(pct, crate::css::Unit::Percent) => Some(format!("{pct}%")),
            _ => None,
        })
        .unwrap_or_else(|| "0% 0%".to_owned());
    let ptoks: Vec<&str> = bg_pos.split_whitespace().collect();
    let ox = parse_pos_axis(ptoks.first().copied().unwrap_or("0%"), box_rect.width, dw);
    let oy = parse_pos_axis(ptoks.get(1).copied().unwrap_or("0%"), box_rect.height, dh);

    list.push(DisplayItem::PushClip { rect: box_rect });
    list.push(DisplayItem::Image {
        rect: Rect {
            x: box_rect.x + ox,
            y: box_rect.y + oy,
            width: dw,
            height: dh,
        },
        surface: img,
    });
    list.push(DisplayItem::PopClip);
}

fn resolve_border_radii(styled: &crate::style::StyledNode<'_>, rect: Rect) -> [f32; 4] {
    let basis = rect.width.min(rect.height).max(0.0);
    let base = styled
        .value("border-radius")
        .map(|v| match v {
            Value::Length(pct, crate::css::Unit::Percent) => basis * (*pct / 100.0),
            _ => v.to_px(),
        })
        .unwrap_or(0.0);
    let corner = |prop: &str| -> f32 {
        styled
            .value(prop)
            .map(|v| match v {
                Value::Length(pct, crate::css::Unit::Percent) => basis * (*pct / 100.0),
                _ => v.to_px(),
            })
            .unwrap_or(base)
            .max(0.0)
            .min(basis * 0.5)
    };
    [
        corner("border-top-left-radius"),
        corner("border-top-right-radius"),
        corner("border-bottom-right-radius"),
        corner("border-bottom-left-radius"),
    ]
}

fn point_in_rounded_rect(px: f32, py: f32, rect: Rect, radii: [f32; 4]) -> bool {
    if px < rect.x || px > rect.x + rect.width || py < rect.y || py > rect.y + rect.height {
        return false;
    }
    let [tl, tr, br, bl] = radii;
    if tl > 0.0 && px < rect.x + tl && py < rect.y + tl {
        let dx = (rect.x + tl) - px;
        let dy = (rect.y + tl) - py;
        return dx * dx + dy * dy <= tl * tl;
    }
    if tr > 0.0 && px > rect.x + rect.width - tr && py < rect.y + tr {
        let dx = px - (rect.x + rect.width - tr);
        let dy = (rect.y + tr) - py;
        return dx * dx + dy * dy <= tr * tr;
    }
    if br > 0.0 && px > rect.x + rect.width - br && py > rect.y + rect.height - br {
        let dx = px - (rect.x + rect.width - br);
        let dy = py - (rect.y + rect.height - br);
        return dx * dx + dy * dy <= br * br;
    }
    if bl > 0.0 && px < rect.x + bl && py > rect.y + rect.height - bl {
        let dx = (rect.x + bl) - px;
        let dy = py - (rect.y + rect.height - bl);
        return dx * dx + dy * dy <= bl * bl;
    }
    true
}
