# AeroJS

Independent, V8/SpiderMonkey-class ECMAScript 2025 engine written in Rust (`no_std + alloc` core).

## Architecture
- **Values**: 8-byte NaN-boxed `Value` (`aero-js/src/value.rs`)
- **GC**: Tracing garbage collector (`aero-js/src/heap/`) — no `Rc<RefCell>` in core
- **Strings**: Flat Latin-1 / UTF-16, ropes, and interned atom table (`aero-js/src/string/`)
- **Objects**: Shapes (hidden classes), inline caches, property attributes, accessors (`aero-js/src/object/`)
- **VM**: Register bytecode, compile-time slot resolution, lazy function compilation, own VM stack, interrupt flag

## Commands
```bash
cd engines/aero-js
cargo test --workspace
cargo check -p aero-js --no-default-features
./tools/run_test262.sh
./tools/bench.sh
```
