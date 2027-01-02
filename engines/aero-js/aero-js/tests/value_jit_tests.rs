use aero_js::eval_in_vm;
use aero_js::interp::Vm;

#[test]
fn value_jit_floats_strings_objects_arrays_6args_closures_exceptions_and_osr() {
    let mut vm = Vm::new();

    // 1. Floats & >4 arguments (6 args) compiled by Value-JIT after warm-up
    let res = eval_in_vm(
        &mut vm,
            r#"
        function sum6(a, b, c, d, e, f) {
            return a + b + c + d + e + f;
        }
        let acc = 0;
        for (let i = 0; i < 20; i++) {
            acc = sum6(1.5, 2.25, 3, 4, 5, i * 0.5);
        }
        acc;
    "#,
        )
        .unwrap();
    assert_eq!(res.as_f64(), Some(1.5 + 2.25 + 3.0 + 4.0 + 5.0 + 19.0 * 0.5));

    // 2. String concatenation & constants inside Value-JIT
    let sres = eval_in_vm(
        &mut vm,
            r#"
        function greet(name, count) {
            return "hi-" + name + "-" + count;
        }
        let out = "";
        for (let i = 0; i < 15; i++) {
            out = greet("aero", i);
        }
        out;
    "#,
        )
        .unwrap();
    assert_eq!(vm.format_value(sres), "hi-aero-14");

    // 3. Objects, Arrays, and IC property get/set inside Value-JIT
    let ores = eval_in_vm(
        &mut vm,
            r#"
        function makePoint(x, y) {
            let p = { x: x, y: y };
            let arr = [p.x, p.y];
            p.sum = arr[0] + arr[1];
            return p.sum;
        }
        let total = 0;
        for (let i = 0; i < 15; i++) {
            total += makePoint(i, 2.5);
        }
        total;
    "#,
        )
        .unwrap();
    // sum_{i=0..14} (i + 2.5) = 105 + 37.5 = 142.5
    assert_eq!(ores.as_f64(), Some(142.5));

    // 4. Closures + nested calls inside Value-JIT
    let cres = eval_in_vm(
        &mut vm,
            r#"
        function outer(x) {
            let fn1 = function(y) { return y * 2; };
            return fn1(x) + 1;
        }
        let v = 0;
        for (let i = 0; i < 15; i++) {
            v = outer(i);
        }
        v;
    "#,
        )
        .unwrap();
    assert_eq!(cres.as_i32(), Some(29));

    // 5. Exceptions thrown inside Value-JIT caught by caller try/catch
    let eres = eval_in_vm(
        &mut vm,
            r#"
        function maybeThrow(flag) {
            if (flag) throw "jit_boom";
            return 42;
        }
        let caught = "";
        for (let i = 0; i < 12; i++) {
            try {
                maybeThrow(i === 11);
            } catch (e) {
                caught = e;
            }
        }
        caught;
    "#,
        )
        .unwrap();
    assert_eq!(vm.format_value(eres), "jit_boom");

    // 6. OSR hot loop (top-level backward jump enters Value-JIT mid-execution)
    let osr_res = eval_in_vm(
        &mut vm,
            r#"
        let s = 0;
        for (let i = 0; i < 200; i++) {
            s = s + 0.5;
        }
        s;
    "#,
        )
        .unwrap();
    assert_eq!(osr_res.as_f64(), Some(100.0));

    // 7. Bound function calling Value-JIT with Closure
    let bres = eval_in_vm(
        &mut vm,
        r#"
        function mk(a, b) {
            var f = function() { return "ok"; };
            return f;
        }
        var bound = mk.bind(undefined, "x");
        var out = null;
        for (var i = 0; i < 12; i++) {
            var fn2 = bound(i);
            out = fn2();
        }
        out;
    "#,
    )
    .unwrap();
    assert_eq!(vm.format_value(bres), "ok");
}

#[test]
fn step8_gc_pause_and_code_cache_gate() {
    let mut vm = Vm::new();
    // Promote a substantial live object graph to old-gen, then verify minor GC pause < 5 ms.
    let _ = eval_in_vm(
        &mut vm,
        r#"
        const keep = [];
        for (let i = 0; i < 20000; i++) keep.push({ id: i, tag: "o" + i });
        globalThis.__keep = keep;
        "#,
    )
    .unwrap();
    let _ = vm.heap.collect(&[]);
    let t0 = std::time::Instant::now();
    let _ = vm.heap.collect_minor(&[]);
    let minor_us = t0.elapsed().as_micros();
    assert!(
        minor_us < 5_000,
        "expected minor GC pause < 5000 us, got {} us",
        minor_us
    );

    // Verify AEROBC01 CodeBlock binary codec roundtrip (used by AEROC002 disk cache).
    let src = "function f(n){ let s=0; for(let i=0;i<n;i++) s+=(i&7); return s; } f(100);";
    let ast = aero_js::parser::parse_program(src).unwrap();
    let mut ctx = aero_js::compiler::CompileCtx {
        heap: &mut vm.heap,
        atoms: &mut vm.realm.atoms,
    };
    let cb = aero_js::compiler::compile_program(&ast, &mut ctx).unwrap();
    let encoded = aero_js::bytecode::codec::encode_code_block(&cb, &vm.realm.atoms);
    let decoded = aero_js::bytecode::codec::decode_code_block(&encoded, &mut vm.heap, &mut vm.realm.atoms)
        .expect("decode_code_block");
    assert_eq!(decoded.ops.len(), cb.ops.len());
}

