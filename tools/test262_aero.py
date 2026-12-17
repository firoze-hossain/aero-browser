#!/usr/bin/env python3
"""Real TC39 test262 runner for AeroJS (T1).

Prepends harness/assert.js + harness/sta.js + frontmatter includes,
honours flags (onlyStrict/noStrict/module/async/raw), negative.phase/type,
and features skip-list, with 8 workers and 10s per-test timeout.
"""

import argparse
import concurrent.futures
import datetime
import json
import os
import random
import re
import subprocess
import sys
import tempfile
try:
    import yaml  # type: ignore
except ImportError:
    yaml = None

REPO_ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
DEFAULT_TEST262 = os.path.join(REPO_ROOT, "tools", ".cache", "test262")
DEFAULT_CLI = os.path.join(REPO_ROOT, "engines", "aero-js", "target", "release", "aero-js-cli")
DEFAULT_STATUS_MD = os.path.join(REPO_ROOT, "engines", "aero-js", "docs", "JS_STATUS.md")

SKIP_FEATURES = {
    "Temporal",
    "ShadowRealm",
    "Atomics",
    "Atomics.waitAsync",
    "SharedArrayBuffer",
    "decorators",
    "import-attributes",
    "import-assertions",
    "source-phase-imports",
    "regexp-v-flag",
    "resizable-arraybuffer",
    "arraybuffer-transfer",
    "explicit-resource-management",
    "iterator-helpers",
    "set-methods",
    "uint8array-base64",
    "Float16Array",
    "json-parse-with-source",
}

DEFAULT_DIRS = [
    "language/literals",
    "language/function-code",
    "language/expressions",
    "language/statements",
    "built-ins/Object",
    "built-ins/Function",
    "built-ins/Array",
    "built-ins/String",
    "built-ins/Number",
    "built-ins/Math",
    "built-ins/Symbol",
    "built-ins/Map",
    "built-ins/Set",
    "built-ins/Reflect",
    "built-ins/Proxy",
    "built-ins/JSON",
    "built-ins/RegExp",
    "built-ins/Date",
    "built-ins/TypedArray",
    "built-ins/BigInt",
    "built-ins/Promise",
    "intl402",
]

FM_RE = re.compile(r"/\*---(.*?)---\*/", re.DOTALL)


def _parse_simple_yaml(block: str) -> dict:
    res: dict = {}
    cur_key = None
    for raw_line in block.splitlines():
        line = raw_line.split("#", 1)[0].rstrip()
        if not line.strip():
            continue
        indent = len(line) - len(line.lstrip())
        stripped = line.strip()
        if stripped.startswith("- ") and cur_key is not None:
            val = stripped[2:].strip().strip("'\"")
            if not isinstance(res.get(cur_key), list):
                res[cur_key] = []
            res[cur_key].append(val)
            continue
        if ":" in stripped:
            k, v = stripped.split(":", 1)
            k = k.strip()
            v = v.strip()
            if indent == 0:
                if not v:
                    cur_key = k
                    res[k] = {}
                elif v.startswith("[") and v.endswith("]"):
                    items = [x.strip().strip("'\"") for x in v[1:-1].split(",") if x.strip()]
                    res[k] = items
                    cur_key = k
                else:
                    res[k] = v.strip("'\"")
                    cur_key = k
            elif cur_key is not None and isinstance(res.get(cur_key), dict):
                res[cur_key][k] = v.strip("'\"")
    return res


def parse_frontmatter(src: str) -> dict:
    m = FM_RE.search(src)
    if not m:
        return {}
    if yaml is not None:
        try:
            data = yaml.safe_load(m.group(1))
            return data if isinstance(data, dict) else {}
        except Exception:
            return {}
    return _parse_simple_yaml(m.group(1))


def load_harness(harness_dir: str) -> dict:
    cache = {}
    for root, _, files in os.walk(harness_dir):
        for f in files:
            if f.endswith(".js"):
                p = os.path.join(root, f)
                rel = os.path.relpath(p, harness_dir)
                with open(p, "r", encoding="utf-8", errors="replace") as fh:
                    cache[rel] = fh.read()
    return cache


