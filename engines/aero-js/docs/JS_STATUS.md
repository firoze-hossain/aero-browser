# AeroJS Status

Last updated: `2026-12-07 06:56 UTC`

## Test Results (`cargo test --workspace`)

- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.50s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
- `test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`

## Release Microbenchmarks (`aero-js-cli --bench`)

- `bench_fib32: 2178309 (699.01 ms)`
- `bench_rope_1m: 1000000 (170.49 ms)`

## Missing / Unimplemented (Throw `TypeError: not implemented`)

- `Promise`, `async`/`await`, microtask `JobQueue` wiring (M4)
- ES Modules (`import`/`export`) linking (M4)
- `RegExp` bytecode VM (M5)
- `Proxy`, `Reflect`, `Map`, `Set`, `WeakMap`, `WeakSet`, `Symbol`, `BigInt`, `Date`, `Intl`, `JSON.parse` (M5)
- Bytecode disk cache & startup snapshot (M6)
- Baseline JIT (M7)
