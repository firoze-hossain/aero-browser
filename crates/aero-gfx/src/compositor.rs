//! Phase 4.3 Retained Layer Compositor:
//! - `256x256` tiled retained layers with damage tracking (`DamageRect`)
//! - 2D/3D `Matrix4x4` transforms + CSS `transform` parser
//! - Compositor-thread `scroll_layer` & `tick_animations` (`opacity` / `transform` / `will-change`)

use alloc::vec;
use alloc::vec::Vec;

use crate::effects::{blend_pixel_mode, round_i32, BlendMode, Rgba8};

/// Standard tile edge length in pixels for retained layer backing stores.
pub const TILE_SIZE: usize = 256;

/// Rectangular damage region in layer-local coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DamageRect {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }
}

/// 4x4 column-major transform matrix for 2D & 3D CSS transforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix4x4 {
    pub m: [f32; 16],
}

impl Default for Matrix4x4 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Matrix4x4 {
    pub const fn identity() -> Self {
        Self {
            m: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0, //
            ],
        }
    }

    pub const fn translate(tx: f32, ty: f32, tz: f32) -> Self {
        Self {
            m: [
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                tx, ty, tz, 1.0, //
            ],
        }
    }

    pub const fn scale(sx: f32, sy: f32, sz: f32) -> Self {
        Self {
            m: [
                sx, 0.0, 0.0, 0.0, //
                0.0, sy, 0.0, 0.0, //
                0.0, 0.0, sz, 0.0, //
                0.0, 0.0, 0.0, 1.0, //
            ],
        }
    }

    pub fn rotate_z(deg: f32) -> Self {
        let r = deg.to_radians();
        let (s, c) = sin_cos(r);
        Self {
            m: [
                c, s, 0.0, 0.0, //
                -s, c, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0, //
            ],
        }
    }

    pub fn mul(&self, rhs: &Self) -> Self {
        let mut out = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                out[col * 4 + row] = self.m[row] * rhs.m[col * 4]
                    + self.m[4 + row] * rhs.m[col * 4 + 1]
                    + self.m[8 + row] * rhs.m[col * 4 + 2]
                    + self.m[12 + row] * rhs.m[col * 4 + 3];
            }
        }
        Self { m: out }
    }

    pub fn transform_point(&self, x: f32, y: f32) -> (f32, f32) {
        let w = (self.m[3] * x + self.m[7] * y + self.m[15]).max(1e-5);
        let nx = (self.m[0] * x + self.m[4] * y + self.m[12]) / w;
        let ny = (self.m[1] * x + self.m[5] * y + self.m[13]) / w;
        (nx, ny)
    }

    pub fn is_axis_aligned_translation(&self) -> bool {
        (self.m[0] - 1.0).abs() < 1e-4
            && self.m[1].abs() < 1e-4
            && self.m[4].abs() < 1e-4
            && (self.m[5] - 1.0).abs() < 1e-4
    }

    pub fn translation(&self) -> (f32, f32) {
        (self.m[12], self.m[13])
    }

    pub fn lerp(&self, to: &Self, t: f32) -> Self {
        let mut m = [0.0f32; 16];
        for (i, dst) in m.iter_mut().enumerate() {
            *dst = self.m[i] + (to.m[i] - self.m[i]) * t;
        }
        Self { m }
    }

    /// Parses CSS `transform` functions (`translate`, `translateX`, `translateY`, `translate3d`,
    /// `scale`, `scaleX`, `scaleY`, `rotate`, `rotateZ`).
    pub fn parse_css_transform(s: &str) -> Self {
        let mut mat = Self::identity();
        let lower = s.trim().to_ascii_lowercase();
        let mut rest = lower.as_str();
        while let Some(open) = rest.find('(') {
            let fn_name = rest[..open].split_whitespace().last().unwrap_or("");
            let after = &rest[open + 1..];
            let Some(close) = after.find(')') else {
                break;
            };
            let args_str = &after[..close];
            let nums: Vec<f32> = args_str
                .split(',')
                .filter_map(|a| {
                    let t = a.trim().trim_end_matches("px").trim_end_matches("deg");
                    t.parse::<f32>().ok()
                })
                .collect();
            let step = match fn_name {
                "translate" => Self::translate(
                    nums.first().copied().unwrap_or(0.0),
                    nums.get(1).copied().unwrap_or(0.0),
                    0.0,
                ),
                "translatex" => Self::translate(nums.first().copied().unwrap_or(0.0), 0.0, 0.0),
                "translatey" => Self::translate(0.0, nums.first().copied().unwrap_or(0.0), 0.0),
                "translate3d" => Self::translate(
                    nums.first().copied().unwrap_or(0.0),
                    nums.get(1).copied().unwrap_or(0.0),
                    nums.get(2).copied().unwrap_or(0.0),
                ),
                "scale" => {
                    let sx = nums.first().copied().unwrap_or(1.0);
                    let sy = nums.get(1).copied().unwrap_or(sx);
                    Self::scale(sx, sy, 1.0)
                }
                "scalex" => Self::scale(nums.first().copied().unwrap_or(1.0), 1.0, 1.0),
                "scaley" => Self::scale(1.0, nums.first().copied().unwrap_or(1.0), 1.0),
                "rotate" | "rotatez" => Self::rotate_z(nums.first().copied().unwrap_or(0.0)),
                _ => Self::identity(),
            };
            mat = mat.mul(&step);
            rest = &after[close + 1..];
        }
        mat
    }
}

