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
| Multi-Tier JIT (`jit/mod.rs`, `jit/value_jit.rs`) | **Wired (Default OFF; `--jit` / `AERO_JIT=1` opt-in)** | Tier 1 Baseline (`hot_count >= 8`) + Tier 2 Optimizing IR (`hot_count >= 64`) + NaN-boxed `ValueJit` (`x86_64` & `aarch64`) with OSR & W^X. Passes **17/17** `realworld_corpus` libraries (including Babel & `mathjs`) both JIT ON and JIT OFF; kept default OFF until 24 h differential fuzzing completes |
| Browser Bridge (`crates/aero-js-bridge`) | **Partial** | Layout-driven `IntersectionObserver` + `ResizeObserver`, `MutationObserver` queue, `getBoundingClientRect`, `Blob`, `FormData`, `ReadableStream`, `MessageChannel`, `fetch` request body/headers (T10) |

## Real TC39 test262 Baseline

<!-- TEST262_START -->
Last measured: `2026-12-17 13:23 UTC` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)

**Overall (sampled): 2858/2943 (97.1%)**

| Directory | Passed | Ran | Skipped | Pass % |
|---|---:|---:|---:|---:|
| `language/literals` | 148 | 150 | 0 | 98.7% |
| `language/function-code` | 148 | 150 | 0 | 98.7% |
| `language/expressions` | 144 | 148 | 2 | 97.3% |
| `language/statements` | 143 | 147 | 3 | 97.3% |
| `built-ins/Object` | 141 | 150 | 0 | 94.0% |
| `built-ins/Function` | 144 | 150 | 0 | 96.0% |
| `built-ins/Array` | 142 | 144 | 6 | 98.6% |
| `built-ins/String` | 142 | 149 | 1 | 95.3% |
| `built-ins/Number` | 147 | 150 | 0 | 98.0% |
| `built-ins/Math` | 147 | 149 | 1 | 98.7% |
| `built-ins/Symbol` | 90 | 92 | 6 | 97.8% |
| `built-ins/Map` | 148 | 150 | 0 | 98.7% |
| `built-ins/Set` | 82 | 82 | 68 | 100.0% |
| `built-ins/Reflect` | 146 | 150 | 0 | 97.3% |
| `built-ins/Proxy` | 142 | 150 | 0 | 94.7% |
| `built-ins/JSON` | 125 | 130 | 20 | 96.2% |
| `built-ins/RegExp` | 131 | 139 | 11 | 94.2% |
| `built-ins/Date` | 146 | 147 | 3 | 99.3% |
| `built-ins/TypedArray` | 125 | 127 | 23 | 98.4% |
| `built-ins/BigInt` | 74 | 77 | 0 | 96.1% |
| `built-ins/Promise` | 143 | 150 | 0 | 95.3% |
| `intl402` | 60 | 62 | 88 | 96.8% |

Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `bench_fib32 (JIT off): 2178309 (total=547.61 ms, parse_ms=0.079, compile_ms=0.017, exec_ms=547.51, cache_hit=false)`
<!-- TEST262_END -->

### Unskipped Test262 & Reproducible Benchmarks
- **Unskipped Test262** (`python3 tools/test262_aero.py --sample 150 --seed 42 --no-skip-features`): **2938/3175 (92.5%)** (`intl402` 60/150 = 40.0%, skipped-feature breakdown when enabled: `Temporal=91, set-methods=68, resizable-arraybuffer=27, json-parse-with-source=20, regexp-v-flag=12, explicit-resource-management=9, source-phase-imports=2, SharedArrayBuffer=2, Float16Array=1`).
- **Benchmark Suite** (`bash engines/aero-js/tools/bench_suite.sh`):
  - `bench_fib32 (JIT off)`: `497.27 ms` (`bench_rope_1m`: `173.63 ms`, `bench_gc_20k_objs`: `13.10 ms`, 9 pauses, p50 `310 µs`, max `399 µs`)
  - 200 MB heap allocation (`400k` objects / `50k` retained): `821.58 ms`
  - 10k-function (`683 KB`) bundle: `cold=959.6 ms`, `warm=957.8 ms`
