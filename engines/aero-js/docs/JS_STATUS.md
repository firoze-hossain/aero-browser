# AeroJS Status

> [!NOTE]
> `AeroJsBridge` (`crates/aero-js-bridge` + `engines/aero-js`) is now the default and only JS engine in `aero-browser`. `boa_engine` and `boa_gc` have been removed from `crates/aero-engine` and the root workspace (kept only as an optional, non-default `diff` feature in `engines/aero-js/aero-js-cli`).

## Feature Matrix (Honest Status)

| Subsystem | Status | Notes |
|---|---|---|
| Core VM (`Value`, `GcHeap`, `JsString` ropes, Shapes + ICs, Register VM) | **Wired (M1–M2)** | 8-byte NaN-boxed `Value`, generational/incremental GC, UTF-16/Latin-1/rope strings, Monomorphic/Polymorphic/Megamorphic ICs (get + set) |
| Language (`let`/`const`, TDZ, `?.`/`??`, labels, `arguments`, literals, classes) | **Partial** | Missing/broken areas tracked under T3 (`language/` test262 measured below) |
| Built-ins (`Object`, `Function`, `Array`, `String`, `Number`, `Math`, `Map`/`Set`, `TypedArray`, `BigInt`, `Intl`) | **Partial** | Many prototype/static methods missing or incomplete; tracked under T4 |
| `eval` / `new Function` | **Wired** | Direct/indirect `eval`, non-string passthrough, validated `new Function` parameter/body separation, `SyntaxError` propagation |
| `Error.stack` & source excerpts | **Wired** | V8-format stack frames with function names, line:col, and source line + `^` caret excerpts |
| `Bytecode cache & lazy compilation` | **Wired (`AEROC002` / `AEROSNAP2`)** | Full binary `CodeBlock` codec (`AEROBC01`), zero-parse warm disk cache (`eval_cached_disk`), `save_snapshot`/`from_snapshot`, and O(N) `preparse_summary` tested on 10 MB+ bundles |
| Multi-Tier JIT (`jit/mod.rs`) | **Wired (Default On, Linux x86_64 & ARM64)** | Tier 1 Baseline (`hot_count >= 8`) + Tier 2 Optimizing IR (`hot_count >= 64`: constant folding, strength reduction, copy propagation, DCE), 0..=4 i32 args, up to 64 regs, div-by-zero deopt fallback to interpreter |
| Browser Bridge (`crates/aero-js-bridge`) | **Partial** | Layout-driven `IntersectionObserver` + `ResizeObserver`, `MutationObserver` queue, `getBoundingClientRect`, `Blob`, `FormData`, `ReadableStream`, `MessageChannel`, `fetch` request body/headers (T10) |

## Real TC39 test262 Baseline

<!-- TEST262_START -->
Last measured: `2026-12-16 06:12 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2839/2943 (96.5%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 148 | 150 | 0 | 98.7% |
| `language/function-code` | 148 | 150 | 0 | 98.7% |
| `language/expressions` | 134 | 148 | 2 | 90.5% |
| `language/statements` | 140 | 147 | 3 | 95.2% |
| `built-ins/Object` | 141 | 150 | 0 | 94.0% |
| `built-ins/Function` | 144 | 150 | 0 | 96.0% |
| `built-ins/Array` | 139 | 144 | 6 | 96.5% |
| `built-ins/String` | 142 | 149 | 1 | 95.3% |
| `built-ins/Number` | 147 | 150 | 0 | 98.0% |
| `built-ins/Math` | 147 | 149 | 1 | 98.7% |
| `built-ins/Symbol` | 88 | 92 | 6 | 95.7% |
| `built-ins/Map` | 148 | 150 | 0 | 98.7% |
| `built-ins/Set` | 82 | 82 | 68 | 100.0% |
| `built-ins/Reflect` | 146 | 150 | 0 | 97.3% |
| `built-ins/Proxy` | 141 | 150 | 0 | 94.0% |
| `built-ins/JSON` | 125 | 130 | 20 | 96.2% |
| `built-ins/RegExp` | 131 | 139 | 11 | 94.2% |
| `built-ins/Date` | 146 | 147 | 3 | 99.3% |
| `built-ins/TypedArray` | 125 | 127 | 23 | 98.4% |
| `built-ins/BigInt` | 74 | 77 | 0 | 96.1% |
| `built-ins/Promise` | 143 | 150 | 0 | 95.3% |
| `intl402` | 60 | 62 | 88 | 96.8% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32 (JIT off): 2178309 (total=494.23 ms, parse_ms=0.066, compile_ms=0.017, exec_ms=494.15, cache_hit=false)`
<!-- TEST262_END -->
