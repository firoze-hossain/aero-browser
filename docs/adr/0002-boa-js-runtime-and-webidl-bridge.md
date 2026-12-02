# ADR 0002: JavaScript Runtime (`boa_engine`) & WebIDL Layer

## Status
Accepted

## Context
Modern web applications (including YouTube's `base.js`, GitHub, and SPAs) require ES2024 semantics (`Promise`, `async/await`, `Proxy`, `WeakMap`, `Reflect.construct`, modules) that cannot be reliably served by a minimal tree-walker interpreter alone.

## Decision
Use `boa_engine` under `aero_engine::js::web_runtime` for full `std` desktop execution, paired with `JsTabSession` (persistent event loop across ticks) and `DomArena` (`web_dom.rs`), while preserving the `no_std + alloc` `vm.rs` fallback for embedded/NovaOS builds until consolidated.
