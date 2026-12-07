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
    eprintln!("  aero-js-cli -e <code>            Evaluate inline JS");
    eprintln!("  aero-js-cli --dump-ast <file>    Dump parsed AST");
    eprintln!("  aero-js-cli --dump-bytecode <f>  Dump compiled register bytecode");
    eprintln!("  aero-js-cli --bench              Run built-in microbenchmarks");
    eprintln!("  aero-js-cli --test262 <dir>      Run test262 subset");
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
    let mut rt = Runtime::new();
    let t0 = Instant::now();
    let res = rt.eval_formatted(fib_src).expect("fib(32)");
    let fib_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("bench_fib32: {res} ({fib_ms:.2} ms)");

    let rope_src = "let s = ''; for (let i = 0; i < 1000000; i++) { s += 'x'; } s.length;";
    let mut rt2 = Runtime::new();
    let t1 = Instant::now();
    let len = rt2.eval_formatted(rope_src).expect("rope 1M");
    let rope_ms = t1.elapsed().as_secs_f64() * 1000.0;
    println!("bench_rope_1m: {len} ({rope_ms:.2} ms)");
}

fn run_test262_dir(dir: &str) -> i32 {
    let mut total = 0usize;
    let mut passed = 0usize;
    let mut stack = vec![std::path::PathBuf::from(dir)];
    while let Some(p) = stack.pop() {
        let Ok(entries) = fs::read_dir(&p) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("js") {
                total += 1;
                if let Ok(src) = fs::read_to_string(&path) {
                    let mut rt = Runtime::new();
                    if rt.eval(&src).is_ok() {
                        passed += 1;
                    }
                }
            }
        }
    }
    println!("test262_summary: {passed}/{total}");
    0
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        let mut rt = Runtime::new();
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
        "--test262" => {
            let dir = args.get(1).map(|s| s.as_str()).unwrap_or("tests/test262");
            process::exit(run_test262_dir(dir));
        }
        "-e" => {
            let code = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let mut rt = Runtime::new();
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
            let mut ctx = compiler::CompileCtx {
                heap: &mut vm.heap,
                atoms: &mut vm.realm.atoms,
            };
            let cb = compiler::compile_program(&ast, &mut ctx).expect("compile");
            println!("{}", cb.disassemble());
        }
        path => {
            let src = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error reading {path}: {e}");
                    process::exit(1);
                }
            };
            let mut rt = Runtime::new();
            process::exit(run_source(&mut rt, &src, false));
        }
    }
}
