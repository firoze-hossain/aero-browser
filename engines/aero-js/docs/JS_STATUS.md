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
Last measured: `2026-12-07 15:26 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 994/2944 (33.8%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 73 | 150 | 0 | 48.7% |
| `language/function-code` | 99 | 150 | 0 | 66.0% |
| `language/expressions` | 64 | 149 | 1 | 43.0% |
| `language/statements` | 28 | 146 | 4 | 19.2% |
| `built-ins/Object` | 111 | 150 | 0 | 74.0% |
| `built-ins/Function` | 43 | 150 | 0 | 28.7% |
| `built-ins/Array` | 82 | 144 | 6 | 56.9% |
| `built-ins/String` | 46 | 149 | 1 | 30.9% |
| `built-ins/Number` | 63 | 150 | 0 | 42.0% |
| `built-ins/Math` | 45 | 149 | 1 | 30.2% |
| `built-ins/Symbol` | 7 | 92 | 6 | 7.6% |
| `built-ins/Map` | 35 | 150 | 0 | 23.3% |
| `built-ins/Set` | 31 | 82 | 68 | 37.8% |
| `built-ins/Reflect` | 33 | 150 | 0 | 22.0% |
| `built-ins/Proxy` | 33 | 150 | 0 | 22.0% |
| `built-ins/JSON` | 74 | 130 | 20 | 56.9% |
| `built-ins/RegExp` | 28 | 139 | 11 | 20.1% |
| `built-ins/Date` | 12 | 147 | 3 | 8.2% |
| `built-ins/TypedArray` | 12 | 127 | 23 | 9.4% |
| `built-ins/BigInt` | 22 | 77 | 0 | 28.6% |
| `built-ins/Promise` | 50 | 150 | 0 | 33.3% |
| `intl402` | 3 | 63 | 87 | 4.8% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=766.42 ms, parse_ms=0.216, compile_ms=0.025, exec_ms=766.18, cache_hit=false)`
<!-- TEST262_END -->
