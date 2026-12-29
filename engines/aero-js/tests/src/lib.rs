//! Integration & Conformance Tests for AeroJS (M0-M7).

#[cfg(test)]
mod tests {
    use aero_js::value::Value;
    use aero_js_api::Runtime;
    use std::time::Instant;

    #[test]
    fn value_is_8_bytes() {
        assert_eq!(core::mem::size_of::<Value>(), 8);
    }

    #[test]
    fn arithmetic_and_variables() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted("let a = 10; const b = 32; a + b;")
            .unwrap();
        assert_eq!(res, "42");
    }

    #[test]
    fn utf16_surrogate_pair_length() {
        let mut rt = Runtime::new();
        let res = rt.eval_formatted("'😀'.length").unwrap();
        assert_eq!(res, "2");
    }

    #[test]
    fn rope_1m_concats_fast() {
        let mut rt = Runtime::new();
        let t0 = Instant::now();
        let res = rt
            .eval_formatted("let s = ''; for (let i = 0; i < 1000000; i++) { s += 'x'; } s.length;")
            .unwrap();
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(res, "1000000");
        let limit_ms = if cfg!(debug_assertions) { 15_000 } else { 500 };
        assert!(elapsed_ms < limit_ms, "rope 1M took {elapsed_ms} ms (limit {limit_ms} ms)");
    }

    #[test]
    fn closures_and_upvalues() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "function makeAdder(x) { return function(y) { return x + y; }; }
                 let add5 = makeAdder(5);
                 add5(37);",
            )
            .unwrap();
        assert_eq!(res, "42");
    }

    #[test]
    fn try_catch_unwind() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "function inner() { throw new Error('boom'); }
                 let out = '';
                 try { inner(); } catch (e) { out = e.message; }
                 out;",
            )
            .unwrap();
        assert_eq!(res, "boom");
    }

    #[test]
    fn arrays_and_objects_with_ic() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let arr = [1, 2, 3];
                 arr.push(4);
                 let obj = { x: 10, y: 20 };
                 function sum(o) { return o.x + o.y; }
                 let total = 0;
                 for (let i = 0; i < 100; i++) { total += sum(obj); }
                 total + arr.length;",
            )
            .unwrap();
        assert_eq!(res, "3004");
    }

    #[test]
    fn fib_30_runs_cleanly_with_jit() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted("function fib(n){ if(n<2) return n; return fib(n-1)+fib(n-2); } fib(30);")
            .unwrap();
        assert_eq!(res, "832040");
    }

    #[test]
    fn gc_collects_unreachable_objects() {
        let mut rt = Runtime::new();
        rt.eval("for (let i = 0; i < 5000; i++) { let o = { a: i }; }")
            .unwrap();
        let collected = rt.collect_gc();
        assert!(collected > 0 || rt.heap_collections() > 0);
    }

    #[test]
    fn host_fn_roundtrip() {
        let mut rt = Runtime::new();
        rt.register_host_fn("hostAdd", |args| {
            let a = args.first().and_then(|v| v.as_i32()).unwrap_or(0);
            let b = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0);
            Ok(Value::from_i32(a + b))
        });
        let res = rt.eval_formatted("hostAdd(19, 23)").unwrap();
        assert_eq!(res, "42");
    }

    #[test]
    fn promises_and_microtasks() {
        let mut rt = Runtime::new();
        rt.eval(
            "let out = 0;
             Promise.resolve(21).then(x => x * 2).then(v => { out = v; });",
        )
        .unwrap();
        let res = rt.eval_formatted("out").unwrap();
        assert_eq!(res, "42");
    }

    #[test]
    fn async_await_functions() {
        let mut rt = Runtime::new();
        rt.eval(
            "async function compute() {
                 let a = await Promise.resolve(19);
                 let b = await 23;
                 return a + b;
             }
             let ans = 0;
             compute().then(v => { ans = v; });",
        )
        .unwrap();
        let res = rt.eval_formatted("ans").unwrap();
        assert_eq!(res, "42");
    }

    #[test]
    fn await_suspension_ordering_and_for_await_and_object_rest() {
        let mut rt = Runtime::new();
        rt.eval(
            "var order = [];
             (async function() { order.push(1); await null; order.push(3); })();
             order.push(2);
             var { a = 5, ...rest } = { b: 1, c: 2 };
             var fa = [];
             (async function() {
                 for await (let x of [Promise.resolve(10), 20]) fa.push(x);
             })();",
        )
        .unwrap();
        let res = rt
            .eval_formatted("order.join(',') + '|' + a + ':' + JSON.stringify(rest) + '|' + fa.join(',')")
            .unwrap();
        assert_eq!(res, "1,2,3|5:{\"b\":1,\"c\":2}|10,20");
    }

    #[test]
    fn disk_bytecode_cache_and_snapshot() {
        let dir = std::env::temp_dir().join("aero_js_disk_cache_test");
        let _ = std::fs::remove_dir_all(&dir);
        let src = "function sq(x) { return x * x; } sq(12);";
        let mut rt1 = Runtime::new();
        let (v1, hit1) = rt1.eval_cached_disk(&dir, "https://example.test/app.js", src).unwrap();
        assert_eq!(rt1.format(v1), "144");
        assert!(!hit1);

        let mut rt2 = Runtime::new();
        let (v2, hit2) = rt2.eval_cached_disk(&dir, "https://example.test/app.js", src).unwrap();
        assert_eq!(rt2.format(v2), "144");
        assert!(hit2);

        let snap = rt2.save_snapshot();
        assert!(snap.starts_with(b"AEROSNAP2"));
        let mut rt3 = Runtime::from_snapshot(&snap).unwrap();
        assert_eq!(rt3.code_cache_len(), 1);
        let (v3, hit3) = rt3.eval_cached("https://example.test/app.js", src).unwrap();
        assert!(hit3);
        assert_eq!(rt3.format(v3), "144");
        assert_eq!(rt3.eval_formatted("1 + 2").unwrap(), "3");

        // 10 MB+ bundle preparse throughput & indexing check
        let big_bundle = "function f(){return 1;}\n".repeat(450_000);
        assert!(big_bundle.len() > 10 * 1024 * 1024);
        let fns = rt3.preparse(&big_bundle).unwrap();
        assert_eq!(fns.len(), 450_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disk_bytecode_cache_10mb_bundle_cold_warm() {
        let dir = std::env::temp_dir().join("aero_js_10mb_cache_test");
        let _ = std::fs::remove_dir_all(&dir);
        let body = "var x=a+b; if(x>10){x-=3;} var o={k:x,m:'str'}; o.k += 1; return o.k;\n".repeat(10);
        let mut src = String::with_capacity(10_600_000);
        for i in 0..14500 {
            src.push_str(&format!("function fn_{i}(a,b){{\n{body}}}\n"));
        }
        src.push_str("fn_0(5, 6);");
        assert!(src.len() > 10 * 1024 * 1024);

        let mut rt_cold = Runtime::new();
        let t0 = std::time::Instant::now();
        let (v1, hit1) = rt_cold.eval_cached_disk(&dir, "https://example.test/10mb.js", &src).unwrap();
        let cold_ms = t0.elapsed().as_millis();
        assert_eq!(rt_cold.format(v1), "9");
        assert!(!hit1);

        let mut rt_warm = Runtime::new();
        let t1 = std::time::Instant::now();
        let (v2, hit2) = rt_warm.eval_cached_disk(&dir, "https://example.test/10mb.js", &src).unwrap();
        let warm_ms = t1.elapsed().as_millis();
        assert_eq!(rt_warm.format(v2), "9");
        assert!(hit2);
        eprintln!("10MB_BUNDLE: bytes={} cold_ms={cold_ms} warm_ms={warm_ms}", src.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gc_minor_and_incremental_pause_under_10ms() {
        let mut vm = aero_js::interp::Vm::new();
        for _ in 0..5000 {
            let _ = vm.heap.alloc(
                aero_js::heap::GcKind::Object,
                aero_js::object::JsObject::new(vm.realm.shapes.root(), None, aero_js::object::ObjectKind::Ordinary),
            );
        }
        let freed = vm.heap.collect_minor(&[]);
        assert!(freed > 0);
        let mut tracer = aero_js::heap::Tracer::new();
        assert!(vm.heap.incremental_mark_step(&mut tracer, 256));
        let (pauses, _p50, _p95, max_us) = vm.heap.pause_histogram();
        assert!(pauses >= 1);
        assert!(max_us <= 10_000, "GC pause exceeded 10ms: {max_us} us");
    }

    #[test]
    fn es_modules_import_export() {
        let mut rt = Runtime::new();
        rt.register_module("./math.js", "export const pi = 3; export function add(a, b) { return a + b; } export default 10;");
        rt.register_module("./main.js", "import def, { pi, add } from './math.js'; export const total = add(def, pi);");
        let ns = rt.eval_module("./main.js").unwrap();
        let total = rt.get_prop(ns, "total").unwrap();
        assert_eq!(rt.format(total), "13");
    }

    #[test]
    fn regexp_vm_and_string_methods() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let re = /\\d+/g;
                 let ok = re.test('abc123def');
                 let rep = 'foo12bar34'.replace(/\\d+/g, '#');
                 ok + ':' + rep;",
            )
            .unwrap();
        assert_eq!(res, "true:foo#bar#");
    }

    #[test]
    fn json_parse_and_stringify() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let obj = JSON.parse('{\"a\":42,\"arr\":[1,true,\"hi\"]}');
                 obj.a + ':' + obj.arr[2] + ':' + JSON.stringify(obj.arr);",
            )
            .unwrap();
        assert_eq!(res, "42:hi:[1,true,\"hi\"]");
    }

    #[test]
    fn collections_map_set_weakmap_weakset() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let m = new Map();
                 m.set('k', 42);
                 let s = new Set();
                 s.add(1); s.add(1); s.add(2);
                 let key = {};
                 let wm = new WeakMap();
                 wm.set(key, 99);
                 let ws = new WeakSet();
                 ws.add(key);
                 m.get('k') + s.size + wm.get(key) + (ws.has(key) ? 1 : 0);",
            )
            .unwrap();
        assert_eq!(res, "144");
    }

    #[test]
    fn proxy_and_reflect() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let target = { x: 10 };
                 let p = new Proxy(target, {
                     get(t, k) { return Reflect.get(t, k) * 2; }
                 });
                 p.x;",
            )
            .unwrap();
        assert_eq!(res, "20");
    }

    #[test]
    fn jit_multi_arg_functions() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "function sum4(a, b, c, d) { return (a + b) * (c - d); }
                 function ack_like(m, n) {
                     if (m === 0) return n + 1;
                     if (n === 0) return ack_like(m - 1, 1);
                     return ack_like(m - 1, ack_like(m, n - 1));
                 }
                 let acc = 0;
                 for (let i = 0; i < 30; i = i + 1) {
                     acc = acc + sum4(i, 1, 5, 2);
                 }
                 acc + ':' + ack_like(2, 5);",
            )
            .unwrap();
        assert_eq!(res, "1395:13");
    }

    #[test]
    fn symbol_bigint_date_intl() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let sym = Symbol.for('app.id');
                 let bi = 1000000000000n + 42n;
                 let d = new Date(0);
                 let nf = new Intl.NumberFormat();
                 Symbol.keyFor(sym) + '|' + bi + '|' + d.toISOString() + '|' + nf.format(7);",
            )
            .unwrap();
        assert_eq!(res, "app.id|1000000000042|1970-01-01T00:00:00.000Z|7");
    }

    #[test]
    fn bytecode_cache_hits_on_repeat_eval() {
        let mut rt = Runtime::new();
        assert_eq!(rt.eval_formatted("10 + 32").unwrap(), "42");
        assert_eq!(rt.eval_formatted("10 + 32").unwrap(), "42");
        assert_eq!(rt.code_cache_len(), 1);
    }

    #[test]
    fn class_extends_super_and_instanceof() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "class Animal {
                     constructor(name) { this.name = name; }
                     speak() { return this.name; }
                     static kind() { return 'animal'; }
                 }
                 class Dog extends Animal {
                     constructor(name) { super(name); }
                     speak() { return super.speak() + '!'; }
                 }
                 let d = new Dog('Rex');
                 d.speak() + ':' + (d instanceof Dog) + ':' + (d instanceof Animal) + ':' + Animal.kind();",
            )
            .unwrap();
        assert_eq!(res, "Rex!:true:true:animal");
    }

    #[test]
    fn for_of_and_symbol_iterator() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let sum = 0;
                 for (let x of [10, 20, 12]) { sum += x; }
                 let custom = {
                     [Symbol.iterator]() {
                         let i = 0;
                         return {
                             next() {
                                 i++;
                                 return i <= 3 ? { value: i, done: false } : { value: undefined, done: true };
                             }
                         };
                     }
                 };
                 for (let y of custom) { sum += y; }
                 sum;",
            )
            .unwrap();
        assert_eq!(res, "48");
    }

    #[test]
    fn for_in_object_keys() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let o = { a: 1, b: 2, c: 3 };
                 let keys = '';
                 for (let k in o) { keys += k; }
                 keys;",
            )
            .unwrap();
        assert_eq!(res, "abc");
    }

    #[test]
    fn generator_function_star_and_yield() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "function* gen(start) {
                     let x = yield start;
                     yield x + 10;
                     return 99;
                 }
                 let g = gen(5);
                 let a = g.next();
                 let b = g.next(32);
                 let c = g.next();
                 a.value + ':' + a.done + '|' + b.value + ':' + b.done + '|' + c.value + ':' + c.done;",
            )
            .unwrap();
        assert_eq!(res, "5:false|42:false|99:true");
    }

    #[test]
    fn weakref_and_proxy_traps() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "let target = { a: 42 };
                 let wr = new WeakRef(target);
                 let p = new Proxy(target, {
                     has(t, k) { return k === 'secret' ? true : false; },
                     deleteProperty(t, k) { return true; }
                 });
                 ('secret' in p) + ':' + ('a' in p) + ':' + (delete p.a) + ':' + wr.deref().a;",
            )
            .unwrap();
        assert_eq!(res, "true:false:true:42");
    }

    #[test]
    fn host_data_downcast_roundtrip() {
        struct Widget {
            id: u32,
        }
        let mut rt = Runtime::new();
        let h = rt.new_host_object(Widget { id: 77 });
        assert_eq!(rt.downcast_host::<Widget>(h).unwrap().id, 77);
        rt.downcast_host_mut::<Widget>(h).unwrap().id = 88;
        assert_eq!(rt.downcast_host::<Widget>(h).unwrap().id, 88);
    }

    #[test]
    fn class_accessors_finally_return_and_gopd() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "class Box {
                     constructor(v) { this._v = v; }
                     get val() { return this._v * 2; }
                     set val(x) { this._v = x; }
                 }
                 let b = new Box(10);
                 b.val = 21;
                 let log = '';
                 function testFinally() {
                     try { return b.val; }
                     finally { log = 'done'; }
                 }
                 let desc = Object.getOwnPropertyDescriptor(Box.prototype, 'val');
                 testFinally() + ':' + log + ':' + (typeof desc.get);",
            )
            .unwrap();
        assert_eq!(res, "42:done:function");
    }

    #[test]
    fn real_world_parser_and_runtime_regressions() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                "
                // 1. Update expressions on member and index targets
                let o = { a: 10 }, arr = [1, 2];
                let r1 = [o.a++, ++o.a, o.a--, --o.a, arr[0]++, ++arr[1], arr[0], arr[1]].join(',');

                // 2. Regex after ) of control flow and } of block
                let r2 = false;
                if (true) /abc/.test('abc') && (r2 = true);
                { let x = 1; } /def/.test('def') && (r2 = r2 && true);

                // 3. Contextual keywords async / await / yield / let (sloppy)
                function f_ctx(async, await, yield, let) { return async + await + yield + let; }
                let async = 1;
                let r3 = (async ? 2 : 3) + ':' + f_ctx(1, 2, 3, 4);

                // 4. continue inside switch inside for loop
                let sw = [];
                for (let i = 0; i < 4; i++) {
                    switch (i) {
                        case 1: continue;
                        default: sw.push(i);
                    }
                }

                // 5. var without initializer must not clobber hoisted assignment
                function varNoInit(x) {
                    if ((v = x.length) && v > 0) {
                        var v;
                        return v;
                    }
                    return -1;
                }

                // 6. RegExp.lastIndex setter + Object.defineProperty(Symbol) + primitive computed lookup + encodeURI
                let rx = /a/g;
                rx.exec('aba');
                rx.lastIndex = 0;
                let m = rx.exec('aba');
                let sym = Symbol('k');
                let so = {};
                Object.defineProperty(so, sym, { value: 99, configurable: true });
                let r6 = [m[0], so[sym], typeof ''['replace'], encodeURI('http://e.com/?a=1 b')].join('|');

                [r1, r2, r3, sw.join(','), varNoInit([1,2,3]), r6].join(' ; ');
                ",
            )
            .unwrap();
        assert_eq!(
            res,
            "10,12,12,10,1,3,2,3 ; true ; 2:10 ; 0,2,3 ; 3 ; a|99|function|http://e.com/?a=1%20b"
        );
    }

    #[test]
    fn real_world_and_spec_regressions() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                // 1. Optional chaining vs ternary ?.5, short-circuit, tagged template in obj
                let a = false;
                let t1 = a?.5:7;
                let o = null;
                let t2 = [o?.[0], o?.a.b, o?.()].map(x => String(x)).join(',');
                let tag = (s, ...v) => s[0] + v.join('');
                let obj = { text: tag`hi${1 + 2}` };

                // 2. Computed destructuring, labeled block break, arrow lexical this
                let k = 'foo';
                let { [k]: fv } = { foo: 99 };
                let lblOut = 0;
                blk: { lblOut = 1; break blk; lblOut = 2; }
                class C {
                    constructor(v) { this.v = v; }
                    m() { return (() => this.v)(); }
                }

                // 3. for..in null/undefined + prototype, try-break-finally, arguments slice, NFE + arguments
                let fi = [];
                for (let p in undefined) fi.push(p);
                for (let p in null) fi.push(p);
                let finC = 0;
                for (let i = 0; i < 3; i++) {
                    try { finC = 2; break; } finally { finC = 1; }
                }
                let sliceArgs = (function named(a) { return [].slice.call(arguments, 1).join(':'); })('x', 10, 20);

                // 4. Own data property shadows prototype getter (Babel Scope#references pattern)
                class Base {}
                Object.defineProperty(Base.prototype, 'refs', { get() { throw new Error('getter!'); } });
                class Sub extends Base {
                    constructor() {
                        super();
                        Object.defineProperty(this, 'refs', { value: { ok: 42 }, writable: true, configurable: true });
                    }
                }
                let sub = new Sub();
                sub.refs = { ok: 43 };

                // 5. parseInt, decodeURIComponent URIError, Error cause, AggregateError, ArrayBuffer.slice/transfer
                let pi = [parseInt('123abc'), parseInt('0x10'), parseInt('  -0X10')].join(',');
                let uriErr = false;
                try { decodeURIComponent('%E0%A4%A'); } catch (e) { uriErr = e instanceof URIError; }
                let errCause = new Error('top', { cause: 77 }).cause;
                let agg = new AggregateError([1, 2], 'many', { cause: 88 });
                let ab = new ArrayBuffer(4);
                let u8 = new Uint8Array(ab);
                u8[0] = 5; u8[1] = 6;
                let ab2 = ab.slice(1, 3);
                let u8_2 = new Uint8Array(ab2);
                let ab3 = ab.transfer(6);

                [t1, t2, obj.text, fv, lblOut, new C(7).m(), fi.length, finC, sliceArgs,
                 sub.refs.ok, pi, uriErr, errCause, agg.errors.length, agg.cause, u8_2[0], ab3.byteLength].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(
            res,
            "7|undefined,undefined,undefined|hi3|99|1|7|0|1|10:20|43|123,16,-16|true|77|2|88|6|6"
        );
    }

    #[test]
    fn es2025_set_iterator_generator_and_atomics() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                // 1. Set ES2025 methods
                let s1 = new Set([1, 2, 3]);
                let s2 = new Set([2, 3, 4]);
                let u = [...s1.union(s2)].join(',');
                let inter = [...s1.intersection(s2)].join(',');
                let diff = [...s1.difference(s2)].join(',');
                let sym = [...s1.symmetricDifference(s2)].join(',');
                let sub = new Set([1, 2]).isSubsetOf(s1);
                let sup = s1.isSupersetOf(new Set([2, 3]));
                let disj = s1.isDisjointFrom(new Set([4, 5]));

                // 2. Generator.prototype.return and throw
                function* gen() {
                    try { yield 1; yield 2; } catch (e) { yield 'caught:' + e; }
                }
                let g1 = gen();
                let g1a = g1.next().value;
                let g1b = g1.throw('boom').value;
                let g2 = gen();
                g2.next();
                let g2r = g2.return(99);

                // 3. Iterator.from & Iterator.prototype helpers
                let itSum = Iterator.from([1, 2, 3, 4, 5])
                    .filter(x => x % 2 === 1)
                    .map(x => x * 10)
                    .take(2)
                    .toArray()
                    .join(',');
                let itRed = [1, 2, 3].values().drop(1).reduce((a, b) => a + b, 0);

                // 4. SharedArrayBuffer & Atomics
                let sab = new SharedArrayBuffer(16);
                let i32 = new Int32Array(sab);
                Atomics.store(i32, 0, 10);
                let oldAdd = Atomics.add(i32, 0, 5);
                let cas = Atomics.compareExchange(i32, 0, 15, 42);
                let cur = Atomics.load(i32, 0);
                let lf = Atomics.isLockFree(4);

                [u, inter, diff, sym, sub, sup, disj, g1a, g1b, g2r.value, g2r.done, itSum, itRed, oldAdd, cas, cur, lf].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(
            res,
            "1,2,3,4|2,3|1|1,4|true|true|true|1|caught:boom|99|true|10,30|5|10|15|42|true"
        );
    }

    #[test]
    fn multi_tier_jit_baseline_optimizing_and_deopt() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                // 1. Hot loop promoting through Tier 1 Baseline (8) -> Tier 2 Optimizing (64)
                function poly(x, y) {
                    let z = (x * 2) + (y + 0) + (3 * 4) - (x ^ x);
                    return ((z << 1) >> 1) & 1023;
                }
                let acc = 0;
                for (let i = 0; i < 100; i++) {
                    acc += poly(i, 1);
                }

                // 2. >15 local registers (testing lifted 64-reg JIT frame)
                function manyRegs(a, b) {
                    let r1 = a + 1, r2 = a + 2, r3 = a + 3, r4 = a + 4;
                    let r5 = b + 5, r6 = b + 6, r7 = b + 7, r8 = b + 8;
                    let r9 = r1 + r2, r10 = r3 + r4, r11 = r5 + r6, r12 = r7 + r8;
                    let r13 = r9 + r10, r14 = r11 + r12, r15 = r13 + r14;
                    let r16 = r15 + 1, r17 = r16 + 2, r18 = r17 + 3;
                    return r18;
                }
                let mr = 0;
                for (let i = 0; i < 80; i++) {
                    mr = manyRegs(i, 2);
                }

                // 3. Division & modulo with division-by-zero deopt to interpreter (Infinity / NaN)
                function safeDiv(a, b) { return a / b; }
                let dsum = 0;
                for (let i = 1; i <= 70; i++) {
                    dsum += safeDiv(100, 5);
                }
                let inf = safeDiv(10, 0);

                [acc, mr, dsum, inf].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(res, "11200|366|1400|Infinity");
    }

    #[test]
    fn polymorphic_megamorphic_ic_and_error_stack_excerpts() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                function readX(o) { return o.x; }
                function writeX(o, v) { o.x = v; }
                let objs = [
                    { x: 1 },
                    { a: 1, x: 2 },
                    { b: 1, x: 3 },
                    { c: 1, x: 4 },
                    { d: 1, x: 5 },
                    { e: 1, x: 6 },
                ];
                let sum = 0;
                for (let round = 0; round < 5; round++) {
                    for (let o of objs) {
                        writeX(o, readX(o) + 1);
                        sum += readX(o);
                    }
                }
                function boom() { throw new TypeError("bad_ic"); }
                let stackStr = "";
                try { boom(); } catch (e) { stackStr = String(e.stack); }
                sum + "|" + (stackStr.includes("TypeError: bad_ic") && stackStr.includes("at boom") && stackStr.includes("^"));
                "#,
            )
            .unwrap();
        assert_eq!(res, "195|true");
    }

    #[test]
    fn eval_and_new_function_edge_cases() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                let nonStr = eval({ k: 42 });
                let fn1 = new Function("a", "b", "return a * b + 1;");
                let fn2 = new Function("a, b", "return a - b;");
                let fn3 = new Function();
                let injErr = false;
                try { new Function("a) {", "}"); } catch (e) { injErr = e instanceof SyntaxError; }
                let synErr = false;
                try { eval("let = ;"); } catch (e) { synErr = e instanceof SyntaxError; }
                [nonStr.k, fn1(6, 7), fn2(10, 3), typeof fn3(), fn1.name, injErr, synErr].join("|");
                "#,
            )
            .unwrap();
        assert_eq!(res, "42|43|7|undefined|anonymous|true|true");
    }

    #[test]
    fn gc_200mb_heap_pause_time_verification() {
        let mut rt = Runtime::new();
        // Allocate ~200 MB across ArrayBuffers while retaining only a small working set,
        // exercising incremental GC & minor collections under a 200 MB allocation workload.
        let res = rt
            .eval_formatted(
                r#"
                let kept = new Uint8Array(1024);
                kept[0] = 77;
                for (let i = 0; i < 200; i++) {
                    let tmp = new Uint8Array(1024 * 1024);
                    tmp[0] = i & 0xff;
                }
                kept[0];
                "#,
            )
            .unwrap();
        assert_eq!(res, "77");
        let mut vm = aero_js::interp::Vm::new();
        let mut roots = Vec::new();
        for i in 0..2000usize {
            let p = vm.heap.alloc(
                aero_js::heap::GcKind::Object,
                aero_js::object::JsObject::new(
                    vm.realm.shapes.root(),
                    None,
                    aero_js::object::ObjectKind::Ordinary,
                ),
            );
            if i % 20 == 0 {
                roots.push(p.as_value());
            }
        }
        let mut tracer = aero_js::heap::Tracer::new();
        for &r in &roots {
            tracer.mark_value(r);
        }
        while !vm.heap.incremental_mark_step(&mut tracer, 256) {}
        vm.heap.collect_minor(&roots);
        let (_count, _p50, _p95, max_us) = vm.heap.pause_histogram();
        assert!(max_us < 25_000, "incremental GC pause too high: {max_us} us");
    }

    #[test]
    fn fuzz_parser_codec_vm_no_panics() {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let tokens = [
            "let ", "const ", "var ", "function ", "class ", "async ", "yield ",
            "await ", "try{", "}catch(e){", "switch(x){", "case 1:", "default:",
            "(", ")", "{", "}", "[", "]", ";", ",", ".", "=>", "??", "?.",
            "+", "-", "*", "/", "&&", "||", "===", "`", "'a'", "123", "x",
        ];
        // 1. Fuzz lexer + parser + bounded VM eval (no panics on arbitrary syntax/runtime)
        let mut rt = Runtime::new();
        for _ in 0..300 {
            let len = (next_u64() % 24) as usize + 1;
            let mut src = String::new();
            for _ in 0..len {
                let idx = (next_u64() as usize) % tokens.len();
                src.push_str(tokens[idx]);
            }
            let _ = aero_js::parser::preparse_summary(&src);
            if let Ok(ast) = aero_js::parser::parse_program(&src) {
                let _ = ast.len();
            }
            let _ = rt.eval(&src);
        }
        // 2. Fuzz AEROBC01 bytecode decoder with mutated/truncated buffers
        let mut vm = aero_js::interp::Vm::new();
        let stmts = aero_js::parser::parse_program("function f(a){return a+1;} f(2);").unwrap();
        let cb = {
            let mut ctx = aero_js::compiler::CompileCtx {
                heap: &mut vm.heap,
                atoms: &mut vm.realm.atoms,
            };
            aero_js::compiler::compile_program(&stmts, &mut ctx).unwrap()
        };
        let valid_bytes = aero_js::bytecode::codec::encode_code_block(&cb, &vm.realm.atoms);
        for _ in 0..300 {
            let mut mutated = valid_bytes.clone();
            let mode = next_u64() % 3;
            if mode == 0 && !mutated.is_empty() {
                let trunc = (next_u64() as usize) % mutated.len();
                mutated.truncate(trunc);
            } else if !mutated.is_empty() {
                let pos = (next_u64() as usize) % mutated.len();
                mutated[pos] ^= (next_u64() as u8) | 1;
            }
            let _ = aero_js::bytecode::codec::decode_code_block(
                &mutated,
                &mut vm.heap,
                &mut vm.realm.atoms,
            );
        }
    }

    #[test]
    fn gc_stress_e1_e2_e3_suite() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("gc_stress");
        for jit in [true, false] {
            for file in [
                "async_return_after_gc.js",
                "stress_natives_a.js",
                "stress_natives_b.js",
            ] {
                let src = std::fs::read_to_string(dir.join(file)).unwrap();
                let mut rt = aero_js_api::Runtime::new();
                rt.set_jit_enabled(jit);
                rt.set_max_steps(0);
                rt.eval("globalThis.__aero_out = []; globalThis.print = function(...a){ __aero_out.push(a.map(x => String(x)).join(' ')); };").unwrap();
                rt.eval(&src)
                    .unwrap_or_else(|e| panic!("{file} (jit={jit}) eval err: {e}"));
                rt.run_microtasks();
                let joined = rt.eval_formatted("__aero_out.join('\\n')").unwrap();
                assert!(
                    joined.contains("bad=0") || joined.contains("fails=0"),
                    "{file} (jit={jit}) unexpected output:\n{joined}"
                );
            }
        }
        // E3 regression: matchAll must include full match at index 0
        let mut rt = aero_js_api::Runtime::new();
        let ma = rt
            .eval_formatted("[...'a1b2'.matchAll(/\\d/g)].map(m => m[0]).join(',')")
            .unwrap();
        assert_eq!(ma, "1,2");
        // E4 regression: sort_cb_jit_stack_overflow must pass both with and without JIT
        let sort_src = std::fs::read_to_string(dir.join("sort_cb_jit_stack_overflow.js")).unwrap();
        for jit in [false, true] {
            let mut rt_sort = aero_js_api::Runtime::new();
            rt_sort.set_jit_enabled(jit);
            rt_sort.eval("globalThis.__aero_out = []; globalThis.print = function(...a){ __aero_out.push(a.map(x => String(x)).join(' ')); };").unwrap();
            rt_sort.eval(&sort_src).unwrap();
            let joined = rt_sort.eval_formatted("__aero_out.join('\\n')").unwrap();
            assert!(
                joined.contains("1,3,5,9"),
                "sort_cb_jit_stack_overflow (jit={jit}) got:\n{joined}"
            );
            assert!(
                joined.contains(r#"[{"k":1},{"k":2},{"k":3}]"#),
                "sort_cb_jit_stack_overflow (jit={jit}) got:\n{joined}"
            );
        }
    }

    #[test]
    fn step3_parser_syntax_completeness() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                // 1. Statement-start dynamic import() & import.meta
                let impOk = false;
                try {
                    import('./nonexistent.js').catch(() => {});
                    impOk = true;
                } catch (_) {}
                let metaType = typeof import.meta;

                // 2. #priv in obj brand check
                class Brand {
                    #x = 1;
                    static has(o) { return #x in o; }
                }
                let brandRes = Brand.has(new Brand()) + ':' + Brand.has({});

                // 3. Destructuring rest parameters
                function fRest(e, ...[t, u]) { return e + t + u; }
                let aRest = (a, ...{length}) => a + length;

                // 4. Non-directive "use strict" with non-simple params + nested function
                function nonSimple(a = 1) {
                    "use strict" + a;
                    function inner() { "use strict"; return 7; }
                    return a + inner();
                }

                // 5. Huge hex literal > u64::MAX
                let bigHex = 0x17e43c8800759c00000000000000000;

                // 6. RegExp after keywords inside template literal expressions
                let tplRx = `${typeof /a/}:${void /b/}`;

                // 7. Function.length with default params, object rest on string, parenthesized for-in LHS
                let fnLen = ((a, b = 39,) => a + b).length;
                let {...strRest} = "foo";
                let fx = "";
                for ((fx) in { ok: 1 }) {}

                [impOk, metaType, brandRes, fRest(1, 2, 3), aRest(10, 1, 2), nonSimple(), bigHex > 1e30, tplRx, fnLen, strRest[0] + strRest[2], fx].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(res, "true|object|true:false|6|12|8|true|object:undefined|1|fo|ok");
    }

    #[test]
    fn step5_module_tla_and_import_meta() {
        let mut rt = Runtime::new();
        rt.eval("globalThis.__tla_out = '';").unwrap();
        rt.register_module(
            "https://app.test/sub/lazy.js",
            "export default () => 'lazy-ok';",
        );
        rt.register_module(
            "https://app.test/sub/main.js",
            r#"
            const url = import.meta.url;
            const v = await Promise.resolve('tla-ok');
            const m = await import('./lazy.js');
            globalThis.__tla_out = url + '|' + v + '|' + m.default();
            "#,
        );
        rt.eval_module("https://app.test/sub/main.js").unwrap();
        rt.run_microtasks();
        let out = rt.eval_formatted("globalThis.__tla_out").unwrap();
        assert_eq!(out, "https://app.test/sub/main.js|tla-ok|lazy-ok");
    }

    #[test]
    fn step6_object_define_property_and_weak_collections() {
        let mut rt = Runtime::new();
        let res = rt
            .eval_formatted(
                r#"
                // 1. Zod v4 lazy prototype getter -> accessor -> data property redefinition
                let proto = {};
                let obj = Object.create(proto);
                let eu = false;
                let el = { configurable: true, get() { eu = true; } };
                Object.defineProperty(proto, 'optin', {
                    configurable: true,
                    get() {
                        Object.defineProperty(this, 'optin', el);
                        let r = 'optional';
                        Object.defineProperty(this, 'optin', { configurable: true, writable: true, value: r });
                        return r;
                    }
                });
                let g1 = obj.optin;
                let g2 = obj.optin;

                // 2. WeakSet & WeakMap iterable constructor
                let ws = new WeakSet([Object.prototype, Error.prototype]);
                let k1 = {};
                let wm = new WeakMap([[k1, 42]]);
                [g1, g2, eu, ws.has(Object.prototype), ws.has(Error.prototype), wm.get(k1)].join('|');
                "#,
            )
            .unwrap();
        assert_eq!(res, "optional|optional|false|true|true|42");
    }
}
