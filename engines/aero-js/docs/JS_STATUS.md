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
Last measured: `2026-12-07 11:11 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 191/692 (27.6%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/expressions` | 41 | 49 | 0 | 83.7% |
| `language/statements` | 58 | 69 | 0 | 84.1% |
| `built-ins/Object` | 15 | 150 | 0 | 10.0% |
| `built-ins/Array` | 38 | 144 | 6 | 26.4% |
| `built-ins/JSON` | 32 | 130 | 20 | 24.6% |
| `built-ins/Promise` | 7 | 150 | 0 | 4.7% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=3552.91 ms, parse_ms=0.060, compile_ms=0.013, exec_ms=3552.83, cache_hit=false)`
<!-- TEST262_END -->
