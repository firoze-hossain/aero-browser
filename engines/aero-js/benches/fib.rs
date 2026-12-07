//! Standalone benchmark harness for AeroJS (`engines/aero-js/benches/fib.rs`).
//! Run via `cargo run --release -p aero-js-cli -- --bench` or `./tools/bench.sh`.

use aero_js_api::Runtime;
use std::time::Instant;

fn main() {
    let mut rt = Runtime::new();
    let t0 = Instant::now();
    let res = rt
        .eval_formatted("function fib(n){ if(n<2) return n; return fib(n-1)+fib(n-2); } fib(32);")
        .unwrap();
    println!("fib(32) = {res} in {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0);
}
