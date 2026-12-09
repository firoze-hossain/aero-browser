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
Last measured: `2026-12-09 14:25 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2491/2944 (84.6%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 141 | 150 | 0 | 94.0% |
| `language/function-code` | 136 | 150 | 0 | 90.7% |
| `language/expressions` | 127 | 149 | 1 | 85.2% |
| `language/statements` | 119 | 146 | 4 | 81.5% |
| `built-ins/Object` | 130 | 150 | 0 | 86.7% |
| `built-ins/Function` | 119 | 150 | 0 | 79.3% |
| `built-ins/Array` | 110 | 144 | 6 | 76.4% |
| `built-ins/String` | 124 | 149 | 1 | 83.2% |
| `built-ins/Number` | 136 | 150 | 0 | 90.7% |
| `built-ins/Math` | 135 | 149 | 1 | 90.6% |
| `built-ins/Symbol` | 78 | 92 | 6 | 84.8% |
| `built-ins/Map` | 129 | 150 | 0 | 86.0% |
| `built-ins/Set` | 70 | 82 | 68 | 85.4% |
| `built-ins/Reflect` | 132 | 150 | 0 | 88.0% |
| `built-ins/Proxy` | 118 | 150 | 0 | 78.7% |
| `built-ins/JSON` | 107 | 130 | 20 | 82.3% |
| `built-ins/RegExp` | 116 | 139 | 11 | 83.5% |
| `built-ins/Date` | 127 | 147 | 3 | 86.4% |
| `built-ins/TypedArray` | 112 | 127 | 23 | 88.2% |
| `built-ins/BigInt` | 62 | 77 | 0 | 80.5% |
| `built-ins/Promise` | 121 | 150 | 0 | 80.7% |
| `intl402` | 42 | 63 | 87 | 66.7% |

Interpreter microbenchmark (`./engines/aero-js/target/release/aero-js-cli --bench`, Linux `x86_64`, 4 cores, `--release`, JIT disabled by default):
- `bench_fib32: 2178309 (total=729.36 ms, parse_ms=0.057, compile_ms=0.022, exec_ms=729.28, cache_hit=false)` (inline `Date.now()` `fib(32)`: `533.90 ms`)
- `bench_rope_1m: 1000000 (233.05 ms)`
- `bench_gc_20k_objs: 199990000 (total_ms=18.54, gc_pauses=9, p50_us=211, p95_us=348, max_us=348)`

Real-world JS library differential corpus (`engines/aero-js/tests/real_world/run_real_world_libs.sh`, vs Node.js): **11/11 PASS** (`moment`, `d3`, `marked`, `react`, `vue`, `corejs`, `dayjs`, `rxjs`, `lodash`, `immutable`, `acorn`).
<!-- TEST262_END -->
