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
}
