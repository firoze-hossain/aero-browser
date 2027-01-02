//! # Aero Image & SVG Surface
//!
//! Pure-Rust, `no_std + alloc` image buffer, PPM/BMP/TGA decoders,
//! alpha-blended blitting, and basic `<canvas>` / `<svg>` rasterization.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

use crate::css::Color;

/// 32-bit ARGB image surface for `<img>`, `<video>` frames, and `<canvas>`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSurface {
    pub width: usize,
    pub height: usize,
    /// Pixels in `0xAARRGGBB` format.
    pub pixels: Vec<u32>,
}

impl ImageSurface {
    pub fn new(width: usize, height: usize, fill: Color) -> Self {
        let argb = fill.to_argb();
        ImageSurface {
            width,
            height,
            pixels: vec![argb; width * height],
        }
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, color: Color) {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x] = color.to_argb();
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let x0 = x.clamp(0, self.width as i32) as usize;
        let y0 = y.clamp(0, self.height as i32) as usize;
        let x1 = (x + w).clamp(0, self.width as i32) as usize;
        let y1 = (y + h).clamp(0, self.height as i32) as usize;
        let argb = color.to_argb();
        for py in y0..y1 {
            let row = py * self.width;
            for px in x0..x1 {
                self.pixels[row + px] = argb;
            }
        }
    }

    /// Blits this image onto a target XRGB surface at `(dx, dy)` scaled to `(dw, dh)`.
    #[allow(clippy::too_many_arguments)]
    pub fn blit_scaled(
        &self,
        surface: &mut [u32],
        sw: usize,
        sh: usize,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
    ) {
        if self.width == 0 || self.height == 0 || dw <= 0 || dh <= 0 {
            return;
        }
        for oy in 0..dh {
            let py = dy + oy;
            if py < 0 || py >= sh as i32 {
                continue;
            }
            let sy = ((oy as usize * self.height) / dh as usize).min(self.height - 1);
            for ox in 0..dw {
                let px = dx + ox;
                if px < 0 || px >= sw as i32 {
                    continue;
                }
                let sx = ((ox as usize * self.width) / dw as usize).min(self.width - 1);
                let src = self.pixels[sy * self.width + sx];
                let a = ((src >> 24) & 0xFF) as u8;
                if a == 255 {
                    surface[py as usize * sw + px as usize] = src & 0x00FF_FFFF;
                } else if a > 0 {
                    let r = ((src >> 16) & 0xFF) as u8;
                    let g = ((src >> 8) & 0xFF) as u8;
                    let b = (src & 0xFF) as u8;
                    let dst = &mut surface[py as usize * sw + px as usize];
                    *dst = crate::font::blend_pixel(*dst, Color::rgba(r, g, b, a), 255);
                }
            }
        }
    }

    /// Decodes a binary PPM (`P6`) image into an `ImageSurface`.
    pub fn decode_ppm(data: &[u8]) -> Option<Self> {
        if !data.starts_with(b"P6") {
            return None;
        }
        let mut idx = 2usize;
        let read_token = |pos: &mut usize| -> Option<usize> {
            while *pos < data.len() {
                let b = data[*pos];
                if b == b'#' {
                    while *pos < data.len() && data[*pos] != b'\n' {
                        *pos += 1;
                    }
                } else if b.is_ascii_whitespace() {
                    *pos += 1;
                } else {
                    break;
                }
            }
            let start = *pos;
            while *pos < data.len() && !data[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            core::str::from_utf8(&data[start..*pos]).ok()?.parse().ok()
        };
        let w = read_token(&mut idx)?;
        let h = read_token(&mut idx)?;
        let _maxval = read_token(&mut idx)?;
        if idx < data.len() && data[idx].is_ascii_whitespace() {
            idx += 1;
        }
        let needed = w.checked_mul(h)?.checked_mul(3)?;
        if data.len() < idx + needed {
            return None;
        }
        let mut pixels = Vec::with_capacity(w * h);
        for i in 0..(w * h) {
            let p = idx + i * 3;
            pixels.push(Color::rgb(data[p], data[p + 1], data[p + 2]).to_argb());
        }
        Some(ImageSurface {
            width: w,
            height: h,
            pixels,
        })
    }

    /// Decodes an uncompressed 24-bit or 32-bit BMP image into an `ImageSurface`.
    pub fn decode_bmp(data: &[u8]) -> Option<Self> {
        if data.len() < 54 || &data[0..2] != b"BM" {
            return None;
        }
        let pixel_offset = u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
        let w =
            i32::from_le_bytes([data[18], data[19], data[20], data[21]]).unsigned_abs() as usize;
        let h_raw = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
        let top_down = h_raw < 0;
        let h = h_raw.unsigned_abs() as usize;
        let bpp = u16::from_le_bytes([data[28], data[29]]) as usize;
        if bpp != 24 && bpp != 32 {
            return None;
        }
        let bytes_per_px = bpp / 8;
        let row_stride = (w * bytes_per_px).div_ceil(4) * 4;
        if data.len() < pixel_offset + row_stride * h {
            return None;
        }
        let mut pixels = vec![0u32; w * h];
        for row in 0..h {
            let dst_y = if top_down { row } else { h - 1 - row };
            let row_start = pixel_offset + row * row_stride;
            for col in 0..w {
                let p = row_start + col * bytes_per_px;
                let b = data[p];
                let g = data[p + 1];
                let r = data[p + 2];
                let a = if bytes_per_px == 4 { data[p + 3] } else { 255 };
                pixels[dst_y * w + col] = Color::rgba(r, g, b, a).to_argb();
            }
        }
        Some(ImageSurface {
            width: w,
            height: h,
            pixels,
        })
    }

    /// Auto-detects image format (SVG, PNG, JPEG, WebP, GIF, BMP, PPM, ICO) and decodes into `ImageSurface`.
    pub fn decode_auto(data: &[u8]) -> Option<Self> {
        #[cfg(feature = "std")]
        {
            let trimmed_start = data
                .iter()
                .position(|b| !b.is_ascii_whitespace())
                .map(|i| &data[i..])
                .unwrap_or(data);
            if trimmed_start.starts_with(b"<svg")
                || (trimmed_start.starts_with(b"<?xml")
                    && core::str::from_utf8(trimmed_start).is_ok_and(|s| s.contains("<svg")))
            {
                if let Ok(svg_str) = core::str::from_utf8(trimmed_start) {
                    let dom = crate::html::HtmlParser::parse(svg_str);
                    if let Some(svg_id) = dom.get_elements_by_tag_name("svg").into_iter().next() {
                        let elem = dom.element_data(svg_id);
                        let vb_ar = elem
                            .and_then(|e| e.get_attr("viewbox").or_else(|| e.get_attr("viewBox")))
                            .and_then(|vb| {
                                let nums: Vec<f32> = vb
                                    .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                    .filter(|p| !p.is_empty())
                                    .filter_map(|p| p.parse::<f32>().ok())
                                    .collect();
                                if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                                    Some((nums[2] / nums[3], nums[2], nums[3]))
                                } else {
                                    None
                                }
                            });
                        let aw = elem
                            .and_then(|e| e.get_attr("width"))
                            .and_then(|v| v.trim_end_matches("px").parse::<usize>().ok());
                        let ah = elem
                            .and_then(|e| e.get_attr("height"))
                            .and_then(|v| v.trim_end_matches("px").parse::<usize>().ok());
                        let (w, h) = match (aw, ah, vb_ar) {
                            (Some(w), Some(h), _) => (w, h),
                            (Some(w), None, Some((ar, _, _))) => (w, ((w as f32 / ar).round() as usize).max(1)),
                            (None, Some(h), Some((ar, _, _))) => (((h as f32 * ar).round() as usize).max(1), h),
                            (None, None, Some((_, vw, vh))) => ((vw.round() as usize).max(1), (vh.round() as usize).max(1)),
                            (Some(w), None, None) => (w, 150),
                            (None, Some(h), None) => (300, h),
                            (None, None, None) => (300, 150),
                        };
                        return Some(Self::render_svg_node(&dom, svg_id, w.clamp(1, 2048), h.clamp(1, 2048)));
                    }
                }
            }
            // AVIF (ISOBMFF `ftypavif` / `ftypavis`) via rav1d AV1 decoder
            if data.len() > 16
                && &data[4..8] == b"ftyp"
                && (&data[8..12] == b"avif" || &data[8..12] == b"avis")
            {
                if let Some(surf) = decode_avif_isobmff(data) {
                    return Some(surf);
                }
            }
            if let Ok(dyn_img) = image::load_from_memory(data) {
                let rgba = dyn_img.to_rgba8();
                let w = rgba.width() as usize;
                let h = rgba.height() as usize;
                let mut pixels = Vec::with_capacity(w * h);
                for px in rgba.pixels() {
                    let [r, g, b, a] = px.0;
                    pixels.push(Color::rgba(r, g, b, a).to_argb());
                }
                return Some(ImageSurface {
                    width: w,
                    height: h,
                    pixels,
                });
            }
        }
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            Self::decode_png(data)
        } else if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF {
            Self::decode_jpeg(data)
        } else if data.starts_with(b"BM") {
            Self::decode_bmp(data)
        } else if data.starts_with(b"P6") {
            Self::decode_ppm(data)
        } else {
            None
        }
    }

    /// Pure-Rust, `no_std + alloc` baseline JPEG (SOF0) decoder for real web/YouTube thumbnails.
    pub fn decode_jpeg(data: &[u8]) -> Option<Self> {
        decode_jpeg_baseline(data)
    }

    /// Pure-Rust, `no_std + alloc` PNG decoder (RGB, RGBA, Grayscale, Indexed PLTE).
    pub fn decode_png(data: &[u8]) -> Option<Self> {
        if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let mut pos = 8usize;
        let mut width = 0usize;
        let mut height = 0usize;
        let mut bit_depth = 0u8;
        let mut color_type = 0u8;
        let mut palette: Vec<[u8; 3]> = Vec::new();
        let mut trns: Vec<u8> = Vec::new();
        let mut idat = Vec::new();

        while pos + 12 <= data.len() {
            let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                as usize;
            let ctype = &data[pos + 4..pos + 8];
            let cstart = pos + 8;
            let cend = cstart.checked_add(len)?;
            if cend + 4 > data.len() {
                break;
            }
            let chunk = &data[cstart..cend];
            match ctype {
                b"IHDR" if chunk.len() >= 13 => {
                    width = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize;
                    height = u32::from_be_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
                    bit_depth = chunk[8];
                    color_type = chunk[9];
                }
                b"PLTE" => {
                    for rgb in chunk.as_chunks::<3>().0 {
                        palette.push([rgb[0], rgb[1], rgb[2]]);
                    }
                }
                b"tRNS" => {
                    trns.extend_from_slice(chunk);
                }
                b"IDAT" => {
                    idat.extend_from_slice(chunk);
                }
                b"IEND" => break,
                _ => {}
            }
            pos = cend + 4;
        }

        if width == 0 || height == 0 || bit_depth != 8 || idat.len() < 2 {
            return None;
        }
        let bpp: usize = match color_type {
            0 => 1,
            2 => 3,
            3 => 1,
            4 => 2,
            6 => 4,
            _ => return None,
        };
        let raw = decompress_zlib(&idat)?;
        let stride = width * bpp;
        if raw.len() < (stride + 1) * height {
            return None;
        }

        let mut prev_row = vec![0u8; stride];
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let row_in = &raw[y * (stride + 1)..(y + 1) * (stride + 1)];
            let filter = row_in[0];
            let scan = &row_in[1..];
            let mut cur = vec![0u8; stride];
            for i in 0..stride {
                let a = if i >= bpp { cur[i - bpp] } else { 0 };
                let b = prev_row[i];
                let c = if i >= bpp { prev_row[i - bpp] } else { 0 };
                cur[i] = match filter {
                    0 => scan[i],
                    1 => scan[i].wrapping_add(a),
                    2 => scan[i].wrapping_add(b),
                    3 => scan[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                    4 => scan[i].wrapping_add(paeth_predictor(a, b, c)),
                    _ => scan[i],
                };
            }
            for x in 0..width {
                let p = x * bpp;
                let col = match color_type {
                    0 => Color::rgb(cur[p], cur[p], cur[p]),
                    2 => Color::rgb(cur[p], cur[p + 1], cur[p + 2]),
                    3 => {
                        let idx = cur[p] as usize;
                        let rgb = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                        let a = trns.get(idx).copied().unwrap_or(255);
                        Color::rgba(rgb[0], rgb[1], rgb[2], a)
                    }
                    4 => Color::rgba(cur[p], cur[p], cur[p], cur[p + 1]),
                    6 => Color::rgba(cur[p], cur[p + 1], cur[p + 2], cur[p + 3]),
                    _ => Color::BLACK,
                };
                pixels.push(col.to_argb());
            }
            prev_row = cur;
        }

        Some(ImageSurface {
            width,
            height,
            pixels,
        })
    }

    /// Draws a filled circle onto this `ImageSurface`.
    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, color: Color) {
        if r <= 0 {
            return;
        }
        let r2 = r * r;
        let argb = color.to_argb();
        for dy in -r..=r {
            let py = cy + dy;
            if py < 0 || py >= self.height as i32 {
                continue;
            }
            for dx in -r..=r {
                let px = cx + dx;
                if px < 0 || px >= self.width as i32 {
                    continue;
                }
                if dx * dx + dy * dy <= r2 {
                    self.pixels[py as usize * self.width + px as usize] = argb;
                }
            }
        }
    }

    /// Draws a line using Bresenham's algorithm onto this `ImageSurface`.
    pub fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Color) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if x0 >= 0 && y0 >= 0 {
                self.set_pixel(x0 as usize, y0 as usize, color);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Rasterizes an inline `<svg>` DOM subtree into an `ImageSurface`.
    pub fn render_svg_node(
        arena: &crate::dom::ArenaDom,
        svg_id: crate::dom::NodeId,
        width: usize,
        height: usize,
    ) -> Self {
        Self::render_svg_node_with_color(arena, svg_id, width, height, Color::BLACK)
    }

    /// Rasterizes an inline `<svg>` DOM subtree resolving `currentColor` to `current_color`.
    pub fn render_svg_node_with_color(
        arena: &crate::dom::ArenaDom,
        svg_id: crate::dom::NodeId,
        width: usize,
        height: usize,
        current_color: Color,
    ) -> Self {
        Self::render_svg_node_with_css(arena, svg_id, width, height, current_color, None, None, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_svg_node_with_css(
        arena: &crate::dom::ArenaDom,
        svg_id: crate::dom::NodeId,
        width: usize,
        height: usize,
        current_color: Color,
        css_fill: Option<Option<Color>>,
        css_stroke: Option<Option<Color>>,
        css_stroke_width: Option<f32>,
    ) -> Self {
        #[cfg(feature = "std")]
        if let Some(surf) = svg_skia::render_svg_with_css(
            arena,
            svg_id,
            width,
            height,
            current_color,
            css_fill,
            css_stroke,
            css_stroke_width,
        ) {
            return surf;
        }
        let mut surf = ImageSurface::new(width.max(1), height.max(1), Color::TRANSPARENT);
        if let Some(svg_node) = arena.get(svg_id) {
            for &cid in &svg_node.children {
                if let Some(elem) = arena.element_data(cid) {
                    let fill = elem
                        .get_attr("fill")
                        .and_then(|s| {
                            if s.eq_ignore_ascii_case("currentcolor") {
                                Some(current_color)
                            } else {
                                Color::parse(s)
                            }
                        })
                        .unwrap_or(current_color);
                    let stroke = elem.get_attr("stroke").and_then(Color::parse);
                    match elem.tag_name.as_str() {
                        "rect" => {
                            let x = parse_svg_num(elem.get_attr("x")).unwrap_or(0.0) as i32;
                            let y = parse_svg_num(elem.get_attr("y")).unwrap_or(0.0) as i32;
                            let w = parse_svg_num(elem.get_attr("width")).unwrap_or(width as f32)
                                as i32;
                            let h = parse_svg_num(elem.get_attr("height")).unwrap_or(height as f32)
                                as i32;
                            if fill != Color::TRANSPARENT {
                                surf.fill_rect(x, y, w, h, fill);
                            }
                        }
                        "circle" => {
                            let cx = parse_svg_num(elem.get_attr("cx")).unwrap_or(0.0) as i32;
                            let cy = parse_svg_num(elem.get_attr("cy")).unwrap_or(0.0) as i32;
                            let r = parse_svg_num(elem.get_attr("r")).unwrap_or(10.0) as i32;
                            if fill != Color::TRANSPARENT {
                                surf.fill_circle(cx, cy, r, fill);
                            }
                        }
                        "line" => {
                            let x1 = parse_svg_num(elem.get_attr("x1")).unwrap_or(0.0) as i32;
                            let y1 = parse_svg_num(elem.get_attr("y1")).unwrap_or(0.0) as i32;
                            let x2 = parse_svg_num(elem.get_attr("x2")).unwrap_or(0.0) as i32;
                            let y2 = parse_svg_num(elem.get_attr("y2")).unwrap_or(0.0) as i32;
                            surf.draw_line(x1, y1, x2, y2, stroke.unwrap_or(fill));
                        }
                        _ => {}
                    }
                }
            }
        }
        surf
    }
}

#[cfg(feature = "std")]
mod svg_skia {
    use super::ImageSurface;
    use crate::css::Color;
    use crate::dom::{ArenaDom, NodeId};
    use tiny_skia::{
        FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
    };

    #[derive(Clone, Copy)]
    struct SvgInherit {
        fill: Option<Color>,
        stroke: Option<Color>,
        stroke_width: f32,
        opacity: f32,
        current_color: Color,
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_svg_with_css(
        arena: &ArenaDom,
        svg_id: NodeId,
        width: usize,
        height: usize,
        current_color: Color,
        css_fill: Option<Option<Color>>,
        css_stroke: Option<Option<Color>>,
        css_stroke_width: Option<f32>,
    ) -> Option<ImageSurface> {
        let svg_node = arena.get(svg_id)?;
        let w = width.clamp(1, 2048) as u32;
        let h = height.clamp(1, 2048) as u32;
        let mut pixmap = Pixmap::new(w, h)?;

        let mut base_tx = Transform::identity();
        if let Some(elem) = svg_node.element_data() {
            if let Some(vb) = elem
                .get_attr("viewbox")
                .or_else(|| elem.get_attr("viewBox"))
            {
                let nums = parse_num_list(vb);
                if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                    let sx = w as f32 / nums[2];
                    let sy = h as f32 / nums[3];
                    let scale = sx.min(sy);
                    let tx = (w as f32 - nums[2] * scale) * 0.5 - nums[0] * scale;
                    let ty = (h as f32 - nums[3] * scale) * 0.5 - nums[1] * scale;
                    base_tx = Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
                }
            }
        }

        let attr_fill = svg_node
            .element_data()
            .and_then(|e| e.get_attr("fill"))
            .map(|s| parse_svg_paint(s, current_color));
        let attr_stroke = svg_node
            .element_data()
            .and_then(|e| e.get_attr("stroke"))
            .map(|s| parse_svg_paint(s, current_color));
        let attr_sw = svg_node
            .element_data()
            .and_then(|e| e.get_attr("stroke-width"))
            .and_then(|s| s.trim_end_matches("px").parse::<f32>().ok());

        let root_inherit = SvgInherit {
            fill: css_fill.or(attr_fill).unwrap_or(Some(current_color)),
            stroke: css_stroke.or(attr_stroke).flatten(),
            stroke_width: css_stroke_width.or(attr_sw).unwrap_or(1.0),
            opacity: 1.0,
            current_color,
        };

        for &cid in &svg_node.children {
            draw_node(&mut pixmap, arena, cid, base_tx, root_inherit, 0);
        }

        let mut pixels = Vec::with_capacity((w * h) as usize);
        for px in pixmap.pixels() {
            let demul = px.demultiply();
            pixels.push(
                ((demul.alpha() as u32) << 24)
                    | ((demul.red() as u32) << 16)
                    | ((demul.green() as u32) << 8)
                    | (demul.blue() as u32),
            );
        }
        Some(ImageSurface {
            width: w as usize,
            height: h as usize,
            pixels,
        })
    }

    fn parse_svg_paint(s: &str, current_color: Color) -> Option<Color> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("transparent") {
            return None;
        }
        if t.eq_ignore_ascii_case("currentcolor") {
            return Some(current_color);
        }
        if t.starts_with("url(") {
            return Some(current_color);
        }
        Color::parse(t)
    }

    fn draw_node(
        pixmap: &mut Pixmap,
        arena: &ArenaDom,
        id: NodeId,
        parent_tx: Transform,
        parent_inh: SvgInherit,
        depth: usize,
    ) {
        if depth > 64 {
            return;
        }
        let Some(node) = arena.get(id) else {
            return;
        };
        let Some(elem) = node.element_data() else {
            return;
        };
        let tag = elem.tag_name.as_str();
        if matches!(
            tag,
            "defs" | "symbol" | "title" | "desc" | "metadata" | "clippath" | "mask" | "filter"
        ) {
            return;
        }
        let filter_id = elem.get_attr("filter").and_then(extract_url_id);
        let mask_id = elem.get_attr("mask").and_then(extract_url_id);
        let clip_id = elem
            .get_attr("clip-path")
            .or_else(|| elem.get_attr("clipPath"))
            .and_then(extract_url_id);
        if filter_id.is_some() || mask_id.is_some() || clip_id.is_some() {
            if let Some(mut off) = Pixmap::new(pixmap.width(), pixmap.height()) {
                draw_node_inner(&mut off, arena, node, id, parent_tx, parent_inh, elem, tag, depth);
                if let Some(cid) = clip_id {
                    apply_svg_clip(&mut off, arena, cid, parent_tx, parent_inh, depth + 1);
                }
                if let Some(mid) = mask_id {
                    apply_svg_mask(&mut off, arena, mid, parent_tx, parent_inh, depth + 1);
                }
                if let Some(fid) = filter_id {
                    apply_svg_filter(&mut off, arena, fid);
                }
                pixmap.draw_pixmap(
                    0,
                    0,
                    off.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
                return;
            }
        }
        draw_node_inner(pixmap, arena, node, id, parent_tx, parent_inh, elem, tag, depth);
    }

    fn extract_url_id(s: &str) -> Option<&str> {
        let t = s.trim();
        let inner = t.strip_prefix("url(")?.strip_suffix(')')?.trim();
        let inner = inner.trim_matches(|c| c == '"' || c == '\'');
        inner.strip_prefix('#')
    }

    fn resolve_svg_gradient(
        arena: &ArenaDom,
        grad_id: &str,
        bounds: tiny_skia::Rect,
        opacity: f32,
        current_color: Color,
    ) -> Option<tiny_skia::Shader<'static>> {
        let gid = arena.get_element_by_id(grad_id)?;
        let node = arena.get(gid)?;
        let elem = node.element_data()?;
        let tag = elem.tag_name.to_ascii_lowercase();
        if tag != "lineargradient" && tag != "radialgradient" {
            return None;
        }
        let user_space = elem
            .get_attr("gradientUnits")
            .or_else(|| elem.get_attr("gradientunits"))
            .is_some_and(|u| u.eq_ignore_ascii_case("userSpaceOnUse"));
        let parse_coord = |attr: &str, default: f32, span: f32, origin: f32| -> f32 {
            let Some(raw) = elem.get_attr(attr) else {
                return if user_space { default * span + origin } else { origin + default * span };
            };
            let t = raw.trim();
            if let Some(pct) = t.strip_suffix('%').and_then(|s| s.trim().parse::<f32>().ok()) {
                origin + (pct / 100.0) * span
            } else if let Ok(v) = t.trim_end_matches("px").parse::<f32>() {
                if user_space { v } else { origin + v * span }
            } else {
                origin + default * span
            }
        };
        let mut stops = Vec::new();
        for &cid in &node.children {
            let Some(ce) = arena.get(cid).and_then(|n| n.element_data()) else {
                continue;
            };
            if !ce.tag_name.eq_ignore_ascii_case("stop") {
                continue;
            }
            let pos = ce
                .get_attr("offset")
                .map(|o| {
                    let o = o.trim();
                    if let Some(p) = o.strip_suffix('%').and_then(|s| s.trim().parse::<f32>().ok()) {
                        (p / 100.0).clamp(0.0, 1.0)
                    } else {
                        o.parse::<f32>().unwrap_or(0.0).clamp(0.0, 1.0)
                    }
                })
                .unwrap_or(0.0);
            let sc = ce
                .get_attr("stop-color")
                .and_then(|c| parse_svg_paint(c, current_color))
                .unwrap_or(Color::rgba(0, 0, 0, 255));
            let so = ce
                .get_attr("stop-opacity")
                .and_then(|o| o.trim().parse::<f32>().ok())
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let a = ((sc.a as f32) * so * opacity).round().clamp(0.0, 255.0) as u8;
            stops.push(tiny_skia::GradientStop::new(
                pos,
                tiny_skia::Color::from_rgba8(sc.r, sc.g, sc.b, a),
            ));
        }
        if stops.is_empty() {
            return None;
        }
        let spread = match elem.get_attr("spreadMethod").or_else(|| elem.get_attr("spreadmethod")) {
            Some(s) if s.eq_ignore_ascii_case("reflect") => tiny_skia::SpreadMode::Reflect,
            Some(s) if s.eq_ignore_ascii_case("repeat") => tiny_skia::SpreadMode::Repeat,
            _ => tiny_skia::SpreadMode::Pad,
        };
        if tag == "lineargradient" {
            let x1 = parse_coord("x1", 0.0, bounds.width(), bounds.left());
            let y1 = parse_coord("y1", 0.0, bounds.height(), bounds.top());
            let x2 = parse_coord("x2", 1.0, bounds.width(), bounds.left());
            let y2 = parse_coord("y2", 0.0, bounds.height(), bounds.top());
            tiny_skia::LinearGradient::new(
                tiny_skia::Point::from_xy(x1, y1),
                tiny_skia::Point::from_xy(x2, y2),
                stops,
                spread,
                Transform::identity(),
            )
        } else {
            let cx = parse_coord("cx", 0.5, bounds.width(), bounds.left());
            let cy = parse_coord("cy", 0.5, bounds.height(), bounds.top());
            let r = parse_coord("r", 0.5, bounds.width().max(bounds.height()), 0.0).max(0.001);
            let fx = elem.get_attr("fx").map(|_| parse_coord("fx", 0.5, bounds.width(), bounds.left())).unwrap_or(cx);
            let fy = elem.get_attr("fy").map(|_| parse_coord("fy", 0.5, bounds.height(), bounds.top())).unwrap_or(cy);
            tiny_skia::RadialGradient::new(
                tiny_skia::Point::from_xy(fx, fy),
                tiny_skia::Point::from_xy(cx, cy),
                r,
                stops,
                spread,
                Transform::identity(),
            )
        }
    }

    fn apply_svg_clip(
        off: &mut Pixmap,
        arena: &ArenaDom,
        clip_id: &str,
        tx: Transform,
        inh: SvgInherit,
        depth: usize,
    ) {
        let Some(cid) = arena.get_element_by_id(clip_id) else { return; };
        let Some(mut cpm) = Pixmap::new(off.width(), off.height()) else { return; };
        if let Some(node) = arena.get(cid) {
            for &ch in &node.children {
                draw_node(&mut cpm, arena, ch, tx, inh, depth + 1);
            }
        }
        let dst = off.data_mut();
        let mask_data = cpm.data();
        for (px, mpx) in dst.chunks_exact_mut(4).zip(mask_data.chunks_exact(4)) {
            let ma = mpx[3] as u32;
            if ma == 0 {
                px[0] = 0; px[1] = 0; px[2] = 0; px[3] = 0;
            } else if ma < 255 {
                px[0] = ((px[0] as u32 * ma) / 255) as u8;
                px[1] = ((px[1] as u32 * ma) / 255) as u8;
                px[2] = ((px[2] as u32 * ma) / 255) as u8;
                px[3] = ((px[3] as u32 * ma) / 255) as u8;
            }
        }
    }

    fn apply_svg_mask(
        off: &mut Pixmap,
        arena: &ArenaDom,
        mask_id: &str,
        tx: Transform,
        inh: SvgInherit,
        depth: usize,
    ) {
        let Some(mid) = arena.get_element_by_id(mask_id) else { return; };
        let Some(mut mpm) = Pixmap::new(off.width(), off.height()) else { return; };
        if let Some(node) = arena.get(mid) {
            for &ch in &node.children {
                draw_node(&mut mpm, arena, ch, tx, inh, depth + 1);
            }
        }
        let dst = off.data_mut();
        for (px, mpx) in dst.chunks_exact_mut(4).zip(mpm.pixels()) {
            let dm = mpx.demultiply();
            let lum = (0.2126 * dm.red() as f32 + 0.7152 * dm.green() as f32 + 0.0722 * dm.blue() as f32) / 255.0;
            let factor = (lum * (dm.alpha() as f32 / 255.0)).clamp(0.0, 1.0);
            px[0] = (px[0] as f32 * factor) as u8;
            px[1] = (px[1] as f32 * factor) as u8;
            px[2] = (px[2] as f32 * factor) as u8;
            px[3] = (px[3] as f32 * factor) as u8;
        }
    }

    fn apply_svg_filter(off: &mut Pixmap, arena: &ArenaDom, filter_id: &str) {
        let Some(fid) = arena.get_element_by_id(filter_id) else { return; };
        let Some(fnode) = arena.get(fid) else { return; };
        for &ch in &fnode.children {
            let Some(el) = arena.element_data(ch) else { continue };
            if el.tag_name.eq_ignore_ascii_case("fegaussianblur") {
                let std_dev = el
                    .get_attr("stddeviation")
                    .or_else(|| el.get_attr("stdDeviation"))
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.0);
                let radius = (std_dev * 1.5).round().clamp(0.0, 24.0) as usize;
                if radius > 0 {
                    box_blur_pixmap(off, radius);
                }
            }
        }
    }

    fn box_blur_pixmap(pm: &mut Pixmap, radius: usize) {
        let w = pm.width() as usize;
        let h = pm.height() as usize;
        if w == 0 || h == 0 || radius == 0 {
            return;
        }
        let src = pm.data().to_vec();
        let mut tmp = vec![0u8; src.len()];
        let win = (radius * 2 + 1) as u32;
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 4];
                for dx in -(radius as isize)..=(radius as isize) {
                    let sx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let idx = (y * w + sx) * 4;
                    acc[0] += src[idx] as u32;
                    acc[1] += src[idx + 1] as u32;
                    acc[2] += src[idx + 2] as u32;
                    acc[3] += src[idx + 3] as u32;
                }
                let o = (y * w + x) * 4;
                tmp[o] = (acc[0] / win) as u8;
                tmp[o + 1] = (acc[1] / win) as u8;
                tmp[o + 2] = (acc[2] / win) as u8;
                tmp[o + 3] = (acc[3] / win) as u8;
            }
        }
        let dst = pm.data_mut();
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 4];
                for dy in -(radius as isize)..=(radius as isize) {
                    let sy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    let idx = (sy * w + x) * 4;
                    acc[0] += tmp[idx] as u32;
                    acc[1] += tmp[idx + 1] as u32;
                    acc[2] += tmp[idx + 2] as u32;
                    acc[3] += tmp[idx + 3] as u32;
                }
                let o = (y * w + x) * 4;
                dst[o] = (acc[0] / win) as u8;
                dst[o + 1] = (acc[1] / win) as u8;
                dst[o + 2] = (acc[2] / win) as u8;
                dst[o + 3] = (acc[3] / win) as u8;
            }
        }
    }

    fn draw_node_inner(
        pixmap: &mut Pixmap,
        arena: &ArenaDom,
        node: &crate::dom::ArenaNode,
        _id: NodeId,
        parent_tx: Transform,
        parent_inh: SvgInherit,
        elem: &crate::dom::ElementData,
        tag: &str,
        depth: usize,
    ) {
        let local_tx = elem
            .get_attr("transform")
            .map(parse_transform)
            .unwrap_or_else(Transform::identity);
        let tx = parent_tx.pre_concat(local_tx);

        let fill = match elem.get_attr("fill") {
            Some(v) => parse_svg_paint(v, parent_inh.current_color),
            None => parent_inh.fill,
        };
        let stroke = match elem.get_attr("stroke") {
            Some(v) => parse_svg_paint(v, parent_inh.current_color),
            None => parent_inh.stroke,
        };
        let stroke_width = elem
            .get_attr("stroke-width")
            .and_then(|s| s.trim_end_matches("px").parse::<f32>().ok())
            .unwrap_or(parent_inh.stroke_width);
        let opacity = elem
            .get_attr("opacity")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(1.0)
            .clamp(0.0, 1.0)
            * parent_inh.opacity;

        let inh = SvgInherit {
            fill,
            stroke,
            stroke_width,
            opacity,
            current_color: parent_inh.current_color,
        };

        if tag == "use" {
            let href = elem
                .get_attr("href")
                .or_else(|| elem.get_attr("xlink:href"))
                .map(str::trim);
            if let Some(ref_id) = href.and_then(|s| s.strip_prefix('#')) {
                if let Some(tid) = arena.get_element_by_id(ref_id) {
                    if let Some(tnode) = arena.get(tid) {
                        let ux = parse_f(elem.get_attr("x")).unwrap_or(0.0);
                        let uy = parse_f(elem.get_attr("y")).unwrap_or(0.0);
                        let mut use_tx = tx.pre_concat(Transform::from_translate(ux, uy));
                        if let Some(telem) = tnode.element_data() {
                            if telem.tag_name.eq_ignore_ascii_case("symbol") {
                                if let Some(vb) = telem.get_attr("viewBox").or_else(|| telem.get_attr("viewbox")) {
                                    let nums: Vec<f32> = vb
                                        .split(|c: char| c == ',' || c.is_whitespace())
                                        .filter(|s| !s.is_empty())
                                        .filter_map(|s| s.parse::<f32>().ok())
                                        .collect();
                                    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                                        let uw = parse_f(elem.get_attr("width")).unwrap_or(nums[2]);
                                        let uh = parse_f(elem.get_attr("height")).unwrap_or(nums[3]);
                                        let sx = uw / nums[2];
                                        let sy = uh / nums[3];
                                        use_tx = use_tx
                                            .pre_concat(Transform::from_scale(sx, sy))
                                            .pre_concat(Transform::from_translate(-nums[0], -nums[1]));
                                    }
                                }
                                for &ch in &tnode.children {
                                    draw_node(pixmap, arena, ch, use_tx, inh, depth + 1);
                                }
                            } else {
                                draw_node(pixmap, arena, tid, use_tx, inh, depth + 1);
                            }
                        }
                    }
                }
            }
            return;
        }

        let path: Option<Path> = match tag {
            "path" => elem.get_attr("d").and_then(parse_svg_path),
            "rect" => {
                let x = parse_f(elem.get_attr("x")).unwrap_or(0.0);
                let y = parse_f(elem.get_attr("y")).unwrap_or(0.0);
                let w = parse_f(elem.get_attr("width")).unwrap_or(0.0);
                let h = parse_f(elem.get_attr("height")).unwrap_or(0.0);
                let rx = parse_f(elem.get_attr("rx"))
                    .or_else(|| parse_f(elem.get_attr("ry")))
                    .unwrap_or(0.0)
                    .min(w * 0.5)
                    .min(h * 0.5);
                if w > 0.0 && h > 0.0 {
                    build_rounded_rect_path(x, y, w, h, rx)
                } else {
                    None
                }
            }
            "circle" => {
                let cx = parse_f(elem.get_attr("cx")).unwrap_or(0.0);
                let cy = parse_f(elem.get_attr("cy")).unwrap_or(0.0);
                let r = parse_f(elem.get_attr("r")).unwrap_or(0.0);
                if r > 0.0 {
                    PathBuilder::from_circle(cx, cy, r)
                } else {
                    None
                }
            }
            "ellipse" => {
                let cx = parse_f(elem.get_attr("cx")).unwrap_or(0.0);
                let cy = parse_f(elem.get_attr("cy")).unwrap_or(0.0);
                let rx = parse_f(elem.get_attr("rx")).unwrap_or(0.0);
                let ry = parse_f(elem.get_attr("ry")).unwrap_or(0.0);
                if rx > 0.0 && ry > 0.0 {
                    tiny_skia::Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)
                        .and_then(PathBuilder::from_oval)
                } else {
                    None
                }
            }
            "line" => {
                let x1 = parse_f(elem.get_attr("x1")).unwrap_or(0.0);
                let y1 = parse_f(elem.get_attr("y1")).unwrap_or(0.0);
                let x2 = parse_f(elem.get_attr("x2")).unwrap_or(0.0);
                let y2 = parse_f(elem.get_attr("y2")).unwrap_or(0.0);
                let mut pb = PathBuilder::new();
                pb.move_to(x1, y1);
                pb.line_to(x2, y2);
                pb.finish()
            }
            "polygon" | "polyline" => {
                let pts = elem
                    .get_attr("points")
                    .map(parse_num_list)
                    .unwrap_or_default();
                if pts.len() >= 4 {
                    let mut pb = PathBuilder::new();
                    pb.move_to(pts[0], pts[1]);
                    for pair in pts[2..].as_chunks::<2>().0 {
                        pb.line_to(pair[0], pair[1]);
                    }
                    if tag == "polygon" {
                        pb.close();
                    }
                    pb.finish()
                } else {
                    None
                }
            }
            _ => None,
        };

        if let Some(ref p) = path {
            let fill_grad_id = elem.get_attr("fill").and_then(extract_url_id);
            let stroke_grad_id = elem.get_attr("stroke").and_then(extract_url_id);
            let bounds = p.bounds();
            let rule = if elem
                .get_attr("fill-rule")
                .is_some_and(|r| r.eq_ignore_ascii_case("evenodd"))
            {
                FillRule::EvenOdd
            } else {
                FillRule::Winding
            };
            if let Some(gid) = fill_grad_id {
                if let Some(shader) = resolve_svg_gradient(arena, gid, bounds, opacity, inh.current_color) {
                    let mut paint = Paint::default();
                    paint.shader = shader;
                    paint.anti_alias = true;
                    pixmap.fill_path(p, &paint, rule, tx, None);
                }
            } else if let Some(fc) = fill {
                let mut paint = Paint::default();
                let a = ((fc.a as f32) * opacity).round().clamp(0.0, 255.0) as u8;
                paint.set_color_rgba8(fc.r, fc.g, fc.b, a);
                paint.anti_alias = true;
                pixmap.fill_path(p, &paint, rule, tx, None);
            }
            if let Some(gid) = stroke_grad_id {
                if let Some(shader) = resolve_svg_gradient(arena, gid, bounds, opacity, inh.current_color) {
                    let mut paint = Paint::default();
                    paint.shader = shader;
                    paint.anti_alias = true;
                    let st = Stroke {
                        width: stroke_width.max(0.5),
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(p, &paint, &st, tx, None);
                }
            } else if let Some(sc) = stroke {
                let mut paint = Paint::default();
                let a = ((sc.a as f32) * opacity).round().clamp(0.0, 255.0) as u8;
                paint.set_color_rgba8(sc.r, sc.g, sc.b, a);
                paint.anti_alias = true;
                let st = Stroke {
                    width: stroke_width.max(0.5),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                pixmap.stroke_path(p, &paint, &st, tx, None);
            }
        }

        for &cid in &node.children {
            draw_node(pixmap, arena, cid, tx, inh, depth + 1);
        }
    }

    fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
        if r <= 0.01 {
            return tiny_skia::Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
        }
        let k = 0.5522848 * r;
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        pb.finish()
    }

    fn parse_f(v: Option<&str>) -> Option<f32> {
        v?.trim().trim_end_matches("px").parse::<f32>().ok()
    }

    fn parse_num_list(s: &str) -> Vec<f32> {
        let mut out = Vec::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let start = i;
            if bytes[i] == b'-' || bytes[i] == b'+' {
                i += 1;
            }
            let mut has_dot = false;
            while i < bytes.len() {
                let b = bytes[i];
                if b.is_ascii_digit() {
                    i += 1;
                } else if b == b'.' && !has_dot {
                    has_dot = true;
                    i += 1;
                } else if (b == b'e' || b == b'E') && i + 1 < bytes.len() {
                    i += 1;
                    if bytes[i] == b'+' || bytes[i] == b'-' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if i > start {
                if let Ok(v) = s[start..i].parse::<f32>() {
                    out.push(v);
                }
            } else {
                i += 1;
            }
        }
        out
    }

    fn parse_transform(s: &str) -> Transform {
        let mut tx = Transform::identity();
        let mut rest = s.trim();
        while let Some(open) = rest.find('(') {
            let fn_name = rest[..open].trim().to_ascii_lowercase();
            let Some(close) = rest[open + 1..].find(')') else {
                break;
            };
            let args = parse_num_list(&rest[open + 1..open + 1 + close]);
            let t = if fn_name.ends_with("translate") && !args.is_empty() {
                Transform::from_translate(args[0], args.get(1).copied().unwrap_or(0.0))
            } else if fn_name.ends_with("scale") && !args.is_empty() {
                let sx = args[0];
                let sy = args.get(1).copied().unwrap_or(sx);
                Transform::from_scale(sx, sy)
            } else if fn_name.ends_with("rotate") && !args.is_empty() {
                let deg = args[0];
                if args.len() >= 3 {
                    Transform::from_rotate_at(deg, args[1], args[2])
                } else {
                    Transform::from_rotate(deg)
                }
            } else if fn_name.ends_with("matrix") && args.len() == 6 {
                Transform::from_row(args[0], args[1], args[2], args[3], args[4], args[5])
            } else {
                Transform::identity()
            };
            tx = tx.pre_concat(t);
            rest = &rest[open + 1 + close + 1..];
        }
        tx
    }

    struct SvgPathCursor<'a> {
        src: &'a str,
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> SvgPathCursor<'a> {
        fn new(src: &'a str) -> Self {
            Self {
                src,
                bytes: src.as_bytes(),
                pos: 0,
            }
        }

        fn skip_ws_comma(&mut self) {
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b.is_ascii_whitespace() || b == b',' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        fn is_eof(&mut self) -> bool {
            self.skip_ws_comma();
            self.pos >= self.bytes.len()
        }

        fn next_cmd(&mut self) -> Option<char> {
            self.skip_ws_comma();
            let b = *self.bytes.get(self.pos)?;
            if b.is_ascii_alphabetic() {
                self.pos += 1;
                Some(b as char)
            } else {
                None
            }
        }

        fn next_flag(&mut self) -> Option<bool> {
            self.skip_ws_comma();
            let b = *self.bytes.get(self.pos)?;
            if b == b'0' {
                self.pos += 1;
                Some(false)
            } else if b == b'1' {
                self.pos += 1;
                Some(true)
            } else {
                None
            }
        }

        fn next_num(&mut self) -> Option<f32> {
            self.skip_ws_comma();
            let start = self.pos;
            let len = self.bytes.len();
            if self.pos >= len {
                return None;
            }
            if self.bytes[self.pos] == b'-' || self.bytes[self.pos] == b'+' {
                self.pos += 1;
            }
            let mut has_digit = false;
            while self.pos < len && self.bytes[self.pos].is_ascii_digit() {
                has_digit = true;
                self.pos += 1;
            }
            if self.pos < len && self.bytes[self.pos] == b'.' {
                self.pos += 1;
                while self.pos < len && self.bytes[self.pos].is_ascii_digit() {
                    has_digit = true;
                    self.pos += 1;
                }
            }
            if !has_digit {
                self.pos = start;
                return None;
            }
            if self.pos < len && (self.bytes[self.pos] == b'e' || self.bytes[self.pos] == b'E') {
                let exp_pos = self.pos;
                self.pos += 1;
                if self.pos < len && (self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-') {
                    self.pos += 1;
                }
                let mut exp_digits = false;
                while self.pos < len && self.bytes[self.pos].is_ascii_digit() {
                    exp_digits = true;
                    self.pos += 1;
                }
                if !exp_digits {
                    self.pos = exp_pos;
                }
            }
            self.src[start..self.pos].parse::<f32>().ok()
        }
    }

    fn parse_svg_path(d: &str) -> Option<Path> {
        let mut cur = SvgPathCursor::new(d);
        let mut pb = PathBuilder::new();
        let mut cmd = ' ';
        let mut cx = 0.0f32;
        let mut cy = 0.0f32;
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        let mut last_cp_x = 0.0f32;
        let mut last_cp_y = 0.0f32;
        let mut last_cmd = ' ';

        while !cur.is_eof() {
            if let Some(c) = cur.next_cmd() {
                cmd = c;
                if cmd == 'Z' || cmd == 'z' {
                    pb.close();
                    cx = sx;
                    cy = sy;
                    last_cmd = cmd;
                    continue;
                }
            } else if cmd == ' ' {
                break;
            } else if cmd == 'M' {
                cmd = 'L';
            } else if cmd == 'm' {
                cmd = 'l';
            }

            match cmd {
                'M' | 'm' => {
                    let Some(x) = cur.next_num() else {
                        break;
                    };
                    let Some(y) = cur.next_num() else {
                        break;
                    };
                    if cmd == 'm' {
                        cx += x;
                        cy += y;
                    } else {
                        cx = x;
                        cy = y;
                    }
                    sx = cx;
                    sy = cy;
                    pb.move_to(cx, cy);
                }
                'L' | 'l' => {
                    let Some(x) = cur.next_num() else {
                        break;
                    };
                    let Some(y) = cur.next_num() else {
                        break;
                    };
                    if cmd == 'l' {
                        cx += x;
                        cy += y;
                    } else {
                        cx = x;
                        cy = y;
                    }
                    pb.line_to(cx, cy);
                }
                'H' | 'h' => {
                    let Some(x) = cur.next_num() else {
                        break;
                    };
                    cx = if cmd == 'h' { cx + x } else { x };
                    pb.line_to(cx, cy);
                }
                'V' | 'v' => {
                    let Some(y) = cur.next_num() else {
                        break;
                    };
                    cy = if cmd == 'v' { cy + y } else { y };
                    pb.line_to(cx, cy);
                }
                'C' | 'c' => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1, ax2, ay2, ax, ay) = if cmd == 'c' {
                        (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x1, y1, x2, y2, x, y)
                    };
                    pb.cubic_to(ax1, ay1, ax2, ay2, ax, ay);
                    last_cp_x = ax2;
                    last_cp_y = ay2;
                    cx = ax;
                    cy = ay;
                }
                'S' | 's' => {
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1) = if matches!(last_cmd, 'C' | 'c' | 'S' | 's') {
                        (2.0 * cx - last_cp_x, 2.0 * cy - last_cp_y)
                    } else {
                        (cx, cy)
                    };
                    let (ax2, ay2, ax, ay) = if cmd == 's' {
                        (cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x2, y2, x, y)
                    };
                    pb.cubic_to(ax1, ay1, ax2, ay2, ax, ay);
                    last_cp_x = ax2;
                    last_cp_y = ay2;
                    cx = ax;
                    cy = ay;
                }
                'Q' | 'q' => {
                    let (Some(x1), Some(y1), Some(x), Some(y)) = (
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1, ax, ay) = if cmd == 'q' {
                        (cx + x1, cy + y1, cx + x, cy + y)
                    } else {
                        (x1, y1, x, y)
                    };
                    pb.quad_to(ax1, ay1, ax, ay);
                    last_cp_x = ax1;
                    last_cp_y = ay1;
                    cx = ax;
                    cy = ay;
                }
                'T' | 't' => {
                    let (Some(x), Some(y)) = (cur.next_num(), cur.next_num()) else {
                        break;
                    };
                    let (ax1, ay1) = if matches!(last_cmd, 'Q' | 'q' | 'T' | 't') {
                        (2.0 * cx - last_cp_x, 2.0 * cy - last_cp_y)
                    } else {
                        (cx, cy)
                    };
                    let (ax, ay) = if cmd == 't' { (cx + x, cy + y) } else { (x, y) };
                    pb.quad_to(ax1, ay1, ax, ay);
                    last_cp_x = ax1;
                    last_cp_y = ay1;
                    cx = ax;
                    cy = ay;
                }
                'A' | 'a' => {
                    let (
                        Some(rx),
                        Some(ry),
                        Some(rot),
                        Some(large),
                        Some(sweep),
                        Some(x),
                        Some(y),
                    ) = (
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_num(),
                        cur.next_flag(),
                        cur.next_flag(),
                        cur.next_num(),
                        cur.next_num(),
                    ) else {
                        break;
                    };
                    let (ax, ay) = if cmd == 'a' { (cx + x, cy + y) } else { (x, y) };
                    arc_to_cubic(&mut pb, cx, cy, rx, ry, rot, large, sweep, ax, ay);
                    cx = ax;
                    cy = ay;
                }
                _ => break,
            }
            last_cmd = cmd;
        }
        pb.finish()
    }

    #[allow(clippy::too_many_arguments)]
    fn arc_to_cubic(
        pb: &mut PathBuilder,
        x1: f32,
        y1: f32,
        rx_in: f32,
        ry_in: f32,
        phi_deg: f32,
        large_arc: bool,
        sweep: bool,
        x2: f32,
        y2: f32,
    ) {
        if (x1 - x2).abs() < 1e-4 && (y1 - y2).abs() < 1e-4 {
            return;
        }
        let mut rx = rx_in.abs();
        let mut ry = ry_in.abs();
        if rx < 1e-4 || ry < 1e-4 {
            pb.line_to(x2, y2);
            return;
        }
        let phi = phi_deg.to_radians();
        let (sin_p, cos_p) = phi.sin_cos();
        let dx2 = (x1 - x2) * 0.5;
        let dy2 = (y1 - y2) * 0.5;
        let x1p = cos_p * dx2 + sin_p * dy2;
        let y1p = -sin_p * dx2 + cos_p * dy2;

        let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
        if lambda > 1.0 {
            let s = lambda.sqrt();
            rx *= s;
            ry *= s;
        }
        let rx2 = rx * rx;
        let ry2 = ry * ry;
        let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
        let den = rx2 * y1p * y1p + ry2 * x1p * x1p;
        if den < 1e-6 {
            pb.line_to(x2, y2);
            return;
        }
        let factor = (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };
        let cxp = factor * (rx * y1p) / ry;
        let cyp = factor * -(ry * x1p) / rx;
        let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
        let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;

        let vec_angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
            let dot = ux * vx + uy * vy;
            let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-6);
            let a = (dot / len).clamp(-1.0, 1.0).acos();
            if ux * vy - uy * vx < 0.0 {
                -a
            } else {
                a
            }
        };

        let theta1 = vec_angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
        let mut dtheta = vec_angle(
            (x1p - cxp) / rx,
            (y1p - cyp) / ry,
            (-x1p - cxp) / rx,
            (-y1p - cyp) / ry,
        );
        if !sweep && dtheta > 0.0 {
            dtheta -= core::f32::consts::TAU;
        } else if sweep && dtheta < 0.0 {
            dtheta += core::f32::consts::TAU;
        }

        let segs = ((dtheta.abs() / (core::f32::consts::FRAC_PI_2)).ceil() as usize).max(1);
        let delta = dtheta / segs as f32;
        let t = (4.0 / 3.0) * (delta * 0.25).tan();
        let mut cur_t = theta1;
        for _ in 0..segs {
            let next_t = cur_t + delta;
            let (s1, c1) = cur_t.sin_cos();
            let (s2, c2) = next_t.sin_cos();
            let p1x = c1 - t * s1;
            let p1y = s1 + t * c1;
            let p2x = c2 + t * s2;
            let p2y = s2 - t * c2;
            let map_pt = |px: f32, py: f32| -> (f32, f32) {
                let ex = px * rx;
                let ey = py * ry;
                (cos_p * ex - sin_p * ey + cx, sin_p * ex + cos_p * ey + cy)
            };
            let (cp1x, cp1y) = map_pt(p1x, p1y);
            let (cp2x, cp2y) = map_pt(p2x, p2y);
            let (ex, ey) = map_pt(c2, s2);
            pb.cubic_to(cp1x, cp1y, cp2x, cp2y, ex, ey);
            cur_t = next_t;
        }
    }
}

