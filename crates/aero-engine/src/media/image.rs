//! # Aero Image & SVG Surface
//!
//! Pure-Rust, `no_std + alloc` image buffer, PPM/BMP/TGA decoders,
//! alpha-blended blitting, and basic `<canvas>` / `<svg>` rasterization.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    string::String,
    vec,
    vec::Vec,
};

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
        let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]).unsigned_abs() as usize;
        let h_raw = i32::from_le_bytes([data[22], data[23], data[24], data[25]]);
        let top_down = h_raw < 0;
        let h = h_raw.unsigned_abs() as usize;
        let bpp = u16::from_le_bytes([data[28], data[29]]) as usize;
        if bpp != 24 && bpp != 32 {
            return None;
        }
        let bytes_per_px = bpp / 8;
        let row_stride = ((w * bytes_per_px + 3) / 4) * 4;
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

    /// Auto-detects image format (PNG, BMP, PPM) and decodes into `ImageSurface`.
    pub fn decode_auto(data: &[u8]) -> Option<Self> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            Self::decode_png(data)
        } else if data.starts_with(b"BM") {
            Self::decode_bmp(data)
        } else if data.starts_with(b"P6") {
            Self::decode_ppm(data)
        } else {
            None
        }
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
            let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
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
                    for rgb in chunk.chunks_exact(3) {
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
    pub fn render_svg_node(svg_node: &crate::dom::Node, width: usize, height: usize) -> Self {
        let mut surf = ImageSurface::new(width.max(1), height.max(1), Color::TRANSPARENT);
        for child in &svg_node.children {
            if let Some(elem) = child.element_data() {
                let fill = elem
                    .get_attr("fill")
                    .and_then(Color::parse)
                    .unwrap_or(Color::WHITE);
                let stroke = elem.get_attr("stroke").and_then(Color::parse);
                match elem.tag_name.as_str() {
                    "rect" => {
                        let x = parse_svg_num(elem.get_attr("x")).unwrap_or(0.0) as i32;
                        let y = parse_svg_num(elem.get_attr("y")).unwrap_or(0.0) as i32;
                        let w = parse_svg_num(elem.get_attr("width")).unwrap_or(width as f32) as i32;
                        let h = parse_svg_num(elem.get_attr("height")).unwrap_or(height as f32) as i32;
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
        surf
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
