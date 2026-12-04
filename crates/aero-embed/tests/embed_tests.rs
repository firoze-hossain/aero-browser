use aero_embed::{
    aero_view_click, aero_view_copy_url, aero_view_free, aero_view_navigate, aero_view_new,
    aero_view_render_argb, sdk_version, AeroView,
};
use std::ffi::CString;

#[test]
fn test_phase10_aero_embed_rust_and_c_abi() {
    assert!(sdk_version().contains("NovaOS"));

    // Rust SDK
    let mut view = AeroView::new(640, 480);
    view.navigate("about:bookmarks");
    assert_eq!(view.url(), "about:bookmarks");
    let mut buf = vec![0u32; 640 * 480];
    view.render_argb(&mut buf);
    assert!(buf.iter().any(|&p| p != 0));

    // C ABI
    unsafe {
        let handle = aero_view_new(640, 480);
        assert!(!handle.is_null());
        let c_url = CString::new("about:history").unwrap();
        aero_view_navigate(handle, c_url.as_ptr());
        let mut c_buf = vec![0u32; 640 * 480];
        aero_view_render_argb(handle, c_buf.as_mut_ptr(), c_buf.len());
        assert!(c_buf.iter().any(|&p| p != 0));
        let mut out_url = [0u8; 128];
        let n = aero_view_copy_url(handle, out_url.as_mut_ptr(), out_url.len());
        assert_eq!(&out_url[..n], b"about:history");
        aero_view_click(handle, 300, 300);
        aero_view_free(handle);
    }
}
