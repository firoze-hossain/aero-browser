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
Last measured: `2026-12-08 13:59 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2328/2944 (79.1%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 139 | 150 | 0 | 92.7% |
| `language/function-code` | 135 | 150 | 0 | 90.0% |
| `language/expressions` | 120 | 149 | 1 | 80.5% |
| `language/statements` | 91 | 146 | 4 | 62.3% |
| `built-ins/Object` | 122 | 150 | 0 | 81.3% |
| `built-ins/Function` | 110 | 150 | 0 | 73.3% |
| `built-ins/Array` | 100 | 144 | 6 | 69.4% |
| `built-ins/String` | 117 | 149 | 1 | 78.5% |
| `built-ins/Number` | 130 | 150 | 0 | 86.7% |
| `built-ins/Math` | 135 | 149 | 1 | 90.6% |
| `built-ins/Symbol` | 77 | 92 | 6 | 83.7% |
| `built-ins/Map` | 125 | 150 | 0 | 83.3% |
| `built-ins/Set` | 68 | 82 | 68 | 82.9% |
| `built-ins/Reflect` | 133 | 150 | 0 | 88.7% |
| `built-ins/Proxy` | 113 | 150 | 0 | 75.3% |
| `built-ins/JSON` | 99 | 130 | 20 | 76.2% |
| `built-ins/RegExp` | 110 | 139 | 11 | 79.1% |
| `built-ins/Date` | 121 | 147 | 3 | 82.3% |
| `built-ins/TypedArray` | 93 | 127 | 23 | 73.2% |
| `built-ins/BigInt` | 62 | 77 | 0 | 80.5% |
| `built-ins/Promise` | 112 | 150 | 0 | 74.7% |
| `intl402` | 16 | 63 | 87 | 25.4% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=874.73 ms, parse_ms=0.098, compile_ms=0.035, exec_ms=874.60, cache_hit=false)`
<!-- TEST262_END -->
