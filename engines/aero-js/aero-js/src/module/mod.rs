//! ES Modules loader & linker placeholder (M4).
//! Returns explicit `not implemented` until M4 module graph linking is implemented.

use alloc::string::String;

pub struct ModuleRecord {
    pub specifier: String,
}

pub fn link_module(_specifier: &str) -> Result<ModuleRecord, String> {
    Err(String::from("TypeError: ES Modules not implemented"))
}