fn parse_svg_num(v: Option<&str>) -> Option<f32> {
    v?.trim().trim_end_matches("px").parse::<f32>().ok()
}

fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Pure-Rust zlib + DEFLATE decompressor (supports BTYPE=0 stored, BTYPE=1 fixed Huffman, BTYPE=2 dynamic).
fn decompress_zlib(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 2 {
        return None;
    }
    let cmf = data[0];
    if (cmf & 0x0F) != 8 {
        return None;
    }
    let flg = data[1];
    let mut start = 2usize;
    if (flg & 0x20) != 0 {
        start += 4; // FDICT
    }
    if start >= data.len() {
        return None;
    }
    inflate_deflate(&data[start..])
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader {
            data,
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    fn read_bit(&mut self) -> Option<u32> {
        if self.byte_pos >= self.data.len() {
            return None;
        }
        let bit = ((self.data[self.byte_pos] >> self.bit_pos) & 1) as u32;
        self.bit_pos += 1;
        if self.bit_pos == 8 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
        Some(bit)
    }

    fn read_bits(&mut self, count: u8) -> Option<u32> {
        let mut val = 0u32;
        for i in 0..count {
            val |= self.read_bit()? << i;
        }
        Some(val)
    }

    fn align_byte(&mut self) {
        if self.bit_pos > 0 {
            self.bit_pos = 0;
            self.byte_pos += 1;
        }
    }
}

fn inflate_deflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut reader = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let bfinal = reader.read_bit()?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                reader.align_byte();
                if reader.byte_pos + 4 > reader.data.len() {
                    return None;
                }
                let len = u16::from_le_bytes([
                    reader.data[reader.byte_pos],
                    reader.data[reader.byte_pos + 1],
                ]) as usize;
                reader.byte_pos += 4;
                if reader.byte_pos + len > reader.data.len() {
                    return None;
                }
                out.extend_from_slice(&reader.data[reader.byte_pos..reader.byte_pos + len]);
                reader.byte_pos += len;
            }
            1 => {
                let (lit_lens, dist_lens) = fixed_huffman_tables();
                decode_huffman_block(&mut reader, &lit_lens, &dist_lens, &mut out)?;
            }
            2 => {
                let hlit = reader.read_bits(5)? as usize + 257;
                let hdist = reader.read_bits(5)? as usize + 1;
                let hclen = reader.read_bits(4)? as usize + 4;
                const CL_ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut cl_lens = [0u8; 19];
                for i in 0..hclen {
                    cl_lens[CL_ORDER[i]] = reader.read_bits(3)? as u8;
                }
                let cl_tree = build_huffman_tree(&cl_lens);
                let mut all_lens = Vec::with_capacity(hlit + hdist);
                while all_lens.len() < hlit + hdist {
                    let sym = decode_symbol(&mut reader, &cl_tree)?;
                    match sym {
                        0..=15 => all_lens.push(sym as u8),
                        16 => {
                            let rep = reader.read_bits(2)? as usize + 3;
                            let prev = *all_lens.last()?;
                            all_lens.resize(all_lens.len() + rep, prev);
                        }
                        17 => {
                            let rep = reader.read_bits(3)? as usize + 3;
                            all_lens.resize(all_lens.len() + rep, 0);
                        }
                        18 => {
                            let rep = reader.read_bits(7)? as usize + 11;
                            all_lens.resize(all_lens.len() + rep, 0);
                        }
                        _ => return None,
                    }
                }
                let lit_tree = build_huffman_tree(&all_lens[..hlit]);
                let dist_tree = build_huffman_tree(&all_lens[hlit..hlit + hdist]);
                decode_huffman_block(&mut reader, &lit_tree, &dist_tree, &mut out)?;
            }
            _ => return None,
        }
        if bfinal == 1 {
            break;
        }
    }
    Some(out)
}

