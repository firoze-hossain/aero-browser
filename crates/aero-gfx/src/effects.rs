//! Phase 4.2 Visual Effects: analytic AA, gradients, Gaussian blur/shadows,
//! CSS filters, blend modes, clip masks, and subpixel LCD text rendering.

use alloc::vec;
use alloc::vec::Vec;

/// 32-bit RGBA color (`no_std + alloc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn to_xrgb(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    pub const fn from_xrgb(px: u32) -> Self {
        Self {
            r: ((px >> 16) & 0xFF) as u8,
            g: ((px >> 8) & 0xFF) as u8,
            b: (px & 0xFF) as u8,
            a: 255,
        }
    }
}

/// CSS `mix-blend-mode` variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
}

/// Blends foreground `fg` over background `bg_xrgb` using `BlendMode` and coverage `cov` (`0..=1`).
pub fn blend_pixel_mode(bg_xrgb: u32, fg: Rgba8, cov: f32, mode: BlendMode) -> u32 {
    let alpha = ((fg.a as f32 / 255.0) * cov).clamp(0.0, 1.0);
    if alpha <= 0.001 {
        return bg_xrgb;
    }
    let bg = Rgba8::from_xrgb(bg_xrgb);
    let mix_chan = |b: u8, s: u8| -> u8 {
        let bf = b as f32 / 255.0;
        let sf = s as f32 / 255.0;
        let blended = match mode {
            BlendMode::Normal => sf,
            BlendMode::Multiply => bf * sf,
            BlendMode::Screen => 1.0 - (1.0 - bf) * (1.0 - sf),
            BlendMode::Overlay => {
                if bf < 0.5 {
                    2.0 * bf * sf
                } else {
                    1.0 - 2.0 * (1.0 - bf) * (1.0 - sf)
                }
            }
        };
        let out = bf * (1.0 - alpha) + blended * alpha;
        (out * 255.0 + 0.5).clamp(0.0, 255.0) as u8
    };
    let r = mix_chan(bg.r, fg.r);
    let g = mix_chan(bg.g, fg.g);
    let b = mix_chan(bg.b, fg.b);
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Subpixel LCD RGB blending with per-channel `(cov_r, cov_g, cov_b)` coverage.
pub fn blend_subpixel_rgb(bg_xrgb: u32, fg: Rgba8, cov_r: u8, cov_g: u8, cov_b: u8) -> u32 {
    let bg = Rgba8::from_xrgb(bg_xrgb);
    let fa = fg.a as f32 / 255.0;
    let chan = |b: u8, s: u8, c: u8| -> u8 {
        let a = (c as f32 / 255.0) * fa;
        ((b as f32 * (1.0 - a) + s as f32 * a) + 0.5).clamp(0.0, 255.0) as u8
    };
    let r = chan(bg.r, fg.r, cov_r);
    let g = chan(bg.g, fg.g, cov_g);
    let b = chan(bg.b, fg.b, cov_b);
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Analytic signed-distance-field (SDF) anti-aliased coverage (`0.0..=1.0`) for a rounded rectangle.
pub fn aa_coverage_rounded_rect(px: f32, py: f32, w: f32, h: f32, radius: f32) -> f32 {
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let cx = px - w * 0.5;
    let cy = py - h * 0.5;
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;
    let dx = cx.abs() - hx;
    let dy = cy.abs() - hy;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    let dist = sqrt_f32(ox * ox + oy * oy) + dx.max(dy).min(0.0) - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

/// Fills an analytic anti-aliased rounded rectangle onto an `XRGB` surface.
#[allow(clippy::too_many_arguments)]
pub fn fill_aa_rounded_rect(
    surface: &mut [u32],
    surf_w: usize,
    surf_h: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: Rgba8,
) {
    let x0 = floor_i32(x).max(0) as usize;
    let y0 = floor_i32(y).max(0) as usize;
    let x1 = ceil_i32(x + w).min(surf_w as isize).max(0) as usize;
    let y1 = ceil_i32(y + h).min(surf_h as isize).max(0) as usize;
    for py in y0..y1 {
        let row = py * surf_w;
        for px in x0..x1 {
            let cov =
                aa_coverage_rounded_rect(px as f32 + 0.5 - x, py as f32 + 0.5 - y, w, h, radius);
            if cov > 0.0 {
                surface[row + px] =
                    blend_pixel_mode(surface[row + px], color, cov, BlendMode::Normal);
            }
        }
    }
}

/// Gradient color stop `(offset 0..=1, color)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorStop {
    pub offset: f32,
    pub color: Rgba8,
}

/// CSS Gradient descriptor (Linear, Radial, Conic).
#[derive(Debug, Clone)]
pub enum GradientKind {
    Linear {
        angle_deg: f32,
        stops: Vec<ColorStop>,
    },
    Radial {
        cx: f32,
        cy: f32,
        radius: f32,
        stops: Vec<ColorStop>,
    },
    Conic {
        cx: f32,
        cy: f32,
        start_deg: f32,
        stops: Vec<ColorStop>,
    },
}

fn lerp_stops(stops: &[ColorStop], t: f32) -> Rgba8 {
    if stops.is_empty() {
        return Rgba8::new(0, 0, 0, 0);
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].offset {
        return stops[0].color;
    }
    for win in stops.windows(2) {
        let a = win[0];
        let b = win[1];
        if t <= b.offset {
            let span = (b.offset - a.offset).max(1e-5);
            let k = (t - a.offset) / span;
            let mix = |c0: u8, c1: u8| -> u8 {
                (c0 as f32 + (c1 as f32 - c0 as f32) * k + 0.5).clamp(0.0, 255.0) as u8
            };
            return Rgba8::new(
                mix(a.color.r, b.color.r),
                mix(a.color.g, b.color.g),
                mix(a.color.b, b.color.b),
                mix(a.color.a, b.color.a),
            );
        }
    }
    stops[stops.len() - 1].color
}

/// Evaluates a linear, radial, or conic gradient at normalized or pixel coordinates `(px, py)` in `(w, h)`.
pub fn sample_gradient(kind: &GradientKind, px: f32, py: f32, w: f32, h: f32) -> Rgba8 {
    match kind {
        GradientKind::Linear { angle_deg, stops } => {
            let rad = (*angle_deg - 90.0).to_radians();
            let dx = cos_approx(rad);
            let dy = sin_approx(rad);
            let nx = (px / w.max(1.0)) - 0.5;
            let ny = (py / h.max(1.0)) - 0.5;
            let t = (nx * dx + ny * dy) + 0.5;
            lerp_stops(stops, t)
        }
        GradientKind::Radial {
            cx,
            cy,
            radius,
            stops,
        } => {
            let dx = px - *cx;
            let dy = py - *cy;
            let dist = sqrt_f32(dx * dx + dy * dy);
            let t = dist / radius.max(1.0);
            lerp_stops(stops, t)
        }
        GradientKind::Conic {
            cx,
            cy,
            start_deg,
            stops,
        } => {
            let dx = px - *cx;
            let dy = py - *cy;
            let mut deg = atan2_deg(dy, dx) + 90.0 - *start_deg;
            deg = ((deg % 360.0) + 360.0) % 360.0;
            lerp_stops(stops, deg / 360.0)
        }
    }
}

/// Separable box/Gaussian approximation blur on an `XRGB` buffer.
pub fn gaussian_blur_rgba(buf: &mut [u32], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 || buf.len() < w * h {
        return;
    }
    let r = radius.min(32);
    let mut tmp = vec![0u32; w * h];
    let win = (2 * r + 1) as u32;

    // Horizontal pass
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut sr = 0u32;
            let mut sg = 0u32;
            let mut sb = 0u32;
            for k in 0..=(2 * r) {
                let sx = (x as isize + k as isize - r as isize).clamp(0, w as isize - 1) as usize;
                let px = buf[row + sx];
                sr += (px >> 16) & 0xFF;
                sg += (px >> 8) & 0xFF;
                sb += px & 0xFF;
            }
            tmp[row + x] = ((sr / win) << 16) | ((sg / win) << 8) | (sb / win);
        }
    }

    // Vertical pass
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut sr = 0u32;
            let mut sg = 0u32;
            let mut sb = 0u32;
            for k in 0..=(2 * r) {
                let sy = (y as isize + k as isize - r as isize).clamp(0, h as isize - 1) as usize;
                let px = tmp[sy * w + x];
                sr += (px >> 16) & 0xFF;
                sg += (px >> 8) & 0xFF;
                sb += px & 0xFF;
            }
            buf[row + x] = ((sr / win) << 16) | ((sg / win) << 8) | (sb / win);
        }
    }
}

