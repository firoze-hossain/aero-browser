#![no_std]
#![deny(unsafe_code)]

//! AeroJS — Independent ECMAScript 2025 Engine Core (`no_std + alloc`).

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod bigint;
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
    #[cfg(feature = "std")]
    let trace_big = source.len() > 100_000 && std::env::var_os("AERO_DEBUG_TRACE").is_some();
    #[cfg(feature = "std")]
    let t0 = std::time::Instant::now();
    let code = if let Some(&cached) = vm.code_cache.get(&hash) {
        cached
    } else {
        let stmts = parser::parse_program(source)?;
        #[cfg(feature = "std")]
        let t1 = std::time::Instant::now();
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        let compiled = compiler::compile_program(&stmts, &mut ctx)?;
        #[cfg(feature = "std")]
        if trace_big {
            std::eprintln!(
                "[PERF_COMPILE] len={} parse_ms={} compile_ms={}",
                source.len(),
                t1.duration_since(t0).as_millis(),
                t1.elapsed().as_millis()
            );
        }
        vm.code_cache.insert(hash, compiled);
        compiled
    };
    #[cfg(feature = "std")]
    let t_eval = std::time::Instant::now();
    let res = vm.eval_code(code);
    #[cfg(feature = "std")]
    if trace_big {
        std::eprintln!(
            "[PERF_EVAL] len={} eval_ms={} ok={} total_ops={} steps={}",
            source.len(),
            t_eval.elapsed().as_millis(),
            res.is_ok(),
            vm.total_ops,
            vm.steps
        );
        let mut top: alloc::vec::Vec<(u64, u64, String)> = vm
            .native_prof
            .iter()
            .enumerate()
            .filter(|(_, (us, cnt))| *cnt > 0 && *us > 1000)
            .map(|(idx, (us, cnt))| {
                let name = vm.realm.native_meta.get(idx).map(|m| m.1).unwrap_or("");
                (*us, *cnt, if name.is_empty() { alloc::format!("host#{idx}") } else { String::from(name) })
            })
            .collect();
        top.sort_by(|a, b| b.0.cmp(&a.0));
        top.truncate(15);
        std::eprintln!("[PERF_NATIVES] {:?}", top.iter().map(|(us, cnt, n)| alloc::format!("{n}:{}ms(x{cnt})", us / 1000)).collect::<alloc::vec::Vec<_>>());
    }
    res
}
