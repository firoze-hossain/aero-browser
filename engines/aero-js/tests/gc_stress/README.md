Run each file with `aero-js-cli <file>`; every test must print `bad=0` / `done fails=0`.
- async_return_after_gc.js : async fn returned a recycled object after GC (FIXED in this tree).
- stress_natives_a/b.js    : builtins holding unrooted Values across JS callbacks (FIXED via native_gc_guard + explicit roots).
- sort_cb_jit_stack_overflow.js : STILL FAILS with JIT on ("Maximum call stack size exceeded"); passes with --no-jit.
- tools/repro/await_fetch_returns_response.html : serve tools/repro with fetch_echo_server.py (port 8769); 3rd loop iteration returns the Response instead of the array (STILL FAILS).
