//! # AeroJS — Pure-Rust ECMAScript Engine
//!
//! Independent, `no_std + alloc` compatible JavaScript engine with live DOM bindings,
//! timers, storage, JSON, Math, Array/String methods, classes, and closures.

pub mod ast;
pub mod lexer;
pub mod parser;
pub mod vm;

pub use vm::{JsRuntime, JsValue};