struct HuffTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

fn build_huffman_tree(lengths: &[u8]) -> HuffTree {
    let mut counts = [0u16; 16];
    for &l in lengths {
        if (l as usize) < 16 {
            counts[l as usize] += 1;
        }
    }
    counts[0] = 0;
    let mut offs = [0u16; 16];
    let mut sum = 0u16;
    for bits in 1..16 {
        offs[bits] = sum;
        sum += counts[bits];
    }
    let mut symbols = vec![0u16; sum as usize];
    for (sym, &len) in lengths.iter().enumerate() {
        if len != 0 && (len as usize) < 16 {
            let idx = offs[len as usize] as usize;
            offs[len as usize] += 1;
            symbols[idx] = sym as u16;
        }
    }
    HuffTree { counts, symbols }
}

fn decode_symbol(reader: &mut BitReader, tree: &HuffTree) -> Option<u16> {
    let mut code = 0i32;
    let mut first = 0i32;
    let mut index = 0i32;
    for len in 1..16 {
        code |= reader.read_bit()? as i32;
        let count = tree.counts[len] as i32;
        if code - count < first {
            return tree.symbols.get((index + (code - first)) as usize).copied();
        }
        index += count;
        first += count;
        first <<= 1;
        code <<= 1;
    }
    None
}

