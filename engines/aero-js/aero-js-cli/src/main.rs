#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::process;
use std::time::Instant;

use aero_js::{compiler, parser};
use aero_js_api::Runtime;

fn print_usage() {
    eprintln!("aero-js-cli — AeroJS standalone runner & REPL");
    eprintln!("Usage:");
    eprintln!("  aero-js-cli <file.js>            Run JS file");
    eprintln!("  aero-js-cli --module <file.js>   Run ES module file");
    eprintln!("  aero-js-cli -e <code>            Evaluate inline JS");
    eprintln!("  aero-js-cli --dump-ast <file>    Dump parsed AST");
    eprintln!("  aero-js-cli --dump-bytecode <f>  Dump compiled register bytecode");
    eprintln!("  aero-js-cli --bench              Run built-in microbenchmarks");
    eprintln!("  aero-js-cli --diff <file.js>     Differential check: Boa vs AeroJS");
    eprintln!("  aero-js-cli                      Interactive REPL");
}

fn run_source(rt: &mut Runtime, src: &str, print_val: bool) -> i32 {
    match rt.eval_formatted(src) {
        Ok(out) => {
            for line in rt.console_output() {
                println!("{line}");
            }
            if print_val && out != "undefined" {
                println!("{out}");
            }
            0
        }
        Err(e) => {
            eprintln!("Uncaught {e}");
            1
        }
    }
}

fn run_bench() {
    let fib_src = "function fib(n){ if(n<2) return n; return fib(n-1)+fib(n-2); } fib(32);";
    let t_p0 = Instant::now();
    let ast = parser::parse_program(fib_src).expect("parse");
    let parse_ms = t_p0.elapsed().as_secs_f64() * 1000.0;

    let mut vm = aero_js::interp::Vm::new();
    vm.jit_enabled = true;
    let t_c0 = Instant::now();
    let cb = {
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        compiler::compile_program(&ast, &mut ctx).expect("compile")
    };
    let compile_ms = t_c0.elapsed().as_secs_f64() * 1000.0;

    let t_e0 = Instant::now();
    let res = vm.eval_code(cb).map(|v| vm.format_value(v)).expect("fib(32)");
    let exec_ms = t_e0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "bench_fib32 (JIT on): {res} (total={:.2} ms, parse_ms={parse_ms:.3}, compile_ms={compile_ms:.3}, exec_ms={exec_ms:.2}, cache_hit=false)",
        parse_ms + compile_ms + exec_ms
    );

    let mut vm_nojit = aero_js::interp::Vm::new();
    vm_nojit.jit_enabled = false;
    let cb_nojit = {
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm_nojit.heap,
            atoms: &mut vm_nojit.realm.atoms,
        };
        compiler::compile_program(&ast, &mut ctx).expect("compile")
    };
    let t_e1 = Instant::now();
    let res_nojit = vm_nojit.eval_code(cb_nojit).map(|v| vm_nojit.format_value(v)).expect("fib(32) nojit");
    let exec_nojit_ms = t_e1.elapsed().as_secs_f64() * 1000.0;
    println!(
        "bench_fib32 (JIT off): {res_nojit} (total={:.2} ms, parse_ms={parse_ms:.3}, compile_ms={compile_ms:.3}, exec_ms={exec_nojit_ms:.2}, cache_hit=false)",
        parse_ms + compile_ms + exec_nojit_ms
    );

    let rope_src = "let s = ''; for (let i = 0; i < 1000000; i++) { s += 'x'; } s.length;";
    let mut rt2 = Runtime::new();
    let t1 = Instant::now();
    let len = rt2.eval_formatted(rope_src).expect("rope 1M");
    let rope_ms = t1.elapsed().as_secs_f64() * 1000.0;
    println!("bench_rope_1m: {len} ({rope_ms:.2} ms)");

    let gc_src = "let acc = 0; for (let i = 0; i < 20000; i++) { let o = { a: i, b: 'x' + i }; acc += o.a; } acc;";
    let mut vm3 = aero_js::interp::Vm::new();
    let gc_ast = parser::parse_program(gc_src).expect("parse gc");
    let gc_cb = {
        let mut ctx = compiler::CompileCtx {
            heap: &mut vm3.heap,
            atoms: &mut vm3.realm.atoms,
        };
        compiler::compile_program(&gc_ast, &mut ctx).expect("compile gc")
    };
    let t2 = Instant::now();
    let gc_res = vm3.eval_code(gc_cb).map(|v| vm3.format_value(v)).expect("gc bench");
    let gc_total_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let (gc_count, p50_us, p95_us, max_us) = vm3.heap.pause_histogram();
    println!(
        "bench_gc_20k_objs: {gc_res} (total_ms={gc_total_ms:.2}, gc_pauses={gc_count}, p50_us={p50_us}, p95_us={p95_us}, max_us={max_us})"
    );
}