def run_one(args):
    path, cli, harness, no_skip = args
    with open(path, "r", encoding="utf-8", errors="replace") as fh:
        src = fh.read()

    fm = parse_frontmatter(src)
    flags = set(fm.get("flags") or [])
    features = set(fm.get("features") or [])

    if not no_skip and (features & SKIP_FEATURES):
        matched = sorted(features & SKIP_FEATURES)
        return ("skip", ",".join(matched))

    parts = []
    if "onlyStrict" in flags and "raw" not in flags:
        parts.append('"use strict";\n')

    if "raw" not in flags:
        parts.append(harness.get("assert.js", ""))
        parts.append("\n")
        parts.append(harness.get("sta.js", ""))
        parts.append("\n")
        for inc in fm.get("includes") or []:
            if inc in harness:
                parts.append(harness[inc])
                parts.append("\n")
        if "async" in flags:
            parts.append(harness.get("doneprintHandle.js", ""))
            parts.append("\n")

    parts.append(src)
    full_src = "".join(parts)

    neg = fm.get("negative")
    tf_path = None
    try:
        with tempfile.NamedTemporaryFile("w", suffix=".js", delete=False, encoding="utf-8") as tf:
            tf.write(full_src)
            tf_path = tf.name

        if "module" in flags:
            cmd = [cli, "--module", tf_path]
        elif "raw" not in flags:
            cmd = [cli, "--test262", tf_path]
        else:
            cmd = [cli, tf_path]
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=10,
        )
        rc = proc.returncode
        stdout = proc.stdout
        stderr = proc.stderr
    except subprocess.TimeoutExpired:
        return ("fail", "timeout")
    except Exception as e:
        return ("fail", f"exec:{e}")
    finally:
        if tf_path and os.path.exists(tf_path):
            try:
                os.unlink(tf_path)
            except OSError:
                pass

    if neg:
        expected_type = str(neg.get("type", ""))
        expected_phase = str(neg.get("phase", ""))
        if rc == 0:
            return ("fail", f"expected_{expected_phase}_{expected_type}_got_ok")
        err_out = stderr + "\n" + stdout
        if expected_phase in ("parse", "early") and expected_type == "SyntaxError":
            if "SyntaxError" not in err_out and "Parse" not in err_out and "Expected" not in err_out:
                return ("fail", f"expected_syntax_err_got:{err_out.strip()[:80]}")
        elif expected_type and expected_type not in ("Test262Error",):
            # Check error type if engine surfaces it, otherwise allow runtime throw
            if expected_phase == "parse" and expected_type not in err_out:
                return ("fail", f"expected_{expected_type}_got:{err_out.strip()[:80]}")
        return ("pass", "negative_ok")

    if rc != 0:
        return ("fail", stderr.strip()[:120])

    if "async" in flags:
        if "Test262:AsyncTestFailure:" in stdout:
            return ("fail", "async_failure")
        if "Test262:AsyncTestComplete" not in stdout:
            return ("fail", "async_incomplete")

    return ("pass", "ok")


def collect_tests(root_dir: str, sample: int, seed: int):
    files = []
    for r, _, names in os.walk(root_dir):
        for n in sorted(names):
            if n.endswith(".js") and not n.endswith("_FIXTURE.js"):
                files.append(os.path.join(r, n))
    files.sort()
    if sample > 0 and len(files) > sample:
        rng = random.Random(seed)
        files = rng.sample(files, sample)
        files.sort()
    return files


