#!/usr/bin/env bash
set -euo pipefail

DEST="${1:-$(dirname "$0")/../tests/test262}"
if [ -d "$DEST/.git" ]; then
  echo "test262 already cloned at $DEST"
  exit 0
fi
mkdir -p "$(dirname "$DEST")"
git clone --depth 1 https://github.com/tc39/test262.git "$DEST"
echo "test262 fetched into $DEST"
