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
        let mut rt3 = Runtime::from_snapshot(&snap).unwrap();
        assert_eq!(rt3.eval_formatted("1 + 2").unwrap(), "3");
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
}
