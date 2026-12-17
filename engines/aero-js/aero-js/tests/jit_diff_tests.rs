use aero_js::{compiler, interp::Vm, parser};

fn run_with_jit(src: &str, jit_enabled: bool) -> Result<String, String> {
    let ast = parser::parse_program(src).map_err(|e| format!("parse: {e}"))?;
    let mut vm = Vm::new();
    vm.jit_enabled = jit_enabled;
    let mut ctx = compiler::CompileCtx {
        heap: &mut vm.heap,
        atoms: &mut vm.realm.atoms,
    };
    let cb = compiler::compile_program(&ast, &mut ctx).map_err(|e| format!("compile: {e}"))?;
    vm.eval_code(cb).map(|v| vm.format_value(v))
}

#[test]
fn jit_matches_interpreter_on_core_programs() {
    let cases = [
        // Recursive i32 kernel
        "function fib(n){ return n < 2 ? n : fib(n-1) + fib(n-2); } fib(18);",
        // Loop / OSR with mixed types
        "function sum(n){ var s=0; for(var i=0;i<n;i++) s+=i; return s; } sum(200);",
        // Closure + .prototype + instanceof
        "function make(){ function Foo(x){ this.x = x; } Foo.prototype.get = function(){ return this.x; }; var f = new Foo(42); return (f instanceof Foo) + ':' + f.get(); } make();",
        // Sloppy vs strict this coercion
        "function f(){ return typeof this; } f() + ':' + (function(){ 'use strict'; return typeof this; })();",
        // Object/array property ICs and mutations
        "function acc(n){ var a=[1,2,3]; var o={k:10}; for(var i=0;i<n;i++){ o.k += a[i%3]; } return o.k; } acc(50);",
        // Exception propagation out of hot JIT function
        "function boom(n){ if(n>5) throw new TypeError('bad'); return n; } function run(){ var t=0; for(var i=0;i<10;i++){ try { t += boom(i); } catch(e) { t += 100; } } return t; } run();",
        // Returning undefined/null/bool from hot 0-4 arg functions
        "function isEven(n){ return (n % 2) === 0; } function retUndef(n){ if(n<0) return; } var c=0; for(var i=0;i<20;i++) if(isEven(i) === true && retUndef(i) === undefined) c++; c;",
    ];
    for (idx, src) in cases.iter().enumerate() {
        let interp = run_with_jit(src, false);
        let jit = run_with_jit(src, true);
        assert_eq!(interp, jit, "case {idx} diverged: interp={interp:?} jit={jit:?}");
    }
}

#[test]
fn deep_nesting_does_not_abort() {
    // 1000 nested parens / arrays should parse or return an Err cleanly, never abort the process
    let nested_parens = format!("{}{}", "(".repeat(600), ")".repeat(600));
    let _ = parser::parse_program(&nested_parens);

    let nested_calls = "function f(n){ return n<=0 ? 0 : f(n-1)+1; } f(5000);";
    let res = run_with_jit(nested_calls, false);
    assert!(res.is_err(), "expected clean RangeError on deep recursion, got {res:?}");
}
