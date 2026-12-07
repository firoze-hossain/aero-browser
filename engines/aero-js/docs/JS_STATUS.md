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
Last measured: `2026-12-07 15:31 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 1092/2944 (37.1%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 73 | 150 | 0 | 48.7% |
| `language/function-code` | 99 | 150 | 0 | 66.0% |
| `language/expressions` | 64 | 149 | 1 | 43.0% |
| `language/statements` | 28 | 146 | 4 | 19.2% |
| `built-ins/Object` | 112 | 150 | 0 | 74.7% |
| `built-ins/Function` | 44 | 150 | 0 | 29.3% |
| `built-ins/Array` | 82 | 144 | 6 | 56.9% |
| `built-ins/String` | 46 | 149 | 1 | 30.9% |
| `built-ins/Number` | 63 | 150 | 0 | 42.0% |
| `built-ins/Math` | 45 | 149 | 1 | 30.2% |
| `built-ins/Symbol` | 8 | 92 | 6 | 8.7% |
| `built-ins/Map` | 64 | 150 | 0 | 42.7% |
| `built-ins/Set` | 49 | 82 | 68 | 59.8% |
| `built-ins/Reflect` | 59 | 150 | 0 | 39.3% |
| `built-ins/Proxy` | 32 | 150 | 0 | 21.3% |
| `built-ins/JSON` | 74 | 130 | 20 | 56.9% |
| `built-ins/RegExp` | 29 | 139 | 11 | 20.9% |
| `built-ins/Date` | 34 | 147 | 3 | 23.1% |
| `built-ins/TypedArray` | 14 | 127 | 23 | 11.0% |
| `built-ins/BigInt` | 22 | 77 | 0 | 28.6% |
| `built-ins/Promise` | 48 | 150 | 0 | 32.0% |
| `intl402` | 3 | 63 | 87 | 4.8% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=1018.49 ms, parse_ms=0.060, compile_ms=6.133, exec_ms=1012.30, cache_hit=false)`
<!-- TEST262_END -->