fn fixed_huffman_tables() -> (HuffTree, HuffTree) {
    let mut lit = [0u8; 288];
    lit[0..144].fill(8);
    lit[144..256].fill(9);
    lit[256..280].fill(7);
    lit[280..288].fill(8);
    let dist = [5u8; 32];
    (build_huffman_tree(&lit), build_huffman_tree(&dist))
}

fn decode_huffman_block(
    reader: &mut BitReader,
    lit_tree: &HuffTree,
    dist_tree: &HuffTree,
    out: &mut Vec<u8>,
) -> Option<()> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];

    loop {
        let sym = decode_symbol(reader, lit_tree)? as usize;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            break;
        } else {
            let lidx = sym - 257;
            if lidx >= 29 {
                return None;
            }
            let length = LEN_BASE[lidx] + reader.read_bits(LEN_EXTRA[lidx])? as usize;
            let didx = decode_symbol(reader, dist_tree)? as usize;
            if didx >= 30 {
                return None;
            }
            let dist = DIST_BASE[didx] + reader.read_bits(DIST_EXTRA[didx])? as usize;
            if dist > out.len() {
                return None;
            }
            for _ in 0..length {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
    Some(())
}

// --- Pure-Rust Baseline JPEG (SOF0) Decoder ---

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone, Default)]
struct JpegHuff {
    codes: Vec<(u16, u8, u8)>, // (code, len, sym)
}

