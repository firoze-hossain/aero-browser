//! ECMAScript RegExp engine placeholder (M5).
//! Returns explicit `not implemented` until M5 RegExp bytecode VM is implemented.

use alloc::string::String;

pub struct RegExp;

impl RegExp {
    pub fn compile(_pattern: &str, _flags: &str) -> Result<Self, String> {
        Err(String::from("TypeError: RegExp not implemented"))
    }
}
