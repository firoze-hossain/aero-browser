#!/usr/bin/env bash
set -euo pipefail

CACHE_DIR="$(cd "$(dirname "$0")" && pwd)/.cache"
mkdir -p "$CACHE_DIR"

fetch_sparse() {
  local name="$1"
  local url="$2"
  shift 2
  local dest="$CACHE_DIR/$name"
  if [ -d "$dest/.git" ]; then
    echo "[$name] already present in $dest"
    return 0
  fi
  echo "[$name] cloning shallow sparse checkout into $dest..."
  git clone --depth 1 --filter=blob:none --sparse "$url" "$dest"
  git -C "$dest" sparse-checkout set "$@"
}

fetch_sparse "html5lib-tests" "https://github.com/html5lib/html5lib-tests.git" \
  tokenizer serializer

fetch_sparse "wpt" "https://github.com/web-platform-tests/wpt.git" \
  resources html/syntax/parsing css/css-syntax css/selectors css/CSS2 css/css-flexbox css/css-grid dom/nodes uievents fetch/api/cors content-security-policy

fetch_sparse "test262" "https://github.com/tc39/test262.git" \
  harness test/language/expressions test/language/statements test/language/types test/built-ins/Array test/built-ins/Object test/built-ins/Promise test/built-ins/JSON

echo "Done. Run: cargo run -p aero-engine --example wpt_html5_runner"
