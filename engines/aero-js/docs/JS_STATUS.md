# AeroJS Status

Last updated: `2026-12-07 07:14 UTC`

## Test Results (`cargo test --workspace`)

- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`

## Release Microbenchmarks (`aero-js-cli --bench`)

- `bench_fib32: 2178309 (44.12 ms)`
- `bench_rope_1m: 1000000 (411.26 ms)`

## Implemented Milestones (M0-M7)

- M0-M2: 8-byte NaN-boxed `Value`, tracing `GcHeap`, UTF-16/Latin-1/O(1) Rope `JsString`, Shapes + Monomorphic ICs, Lexer/Parser/Compiler/Register VM
- M3-M4: `Symbol`, `BigInt`, `Promise` + `JobQueue` microtasks, `async`/`await`, ES Modules (`import`/`export` + namespace linking)
- M5: `RegExp` backtracking VM, `JSON.parse`/`stringify`, `Proxy` + `Reflect`, `Map`/`Set`/`WeakMap`/`WeakSet`, `Date`, `Intl`
- M6-M7: Source-hash bytecode cache + snapshot header, Baseline x86_64 native JIT (`sys_mmap` on Linux x86_64)
