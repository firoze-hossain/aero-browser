#!/usr/bin/env python3
"""Step 7: Playwright-like interaction driver (click, type, scroll, submit) & Chromium DOM/box parity check."""

import json
import os
import shutil
import subprocess
import sys
import tempfile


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
        import re
        m = re.search(r"<title>(.*?)</title>", out.stdout, re.S)
        if m:
            import html as html_mod
            return json.loads(html_mod.unescape(m.group(1)))
    finally:
        os.unlink(path)
    return None


if __name__ == "__main__":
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
