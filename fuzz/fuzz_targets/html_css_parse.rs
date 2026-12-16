#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = aero_engine::HtmlParser::parse(s);
        let _ = aero_engine::CssParser::parse(s);
        let _ = aero_engine::Url::parse(s);
        let _ = aero_engine::ContentSecurityPolicy::parse(s);
    }
});