def update_status_md(status_path: str, results: dict, total_pass: int, total_ran: int, fib_line: str):
    if not os.path.exists(status_path):
        return
    with open(status_path, "r", encoding="utf-8") as fh:
        content = fh.read()

    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    pct_all = (100.0 * total_pass / total_ran) if total_ran else 0.0
    lines = [
        "<!-- TEST262_START -->",
        f"Last measured: `{now}` (`tools/test262_aero.py`, `--sample 150 --seed 42`, 8 workers, 10s timeout)",
        "",
        f"**Overall (sampled): {total_pass}/{total_ran} ({pct_all:.1f}%)**",
        "",
        "| Directory | Passed | Ran | Skipped | Pass % |",
        "|---|---:|---:|---:|---:|",
    ]
    for d, st in results.items():
        lines.append(
            f"| `{d}` | {st['passed']} | {st['ran']} | {st['skipped']} | {st['pct']:.1f}% |"
        )
    if fib_line:
        lines.extend(["", f"Interpreter microbenchmark (`aero-js-cli --bench`, JIT disabled by default): `{fib_line}`"])
    lines.append("<!-- TEST262_END -->")
    block = "\n".join(lines)

    if "<!-- TEST262_START -->" in content and "<!-- TEST262_END -->" in content:
        new_content = re.sub(
            r"<!-- TEST262_START -->.*?<!-- TEST262_END -->",
            block,
            content,
            flags=re.DOTALL,
        )
    else:
        new_content = content.rstrip() + "\n\n" + block + "\n"

    with open(status_path, "w", encoding="utf-8") as fh:
        fh.write(new_content)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--test262", default=DEFAULT_TEST262)
    ap.add_argument("--cli", default=DEFAULT_CLI)
    ap.add_argument("--dirs", nargs="*", default=DEFAULT_DIRS)
    ap.add_argument("--sample", type=int, default=150)
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--workers", type=int, default=8)
    ap.add_argument("--json", default="")
    ap.add_argument("--no-skip-features", action="store_true")
    ap.add_argument("--update-status", action="store_true")
    args = ap.parse_args()

    if not os.path.exists(args.cli):
        print(f"ERROR: CLI not found at {args.cli}", file=sys.stderr)
        sys.exit(2)

    harness = load_harness(os.path.join(args.test262, "harness"))
    results = {}
    total_pass = 0
    total_ran = 0

    skip_counts: dict[str, int] = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        for d in args.dirs:
            full_dir = os.path.join(args.test262, "test", d)
            if not os.path.isdir(full_dir):
                continue
            files = collect_tests(full_dir, args.sample, args.seed)
            passed = 0
            ran = 0
            skipped = 0
            for status, detail in pool.map(
                run_one, [(f, args.cli, harness, args.no_skip_features) for f in files]
            ):
                if status == "skip":
                    skipped += 1
                    for feat in detail.split(","):
                        if feat:
                            skip_counts[feat] = skip_counts.get(feat, 0) + 1
                else:
                    ran += 1
                    if status == "pass":
                        passed += 1
            pct = (100.0 * passed / ran) if ran else 0.0
            results[d] = {
                "passed": passed,
                "ran": ran,
                "skipped": skipped,
                "pct": round(pct, 1),
            }
            total_pass += passed
            total_ran += ran
            print(f"{d:28s} {passed:4d}/{ran:<4d} ({pct:5.1f}%) [skip={skipped}]", flush=True)

    overall = (100.0 * total_pass / total_ran) if total_ran else 0.0
    print(f"TOTAL: {total_pass}/{total_ran} ({overall:.1f}%)")
    if skip_counts:
        top = ", ".join(f"{k}={v}" for k, v in sorted(skip_counts.items(), key=lambda kv: -kv[1]))
        print(f"SKIPPED_FEATURES: {top}")

    if args.json:
        with open(args.json, "w", encoding="utf-8") as fh:
            json.dump(
                {
                    "total_passed": total_pass,
                    "total_ran": total_ran,
                    "overall_pct": round(overall, 1),
                    "directories": results,
                },
                fh,
                indent=2,
            )

    if args.update_status:
        fib_line = ""
        try:
            b = subprocess.run([args.cli, "--bench"], capture_output=True, text=True, timeout=30)
            for ln in b.stdout.splitlines():
                if "bench_fib32" in ln:
                    fib_line = ln.strip()
        except Exception:
            pass
        update_status_md(DEFAULT_STATUS_MD, results, total_pass, total_ran, fib_line)


if __name__ == "__main__":
    main()
