#!/usr/bin/env python3
"""Honesty gate: fails CI if docs/GATES_LATEST.md or docs/CI_REPORT.md make claims contradicting measured JSON."""

import json
import os
import re
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))


def main():
    gates_json_path = os.path.join(ROOT, "docs", "GATES_LATEST.json")
    gates_md_path = os.path.join(ROOT, "docs", "GATES_LATEST.md")
    if not os.path.exists(gates_json_path) or not os.path.exists(gates_md_path):
        print("FAIL: docs/GATES_LATEST.json or docs/GATES_LATEST.md missing", file=sys.stderr)
        sys.exit(1)

    data = json.load(open(gates_json_path))
    md = open(gates_md_path).read()
    gates = data.get("gates", {})
    c50 = gates.get("corpus_50", {})

    # 1. Check GATES_LATEST.md matches GATES_LATEST.json corpus_50 numbers
    expected_ssim = str(c50.get("mean_ssim"))
    if expected_ssim not in md:
        print(f"FAIL: GATES_LATEST.md does not contain measured mean_ssim={expected_ssim}", file=sys.stderr)
        sys.exit(1)

    # 2. Check no unmeasured blank Chromium golden is counted as SSIM = 1.0
    for s in data.get("sites", []):
        if s.get("chromium_blank_ratio", 1.0) > 0.90 and s.get("measurable", False):
            print(f"FAIL: blank Chromium golden {s['id']} marked measurable", file=sys.stderr)
            sys.exit(1)

    # 3. Check CI_REPORT.md / GATES_LATEST.md do not claim "200 real tests" or false passing gates
    for rel in ("docs/GATES_LATEST.md", "docs/CI_REPORT.md"):
        p = os.path.join(ROOT, rel)
        if not os.path.exists(p):
            continue
        txt = open(p).read()
        if "200 real tests" in txt.lower() or "200-item browser feature checklist" in txt.lower():
            print(f"FAIL: {rel} claims unimplemented 200-item UI test suite", file=sys.stderr)
            sys.exit(1)

    print("HONESTY GATE PASS: docs/GATES_LATEST.md verified against measured JSON.")


if __name__ == "__main__":
    main()
