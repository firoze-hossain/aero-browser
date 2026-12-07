//! Baseline JIT backend placeholder (M7).
//! Per §1.5: `#[allow(unsafe_code)]` is permitted only on `heap`, `jit`, and `value`.

pub struct JitConfig {
    pub hot_threshold: u32,
}

impl Default for JitConfig {
    fn default() -> Self {
        Self { hot_threshold: 50 }
    }
}