impl JpegHuff {
    fn from_dht(counts: &[u8; 16], syms: &[u8]) -> Self {
        let mut codes = Vec::new();
        let mut code = 0u16;
        let mut idx = 0usize;
        for bits in 1..=16u8 {
            let cnt = counts[(bits - 1) as usize] as usize;
            for _ in 0..cnt {
                if idx < syms.len() {
                    codes.push((code, bits, syms[idx]));
                    idx += 1;
                }
                code += 1;
            }
            code <<= 1;
        }
        JpegHuff { codes }
    }
}

struct JpegBitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> JpegBitReader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        JpegBitReader {
            data,
            pos,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn fill(&mut self, need: u8) {
        while self.bit_cnt < need {
            let b = if self.pos < self.data.len() {
                let v = self.data[self.pos];
                self.pos += 1;
                if v == 0xFF {
                    if self.pos < self.data.len() && self.data[self.pos] == 0x00 {
                        self.pos += 1; // byte stuffing
                    } else if self.pos < self.data.len()
                        && (0xD0..=0xD7).contains(&self.data[self.pos])
                    {
                        self.pos += 1; // RSTn marker
                        continue;
                    }
                }
                v
            } else {
                0
            };
            self.bit_buf = (self.bit_buf << 8) | (b as u32);
            self.bit_cnt += 8;
        }
    }

