//! Integration & Conformance Tests for AeroJS (M0-M2).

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
        // In debug mode allow generous headroom; release benchmark targets < 50ms
        assert!(elapsed_ms < 5000, "rope 1M took {elapsed_ms} ms");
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
    fn unimplemented_builtin_throws_type_error() {
        let mut rt = Runtime::new();
        let err = rt.eval_formatted("Promise()").unwrap_err();
        assert!(err.contains("TypeError: not implemented"), "got: {err}");
    }

    #[test]
    fn fib_30_runs_cleanly() {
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
}