/// Renders a soft Gaussian `box-shadow` onto an `XRGB` surface.
#[allow(clippy::too_many_arguments)]
pub fn render_box_shadow(
    surface: &mut [u32],
    surf_w: usize,
    surf_h: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    blur_radius: f32,
    spread: f32,
    radius: f32,
    color: Rgba8,
) {
    if color.a == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let sx = x + dx - spread;
    let sy = y + dy - spread;
    let sw = (w + spread * 2.0).max(0.0);
    let sh = (h + spread * 2.0).max(0.0);
    let pad = (ceil_i32(blur_radius) as f32).max(1.0);
    let x0 = floor_i32(sx - pad).max(0) as usize;
    let y0 = floor_i32(sy - pad).max(0) as usize;
    let x1 = ceil_i32(sx + sw + pad).min(surf_w as isize).max(0) as usize;
    let y1 = ceil_i32(sy + sh + pad).min(surf_h as isize).max(0) as usize;
    let elem_r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let elem_hx = w * 0.5 - elem_r;
    let elem_hy = h * 0.5 - elem_r;
    for py in y0..y1 {
        let row = py * surf_w;
        for px in x0..x1 {
            let ecx = px as f32 + 0.5 - (x + w * 0.5);
            let ecy = py as f32 + 0.5 - (y + h * 0.5);
            let eddx = (ecx.abs() - elem_hx).max(0.0);
            let eddy = (ecy.abs() - elem_hy).max(0.0);
            let elem_dist = sqrt_f32(eddx * eddx + eddy * eddy)
                + (ecx.abs() - elem_hx).max(ecy.abs() - elem_hy).min(0.0)
                - elem_r;
            if elem_dist <= 0.0 {
                continue;
            }
            let cx = px as f32 + 0.5 - (sx + sw * 0.5);
            let cy = py as f32 + 0.5 - (sy + sh * 0.5);
            let r = radius.clamp(0.0, (sw * 0.5).min(sh * 0.5));
            let hx = sw * 0.5 - r;
            let hy = sh * 0.5 - r;
            let ddx = (cx.abs() - hx).max(0.0);
            let ddy = (cy.abs() - hy).max(0.0);
            let dist =
                sqrt_f32(ddx * ddx + ddy * ddy) + (cx.abs() - hx).max(cy.abs() - hy).min(0.0) - r;
            let cov = if dist <= 0.0 {
                1.0
            } else {
                (1.0 - dist / pad).clamp(0.0, 1.0)
            };
            if cov > 0.0 {
                surface[row + px] =
                    blend_pixel_mode(surface[row + px], color, cov * cov, BlendMode::Normal);
            }
        }
    }
}

