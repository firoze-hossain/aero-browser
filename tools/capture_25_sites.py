#!/usr/bin/env python3
"""Step 7: Capture & measure 25 live/recorded sites (monolith + Chromium screenshot/box JSON vs Aero)."""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SITES_JSON = os.path.join(ROOT, "tools", "sites_25.json")
OUT_DIR = os.path.join(ROOT, "tools", "corpus_25")
AERO_BIN = os.path.join(ROOT, "target", "release", "aero")


def find_chromium():
    for name in ("brave-browser", "chromium", "chromium-browser", "google-chrome"):
        p = shutil.which(name)
        if p:
            return p
    return None


def parse_aero_boxes(layout_txt: str):
    boxes = []
    pat = re.compile(r"<([a-zA-Z0-9_-]+)(?:#([^\s>]+))?[^>]*>\s+\[x=([0-9.-]+)\s+y=([0-9.-]+)\s+w=([0-9.-]+)\s+h=([0-9.-]+)\]")
    for line in layout_txt.splitlines():
        m = pat.search(line)
        if m:
            boxes.append({
                "tag": m.group(1).lower(),
                "id": m.group(2) or "",
                "x": float(m.group(3)),
                "y": float(m.group(4)),
                "w": float(m.group(5)),
                "h": float(m.group(6)),
            })
    return boxes


def capture_site(site, chromium_bin, monolith_bin, timeout_s=25):
    sid = site["id"]
    url = site["url"]
    site_dir = os.path.join(OUT_DIR, sid)
    os.makedirs(site_dir, exist_ok=True)
    html_path = os.path.join(site_dir, "page.html")
    png_path = os.path.join(site_dir, "chromium.png")
    aero_trace_path = os.path.join(site_dir, "aero_trace.json")
    aero_layout_path = os.path.join(site_dir, "aero_layout.txt")

    if monolith_bin:
        subprocess.run([monolith_bin, url, "-o", html_path], timeout=timeout_s, check=False)
    if chromium_bin:
        if not os.path.exists(html_path):
            res = subprocess.run(
                [chromium_bin, "--headless=new", "--disable-gpu", "--no-sandbox",
                 "--virtual-time-budget=4000", "--dump-dom", url],
                capture_output=True, text=True, timeout=timeout_s,
            )
            if res.returncode == 0 and res.stdout:
                with open(html_path, "w") as f:
                    f.write(res.stdout)
        subprocess.run(
            [chromium_bin, "--headless=new", "--disable-gpu", "--no-sandbox",
             "--window-size=1280,720", f"--screenshot={png_path}", url],
            capture_output=True, timeout=timeout_s, check=False,
        )

    aero_ok = False
    js_errors = -1
    boxes_count = 0
    if os.path.exists(AERO_BIN):
        env = os.environ.copy()
        env.setdefault("AERO_TRACE_MAX_MS", "20000")
        res = subprocess.run(
            [AERO_BIN, "--trace-url", url, "--dump-layout", aero_layout_path],
            capture_output=True, text=True, timeout=timeout_s + 10, env=env,
        )
        txt = res.stdout
        if "{" in txt:
            try:
                data = json.loads(txt[txt.find("{"):])
                with open(aero_trace_path, "w") as f:
                    json.dump(data, f, indent=2)
                issues = data.get("issues", [])
                js_errors = sum(1 for i in issues if i.get("category") == "JS")
                aero_ok = True
            except Exception:
                pass
        if os.path.exists(aero_layout_path):
            boxes_count = len(parse_aero_boxes(open(aero_layout_path).read()))

    return {
        "id": sid,
        "url": url,
        "html_captured": os.path.exists(html_path),
        "chromium_png": os.path.exists(png_path),
        "aero_ok": aero_ok,
        "js_errors": js_errors,
        "aero_boxes": boxes_count,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=25)
    ap.add_argument("--ids", nargs="*")
    args = ap.parse_args()

    sites = json.load(open(SITES_JSON))
    if args.ids:
        sites = [s for s in sites if s["id"] in args.ids]
    sites = sites[: args.limit]

    chromium_bin = find_chromium()
    monolith_bin = shutil.which("monolith")
    os.makedirs(OUT_DIR, exist_ok=True)
    report = []
    for s in sites:
        try:
            r = capture_site(s, chromium_bin, monolith_bin)
        except Exception as e:
            r = {"id": s["id"], "url": s["url"], "error": str(e)}
        print(json.dumps(r), flush=True)
        report.append(r)
    with open(os.path.join(OUT_DIR, "report.json"), "w") as f:
        json.dump(report, f, indent=2)


if __name__ == "__main__":
    main()