fn run_diff(path: &str) -> i32 {
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading {path}: {e}");
            return 2;
        }
    };
    let mut aero_rt = Runtime::new();
    let aero_res = aero_rt.eval_formatted(&src);

    #[cfg(feature = "diff")]
    let boa_res: Result<String, String> = {
        let mut ctx = boa_engine::Context::default();
        match ctx.eval(boa_engine::Source::from_bytes(src.as_bytes())) {
            Ok(v) => Ok(v
                .to_string(&mut ctx)
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|_| "undefined".to_string())),
            Err(e) => Err(e.to_string()),
        }
    };
    #[cfg(not(feature = "diff"))]
    let boa_res: Result<String, String> = Err("diff feature disabled".to_string());

    println!("aero: {aero_res:?}");
    println!("boa : {boa_res:?}");
    match (&aero_res, &boa_res) {
        (Ok(a), Ok(b)) if a == b => {
            println!("DIFF: MATCH");
            0
        }
        (Err(_), Err(_)) => {
            println!("DIFF: BOTH_ERR");
            0
        }
        _ => {
            println!("DIFF: MISMATCH");
            1
        }
    }
}

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let mut jit_override: Option<bool> = None;
    let mut args = Vec::with_capacity(raw_args.len());
    for a in raw_args {
        if a == "--jit" {
            jit_override = Some(true);
        } else if a == "--no-jit" {
            jit_override = Some(false);
        } else {
            args.push(a);
        }
    }
    let make_runtime = || {
        let mut rt = Runtime::new();
        if let Some(j) = jit_override {
            rt.set_jit_enabled(j);
        }
        rt
    };
    if args.is_empty() {
        let mut rt = make_runtime();
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        loop {
            print!("aero-js> ");
            let _ = stdout.flush();
            let mut line = String::new();
            match stdin.lock().read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed == ".exit" {
                        break;
                    }
                    let _ = run_source(&mut rt, trimmed, true);
                }
            }
        }
        return;
    }

    match args[0].as_str() {
        "-h" | "--help" => print_usage(),
        "--bench" => run_bench(),
        "--diff" | "--js-engine=both" => {
            let Some(path) = args.get(1) else {
                print_usage();
                process::exit(2);
            };
            process::exit(run_diff(path));
        }
        "--test262" => {
            let Some(path) = args.get(1) else {
                print_usage();
                process::exit(2);
            };
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error reading {path}: {e}");
                    process::exit(1);
                }
            };
            let mut rt = make_runtime();
            rt.install_test262_host();
            process::exit(run_source(&mut rt, &src, false));
        }
        "--module" => {
            let Some(path) = args.get(1) else {
                print_usage();
                process::exit(2);
            };
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error reading {path}: {e}");
                    process::exit(1);
                }
            };
            let mut rt = make_runtime();
            rt.register_module(path, &src);
            match rt.eval_module(path) {
                Ok(_) => {
                    for line in rt.console_output() {
                        println!("{line}");
                    }
                    process::exit(0);
                }
                Err(e) => {
                    eprintln!("Uncaught {e}");
                    process::exit(1);
                }
            }
        }
        "-e" => {
            let code = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let mut rt = make_runtime();
            process::exit(run_source(&mut rt, code, true));
        }
        "--dump-ast" => {
            let Some(path) = args.get(1) else {
                print_usage();
                process::exit(2);
            };
            let src = fs::read_to_string(path).expect("read file");
            let ast = parser::parse_program(&src).expect("parse");
            println!("{ast:#?}");
        }
        "--dump-bytecode" => {
            let Some(path) = args.get(1) else {
                print_usage();
                process::exit(2);
            };
            let src = fs::read_to_string(path).expect("read file");
            let ast = parser::parse_program(&src).expect("parse");
            let mut vm = aero_js::interp::Vm::new();
    vm.jit_enabled = true;
            let mut ctx = compiler::CompileCtx {
                heap: &mut vm.heap,
                atoms: &mut vm.realm.atoms,
            };
            let cb = compiler::compile_program(&ast, &mut ctx).expect("compile");
            println!("{}", cb.disassemble());
            for nf in cb.nested_fns.iter() {
                println!("Fn {} arity={} max_regs={} ops={}", nf.name, nf.arity, nf.max_regs, nf.ops.len());
                for (i, op) in nf.ops.iter().enumerate() {
                    println!("  {:04}: {:?}", i, op);
                }
            }
        }
        path => {
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error reading {path}: {e}");
                    process::exit(1);
                }
            };
            let mut rt = make_runtime();
            let _ = rt.eval(
                "if (typeof Path2D === 'undefined') { \
                 globalThis.Path2D = class Path2D { \
                   constructor(p) { this.__ops = (p && p.__ops) ? p.__ops.slice() : (typeof p === 'string' ? [p] : []); } \
                   addPath(p) { if (p && p.__ops) this.__ops.push(...p.__ops); } \
                   closePath() {} moveTo() {} lineTo() {} bezierCurveTo() {} quadraticCurveTo() {} \
                   arc() {} arcTo() {} ellipse() {} rect() {} roundRect() {} \
                 }; \
                 }",
            );
            process::exit(run_source(&mut rt, &src, false));
        }
    }
}
