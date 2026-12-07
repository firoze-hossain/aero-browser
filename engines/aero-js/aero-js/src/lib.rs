#![no_std]
#![deny(unsafe_code)]

//! AeroJS — Independent ECMAScript 2025 Engine Core (`no_std + alloc`).

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod builtins;
pub mod bytecode;
pub mod compiler;
#[allow(unsafe_code)]
pub mod heap;
pub mod interp;
#[allow(unsafe_code)]
pub mod jit;
pub mod job;
pub mod lexer;
pub mod module;
pub mod object;
pub mod parser;
pub mod realm;
pub mod regexp;
pub mod scope;
pub mod string;
#[allow(unsafe_code)]
pub mod value;

use alloc::string::String;

/// Evaluate a source script in a fresh or existing `Vm` (with bytecode cache).
pub fn eval_in_vm(vm: &mut interp::Vm, source: &str) -> Result<value::Value, String> {
    vm.last_source = Some(String::from(source));
    let hash = bytecode::CodeBlock::hash_source(source);
    let code = if let Some(&cached) = vm.code_cache.get(&hash) {
        cached
    } else {
        let stmts = parser::parse_program(source)?;
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        let compiled = compiler::compile_program(&stmts, &mut ctx)?;
        vm.code_cache.insert(hash, compiled);
        compiled
    };
    vm.eval_code(code)
}