    fn read_bits(&mut self, n: u8) -> u32 {
        if n == 0 {
            return 0;
        }
        self.fill(n);
        self.bit_cnt -= n;
        (self.bit_buf >> self.bit_cnt) & ((1u32 << n) - 1)
    }

    fn decode_huff(&mut self, table: &JpegHuff) -> Option<u8> {
        let mut code = 0u16;
        let mut ci = 0usize;
        for len in 1..=16u8 {
            code = (code << 1) | (self.read_bits(1) as u16);
            while ci < table.codes.len() && table.codes[ci].1 == len {
                if table.codes[ci].0 == code {
                    return Some(table.codes[ci].2);
                }
                ci += 1;
            }
        }
        None
    }

    fn receive_extend(&mut self, s: u8) -> i32 {
        if s == 0 {
            return 0;
        }
        let v = self.read_bits(s) as i32;
        if v < (1 << (s - 1)) {
            v + (-1 << s) + 1
        } else {
            v
        }
    }
}

#[derive(Clone, Copy, Default)]
struct JpegComp {
    id: u8,
    h_samp: u8,
    v_samp: u8,
    qt_idx: usize,
    dc_idx: usize,
    ac_idx: usize,
    dc_pred: i32,
}

fn decode_jpeg_baseline(data: &[u8]) -> Option<ImageSurface> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut pos = 2usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut qtables = [[0i32; 64]; 4];
    let mut dc_huff: [Option<JpegHuff>; 4] = [None, None, None, None];
    let mut ac_huff: [Option<JpegHuff>; 4] = [None, None, None, None];
    let mut comps: Vec<JpegComp> = Vec::new();
    let mut restart_interval = 0usize;

    while pos + 1 < data.len() {
        if data[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0xD9 {
            break; // EOI
        }
        if marker == 0x00 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            break;
        }
        let seg = &data[pos + 2..pos + seg_len];
        pos += seg_len;

        match marker {
            0xDB => {
                // DQT
                let mut p = 0;
                while p + 65 <= seg.len() {
                    let info = seg[p];
                    let prec = (info >> 4) & 0xF;
                    let idx = (info & 0xF) as usize;
                    p += 1;
                    if prec == 0 && idx < 4 && p + 64 <= seg.len() {
                        for k in 0..64 {
                            qtables[idx][ZIGZAG[k]] = seg[p + k] as i32;
                        }
                        p += 64;
                    } else {
                        break;
                    }
                }
            }
            0xC0 => {
                // SOF0 Baseline DCT
                if seg.len() < 6 {
                    return None;
                }
                height = u16::from_be_bytes([seg[1], seg[2]]) as usize;
                width = u16::from_be_bytes([seg[3], seg[4]]) as usize;
                let ncomp = seg[5] as usize;
                comps.clear();
                for i in 0..ncomp {
                    if 6 + i * 3 + 3 > seg.len() {
                        return None;
                    }
                    let id = seg[6 + i * 3];
                    let samp = seg[6 + i * 3 + 1];
                    let qt = seg[6 + i * 3 + 2] as usize;
                    comps.push(JpegComp {
                        id,
                        h_samp: (samp >> 4).max(1),
                        v_samp: (samp & 0xF).max(1),
                        qt_idx: qt.min(3),
                        ..Default::default()
                    });
                }
            }
            0xC4 => {
                // DHT
                let mut p = 0;
                while p + 17 <= seg.len() {
                    let info = seg[p];
                    let class = (info >> 4) & 1;
                    let idx = (info & 0xF) as usize;
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&seg[p + 1..p + 17]);
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    p += 17;
                    if p + total > seg.len() || idx >= 4 {
                        break;
                    }
                    let h = JpegHuff::from_dht(&counts, &seg[p..p + total]);
                    if class == 0 {
                        dc_huff[idx] = Some(h);
                    } else {
                        ac_huff[idx] = Some(h);
                    }
                    p += total;
                }
            }
            0xDD => {
                if seg.len() >= 2 {
                    restart_interval = u16::from_be_bytes([seg[0], seg[1]]) as usize;
                }
            }
            0xDA => {
                // SOS
                if seg.is_empty() || width == 0 || height == 0 || comps.is_empty() {
                    return None;
                }
                let nscan = seg[0] as usize;
                for i in 0..nscan {
                    if 1 + i * 2 + 2 > seg.len() {
                        break;
                    }
                    let cid = seg[1 + i * 2];
                    let tbl = seg[1 + i * 2 + 1];
                    if let Some(c) = comps.iter_mut().find(|c| c.id == cid) {
                        c.dc_idx = ((tbl >> 4) & 3) as usize;
                        c.ac_idx = (tbl & 3) as usize;
                    }
                }
                break;
            }
            _ => {}
        }
    }

    if width == 0 || height == 0 || comps.is_empty() {
        return None;
    }

    let max_h = comps.iter().map(|c| c.h_samp as usize).max().unwrap_or(1);
    let max_v = comps.iter().map(|c| c.v_samp as usize).max().unwrap_or(1);
    let mcu_w = max_h * 8;
    let mcu_h = max_v * 8;
    let mcus_x = width.div_ceil(mcu_w);
    let mcus_y = height.div_ceil(mcu_h);

    let mut reader = JpegBitReader::new(data, pos);
    let mut pixels = vec![0u32; width * height];
    let mut mcu_count = 0usize;

    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            if restart_interval > 0 && mcu_count > 0 && mcu_count.is_multiple_of(restart_interval) {
                reader.bit_cnt = 0;
                for c in &mut comps {
                    c.dc_pred = 0;
                }
            }
            mcu_count += 1;

            let mut comp_blocks: Vec<Vec<[i32; 64]>> = Vec::with_capacity(comps.len());
            for c_idx in 0..comps.len() {
                let h_s = comps[c_idx].h_samp as usize;
                let v_s = comps[c_idx].v_samp as usize;
                let mut blocks = Vec::with_capacity(h_s * v_s);
                for _ in 0..(h_s * v_s) {
                    let mut coeffs = [0i32; 64];
                    let dc_t = dc_huff[comps[c_idx].dc_idx].as_ref()?;
                    let ac_t = ac_huff[comps[c_idx].ac_idx].as_ref()?;
                    let s = reader.decode_huff(dc_t)?;
                    let diff = reader.receive_extend(s);
                    comps[c_idx].dc_pred += diff;
                    coeffs[0] = comps[c_idx].dc_pred * qtables[comps[c_idx].qt_idx][0];

                    let mut k = 1usize;
                    while k < 64 {
                        let rs = reader.decode_huff(ac_t)?;
                        if rs == 0 {
                            break;
                        }
                        let run = (rs >> 4) as usize;
                        let sz = rs & 0xF;
                        if rs == 0xF0 {
                            k += 16;
                            continue;
                        }
                        k += run;
                        if k >= 64 {
                            break;
                        }
                        let val = reader.receive_extend(sz);
                        let zz = ZIGZAG[k];
                        coeffs[zz] = val * qtables[comps[c_idx].qt_idx][zz];
                        k += 1;
                    }
                    blocks.push(idct_8x8(&coeffs));
                }
                comp_blocks.push(blocks);
            }

            // Convert MCU YCbCr -> RGB
            for py in 0..mcu_h {
                let gy = my * mcu_h + py;
                if gy >= height {
                    continue;
                }
                for px in 0..mcu_w {
                    let gx = mx * mcu_w + px;
                    if gx >= width {
                        continue;
                    }
                    let sample_comp = |ci: usize| -> i32 {
                        let c = &comps[ci];
                        let cx = (px * c.h_samp as usize) / max_h;
                        let cy = (py * c.v_samp as usize) / max_v;
                        let bx = cx / 8;
                        let by = cy / 8;
                        let blk = &comp_blocks[ci][by * (c.h_samp as usize) + bx];
                        blk[(cy % 8) * 8 + (cx % 8)]
                    };
                    let y_val = sample_comp(0);
                    let (r, g, b) = if comps.len() >= 3 {
                        let cb = sample_comp(1) - 128;
                        let cr = sample_comp(2) - 128;
                        let r = (y_val + ((359 * cr) >> 8)).clamp(0, 255) as u8;
                        let g = (y_val - ((88 * cb + 183 * cr) >> 8)).clamp(0, 255) as u8;
                        let b = (y_val + ((454 * cb) >> 8)).clamp(0, 255) as u8;
                        (r, g, b)
                    } else {
                        let l = y_val.clamp(0, 255) as u8;
                        (l, l, l)
                    };
                    pixels[gy * width + gx] = Color::rgb(r, g, b).to_argb();
                }
            }
        }
    }

    Some(ImageSurface {
        width,
        height,
        pixels,
    })
}

