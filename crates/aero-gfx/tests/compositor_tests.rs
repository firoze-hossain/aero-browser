use aero_gfx::backend::{BackendKind, GfxCompositor, SoftwareCompositor, LAYER_COMPOSITE_WGSL};
use aero_gfx::compositor::{
    DamageRect, Easing, LayerAnimation, Matrix4x4, PropertyAnimation, RetainedCompositor,
    RetainedLayer, TILE_SIZE,
};
use aero_gfx::effects::{
    aa_coverage_rounded_rect, apply_filters_rgba, blend_pixel_mode, blend_subpixel_rgb,
    fill_aa_rounded_rect, gaussian_blur_rgba, parse_css_blend_mode, render_box_shadow,
    sample_gradient, BlendMode, ClipMask, ColorStop, FilterOp, GradientKind, Rgba8,
};

#[test]
fn test_phase4_visual_effects_aa_gradients_shadows_filters_and_subpixel() {
    // 1. Analytic AA rounded rect
    let mut surf = vec![0xFF_FF_FF_FFu32; 64 * 64];
    fill_aa_rounded_rect(
        &mut surf,
        64,
        64,
        8.0,
        8.0,
        40.0,
        24.0,
        6.0,
        Rgba8::new(26, 115, 232, 255),
    );
    assert!(aa_coverage_rounded_rect(20.0, 12.0, 40.0, 24.0, 6.0) > 0.99);
    assert!(aa_coverage_rounded_rect(-2.0, -2.0, 40.0, 24.0, 6.0) < 0.01);

    // 2. Linear / Radial / Conic gradients
    let stops = vec![
        ColorStop {
            offset: 0.0,
            color: Rgba8::new(255, 0, 0, 255),
        },
        ColorStop {
            offset: 1.0,
            color: Rgba8::new(0, 0, 255, 255),
        },
    ];
    let lin = sample_gradient(
        &GradientKind::Linear {
            angle_deg: 180.0,
            stops: stops.clone(),
        },
        50.0,
        0.0,
        100.0,
        100.0,
    );
    let rad = sample_gradient(
        &GradientKind::Radial {
            cx: 50.0,
            cy: 50.0,
            radius: 50.0,
            stops: stops.clone(),
        },
        50.0,
        50.0,
        100.0,
        100.0,
    );
    let con = sample_gradient(
        &GradientKind::Conic {
            cx: 50.0,
            cy: 50.0,
            start_deg: 0.0,
            stops,
        },
        50.0,
        10.0,
        100.0,
        100.0,
    );
    assert_eq!(rad, Rgba8::new(255, 0, 0, 255));
    assert!(lin.r > 200 || lin.b > 200);
    assert!(con.r > 200 || con.b > 200);

    // 3. Gaussian blur, box-shadow, CSS filter, blend mode & subpixel text
    render_box_shadow(
        &mut surf,
        64,
        64,
        10.0,
        10.0,
        30.0,
        20.0,
        2.0,
        4.0,
        6.0,
        0.0,
        4.0,
        Rgba8::new(0, 0, 0, 96),
    );
    gaussian_blur_rgba(&mut surf, 64, 64, 2);
    apply_filters_rgba(
        &mut surf,
        64,
        64,
        &[FilterOp::Brightness(1.05), FilterOp::Grayscale(0.5)],
    );
    let mul = blend_pixel_mode(
        0xFF_FF_FF_FF,
        Rgba8::new(128, 64, 32, 255),
        1.0,
        BlendMode::Multiply,
    );
    assert_eq!(Rgba8::from_xrgb(mul).r, 128);
    let sub = blend_subpixel_rgb(0x00_00_00_00, Rgba8::new(255, 255, 255, 255), 255, 128, 0);
    assert_eq!(Rgba8::from_xrgb(sub).r, 255);
    assert_eq!(Rgba8::from_xrgb(sub).g, 128);
    assert_eq!(Rgba8::from_xrgb(sub).b, 0);
}

