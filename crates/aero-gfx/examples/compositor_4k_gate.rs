//! Phase 4 Frame-Time Gate: 60 fps @ 4K (< 16.67 ms) and 120 Hz @ 1080p (< 8.33 ms).
use std::time::Instant;

use aero_gfx::backend::{create_compositor, BackendKind};
use aero_gfx::compositor::{
    Easing, LayerAnimation, Matrix4x4, PropertyAnimation, RetainedCompositor, RetainedLayer,
};

fn bench_resolution(width: u32, height: u32, frames: usize, budget_ms: f64, label: &str) -> bool {
    let mut comp = RetainedCompositor::new();
    comp.add_layer(RetainedLayer::new(
        1,
        0.0,
        0.0,
        width,
        height,
        0xFF_0F_17_2A,
    ));
    comp.add_layer(RetainedLayer::new(2, 40.0, 40.0, 640, 360, 0xCC_25_63_EB));
    comp.add_animation(LayerAnimation {
        layer_id: 2,
        property: PropertyAnimation::Transform {
            from: Matrix4x4::translate(0.0, 0.0, 0.0),
            to: Matrix4x4::translate(200.0, 0.0, 0.0),
        },
        duration_ms: 1000.0,
        elapsed_ms: 0.0,
        easing: Easing::Linear,
        loop_forever: true,
    });

    let mut backend = create_compositor(width, height);
    let mut out = vec![0u32; (width as usize) * (height as usize)];

    // Warmup
    backend.composite_to_xrgb(&comp, &mut out);

    let start = Instant::now();
    for _ in 0..frames {
        comp.scroll_layer(1, 0.0, 16.0);
        comp.tick_animations(8.0);
        backend.composite_to_xrgb(&comp, &mut out);
    }
    let avg_ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let kind_str = match backend.kind() {
        BackendKind::Wgpu => "wgpu",
        BackendKind::SoftwareCpu => "software-cpu",
    };
    println!("{label} ({width}x{height}, {kind_str}): avg={avg_ms:.2} ms/frame (budget < {budget_ms:.2} ms)");
    avg_ms < budget_ms
}

fn main() {
    let ok_4k = bench_resolution(3840, 2160, 60, 16.67, "Phase 4 4K@60fps");
    let ok_120 = bench_resolution(1920, 1080, 120, 8.33, "Phase 4 1080p@120Hz");
    if !ok_4k || !ok_120 {
        eprintln!("FAIL: Phase 4 compositor frame-time budget exceeded!");
        std::process::exit(1);
    }
    println!("PHASE 4 COMPOSITOR FRAME-TIME GATE PASSED.");
}
