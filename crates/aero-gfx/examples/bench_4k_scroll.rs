use std::time::Instant;

use aero_gfx::backend::{GfxCompositor, SoftwareCompositor};
use aero_gfx::compositor::{
    Easing, LayerAnimation, Matrix4x4, PropertyAnimation, RetainedCompositor, RetainedLayer,
};

fn main() {
    let width = 3840u32;
    let height = 2160u32;
    let mut comp = RetainedCompositor::new();
    comp.add_layer(RetainedLayer::new(
        1,
        0.0,
        0.0,
        width,
        height * 2,
        0xFF_0F_17_2A,
    ));
    comp.add_layer(RetainedLayer::new(2, 120.0, 120.0, 640, 360, 0xFF_38_BD_F8));
    comp.add_animation(LayerAnimation {
        layer_id: 2,
        property: PropertyAnimation::Opacity { from: 0.4, to: 1.0 },
        duration_ms: 1000.0,
        elapsed_ms: 0.0,
        easing: Easing::EaseInOut,
        loop_forever: true,
    });
    comp.add_animation(LayerAnimation {
        layer_id: 2,
        property: PropertyAnimation::Transform {
            from: Matrix4x4::translate(0.0, 0.0, 0.0),
            to: Matrix4x4::translate(400.0, 0.0, 0.0),
        },
        duration_ms: 1000.0,
        elapsed_ms: 0.0,
        easing: Easing::Linear,
        loop_forever: true,
    });

    let mut backend = SoftwareCompositor::new(width, height);
    let mut out = vec![0u32; (width * height) as usize];
    let frames = 120u32;
    let t0 = Instant::now();
    for _ in 0..frames {
        comp.scroll_layer(1, 0.0, 8.0);
        comp.tick_animations(8.333);
        backend.composite_to_xrgb(&comp, &mut out);
    }
    let elapsed = t0.elapsed();
    let avg_ms = elapsed.as_secs_f64() * 1000.0 / frames as f64;
    let fps = 1000.0 / avg_ms;
    println!(
        "4K (3840x2160) Retained Scroll+Anim ({frames} frames): total={elapsed:.2?}, avg={avg_ms:.2} ms/frame ({fps:.1} fps)"
    );
}