/// Animation timing easing function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    #[default]
    Linear,
    EaseInOut,
}

impl Easing {
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseInOut => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// Compositor-thread animated property (`opacity` or `transform`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PropertyAnimation {
    Opacity { from: f32, to: f32 },
    Transform { from: Matrix4x4, to: Matrix4x4 },
}

/// Active compositor-thread animation attached to a `RetainedLayer`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerAnimation {
    pub layer_id: u64,
    pub property: PropertyAnimation,
    pub duration_ms: f32,
    pub elapsed_ms: f32,
    pub easing: Easing,
    pub loop_forever: bool,
}

/// A single `256x256` tile metadata slot with dirty damage flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerTile {
    pub col: u32,
    pub row: u32,
    pub dirty: bool,
}

/// Retained compositor layer with tiled backing store and damage tracking.
#[derive(Debug, Clone)]
pub struct RetainedLayer {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub width: u32,
    pub height: u32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub opacity: f32,
    pub transform: Matrix4x4,
    pub blend_mode: BlendMode,
    pub will_change: bool,
    pub pixels: Vec<u32>,
    pub tiles: Vec<LayerTile>,
    pub tiles_x: u32,
    pub tiles_y: u32,
}

impl RetainedLayer {
    pub fn new(id: u64, x: f32, y: f32, width: u32, height: u32, fill_xrgb: u32) -> Self {
        let tiles_x = width.div_ceil(TILE_SIZE as u32).max(1);
        let tiles_y = height.div_ceil(TILE_SIZE as u32).max(1);
        let mut tiles = Vec::with_capacity((tiles_x * tiles_y) as usize);
        for row in 0..tiles_y {
            for col in 0..tiles_x {
                tiles.push(LayerTile {
                    col,
                    row,
                    dirty: true,
                });
            }
        }
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            id,
            x,
            y,
            width,
            height,
            scroll_x: 0.0,
            scroll_y: 0.0,
            opacity: 1.0,
            transform: Matrix4x4::identity(),
            blend_mode: BlendMode::Normal,
            will_change: false,
            pixels: vec![fill_xrgb; len],
            tiles,
            tiles_x,
            tiles_y,
        }
    }

    /// Marks tiles overlapping `rect` as dirty for incremental re-rasterization.
    pub fn mark_damage(&mut self, rect: DamageRect) {
        for tile in &mut self.tiles {
            let tile_rect = DamageRect::new(
                tile.col * TILE_SIZE as u32,
                tile.row * TILE_SIZE as u32,
                TILE_SIZE as u32,
                TILE_SIZE as u32,
            );
            if tile_rect.intersects(&rect) {
                tile.dirty = true;
            }
        }
    }

    pub fn dirty_tile_count(&self) -> usize {
        self.tiles.iter().filter(|t| t.dirty).count()
    }

    pub fn clear_damage(&mut self) {
        for tile in &mut self.tiles {
            tile.dirty = false;
        }
    }
}

/// Retained tiled layer compositor supporting O(1) scroll offsets & compositor-thread animations.
#[derive(Debug, Clone, Default)]
pub struct RetainedCompositor {
    pub layers: Vec<RetainedLayer>,
    pub animations: Vec<LayerAnimation>,
}

