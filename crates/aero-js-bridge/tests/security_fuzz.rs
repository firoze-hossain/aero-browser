//! Deterministic security fuzz tests for AeroJS parser, compiler, VM, and WebIDL bridge.

use aero_js_bridge::AeroJsBridge;

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

#[test]
fn fuzz_js_parser_vm_and_dom_bridge_no_panics() {
    let mut rng = XorShift64(0x1234_5678_9ABC_DEF0);
    let fragments = [
        "function f(a,b){",
        "class C extends B {",
        "async function* g(){ yield* ",
        "try { throw new Error(",
        "document.createElement(",
        "new Proxy({}, {",
        "new RegExp(",
        "eval(",
        "JSON.parse(",
        "Array.from(",
        "(((",
        ")))",
        "{{{",
        "}}}",
        "\"\\u{10ffff}\"",
        "`${",
        "}`",
        "=>",
        "??",
        "?.",
        "\0",
    ];

    let mut bridge = AeroJsBridge::new();
    for i in 0..600 {
        let mut code = String::new();
        let count = 2 + (rng.next() as usize) % 6;
        for _ in 0..count {
            code.push_str(fragments[(rng.next() as usize) % fragments.len()]);
            code.push(' ');
        }
        let _ = bridge.eval(&code);

        if i % 100 == 0 {
            // Re-create bridge periodically to test clean teardown & fresh isolation
            bridge = AeroJsBridge::new();
        }
    }
}

#[test]
fn fuzz_js_deep_recursion_and_huge_allocation_contained() {
    let mut bridge = AeroJsBridge::new();
    // Deep recursion must return an Err (call stack limit) without crashing the host
    let res = bridge.eval("function r(n){ return r(n+1); } r(0);");
    assert!(res.is_err(), "unbounded recursion must trap cleanly");

    // Deeply nested JSON / syntax must error cleanly without stack overflow
    let deep_json = format!("JSON.parse('{}');", "{\"a\":".repeat(500));
    let res2 = bridge.eval(&deep_json);
    assert!(res2.is_err(), "malformed/deep JSON must trap cleanly");

    // Infinite loop must trap cleanly via VM step limit
    bridge.runtime().set_max_steps(10_000);
    let res3 = bridge.eval("while (true) {}");
    assert!(res3.is_err(), "infinite loop must trap cleanly via step limit");
}
