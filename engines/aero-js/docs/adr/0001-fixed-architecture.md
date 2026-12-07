# ADR 0001: Fixed Architectural Decisions

- **Status**: Accepted
- **Decisions**:
  1. 8-byte NaN-boxed `Value` representation.
  2. Own tracing GC in `heap/` (no `Rc<RefCell>` in core runtime).
  3. Register-based bytecode VM with explicit VM call-frame stack (no native Rust recursion per JS call).
  4. Latin-1 / UTF-16 strings with ropes and an interned atom table.
  5. Hidden-class `Shape`s + inline caches + feedback vectors.
  6. Compile-time slot/upvalue resolution and lazy function compilation.
  7. Bytecode cache, startup snapshot, and interrupt flag for time-slicing.
