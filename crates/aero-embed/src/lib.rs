//! # Aero Embeddable SDK (`aero-embed`)
//!
//! Pure-Rust & C ABI (`extern "C"`) embeddable webview SDK for third-party applications
//! and native NovaOS integration.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[cfg(feature = "novaos")]
pub mod novaos;

use alloc::boxed::Box;
use alloc::string::String;
use core::ffi::{c_char, CStr};

use aero_ui::AeroBrowser;

/// High-level Rust embeddable webview handle.
pub struct AeroView {
    pub browser: AeroBrowser,
    pub width: usize,
    pub height: usize,
}

impl AeroView {
    pub fn new(width: usize, height: usize) -> Self {
        let mut browser = AeroBrowser::new();
        browser.set_viewport(width.max(320), height.max(240), 1.0);
        Self {
            browser,
            width: width.max(320),
            height: height.max(240),
        }
    }

    pub fn navigate(&mut self, url: &str) {
        self.browser.navigate(url);
    }

    pub fn title(&self) -> &str {
        &self.browser.active_tab().title
    }

    pub fn url(&self) -> &str {
        &self.browser.active_tab().url
    }

    pub fn render_argb(&mut self, out_pixels: &mut [u32]) {
        if out_pixels.len() >= self.width * self.height {
            self.browser.render(out_pixels, self.width, self.height);
        }
    }

    pub fn click(&mut self, x: i32, y: i32) {
        self.browser.handle_click(x, y, self.width, self.height);
    }

    pub fn scroll(&mut self, delta_y: f32) -> bool {
        self.browser.handle_scroll(delta_y)
    }

    pub fn go_back(&mut self) -> bool {
        self.browser.go_back()
    }
}

/// Opaque C ABI handle for `AeroView`.
#[repr(C)]
pub struct AeroViewHandle {
    _private: [u8; 0],
}

#[no_mangle]
pub extern "C" fn aero_view_new(width: u32, height: u32) -> *mut AeroViewHandle {
    let view = Box::new(AeroView::new(width as usize, height as usize));
    Box::into_raw(view) as *mut AeroViewHandle
}

/// # Safety
/// `handle` must be a valid pointer returned by `aero_view_new` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn aero_view_free(handle: *mut AeroViewHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle as *mut AeroView));
    }
}

/// # Safety
/// `handle` must be valid and `url_utf8` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aero_view_navigate(handle: *mut AeroViewHandle, url_utf8: *const c_char) {
    if handle.is_null() || url_utf8.is_null() {
        return;
    }
    let view = &mut *(handle as *mut AeroView);
    if let Ok(url) = CStr::from_ptr(url_utf8).to_str() {
        view.navigate(url);
    }
}

/// # Safety
/// `handle` must be valid and `pixels` must point to at least `width * height` `u32` elements.
#[no_mangle]
pub unsafe extern "C" fn aero_view_render_argb(
    handle: *mut AeroViewHandle,
    pixels: *mut u32,
    len: usize,
) {
    if handle.is_null() || pixels.is_null() {
        return;
    }
    let view = &mut *(handle as *mut AeroView);
    let slice = core::slice::from_raw_parts_mut(pixels, len);
    view.render_argb(slice);
}

/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn aero_view_click(handle: *mut AeroViewHandle, x: i32, y: i32) {
    if handle.is_null() {
        return;
    }
    let view = &mut *(handle as *mut AeroView);
    view.click(x, y);
}

/// # Safety
/// `handle` must be valid and `out_buf` must be writable for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn aero_view_copy_url(
    handle: *const AeroViewHandle,
    out_buf: *mut u8,
    out_cap: usize,
) -> usize {
    if handle.is_null() || out_buf.is_null() || out_cap == 0 {
        return 0;
    }
    let view = &*(handle as *const AeroView);
    let bytes = view.url().as_bytes();
    let n = bytes.len().min(out_cap - 1);
    core::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
    *out_buf.add(n) = 0;
    n
}

pub fn sdk_version() -> String {
    String::from("aero-embed 0.1.0 (NovaOS + Desktop C ABI)")
}
