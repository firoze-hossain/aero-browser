//! Zero-copy GPU YUV -> RGB video presentation layer (`aero-gfx`).
//!
//! Provides `Yuv420Frame`, a WGSL `YUV_TO_RGB_WGSL` shader for `wgpu` zero-copy GPU
//! conversion, and a `no_std + alloc` CPU BT.709/BT.601 fallback.

use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum YuvColorSpace {
    #[default]
    Bt709,
    Bt601,
}

#[derive(Debug, Clone)]
pub struct Yuv420Frame {
    pub width: u32,
    pub height: u32,
    pub y_stride: u32,
    pub uv_stride: u32,
    pub y_plane: Vec<u8>,
    pub u_plane: Vec<u8>,
    pub v_plane: Vec<u8>,
    pub color_space: YuvColorSpace,
}

/// WGSL shader for direct GPU YUV420 -> RGBA8 conversion (BT.709 studio swing).
pub const YUV_TO_RGB_WGSL: &str = r#"
@group(0) @binding(0) var y_tex: texture_2d<f32>;
@group(0) @binding(1) var u_tex: texture_2d<f32>;
@group(0) @binding(2) var v_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

@fragment
fn fs_yuv_to_rgb(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let y = (textureSample(y_tex, samp, uv).r - 0.0625) * 1.16438356;
    let u = textureSample(u_tex, samp, uv).r - 0.5;
    let v = textureSample(v_tex, samp, uv).r - 0.5;
    let r = clamp(y + 1.79274107 * v, 0.0, 1.0);
    let g = clamp(y - 0.21324861 * u - 0.53290933 * v, 0.0, 1.0);
    let b = clamp(y + 2.11240179 * u, 0.0, 1.0);
    return vec4<f32>(r, g, b, 1.0);
}
"#;

/// Converts a `Yuv420Frame` to packed `0xFFRRGGBB` pixels using integer BT.709/BT.601 math.
pub fn yuv420_to_xrgb_cpu(frame: &Yuv420Frame, out: &mut [u32]) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w == 0 || h == 0 || out.len() < w * h {
        return;
    }
    let ys = frame.y_stride as usize;
    let uvs = frame.uv_stride as usize;
    for py in 0..h {
        let y_row = py * ys;
        let uv_row = (py / 2) * uvs;
        for px in 0..w {
            let y_raw = frame.y_plane.get(y_row + px).copied().unwrap_or(16) as i32;
            let u_raw = frame.u_plane.get(uv_row + (px / 2)).copied().unwrap_or(128) as i32;
            let v_raw = frame.v_plane.get(uv_row + (px / 2)).copied().unwrap_or(128) as i32;
            let c = (y_raw - 16).max(0);
            let d = u_raw - 128;
            let e = v_raw - 128;
            let (r, g, b) = match frame.color_space {
                YuvColorSpace::Bt709 => (
                    ((298 * c + 459 * e + 128) >> 8).clamp(0, 255) as u32,
                    ((298 * c - 55 * d - 136 * e + 128) >> 8).clamp(0, 255) as u32,
                    ((298 * c + 541 * d + 128) >> 8).clamp(0, 255) as u32,
                ),
                YuvColorSpace::Bt601 => (
                    ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u32,
                    ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u32,
                    ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u32,
                ),
            };
            out[py * w + px] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }
}

/// GPU YUV->RGB shader pipeline handle (`wgpu` feature).
#[cfg(feature = "gpu")]
pub struct WgpuYuvVideoPipeline {
    pub shader_module: wgpu::ShaderModule,
}

#[cfg(feature = "gpu")]
impl WgpuYuvVideoPipeline {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aero-gfx-yuv-to-rgb"),
            source: wgpu::ShaderSource::Wgsl(YUV_TO_RGB_WGSL.into()),
        });
        Self { shader_module }
    }
}
