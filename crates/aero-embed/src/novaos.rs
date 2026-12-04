//! Native NovaOS framebuffer & window-server integration (`--features novaos`).

use crate::AeroView;

/// Blits an `AeroView` ARGB8888 surface directly into a NovaOS compositor framebuffer slice.
pub fn blit_to_novaos_framebuffer(view: &mut AeroView, fb: &mut [u32], fb_pitch_pixels: usize) {
    let w = view.width;
    let h = view.height;
    let mut tmp = alloc::vec![0u32; w * h];
    view.render_argb(&mut tmp);
    for row in 0..h {
        let dst_off = row * fb_pitch_pixels;
        let src_off = row * w;
        if dst_off + w <= fb.len() && src_off + w <= tmp.len() {
            fb[dst_off..dst_off + w].copy_from_slice(&tmp[src_off..src_off + w]);
        }
    }
}