/// Renders an inset CSS `box-shadow` clipped to the box interior `(x, y, w, h)`.
#[allow(clippy::too_many_arguments)]
pub fn render_inset_box_shadow(
    surface: &mut [u32],
    surf_w: usize,
    surf_h: usize,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    blur_radius: f32,
    spread: f32,
    radius: f32,
    color: Rgba8,
) {
    if color.a == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let x0 = floor_i32(x).max(0) as usize;
    let y0 = floor_i32(y).max(0) as usize;
    let x1 = ceil_i32(x + w).min(surf_w as isize).max(0) as usize;
    let y1 = ceil_i32(y + h).min(surf_h as isize).max(0) as usize;
    let br = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let bhx = w * 0.5 - br;
    let bhy = h * 0.5 - br;

    let ix = x + dx + spread;
    let iy = y + dy + spread;
    let iw = (w - spread * 2.0).max(0.0);
    let ih = (h - spread * 2.0).max(0.0);
    let ir = (radius - spread).clamp(0.0, (iw * 0.5).min(ih * 0.5));
    let ihx = iw * 0.5 - ir;
    let ihy = ih * 0.5 - ir;
    let blur = blur_radius.max(0.5);

    for py in y0..y1 {
        let row = py * surf_w;
        for px in x0..x1 {
            let pxf = px as f32 + 0.5;
            let pyf = py as f32 + 0.5;
            // Clip to outer rounded box
            let bcx = pxf - (x + w * 0.5);
            let bcy = pyf - (y + h * 0.5);
            let bdx = (bcx.abs() - bhx).max(0.0);
            let bdy = (bcy.abs() - bhy).max(0.0);
            let dist_box = sqrt_f32(bdx * bdx + bdy * bdy)
                + (bcx.abs() - bhx).max(bcy.abs() - bhy).min(0.0)
                - br;
            if dist_box > 0.5 {
                continue;
            }
            let box_cov = (0.5 - dist_box).clamp(0.0, 1.0);

            let shadow_cov = if iw <= 0.0 || ih <= 0.0 {
                1.0
            } else {
                let icx = pxf - (ix + iw * 0.5);
                let icy = pyf - (iy + ih * 0.5);
                let idx = (icx.abs() - ihx).max(0.0);
                let idy = (icy.abs() - ihy).max(0.0);
                let dist_in = sqrt_f32(idx * idx + idy * idy)
                    + (icx.abs() - ihx).max(icy.abs() - ihy).min(0.0)
                    - ir;
                if dist_in >= 0.0 {
                    1.0
                } else {
                    (1.0 + dist_in / blur).clamp(0.0, 1.0)
                }
            };
            let cov = box_cov * shadow_cov;
            if cov > 0.0 {
                surface[row + px] =
                    blend_pixel_mode(surface[row + px], color, cov, BlendMode::Normal);
            }
        }
    }
}