impl RetainedCompositor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_layer(&mut self, layer: RetainedLayer) {
        self.layers.push(layer);
    }

    pub fn add_animation(&mut self, anim: LayerAnimation) {
        self.animations.push(anim);
    }

    /// Updates compositor-thread `scroll_x`/`scroll_y` without re-running layout or tile rasterization.
    pub fn scroll_layer(&mut self, layer_id: u64, dx: f32, dy: f32) -> bool {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == layer_id) {
            layer.scroll_x += dx;
            layer.scroll_y += dy;
            true
        } else {
            false
        }
    }

    /// Advances active `opacity` and `transform` animations by `dt_ms`.
    pub fn tick_animations(&mut self, dt_ms: f32) {
        let mut completed = Vec::new();
        for (idx, anim) in self.animations.iter_mut().enumerate() {
            anim.elapsed_ms += dt_ms.max(0.0);
            let dur = anim.duration_ms.max(1.0);
            let raw_t = if anim.loop_forever {
                (anim.elapsed_ms % dur) / dur
            } else {
                (anim.elapsed_ms / dur).min(1.0)
            };
            let t = anim.easing.eval(raw_t);
            if let Some(layer) = self.layers.iter_mut().find(|l| l.id == anim.layer_id) {
                match anim.property {
                    PropertyAnimation::Opacity { from, to } => {
                        layer.opacity = (from + (to - from) * t).clamp(0.0, 1.0);
                    }
                    PropertyAnimation::Transform { from, to } => {
                        layer.transform = from.lerp(&to, t);
                    }
                }
            }
            if !anim.loop_forever && anim.elapsed_ms >= dur {
                completed.push(idx);
            }
        }
        for idx in completed.into_iter().rev() {
            self.animations.remove(idx);
        }
    }

    /// Composites all visible retained layers onto an `XRGB` surface (`width x height`).
    pub fn composite_to_surface(&self, out: &mut [u32], width: usize, height: usize) {
        if out.len() < width * height {
            return;
        }
        for layer in &self.layers {
            if layer.opacity <= 0.001 || layer.width == 0 || layer.height == 0 {
                continue;
            }
            let lw = layer.width as usize;
            let lh = layer.height as usize;
            if layer.pixels.len() < lw * lh {
                continue;
            }

            if layer.transform.is_axis_aligned_translation()
                && (layer.opacity - 1.0).abs() < 1e-3
                && layer.blend_mode == BlendMode::Normal
            {
                let (tx, ty) = layer.transform.translation();
                let ox = round_i32(layer.x + tx - layer.scroll_x);
                let oy = round_i32(layer.y + ty - layer.scroll_y);
                let x0 = ox.max(0) as usize;
                let y0 = oy.max(0) as usize;
                let x1 = (ox + lw as isize).min(width as isize).max(0) as usize;
                let y1 = (oy + lh as isize).min(height as isize).max(0) as usize;
                if x1 <= x0 || y1 <= y0 {
                    continue;
                }
                let copy_w = x1 - x0;
                let src_x0 = (x0 as isize - ox) as usize;
                for py in y0..y1 {
                    let sy = (py as isize - oy) as usize;
                    let src_row = sy * lw + src_x0;
                    let dst_row = py * width + x0;
                    out[dst_row..dst_row + copy_w]
                        .copy_from_slice(&layer.pixels[src_row..src_row + copy_w]);
                }
            } else {
                let (tx, ty) = layer.transform.translation();
                let ox = round_i32(layer.x + tx - layer.scroll_x);
                let oy = round_i32(layer.y + ty - layer.scroll_y);
                let x0 = ox.max(0) as usize;
                let y0 = oy.max(0) as usize;
                let x1 = (ox + lw as isize).min(width as isize).max(0) as usize;
                let y1 = (oy + lh as isize).min(height as isize).max(0) as usize;
                let alpha_u8 = round_i32((layer.opacity * 255.0).clamp(0.0, 255.0)) as u8;
                for py in y0..y1 {
                    let sy = (py as isize - oy) as usize;
                    let dst_row = py * width;
                    let src_row = sy * lw;
                    for px in x0..x1 {
                        let sx = (px as isize - ox) as usize;
                        let mut fg = Rgba8::from_xrgb(layer.pixels[src_row + sx]);
                        fg.a = alpha_u8;
                        out[dst_row + px] =
                            blend_pixel_mode(out[dst_row + px], fg, 1.0, layer.blend_mode);
                    }
                }
            }
        }
    }
}

fn sin_cos(rad: f32) -> (f32, f32) {
    #[cfg(feature = "std")]
    {
        rad.sin_cos()
    }
    #[cfg(not(feature = "std"))]
    {
        let mut x = rad % (2.0 * core::f32::consts::PI);
        if x > core::f32::consts::PI {
            x -= 2.0 * core::f32::consts::PI;
        } else if x < -core::f32::consts::PI {
            x += 2.0 * core::f32::consts::PI;
        }
        let x2 = x * x;
        let s = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0));
        let c = 1.0 - x2 / 2.0 * (1.0 - x2 / 12.0);
        (s, c)
    }
}
