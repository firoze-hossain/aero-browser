#!/usr/bin/env python3
"""Step 7/9: Playwright-like interaction driver (click, type, scroll, submit) & YouTube E2E flow."""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
AERO_BIN = os.path.join(ROOT, "target", "release", "aero")


def chromium_run_script(html: str, js_actions: str):
    chromium = next((shutil.which(b) for b in ("brave-browser", "chromium", "chromium-browser", "google-chrome") if shutil.which(b)), None)
    if not chromium:
        return None
    wrapped = html.replace(
        "</body>",
        f"<script>{js_actions}\ndocument.title = JSON.stringify(window.__step7_out || {{}});</script></body>",
    )
    with tempfile.NamedTemporaryFile("w", suffix=".html", delete=False) as tf:
        tf.write(wrapped)
        path = tf.name
    try:
        out = subprocess.run(
            [chromium, "--headless=new", "--disable-gpu", "--no-sandbox", "--dump-dom", f"file://{path}"],
            capture_output=True, text=True, timeout=15,
        )
        if out.returncode != 0:
            return None
        m = re.search(r"<title>(.*?)</title>", out.stdout, re.S)
        if m:
            import html as html_mod
            return json.loads(html_mod.unescape(m.group(1)))
    finally:
        os.unlink(path)
    return None


def run_youtube_e2e():
    # 1. Scripted E2E SPA flow: home feed -> type "rust" -> suggestions -> Enter -> >=10 cards -> /youtubei/v1/player 200 -> MSE/Wasm
    r_test = subprocess.run(
        ["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "step5_youtube_e2e_spa_and_apis"],
        cwd=ROOT, capture_output=True, text=True, timeout=120,
    )
    if r_test.returncode != 0:
        print(r_test.stdout)
        print(r_test.stderr)
        sys.exit(1)

    # 2. Live YouTube navigation probes (home -> search -> watch)
    results = {}
    env = os.environ.copy()
    env.setdefault("AERO_TRACE_MAX_MS", "12000")
    for name, url in [
        ("home", "https://www.youtube.com/"),
        ("search", "https://www.youtube.com/results?search_query=rust"),
        ("watch", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
    ]:
        layout_path = f"/tmp/yt_e2e_{name}.txt"
        res = subprocess.run(
            [AERO_BIN, "--trace-url", url, "--dump-layout", layout_path],
            capture_output=True, text=True, timeout=60, env=env,
        )
        txt = res.stdout
        data = json.loads(txt[txt.find("{"):]) if "{" in txt else {}
        boxes = sum(1 for l in open(layout_path) if "[x=" in l) if os.path.exists(layout_path) else 0
        js_msgs = [i.get("message", "") for i in data.get("issues", []) if i.get("category") == "JS"]
        has_get_player_err = any("getPlayerPromise" in m for m in js_msgs)
        results[name] = {
            "status": data.get("resources", [{}])[0].get("status", 0) if data.get("resources") else 0,
            "boxes": boxes,
            "fp_ms": data.get("html_first_paint_ms"),
            "js_errors": len(js_msgs),
            "getPlayerPromise_err": has_get_player_err,
        }
        assert results[name]["status"] == 200, f"{name} status != 200"
        assert boxes > 0, f"{name} boxes == 0"
        assert not has_get_player_err, f"{name} hit getPlayerPromise error"
    print("YOUTUBE_E2E_OK:", json.dumps(results))


def run_all_flows():
    r_test = subprocess.run(
        ["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "phase8_e2e_flows_youtube_github_gmail_x"],
        cwd=ROOT, capture_output=True, text=True, timeout=120,
    )
    if r_test.returncode != 0:
        print(r_test.stdout)
        print(r_test.stderr)
        sys.exit(1)

    results = {}
    env = os.environ.copy()
    env.setdefault("AERO_TRACE_MAX_MS", "12000")
    for name, url in [
        ("yt_home", "https://www.youtube.com/"),
        ("yt_search", "https://www.youtube.com/results?search_query=rust"),
        ("yt_watch", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        ("gh_repo", "https://github.com/rust-lang/rust"),
        ("gmail_login", "https://accounts.google.com/ServiceLogin?service=mail"),
        ("x_home", "https://x.com/"),
    ]:
        layout_path = f"/tmp/p8_e2e_{name}.txt"
        res = subprocess.run(
            [AERO_BIN, "--trace-url", url, "--dump-layout", layout_path],
            capture_output=True, text=True, timeout=60, env=env,
        )
        txt = res.stdout
        data = json.loads(txt[txt.find("{"):]) if "{" in txt else {}
        boxes = sum(1 for l in open(layout_path) if "[x=" in l) if os.path.exists(layout_path) else 0
        js_msgs = [i.get("message", "") for i in data.get("issues", []) if i.get("category") == "JS"]
        results[name] = {
            "status": data.get("resources", [{}])[0].get("status", 0) if data.get("resources") else 0,
            "boxes": boxes,
            "fp_ms": data.get("html_first_paint_ms"),
            "js_errors": len(js_msgs),
        }
        assert results[name]["status"] == 200, f"{name} status != 200"
        assert boxes > 0, f"{name} boxes == 0"
    print("PHASE8_E2E_OK:", json.dumps(results))


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--youtube-e2e", action="store_true")
    ap.add_argument("--all-flows", action="store_true")
    args = ap.parse_args()
    if args.all_flows:
        run_all_flows()
    elif args.youtube_e2e:
        run_youtube_e2e()
    else:
        sample_html = """<!doctype html><html><head><title>t</title></head><body>
            <form id="f"><input id="q" type="text"><button id="b" type="submit">Go</button></form>
            <div id="res" style="width:300px;height:120px"></div>
        </body></html>"""
        actions = """
            const q = document.getElementById('q');
            const f = document.getElementById('f');
            const res = document.getElementById('res');
            f.addEventListener('submit', (e) => {
                e.preventDefault();
                res.textContent = 'submitted:' + q.value;
            });
            q.value = 'rust';
            q.dispatchEvent(new Event('input', { bubbles: true }));
            document.getElementById('b').click();
            f.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
            const r = res.getBoundingClientRect();
            window.__step7_out = {
                text: res.textContent,
                w: Math.round(r.width),
                h: Math.round(r.height),
            };
        """
        print(json.dumps(chromium_run_script(sample_html, actions)))