#[test]
fn test_phase4_retained_tiled_compositor_animations_and_4k_scroll() {
    assert!(LAYER_COMPOSITE_WGSL.contains("vs_main"));
    assert!(LAYER_COMPOSITE_WGSL.contains("fs_main"));

    let mut layer = RetainedLayer::new(1, 0.0, 0.0, 1024, 1024, 0xFF_0F_17_2A);
    assert_eq!(layer.tiles_x, 1024 / TILE_SIZE as u32);
    assert_eq!(layer.dirty_tile_count(), 16);
    layer.clear_damage();
    assert_eq!(layer.dirty_tile_count(), 0);
    layer.mark_damage(DamageRect::new(10, 10, 20, 20));
    assert_eq!(layer.dirty_tile_count(), 1);

    let mut comp = RetainedCompositor::new();
    comp.add_layer(layer);
    comp.add_animation(LayerAnimation {
        layer_id: 1,
        property: PropertyAnimation::Opacity { from: 0.2, to: 1.0 },
        duration_ms: 100.0,
        elapsed_ms: 0.0,
        easing: Easing::EaseInOut,
        loop_forever: false,
    });
    comp.add_animation(LayerAnimation {
        layer_id: 1,
        property: PropertyAnimation::Transform {
            from: Matrix4x4::translate(0.0, 0.0, 0.0),
            to: Matrix4x4::translate(100.0, 0.0, 0.0),
        },
        duration_ms: 100.0,
        elapsed_ms: 0.0,
        easing: Easing::Linear,
        loop_forever: false,
    });
    comp.tick_animations(50.0);
    assert!((comp.layers[0].opacity - 0.6).abs() < 0.05);
    assert!((comp.layers[0].transform.translation().0 - 50.0).abs() < 0.5);
    comp.tick_animations(50.0);
    assert!((comp.layers[0].opacity - 1.0).abs() < 0.01);
    assert!(comp.animations.is_empty());

    // 4K (3840x2160) retained compositor scroll + present check
    let mut comp_4k = RetainedCompositor::new();
    comp_4k.add_layer(RetainedLayer::new(7, 0.0, 0.0, 3840, 2160, 0xFF_1E_29_3B));
    let mut cpu = SoftwareCompositor::new(3840, 2160);
    assert_eq!(cpu.kind(), BackendKind::SoftwareCpu);
    let mut out_4k = vec![0u32; 3840 * 2160];
    assert!(comp_4k.scroll_layer(7, 0.0, 120.0));
    cpu.composite_to_xrgb(&comp_4k, &mut out_4k);
    assert_eq!(out_4k[120 * 3840 + 100], 0xFF_1E_29_3B);

    // ClipMask, CSS transform parser, and blend-mode parser
    let mask = ClipMask::rounded_rect(10, 10, 40, 40, 8.0);
    assert!(mask.coverage_at(30, 30) > 0.99);
    assert_eq!(mask.coverage_at(0, 0), 0.0);
    let m = Matrix4x4::parse_css_transform("translate(24px, 12px) scale(2)");
    let (px, py) = m.transform_point(5.0, 5.0);
    assert!((px - 34.0).abs() < 0.01 && (py - 22.0).abs() < 0.01);
    assert_eq!(parse_css_blend_mode("multiply"), BlendMode::Multiply);
}

#[test]
fn test_phase7_zero_copy_yuv_to_rgb_shader_and_cpu_fallback() {
    use aero_gfx::video::{yuv420_to_xrgb_cpu, Yuv420Frame, YuvColorSpace, YUV_TO_RGB_WGSL};

    assert!(YUV_TO_RGB_WGSL.contains("fs_yuv_to_rgb"));
    let frame = Yuv420Frame {
        width: 4,
        height: 4,
        y_stride: 4,
        uv_stride: 2,
        y_plane: vec![235; 16], // studio white Y
        u_plane: vec![128; 4],
        v_plane: vec![128; 4],
        color_space: YuvColorSpace::Bt709,
    };
    let mut out = vec![0u32; 16];
    yuv420_to_xrgb_cpu(&frame, &mut out);
    assert_eq!(out[0] & 0x00FF_FFFF, 0x00FF_FFFF);
}
