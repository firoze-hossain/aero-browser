#!/usr/bin/env bash
# Real-world library conformance: run popular npm libraries on aero-js and compare output with Node.
# Usage: ./run_real_world_libs.sh /path/to/aero-js-cli     (needs node + npm + network once)
set -u
BIN=${1:?path to aero-js-cli}; HERE=$(cd "$(dirname "$0")" && pwd); W=$HERE/.work; mkdir -p "$W" && cd "$W"
[ -d node_modules/lodash ] || { npm init -y >/dev/null 2>&1; npm i --silent --no-audit --no-fund lodash@4 moment@2 react@18 marked@4 dayjs@1 immutable@4 rxjs@7 vue@3 d3-array@3 core-js-bundle@3 acorn@8; }
N=node_modules
declare -A SRC=( [lodash]=$N/lodash/lodash.js [moment]=$N/moment/min/moment.min.js [dayjs]=$N/dayjs/dayjs.min.js [marked]=$N/marked/marked.min.js [immutable]=$N/immutable/dist/immutable.min.js [rxjs]=$N/rxjs/dist/bundles/rxjs.umd.min.js [react]=$N/react/umd/react.production.min.js [d3]=$N/d3-array/dist/d3-array.min.js [acorn]=$N/acorn/dist/acorn.js [vue]=$N/vue/dist/vue.global.prod.js [corejs]=$N/core-js-bundle/index.js )
pass=0; total=0
for c in "${!SRC[@]}"; do
  { echo "var self=globalThis,window=globalThis,global=globalThis;"; cat "${SRC[$c]}"; echo; cat "$HERE/$c.test.js"; } > "$c.js"
  exp=$(node -e "var vm=require('vm');var s=require('fs').readFileSync('$c.js','utf8').replace(/console\.log/g,'__out');vm.runInContext(s,vm.createContext({__out:(...a)=>console.log(a.join(' ')),console,queueMicrotask,setTimeout}))" 2>&1 | head -c 400)
  got=$(timeout 60 "$BIN" "$c.js" 2>&1 | head -c 400); total=$((total+1))
  if [ "$exp" = "$got" ]; then pass=$((pass+1)); echo "PASS $c"; else echo "FAIL $c"; echo "  node: $exp"; echo "  aero: $got"; fi
done
echo "REAL-WORLD LIBS: $pass/$total"
