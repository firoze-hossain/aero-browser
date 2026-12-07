# AeroJS Architecture

1. **Zero Browser Coupling**: `aero-js`, `aero-js-api`, and `aero-js-cli` never depend on any `aero-*` browser crate.
2. **8-Byte NaN-Boxed `Value`**: IEEE-754 quiet-NaN payload encoding for `f64`, `i32`, `bool`, `undefined`, `null`, `Symbol`, and 48-bit aligned `GcPtr` tags (`Object`, `String`, `BigInt`).
3. **Tracing GC (`heap/`)**: Explicit root/handle stack + mark-and-sweep collector (`Trace` trait), evolving to incremental/generational with write barriers.
4. **Shapes & Inline Caches (`object/`, `interp/`)**: Hidden-class `Shape` transition trees + per-site feedback vectors (`GetById`, `SetById`, `Call`).
5. **Register Bytecode (`bytecode/`, `compiler/`, `interp/`)**: Fixed-width / compact register instructions, compile-time local/upvalue slot resolution, lazy inner-function compilation, bytecode serialization, and interrupt checks in loop/call headers.
6. **Safety Boundary**: `#![deny(unsafe_code)]` at crate root with `#[allow(unsafe_code)]` restricted strictly to `value.rs`, `heap/`, and `jit/`. `#![forbid(unsafe_code)]` in `aero-js-api` and `aero-js-cli`.
