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
| `Bytecode cache & lazy compilation` | **Partial / Stub** | In-memory URL+hash `code_cache` wired (`eval_cached`); no lazy preparser or disk persistence yet (T7) |
| Experimental x86_64 JIT (`jit/mod.rs`) | **Benchmark-only special case (Gated)** | Compiles only 1-arg integer functions (`<=15` regs, Linux x86_64) behind `experimental-jit`; disabled by default (T11) |
| Browser Bridge (`crates/aero-js-bridge`) | **Partial** | Layout-driven `IntersectionObserver` + `ResizeObserver`, `MutationObserver` queue, `getBoundingClientRect`, `Blob`, `FormData`, `ReadableStream`, `MessageChannel`, `fetch` request body/headers (T10) |

## Real TC39 test262 Baseline

<!-- TEST262_START -->
Last measured: `2026-12-09 00:57 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2411/2944 (81.9%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 141 | 150 | 0 | 94.0% |
| `language/function-code` | 135 | 150 | 0 | 90.0% |
| `language/expressions` | 124 | 149 | 1 | 83.2% |
| `language/statements` | 113 | 146 | 4 | 77.4% |
| `built-ins/Object` | 128 | 150 | 0 | 85.3% |
| `built-ins/Function` | 112 | 150 | 0 | 74.7% |
| `built-ins/Array` | 102 | 144 | 6 | 70.8% |
| `built-ins/String` | 121 | 149 | 1 | 81.2% |
| `built-ins/Number` | 136 | 150 | 0 | 90.7% |
| `built-ins/Math` | 135 | 149 | 1 | 90.6% |
| `built-ins/Symbol` | 77 | 92 | 6 | 83.7% |
| `built-ins/Map` | 128 | 150 | 0 | 85.3% |
| `built-ins/Set` | 69 | 82 | 68 | 84.1% |
| `built-ins/Reflect` | 132 | 150 | 0 | 88.0% |
| `built-ins/Proxy` | 111 | 150 | 0 | 74.0% |
| `built-ins/JSON` | 103 | 130 | 20 | 79.2% |
| `built-ins/RegExp` | 113 | 139 | 11 | 81.3% |
| `built-ins/Date` | 121 | 147 | 3 | 82.3% |
| `built-ins/TypedArray` | 101 | 127 | 23 | 79.5% |
| `built-ins/BigInt` | 62 | 77 | 0 | 80.5% |
| `built-ins/Promise` | 116 | 150 | 0 | 77.3% |
| `intl402` | 31 | 63 | 87 | 49.2% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=2015.04 ms, parse_ms=0.079, compile_ms=0.026, exec_ms=2014.93, cache_hit=false)`
<!-- TEST262_END -->
