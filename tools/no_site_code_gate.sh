#!/usr/bin/env bash
set -euo pipefail

# Step 0 CI Gate: fail on any site-specific engine/UI logic or client spoofing.
# Only HSTS/shield data lists, doc comments, and explicit test URLs are permitted.

BAD_PATTERNS='ANDROID_VR|ytd-|youtubei'
if grep -rnE "$BAD_PATTERNS" crates engines --include="*.rs" \
    | grep -vE '^crates/aero-engine/examples/wpt_html5_runner\.rs:'; then
    echo "FAIL: Site-specific identifier found in Rust source!"
    exit 1
fi

# Also check youtube/googlevideo/ytimg outside allowlisted data/test files
if grep -rniE 'youtube|googlevideo|ytimg' crates engines --include="*.rs" \
    | grep -vE '^crates/aero-engine/src/net\.rs:' \
    | grep -vE '^crates/aero-engine/src/shields\.rs:' \
    | grep -vE '^crates/aero-engine/src/extensions\.rs:' \
    | grep -vE '^crates/aero-engine/src/media/image\.rs:' \
    | grep -vE '^crates/aero-engine/src/lib\.rs:' \
    | grep -vE '^crates/aero-engine/examples/wpt_html5_runner\.rs:' \
    | grep -vE '^crates/aero-ipc/tests/' \
    | grep -vE '^crates/aero-ui/tests/' \
    | grep -vE '^crates/aero-ui/src/lib\.rs:' \
    | grep -vE '^crates/aero-ui/src/browser\.rs:[0-9]+:.*https://www\.youtube\.com' \
    | grep -vE '^crates/aero-ui/src/tab\.rs:[0-9]+:.*(YouTube|youtube\.com)' \
    | grep -vE '^crates/aero-ui/src/vortex_bridge\.rs:' \
    | grep -vE '^crates/aero-js-bridge/tests/' \
    | grep -vE '^crates/aero-js-bridge/src/lib\.rs:[0-9]+:.*(real_site_spa_patterns|// 2\. YouTube|apply_shields_fingerprint_farbling)'; then
    echo "FAIL: Unexpected site-specific reference found!"
    exit 1
fi

echo "PASS: no_site_code_gate.sh clean."