#[test]
fn step10_m4_async_uint8array_gc_stress_1000_iters() {
    let mut vm = Vm::new();
    vm.heap.stress_mode = true;
    let res = eval_in_vm(
        &mut vm,
        r#"
        let out = 0;
        async function m4(iters) {
            let acc = 0;
            for (let i = 0; i < iters; i++) {
                let u = new Uint8Array(64);
                u.set([i & 255, (i + 1) & 255, (i + 2) & 255]);
                let s = u.subarray(1, 32);
                let c = s.slice(0, 8);
                let g = { k: "s" + i, arr: [i, i + 1, i + 2] };
                await Promise.resolve(g);
                acc += c[0] + s[1];
            }
            out = acc;
            return acc;
        }
        m4(1000);
        out;
        "#,
    )
    .unwrap();
    vm.run_microtasks();
    let final_out = eval_in_vm(&mut vm, "out").unwrap();
    let _ = res;
    assert_eq!(final_out.as_i32(), Some(250128));
}

#[test]
fn step9_m4_async_uint8array_10000_consecutive_runs() {
    let mut vm = Vm::new();
    vm.heap.stress_mode = true;
    for run in 0..10_000 {
        let res = eval_in_vm(
            &mut vm,
            r#"
            (async function() {
                let acc = 0;
                for (let i = 0; i < 10; i++) {
                    let u = new Uint8Array(64);
                    u.set([i & 255, (i + 1) & 255, (i + 2) & 255]);
                    let s = u.subarray(1, 32);
                    let c = s.slice(0, 8);
                    let g = { k: "s" + i, arr: [i, i + 1, i + 2] };
                    await Promise.resolve(g);
                    acc += c[0] + s[1];
                }
                return acc;
            })();
            "#,
        );
        assert!(res.is_ok(), "run {run} failed: {:?}", res);
        vm.run_microtasks();
    }
}

#[test]
fn opt_call_computed_this_class_strict_and_jit_iter_next() {
    let mut vm = Vm::new();
    let res = eval_in_vm(
        &mut vm,
        r#"
        var U = class {
            constructor(j) { this.j = j; }
            D() { return this.j; }
            self() { return this; }
        };
        const u = new U(42);
        const c = { a: { b: () => u } };
        const g = { d: { 97: 'a', 188: 'b', 31: 'D' } };
        const r1 = c[g.d[97]][g.d[188]]()[g.d[31]]?.();
        const r2 = c[g.d[97]]?.[g.d[188]]()?.[g.d[31]]?.();
        const detached = U.prototype.self;
        const r3 = detached() === undefined;

        function sumForOf(arr) {
            let s = 0;
            for (const x of arr) s += x;
            return s;
        }
        let total = 0;
        for (let i = 0; i < 20; i++) total += sumForOf([1, 2, 3, 4]);
        r1 === 42 && r2 === 42 && r3 === true && total === 200;
        "#,
    )
    .unwrap();
    assert_eq!(res.as_bool(), Some(true), "got {:?}", res);
}

#[test]
fn yield_star_try_finally_forwarding() {
    let mut vm = Vm::new();
    let res = eval_in_vm(
        &mut vm,
        r#"
            function J(x) { return x; }
            class Xi {
                constructor(fn) {
                    this.internalState = "pending";
                    this.onFulfillCallbacks = [];
                    this.onRejectedCallbacks = [];
                    fn(v => { this.internalState = "fulfilled"; this.result = v; for (let cb of this.onFulfillCallbacks) cb(v); },
                       e => { this.internalState = "rejected"; this.error = e; for (let cb of this.onRejectedCallbacks) cb(e); });
                }
            }
            function KI(v) { return v instanceof Xi ? v : new Xi(r => r(v)); }
            function IJ7(n, g, w) {
                let res, rej;
                let e = new Xi((a, b) => { res = a; rej = b; });
                n.onFulfillCallbacks.push(b => { try { res(g ? g(b) : b); } catch (c) { rej(c); } });
                if (n.internalState === "fulfilled") { for (let cb of n.onFulfillCallbacks.splice(0)) cb(n.result); }
                return e;
            }
            function Yjb(N, g) {
                return g.done ? KI(g.value) : IJ7(g.value.future, w => Yjb(N, N.next(w)));
            }
            function Ec(self, fn) {
                let gen = fn.call(self);
                return Yjb(gen, gen.next());
            }
            function fI(N) {
                var g = J, w = J;
                return function*() {
                    w();
                    try { return yield g({ future: KI(N) }); }
                    finally { g(); }
                }();
            }
            function runYuD(N) {
                return Ec(null, function() {
                    var g = this, w = J, e = J;
                    return function*() {
                        e();
                        try {
                            let h;
                            try { h = e(yield* w(fI(KI(N)))); }
                            catch (b) { return e(), { failed: b }; }
                            return { ok: h.v };
                        } finally { w(); }
                    }();
                });
            }
            let zcd = Ec(null, function() {
                var e = J, h = J;
                return function*() {
                    h();
                    try {
                        let p = h(yield* e(fI(runYuD({ v: 123 }))));
                        return p;
                    } finally { e(); }
                }();
            });
            let ok = zcd.result && zcd.result.result && zcd.result.result.ok === 123;
            ok;
            "#,
        )
        .unwrap();
    assert_eq!(res.as_bool(), Some(true), "got {:?}", res);
}
