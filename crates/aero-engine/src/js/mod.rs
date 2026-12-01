//! # AeroJS — Pure-Rust ECMAScript Engine
//!
//! Independent, `no_std + alloc` compatible JavaScript engine with live DOM bindings,
//! timers, storage, JSON, Math, Array/String methods, classes, and closures.

pub mod ast;
pub mod lexer;
pub mod parser;
pub mod vm;
#[cfg(feature = "std")]
pub mod wasm_runtime;
#[cfg(feature = "std")]
pub mod web_dom;
#[cfg(feature = "std")]
pub mod web_runtime;
#[cfg(feature = "std")]
pub mod webgl;

pub use vm::{JsRuntime, JsValue};
#[cfg(feature = "std")]
pub use web_runtime::{hydrate_html_with_js, JsTabSession, SharedHttpFn};
