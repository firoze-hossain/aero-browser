#![no_main]
//! Fuzz target template for AeroJS lexer & parser (`cargo fuzz run parser`).

use aero_js::parser;

#[allow(dead_code)]
pub fn fuzz_once(data: &[u8]) {
    if let Ok(s) = core::str::from_utf8(data) {
        let _ = parser::parse_program(s);
    }
}