fn idct_8x8(coeffs: &[i32; 64]) -> [i32; 64] {
    // Fixed-point 8x8 separable IDCT (scaled by 2^10)
    const COS: [i32; 64] = [
        1024, 1024, 1024, 1024, 1024, 1024, 1024, 1024, 1420, 1202, 804, 283, -283, -804, -1202,
        -1420, 1338, 554, -554, -1338, -1338, -554, 554, 1338, 1202, -283, -1420, -804, 804, 1420,
        283, -1202, 1024, -1024, -1024, 1024, 1024, -1024, -1024, 1024, 804, -1420, 283, 1202,
        -1202, -283, 1420, -804, 554, -1338, 1338, -554, -554, 1338, -1338, 554, 283, -804, 1202,
        -1420, 1420, -1202, 804, -283,
    ];
    let mut tmp = [0i32; 64];
    for row in 0..8 {
        for x in 0..8 {
            let mut sum = 0i64;
            for u in 0..8 {
                sum += (coeffs[row * 8 + u] as i64) * (COS[u * 8 + x] as i64);
            }
            tmp[row * 8 + x] = (sum >> 10) as i32;
        }
    }
    let mut out = [0i32; 64];
    for col in 0..8 {
        for y in 0..8 {
            let mut sum = 0i64;
            for v in 0..8 {
                sum += (tmp[v * 8 + col] as i64) * (COS[v * 8 + y] as i64);
            }
            out[y * 8 + col] = (((sum >> 13) + 128).clamp(0, 255)) as i32;
        }
    }
    out
}

