//! # Aero Graphics & Retained Layer Compositor (`aero-gfx`)
//!
//! `no_std + alloc` compatible compositor with a `wgpu` GPU backend (Vulkan/Metal/D3D12
//! under the `gpu` feature) and a deterministic software CPU fallback for headless/NovaOS.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod backend;
pub mod compositor;
pub mod effects;
pub mod video;

#[cfg(feature = "gpu")]
pub use backend::WgpuCompositor;
pub use backend::{BackendKind, GfxCompositor, SoftwareCompositor};
pub use compositor::{
    DamageRect, Easing, LayerAnimation, Matrix4x4, PropertyAnimation, RetainedCompositor,
    RetainedLayer, TILE_SIZE,
};
pub use effects::{
    aa_coverage_rounded_rect, apply_filters_rgba, blend_pixel_mode, blend_subpixel_rgb,
    fill_aa_rounded_rect, gaussian_blur_rgba, parse_css_blend_mode, render_box_shadow,
    render_inset_box_shadow, sample_gradient, BlendMode, ClipMask, ColorStop, FilterOp,
    GradientKind, Rgba8,
};
