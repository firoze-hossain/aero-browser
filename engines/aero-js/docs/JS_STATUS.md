# AeroJS Status

> [!NOTE]
> `boa_engine` remains the default JS engine in `aero-engine` until AeroJS passes the test262 >= 95% gate and real-site differential checks. `AERO_JS_ENGINE=aerojs` opts into `crates/aero-js-bridge` for testing.

## Feature Matrix (Honest Status)

| Subsystem | Status | Notes |
|---|---|---|
| Core VM (`Value`, `GcHeap`, `JsString` ropes, Shapes + ICs, Register VM) | **Wired (M1–M2)** | 8-byte NaN-boxed `Value`, mark-sweep GC, UTF-16/Latin-1/rope strings, monomorphic ICs |
| Language (`let`/`const`, TDZ, `?.`/`??`, labels, `arguments`, literals, classes) | **Partial** | Missing/broken areas tracked under T3 (`language/` test262 measured below) |
| Built-ins (`Object`, `Function`, `Array`, `String`, `Number`, `Math`, `Map`/`Set`, `TypedArray`, `BigInt`, `Intl`) | **Partial** | Many prototype/static methods missing or incomplete; tracked under T4 |
| `eval` / `new Function` | **Missing / Partial** | Dynamic compilation not yet wired to `eval` / `Function` constructor |
| `Error.stack` & source excerpts | **Missing** | Tracked under T5 |
| Bytecode cache & lazy compilation | **Partial / Stub** | Source-hash header only; no lazy preparser or warm-load bytecode persistence yet (T7) |
| Experimental x86_64 JIT (`jit/mod.rs`) | **Benchmark-only special case (Gated)** | Compiles only 1-arg integer functions (`<=15` regs, Linux x86_64) behind `experimental-jit`; disabled by default (T11) |
| Browser Bridge (`crates/aero-js-bridge`) | **Partial** | Observers, `getBoundingClientRect`, `Blob`, `FormData`, `ReadableStream`, `MessageChannel`, `fetch` request body/headers tracked under T10 |

## Real TC39 test262 Baseline

<!-- TEST262_START -->
Last measured: `2026-12-08 01:25 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 1231/2944 (41.8%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 74 | 150 | 0 | 49.3% |
| `language/function-code` | 99 | 150 | 0 | 66.0% |
| `language/expressions` | 63 | 149 | 1 | 42.3% |
| `language/statements` | 33 | 146 | 4 | 22.6% |
| `built-ins/Object` | 113 | 150 | 0 | 75.3% |
| `built-ins/Function` | 64 | 150 | 0 | 42.7% |
| `built-ins/Array` | 83 | 144 | 6 | 57.6% |
| `built-ins/String` | 53 | 149 | 1 | 35.6% |
| `built-ins/Number` | 73 | 150 | 0 | 48.7% |
| `built-ins/Math` | 67 | 149 | 1 | 45.0% |
| `built-ins/Symbol` | 31 | 92 | 6 | 33.7% |
| `built-ins/Map` | 72 | 150 | 0 | 48.0% |
| `built-ins/Set` | 49 | 82 | 68 | 59.8% |
| `built-ins/Reflect` | 60 | 150 | 0 | 40.0% |
| `built-ins/Proxy` | 35 | 150 | 0 | 23.3% |
| `built-ins/JSON` | 74 | 130 | 20 | 56.9% |
| `built-ins/RegExp` | 31 | 139 | 11 | 22.3% |
| `built-ins/Date` | 44 | 147 | 3 | 29.9% |
| `built-ins/TypedArray` | 24 | 127 | 23 | 18.9% |
| `built-ins/BigInt` | 29 | 77 | 0 | 37.7% |
| `built-ins/Promise` | 52 | 150 | 0 | 34.7% |
| `intl402` | 8 | 63 | 87 | 12.7% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=1986.89 ms, parse_ms=0.232, compile_ms=0.276, exec_ms=1986.38, cache_hit=false)`
<!-- TEST262_END -->
