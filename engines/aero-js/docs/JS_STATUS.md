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
Last measured: `2026-12-08 09:44 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2063/2943 (70.1%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 125 | 150 | 0 | 83.3% |
| `language/function-code` | 116 | 150 | 0 | 77.3% |
| `language/expressions` | 98 | 149 | 1 | 65.8% |
| `language/statements` | 65 | 146 | 4 | 44.5% |
| `built-ins/Object` | 120 | 150 | 0 | 80.0% |
| `built-ins/Function` | 102 | 150 | 0 | 68.0% |
| `built-ins/Array` | 95 | 143 | 7 | 66.4% |
| `built-ins/String` | 99 | 149 | 1 | 66.4% |
| `built-ins/Number` | 128 | 150 | 0 | 85.3% |
| `built-ins/Math` | 135 | 149 | 1 | 90.6% |
| `built-ins/Symbol` | 57 | 92 | 6 | 62.0% |
| `built-ins/Map` | 120 | 150 | 0 | 80.0% |
| `built-ins/Set` | 66 | 82 | 68 | 80.5% |
| `built-ins/Reflect` | 121 | 150 | 0 | 80.7% |
| `built-ins/Proxy` | 86 | 150 | 0 | 57.3% |
| `built-ins/JSON` | 90 | 130 | 20 | 69.2% |
| `built-ins/RegExp` | 105 | 139 | 11 | 75.5% |
| `built-ins/Date` | 107 | 147 | 3 | 72.8% |
| `built-ins/TypedArray` | 78 | 127 | 23 | 61.4% |
| `built-ins/BigInt` | 55 | 77 | 0 | 71.4% |
| `built-ins/Promise` | 88 | 150 | 0 | 58.7% |
| `intl402` | 7 | 63 | 87 | 11.1% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=186.00 ms, parse_ms=0.026, compile_ms=0.014, exec_ms=185.96, cache_hit=false)`
<!-- TEST262_END -->