/// Alpha clip mask (`0..=255` coverage per pixel) for rounded/path clipping (`no_std + alloc`).
#[derive(Debug, Clone)]
pub struct ClipMask {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
}

impl ClipMask {
    /// Builds a rounded-rectangle analytic AA clip mask.
    pub fn rounded_rect(x: usize, y: usize, width: usize, height: usize, radius: f32) -> Self {
        let mut alpha = vec![0u8; width.saturating_mul(height)];
        for py in 0..height {
            for px in 0..width {
                let cov = aa_coverage_rounded_rect(
                    px as f32 + 0.5,
                    py as f32 + 0.5,
                    width as f32,
                    height as f32,
                    radius,
                );
                alpha[py * width + px] = (cov * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
        Self {
            x,
            y,
            width,
            height,
            alpha,
        }
    }

    /// Returns mask coverage `0.0..=1.0` at surface pixel `(px, py)`.
    pub fn coverage_at(&self, px: usize, py: usize) -> f32 {
        if px < self.x || py < self.y {
            return 0.0;
        }
        let lx = px - self.x;
        let ly = py - self.y;
        if lx >= self.width || ly >= self.height {
            return 0.0;
        }
        self.alpha[ly * self.width + lx] as f32 / 255.0
    }
}

/// Alpha clip mask (`0..=255` coverage) helper.
pub fn parse_css_blend_mode(s: &str) -> BlendMode {
    match s.trim().to_ascii_lowercase().as_str() {
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        _ => BlendMode::Normal,
    }
}

/// CSS `filter` operation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterOp {
    Blur(f32),
    Brightness(f32),
    Contrast(f32),
    Grayscale(f32),
    DropShadow {
        dx: f32,
        dy: f32,
        blur: f32,
        color: Rgba8,
    },
}

/// Applies CSS `filter` operations in-place on an `XRGB` pixel buffer.
pub fn apply_filters_rgba(buf: &mut [u32], w: usize, h: usize, ops: &[FilterOp]) {
    for op in ops {
        match *op {
            FilterOp::Blur(r) => gaussian_blur_rgba(buf, w, h, r.max(0.0) as usize),
            FilterOp::Brightness(factor) => {
                for px in buf.iter_mut() {
                    let c = Rgba8::from_xrgb(*px);
                    let r = (c.r as f32 * factor).clamp(0.0, 255.0) as u8;
                    let g = (c.g as f32 * factor).clamp(0.0, 255.0) as u8;
                    let b = (c.b as f32 * factor).clamp(0.0, 255.0) as u8;
                    *px = Rgba8::new(r, g, b, 255).to_xrgb();
                }
            }
            FilterOp::Contrast(factor) => {
                for px in buf.iter_mut() {
                    let c = Rgba8::from_xrgb(*px);
                    let adj = |v: u8| -> u8 {
                        (((v as f32 / 255.0 - 0.5) * factor + 0.5) * 255.0).clamp(0.0, 255.0) as u8
                    };
                    *px = Rgba8::new(adj(c.r), adj(c.g), adj(c.b), 255).to_xrgb();
                }
            }
            FilterOp::Grayscale(amount) => {
                let k = amount.clamp(0.0, 1.0);
                for px in buf.iter_mut() {
                    let c = Rgba8::from_xrgb(*px);
                    let luma = 0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32;
                    let mix = |v: u8| -> u8 {
                        (v as f32 * (1.0 - k) + luma * k + 0.5).clamp(0.0, 255.0) as u8
                    };
                    *px = Rgba8::new(mix(c.r), mix(c.g), mix(c.b), 255).to_xrgb();
                }
            }
            FilterOp::DropShadow { .. } => {}
        }
    }
}

pub(crate) fn floor_i32(v: f32) -> isize {
    let i = v as isize;
    if (i as f32) > v {
        i - 1
    } else {
        i
    }
}

pub(crate) fn ceil_i32(v: f32) -> isize {
    let i = v as isize;
    if (i as f32) < v {
        i + 1
    } else {
        i
    }
}

pub(crate) fn round_i32(v: f32) -> isize {
    if v >= 0.0 {
        (v + 0.5) as isize
    } else {
        (v - 0.5) as isize
    }
}

fn sqrt_f32(v: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        v.sqrt()
    }
    #[cfg(not(feature = "std"))]
    {
        if v <= 0.0 {
            return 0.0;
        }
        let mut x = v;
        for _ in 0..8 {
            x = 0.5 * (x + v / x);
        }
        x
    }
}

fn sin_approx(rad: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        rad.sin()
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
        x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0))
    }
}

fn cos_approx(rad: f32) -> f32 {
    sin_approx(rad + core::f32::consts::FRAC_PI_2)
}

fn atan2_deg(y: f32, x: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        y.atan2(x).to_degrees()
    }
    #[cfg(not(feature = "std"))]
    {
        if x == 0.0 {
            return if y >= 0.0 { 90.0 } else { -90.0 };
        }
        let z = y / x;
        let abs_z = z.abs();
        let rad = if abs_z <= 1.0 {
            z / (1.0 + 0.28 * z * z)
        } else {
            let sign = if z >= 0.0 { 1.0 } else { -1.0 };
            sign * core::f32::consts::FRAC_PI_2 - z / (z * z + 0.28)
        };
        let deg = rad * (180.0 / core::f32::consts::PI);
        if x < 0.0 {
            if y >= 0.0 {
                deg + 180.0
            } else {
                deg - 180.0
            }
        } else {
            deg
        }
    }
}
