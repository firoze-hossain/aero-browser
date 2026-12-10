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
Last measured: `2026-12-10 01:02 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2560/2944 (87.0%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 141 | 150 | 0 | 94.0% |
| `language/function-code` | 136 | 150 | 0 | 90.7% |
| `language/expressions` | 127 | 149 | 1 | 85.2% |
| `language/statements` | 119 | 146 | 4 | 81.5% |
| `built-ins/Object` | 130 | 150 | 0 | 86.7% |
| `built-ins/Function` | 121 | 150 | 0 | 80.7% |
| `built-ins/Array` | 121 | 144 | 6 | 84.0% |
| `built-ins/String` | 125 | 149 | 1 | 83.9% |
| `built-ins/Number` | 136 | 150 | 0 | 90.7% |
| `built-ins/Math` | 146 | 149 | 1 | 98.0% |
| `built-ins/Symbol` | 83 | 92 | 6 | 90.2% |
| `built-ins/Map` | 133 | 150 | 0 | 88.7% |
| `built-ins/Set` | 80 | 82 | 68 | 97.6% |
| `built-ins/Reflect` | 142 | 150 | 0 | 94.7% |
| `built-ins/Proxy` | 119 | 150 | 0 | 79.3% |
| `built-ins/JSON` | 113 | 130 | 20 | 86.9% |
| `built-ins/RegExp` | 116 | 139 | 11 | 83.5% |
| `built-ins/Date` | 132 | 147 | 3 | 89.8% |
| `built-ins/TypedArray` | 112 | 127 | 23 | 88.2% |
| `built-ins/BigInt` | 64 | 77 | 0 | 83.1% |
| `built-ins/Promise` | 122 | 150 | 0 | 81.3% |
| `intl402` | 42 | 63 | 87 | 66.7% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32: 2178309 (total=1350.61 ms, parse_ms=0.079, compile_ms=0.031, exec_ms=1350.50, cache_hit=false)`
<!-- TEST262_END -->