#[cfg(feature = "std")]
fn decode_avif_isobmff(data: &[u8]) -> Option<ImageSurface> {
    fn find_av1c_config_obus(box_data: &[u8]) -> Option<&[u8]> {
        let mut p = 0usize;
        while p + 8 <= box_data.len() {
            let sz = u32::from_be_bytes([box_data[p], box_data[p + 1], box_data[p + 2], box_data[p + 3]]) as usize;
            let tp = &box_data[p + 4..p + 8];
            if sz < 8 || p + sz > box_data.len() {
                break;
            }
            let inner = &box_data[p + 8..p + sz];
            if tp == b"av1C" {
                return (inner.len() > 4).then_some(&inner[4..]);
            }
            if matches!(tp, b"iprp" | b"ipco") {
                if let Some(found) = find_av1c_config_obus(inner) {
                    return Some(found);
                }
            }
            p += sz;
        }
        None
    }

    let mut config_obus: Option<&[u8]> = None;
    let mut mdat_payload: Option<&[u8]> = None;
    let mut pos = 0usize;
    while pos + 8 <= data.len() {
        let mut box_size = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let box_type = &data[pos + 4..pos + 8];
        let mut hdr_len = 8usize;
        if box_size == 1 && pos + 16 <= data.len() {
            box_size = u64::from_be_bytes([
                data[pos + 8], data[pos + 9], data[pos + 10], data[pos + 11],
                data[pos + 12], data[pos + 13], data[pos + 14], data[pos + 15],
            ]) as usize;
            hdr_len = 16;
        } else if box_size == 0 {
            box_size = data.len() - pos;
        }
        if box_size < hdr_len || pos + box_size > data.len() {
            break;
        }
        let body = &data[pos + hdr_len..pos + box_size];
        if box_type == b"meta" && body.len() > 4 {
            // `meta` is a FullBox (4 bytes version + flags before child boxes)
            config_obus = find_av1c_config_obus(&body[4..]);
        } else if box_type == b"mdat" && !body.is_empty() {
            mdat_payload = Some(body);
        }
        pos += box_size;
    }

    let payload = mdat_payload?;
    let mut dec = super::video_codecs::PureAv1Decoder::new()?;
    let frame = if let Some(cfg) = config_obus.filter(|c| !c.is_empty()) {
        let mut combined = Vec::with_capacity(cfg.len() + payload.len());
        combined.extend_from_slice(cfg);
        combined.extend_from_slice(payload);
        dec.decode_obu_to_argb(&combined)
            .or_else(|| dec.decode_obu_to_argb(payload))
    } else {
        dec.decode_obu_to_argb(payload)
    }?;
    Some(ImageSurface {
        width: frame.width as usize,
        height: frame.height as usize,
        pixels: frame.argb,
    })
}
