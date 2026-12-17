#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
CLI="${1:-$ROOT/engines/aero-js/target/release/aero-js-cli}"

if [ ! -x "$CLI" ]; then
  echo "Building aero-js-cli release..."
  cargo build --release --manifest-path "$ROOT/engines/aero-js/Cargo.toml" --bin aero-js-cli
fi

echo "=== 1. Built-in Microbenchmarks ==="
"$CLI" --bench

echo ""
echo "=== 2. 200 MB Heap GC Pause Benchmark ==="
GC_JS="$(mktemp /tmp/aero_gc200_XXXXXX.js)"
cat << 'EOF' > "$GC_JS"
// Allocate ~200 MB of transient + retained objects to measure GC pauses
let retained = [];
let t0 = Date.now();
for (let i = 0; i < 400000; i++) {
  let o = { a: i, b: i + 1, s: "item_" + i, arr: [i, i + 1, i + 2, i + 3] };
  if ((i & 7) === 0) retained.push(o);
}
let dt = Date.now() - t0;
console.log("gc_200mb_retained=" + retained.length + " elapsed_ms=" + dt);
EOF
"$CLI" "$GC_JS"
rm -f "$GC_JS"

echo ""
echo "=== 3. Bundle Cold vs Warm Timing (10k functions, ~700 KB) ==="
BUNDLE_JS="$(mktemp /tmp/aero_bundle_XXXXXX.js)"
python3 - "$BUNDLE_JS" << 'PY'
import sys
out = sys.argv[1]
chunk = "function fn_CHUNK(a,b){var s=a+b;for(var i=0;i<5;i++){s+=i;}return s;}\n"
with open(out, "w") as f:
    for i in range(10000):
        f.write(chunk.replace("CHUNK", str(i)))
    f.write("console.log('bundle_ok=' + fn_0(1, 2));\n")
PY
ls -lh "$BUNDLE_JS"
python3 - "$CLI" "$BUNDLE_JS" << 'PY'
import subprocess, sys, time
cli, js = sys.argv[1], sys.argv[2]
for label in ("cold", "warm"):
    t0 = time.perf_counter()
    p = subprocess.run([cli, js], capture_output=True, text=True)
    ms = (time.perf_counter() - t0) * 1000.0
    print(f"bundle_700kb_{label}_ms={ms:.1f} rc={p.returncode} out={p.stdout.strip()}")
PY
rm -f "$BUNDLE_JS"
