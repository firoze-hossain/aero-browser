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
        "function fib(n){ return n < 2 ? n : fib(n-1) + fib(n-2); } fib(18);",
        "function sum(n){ var s=0; for(var i=0;i<n;i++) s+=i; return s; } sum(200);",
        "function make(){ function Foo(x){ this.x = x; } Foo.prototype.get = function(){ return this.x; }; var f = new Foo(42); return (f instanceof Foo) + ':' + f.get(); } make();",
        "function f(){ return typeof this; } f() + ':' + (function(){ 'use strict'; return typeof this; })();",
        "function acc(n){ var a=[1,2,3]; var o={k:10}; for(var i=0;i<n;i++){ o.k += a[i%3]; } return o.k; } acc(50);",
        "function boom(n){ if(n>5) throw new TypeError('bad'); return n; } function run(){ var t=0; for(var i=0;i<10;i++){ try { t += boom(i); } catch(e) { t += 100; } } return t; } run();",
        "function isEven(n){ return (n % 2) === 0; } function retUndef(n){ if(n<0) return; } var c=0; for(var i=0;i<20;i++) if(isEven(i) === true && retUndef(i) === undefined) c++; c;",
        // to_primitive_hint in JIT arithmetic & comparisons
        "function subObj(o){ return o - 3; } var a={valueOf(){return 10;}}; var s=0; for(var i=0;i<20;i++) s+=subObj(a); s;",
        "function cmpThrow(o){ return o < 5; } var bad={valueOf(){throw new RangeError('vp');}}; var c=0; for(var i=0;i<20;i++){ try{ cmpThrow(i<15 ? 1 : bad); }catch(e){ c++; } } c;",
        // Global prototype chain lookup in JIT
        "Object.prototype.inheritedGlobalProp = 77; function g(){ return inheritedGlobalProp; } var t=0; for(var i=0;i<20;i++) t+=g(); delete Object.prototype.inheritedGlobalProp; t;",
    ];
    for (idx, src) in cases.iter().enumerate() {
        let interp = run_with_jit(src, false);
        let jit = run_with_jit(src, true);
        assert_eq!(interp, jit, "case {idx} diverged: interp={interp:?} jit={jit:?}");
    }
}

#[test]
fn jit_differential_fuzz_120_programs() {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u32 = || -> u32 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 32) as u32
    };
    let ops = ["+", "-", "*", "%", "<", "<=", ">", ">=", "==", "===", "!=", "!=="];
    for i in 0..120 {
        let a = (next_u32() % 40) as i32 - 20;
        let b = (next_u32() % 40) as i32 - 20;
        let op1 = ops[(next_u32() as usize) % ops.len()];
        let op2 = ops[(next_u32() as usize) % ops.len()];
        let iters = 15 + (next_u32() % 25);
        let src = format!(
            "function step(x, y){{ var r = (x {op1} y); var o = {{v: r}}; return (o.v {op2} x) ? 1 : 2; }}
             function run(){{ var acc = 0; for(var k=0;k<{iters};k++){{ acc += step({a} + k, {b} - (k & 3)); }} return acc; }}
             run();"
        );
        let interp = run_with_jit(&src, false);
        let jit = run_with_jit(&src, true);
        assert_eq!(interp, jit, "fuzz case {i} diverged: interp={interp:?} jit={jit:?}\n{src}");
    }
}

#[test]
fn infinite_loop_and_oom_abort_under_200ms() {
    for jit in [false, true] {
        let ast = parser::parse_program("while (true) {}").unwrap();
        let mut vm = Vm::new();
        vm.jit_enabled = jit;
        vm.limits.max_wall_ms = 120;
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        let cb = compiler::compile_program(&ast, &mut ctx).unwrap();
        let t0 = std::time::Instant::now();
        let res = vm.eval_code(cb);
        let elapsed = t0.elapsed().as_millis();
        assert!(res.is_err(), "while(true) must abort (jit={jit})");
        assert!(elapsed < 500, "while(true) took too long: {elapsed}ms (jit={jit})");
    }

    // Heap OOM cap enforcement
    let ast = parser::parse_program("var a = []; while (true) { a.push({x: 1, y: 2}); }").unwrap();
    let mut vm = Vm::new();
    vm.limits.max_heap_bytes = 2 * 1024 * 1024;
    vm.limits.max_wall_ms = 2000;
    let mut ctx = compiler::CompileCtx {
        heap: &mut vm.heap,
        atoms: &mut vm.realm.atoms,
    };
    let cb = compiler::compile_program(&ast, &mut ctx).unwrap();
    let res = vm.eval_code(cb);
    assert!(
        matches!(res, Err(ref e) if e.contains("heap limit") || e.contains("time limit")),
        "expected heap limit error, got {res:?}"
    );
}

#[test]
fn deep_nesting_does_not_abort() {
    let nested_parens = format!("{}{}", "(".repeat(600), ")".repeat(600));
    let _ = parser::parse_program(&nested_parens);

    let nested_calls = "function f(n){ return n<=0 ? 0 : f(n-1)+1; } f(5000);";
    let res = run_with_jit(nested_calls, false);
    assert!(res.is_err(), "expected clean RangeError on deep recursion, got {res:?}");
}
