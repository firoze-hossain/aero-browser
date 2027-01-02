//! # Pure-Rust AV1 (`rav1d`) and H.264 (`openh264`) Video Decoders
//!
//! Provides in-process video frame decoding to `0x00RRGGBB` ARGB buffers:
//! - [`PureAv1Decoder`]: Pure-Rust AV1 decoder powered by `rav1d` (dav1d Rust port).
//! - [`H264Decoder`]: H.264 Annex-B decoder powered by `openh264`.

use std::ptr::NonNull;

use openh264::formats::YUVSource;
use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dSettings};
use rav1d::include::dav1d::headers::{
    DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422,
    DAV1D_PIXEL_LAYOUT_I444,
};
use rav1d::include::dav1d::picture::Dav1dPicture;
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data,
};

/// A decoded video frame in Aero's native `0x00RRGGBB` pixel format.
#[derive(Debug, Clone)]
pub struct DecodedVideoFrame {
    pub width: u32,
    pub height: u32,
    pub argb: Vec<u32>,
}

/// Pure-Rust AV1 video decoder backed by `rav1d`.
pub struct PureAv1Decoder {
    ctx: Option<Dav1dContext>,
}

// SAFETY: `PureAv1Decoder` owns its `Dav1dContext` exclusively.
unsafe impl Send for PureAv1Decoder {}

impl PureAv1Decoder {
    /// Creates a new `rav1d` AV1 decoder instance.
    pub fn new() -> Option<Self> {
        unsafe {
            let mut settings = std::mem::zeroed::<Dav1dSettings>();
            if let Some(s_ptr) = NonNull::new(&mut settings) {
                dav1d_default_settings(s_ptr);
            }
            settings.n_threads = 2;
            settings.max_frame_delay = 1;
            let mut ctx: Option<Dav1dContext> = None;
            let rc = dav1d_open(NonNull::new(&mut ctx), NonNull::new(&mut settings));
            if rc.0 != 0 || ctx.is_none() {
                return None;
            }
            Some(Self { ctx })
        }
    }

    /// Feeds one AV1 OBU packet and returns a decoded ARGB frame if ready.
    pub fn decode_obu_to_argb(&mut self, obu: &[u8]) -> Option<DecodedVideoFrame> {
        let ctx = self.ctx?;
        if obu.is_empty() {
            return None;
        }
        unsafe {
            let mut data = Dav1dData::default();
            let buf = dav1d_data_create(NonNull::new(&mut data), obu.len());
            if buf.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(obu.as_ptr(), buf, obu.len());

            let send_rc = dav1d_send_data(Some(ctx), NonNull::new(&mut data));
            if send_rc.0 != 0 {
                dav1d_data_unref(NonNull::new(&mut data));
            }

            let mut pic = Dav1dPicture::default();
            let mut get_rc = dav1d_get_picture(Some(ctx), NonNull::new(&mut pic));
            if get_rc.0 != 0 {
                // Drain buffered single-frame payloads (e.g. AVIF still images)
                let _ = dav1d_send_data(Some(ctx), None);
                get_rc = dav1d_get_picture(Some(ctx), NonNull::new(&mut pic));
                if get_rc.0 != 0 {
                    return None;
                }
            }
            let frame = dav1d_picture_to_argb(&pic);
            dav1d_picture_unref(NonNull::new(&mut pic));
            frame
        }
    }

    /// Flushes any buffered picture from `rav1d`.
    pub fn flush_picture(&mut self) -> Option<DecodedVideoFrame> {
        let ctx = self.ctx?;
        unsafe {
            let mut pic = Dav1dPicture::default();
            let mut get_rc = dav1d_get_picture(Some(ctx), NonNull::new(&mut pic));
            if get_rc.0 != 0 {
                // Drain buffered single-frame payloads (e.g. AVIF still images)
                let _ = dav1d_send_data(Some(ctx), None);
                get_rc = dav1d_get_picture(Some(ctx), NonNull::new(&mut pic));
                if get_rc.0 != 0 {
                    return None;
                }
            }
            let frame = dav1d_picture_to_argb(&pic);
            dav1d_picture_unref(NonNull::new(&mut pic));
            frame
        }
    }
}

impl Drop for PureAv1Decoder {
    fn drop(&mut self) {
        if self.ctx.is_some() {
            unsafe {
                dav1d_close(NonNull::new(&mut self.ctx));
            }
        }
    }
}

#[inline]
fn yuv_to_argb(y: i32, u: i32, v: i32) -> u32 {
    let c = y - 16;
    let d = u - 128;
    let e = v - 128;
    let r = ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u32;
    let g = ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u32;
    let b = ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u32;
    (r << 16) | (g << 8) | b
}

