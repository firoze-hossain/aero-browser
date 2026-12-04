#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = core::str::from_utf8(data) {
        let _ = aero_engine::html::HtmlParser::parse(text);
        let _ = aero_engine::css::parse_stylesheet(text);
        let _ = aero_engine::json::parse_json(text);
    }
    let _ = aero_ui::pdf::parse_pdf_to_html(data, "fuzz");
});
