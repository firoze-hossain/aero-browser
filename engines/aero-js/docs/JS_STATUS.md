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
Last measured: `2026-12-15 01:55 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2648/2943 (90.0%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 148 | 150 | 0 | 98.7% |
| `language/function-code` | 139 | 150 | 0 | 92.7% |
| `language/expressions` | 117 | 148 | 2 | 79.1% |
| `language/statements` | 123 | 147 | 3 | 83.7% |
| `built-ins/Object` | 130 | 150 | 0 | 86.7% |
| `built-ins/Function` | 142 | 150 | 0 | 94.7% |
| `built-ins/Array` | 120 | 144 | 6 | 83.3% |
| `built-ins/String` | 130 | 149 | 1 | 87.2% |
| `built-ins/Number` | 142 | 150 | 0 | 94.7% |
| `built-ins/Math` | 146 | 149 | 1 | 98.0% |
| `built-ins/Symbol` | 84 | 92 | 6 | 91.3% |
| `built-ins/Map` | 142 | 150 | 0 | 94.7% |
| `built-ins/Set` | 81 | 82 | 68 | 98.8% |
| `built-ins/Reflect` | 144 | 150 | 0 | 96.0% |
| `built-ins/Proxy` | 131 | 150 | 0 | 87.3% |
| `built-ins/JSON` | 115 | 130 | 20 | 88.5% |
| `built-ins/RegExp` | 123 | 139 | 11 | 88.5% |
| `built-ins/Date` | 137 | 147 | 3 | 93.2% |
| `built-ins/TypedArray` | 112 | 127 | 23 | 88.2% |
| `built-ins/BigInt` | 71 | 77 | 0 | 92.2% |
| `built-ins/Promise` | 132 | 150 | 0 | 88.0% |
| `intl402` | 39 | 62 | 88 | 62.9% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=1148.64 ms, parse_ms=0.107, compile_ms=0.056, exec_ms=1148.48, cache_hit=false)`
<!-- TEST262_END -->