unsafe fn dav1d_picture_to_argb(pic: &Dav1dPicture) -> Option<DecodedVideoFrame> {
    let w = pic.p.w.max(0) as usize;
    let h = pic.p.h.max(0) as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let y_ptr = pic.data[0]?.as_ptr() as *const u8;
    let y_stride = pic.stride[0];
    let uv_stride = pic.stride[1];
    let bpc = pic.p.bpc;
    let shift = if bpc > 8 { (bpc - 8) as u32 } else { 0 };
    let layout = pic.p.layout;

    let (ss_x, ss_y) = match layout {
        DAV1D_PIXEL_LAYOUT_I420 => (1usize, 1usize),
        DAV1D_PIXEL_LAYOUT_I422 => (1, 0),
        DAV1D_PIXEL_LAYOUT_I444 | DAV1D_PIXEL_LAYOUT_I400 => (0, 0),
        _ => (1, 1),
    };

    let u_ptr = pic.data[1].map(|p| p.as_ptr() as *const u8);
    let v_ptr = pic.data[2].map(|p| p.as_ptr() as *const u8);

    let mut argb = Vec::with_capacity(w * h);
    for row in 0..h {
        let y_row = y_ptr.offset(row as isize * y_stride);
        let uv_r = (row >> ss_y) as isize;
        for col in 0..w {
            let y_val = if bpc > 8 {
                let p16 = y_row as *const u16;
                ((*p16.add(col) >> shift) as i32).clamp(0, 255)
            } else {
                *y_row.add(col) as i32
            };

            let (u_val, v_val) = if layout == DAV1D_PIXEL_LAYOUT_I400 {
                (128, 128)
            } else if let (Some(up), Some(vp)) = (u_ptr, v_ptr) {
                let uv_c = col >> ss_x;
                let u_row = up.offset(uv_r * uv_stride);
                let v_row = vp.offset(uv_r * uv_stride);
                if bpc > 8 {
                    let u16p = u_row as *const u16;
                    let v16p = v_row as *const u16;
                    (
                        ((*u16p.add(uv_c) >> shift) as i32).clamp(0, 255),
                        ((*v16p.add(uv_c) >> shift) as i32).clamp(0, 255),
                    )
                } else {
                    (*u_row.add(uv_c) as i32, *v_row.add(uv_c) as i32)
                }
            } else {
                (128, 128)
            };

            argb.push(yuv_to_argb(y_val, u_val, v_val));
        }
    }

    Some(DecodedVideoFrame {
        width: w as u32,
        height: h as u32,
        argb,
    })
}

/// H.264 Annex-B video decoder backed by `openh264`.
pub struct H264Decoder {
    inner: openh264::decoder::Decoder,
}

impl H264Decoder {
    /// Creates a new OpenH264 decoder instance.
    pub fn new() -> Option<Self> {
        let inner = openh264::decoder::Decoder::new().ok()?;
        Some(Self { inner })
    }

    /// Decodes an H.264 Annex-B NAL unit packet into an ARGB frame if ready.
    pub fn decode_annexb_to_argb(&mut self, annexb: &[u8]) -> Option<DecodedVideoFrame> {
        if annexb.is_empty() {
            return None;
        }
        let yuv = self.inner.decode(annexb).ok().flatten()?;
        let (w, h) = yuv.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let mut rgba = vec![0u8; w * h * 4];
        yuv.write_rgba8(&mut rgba);
        let mut argb = Vec::with_capacity(w * h);
        for px in rgba.as_chunks::<4>().0 {
            argb.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
        }
        Some(DecodedVideoFrame {
            width: w as u32,
            height: h as u32,
            argb,
        })
    }
}

/// OS hardware video decode backend capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareDecoderKind {
    VideoToolbox,
    VaApi,
    MediaFoundation,
    SoftwareFallback,
}

/// Cross-OS hardware video decoder probe & session wrapper (VideoToolbox / VA-API / MediaFoundation).
#[derive(Debug, Clone, Copy)]
pub struct HardwareVideoDecoder {
    pub kind: HardwareDecoderKind,
    pub zero_copy_gpu_texture: bool,
}

impl HardwareVideoDecoder {
    /// Probes the host OS for hardware-accelerated video decoding libraries (`VideoToolbox` / `libva` / `mfplat`).
    pub fn probe() -> Self {
        #[cfg(target_os = "macos")]
        unsafe {
            let lib = libc::dlopen(
                c"/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox".as_ptr(),
                libc::RTLD_LAZY,
            );
            if !lib.is_null() {
                let has_vt = !libc::dlsym(lib, c"VTDecompressionSessionCreate".as_ptr()).is_null();
                libc::dlclose(lib);
                if has_vt {
                    return Self {
                        kind: HardwareDecoderKind::VideoToolbox,
                        zero_copy_gpu_texture: true,
                    };
                }
            }
        }
        #[cfg(target_os = "linux")]
        unsafe {
            let lib = libc::dlopen(c"libva.so.2".as_ptr(), libc::RTLD_LAZY);
            if !lib.is_null() {
                let has_va = !libc::dlsym(lib, c"vaInitialize".as_ptr()).is_null();
                libc::dlclose(lib);
                if has_va {
                    return Self {
                        kind: HardwareDecoderKind::VaApi,
                        zero_copy_gpu_texture: true,
                    };
                }
            }
        }
        #[cfg(target_os = "windows")]
        unsafe {
            extern "system" {
                fn LoadLibraryA(
                    lp_lib_file_name: *const core::ffi::c_char,
                ) -> *mut core::ffi::c_void;
                fn FreeLibrary(h_lib_module: *mut core::ffi::c_void) -> i32;
            }
            let lib = LoadLibraryA(c"mfplat.dll".as_ptr());
            if !lib.is_null() {
                FreeLibrary(lib);
                return Self {
                    kind: HardwareDecoderKind::MediaFoundation,
                    zero_copy_gpu_texture: true,
                };
            }
        }
        Self {
            kind: HardwareDecoderKind::SoftwareFallback,
            zero_copy_gpu_texture: false,
        }
    }
}
