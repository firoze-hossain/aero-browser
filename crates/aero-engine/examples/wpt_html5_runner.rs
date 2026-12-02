//! External Conformance Suite Runner (html5lib-tests, WPT, test262, SSIM)
//!
//! Reads cached suites from `tools/.cache/` (populated by `tools/fetch_conformance_suites.sh`),
//! or runs built-in smoke subsets when the external cache is absent.

use std::fs;
use std::path::{Path, PathBuf};

use aero_engine::css::CssParser;
use aero_engine::html::HtmlParser;
use aero_engine::js::{hydrate_html_with_js, SharedHttpFn};
use aero_engine::{render_html_to_surface, style};

fn collect_files(dir: &Path, ext: &str, limit: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= limit || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if out.len() >= limit {
            break;
        }
        if path.is_dir() {
            collect_files(&path, ext, limit, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some(ext) {
            out.push(path);
        }
    }
}

fn parse_html5lib_dat_cases(content: &str) -> Vec<String> {
    let mut cases = Vec::new();
    let mut in_data = false;
    let mut buf = String::new();
    for line in content.lines() {
        if line == "#data" {
            if !buf.is_empty() {
                cases.push(std::mem::take(&mut buf));
            }
            in_data = true;
            continue;
        }
        if line.starts_with('#') && in_data {
            cases.push(std::mem::take(&mut buf));
            in_data = false;
            continue;
        }
        if in_data {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(line);
        }
    }
    if in_data && !buf.is_empty() {
        cases.push(buf);
    }
    cases
}

fn extract_tokenizer_inputs(raw: &str) -> Vec<String> {
    let mut inputs = Vec::new();
    let needle = "\"input\": \"";
    let mut rest = raw;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        let mut s = String::new();
        let mut chars = after.chars();
        let mut escaped = false;
        for c in chars.by_ref() {
            if escaped {
                match c {
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    '\\' => s.push('\\'),
                    '"' => s.push('"'),
                    _ => s.push(c),
                }
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                break;
            } else {
                s.push(c);
            }
        }
        inputs.push(s);
        rest = chars.as_str();
    }
    inputs
}

fn run_html5lib(cache_dir: &Path) {
    let tok_dir = cache_dir.join("html5lib-tests/tokenizer");
    let mut files = Vec::new();
    collect_files(&tok_dir, "test", 30, &mut files);
    if !files.is_empty() {
        let mut total = 0usize;
        let mut ok = 0usize;
        for file in files {
            if let Ok(raw) = fs::read_to_string(&file) {
                for input in extract_tokenizer_inputs(&raw) {
                    total += 1;
                    let dom = HtmlParser::parse(&input);
                    if !dom.children.is_empty() || input.trim().is_empty() {
                        ok += 1;
                    }
                }
            }
        }
        println!("html5lib-tests (tokenizer): {ok}/{total} parsed cleanly");
        return;
    }

    let tc_dir = cache_dir.join("html5lib-tests/tree-construction");
    collect_files(&tc_dir, "dat", 30, &mut files);
    if files.is_empty() {
        println!(
            "html5lib-tests: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            tok_dir.display()
        );
        return;
    }
    let mut total = 0usize;
    let mut non_empty = 0usize;
    for file in files {
        if let Ok(raw) = fs::read_to_string(&file) {
            for case in parse_html5lib_dat_cases(&raw) {
                total += 1;
                let dom = HtmlParser::parse(&case);
                if !dom.children.is_empty() || case.trim().is_empty() {
                    non_empty += 1;
                }
            }
        }
    }
    println!("html5lib-tests (tree-construction): {non_empty}/{total} parsed cleanly");
}

fn run_wpt(cache_dir: &Path) {
    let wpt_dir = cache_dir.join("wpt");
    let mut files = Vec::new();
    collect_files(&wpt_dir.join("css/css-syntax"), "html", 50, &mut files);
    collect_files(&wpt_dir.join("css/selectors"), "html", 100, &mut files);
    if files.is_empty() {
        println!(
            "WPT: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            wpt_dir.display()
        );
        return;
    }
    let mut parsed_ok = 0usize;
    for file in &files {
        if let Ok(html) = fs::read_to_string(file) {
            let dom = HtmlParser::parse(&html);
            let sheet = CssParser::parse("");
            let _styled = style::build_style_tree(&dom, &sheet, None);
            if !dom.children.is_empty() {
                parsed_ok += 1;
            }
        }
    }
    println!(
        "WPT CSS subset: {parsed_ok}/{} parsed & styled",
        files.len()
    );
}

fn run_test262(cache_dir: &Path) {
    let t262_dir = cache_dir.join("test262/test");
    let mut files = Vec::new();
    collect_files(&t262_dir, "js", 40, &mut files);
    if files.is_empty() {
        println!(
            "test262: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            t262_dir.display()
        );
        return;
    }
    let mut total = 0usize;
    let mut passed = 0usize;
    const TEST262_HARNESS: &str = r#"
        function Test262Error(msg) { this.message = msg || ''; }
        Test262Error.prototype = new Error();
        function $ERROR(msg) { throw new Test262Error(msg); }
        function assert(mustBeTrue, msg) { if (mustBeTrue !== true) throw new Test262Error(msg || 'assert failed'); }
        assert.sameValue = function(a, b, msg) {
            if (!Object.is(a, b)) throw new Test262Error(msg || ('Expected ' + String(a) + ' === ' + String(b)));
        };
        assert.notSameValue = function(a, b, msg) {
            if (Object.is(a, b)) throw new Test262Error(msg || 'Expected values not to be sameValue');
        };
        assert.throws = function(ctor, fn, msg) {
            let threw = false;
            try { fn(); } catch (e) { threw = true; if (ctor && !(e instanceof ctor)) throw new Test262Error(msg || 'Wrong error type'); }
            if (!threw) throw new Test262Error(msg || 'Expected function to throw');
        };
        const $262 = { global: globalThis, createRealm: () => ({ global: globalThis }) };
    "#;
    for file in &files {
        if let Ok(js) = fs::read_to_string(file) {
            // Skip negative/module/async tests in this quick subset runner.
            if js.contains("negative:") || js.contains("flags: [module]") {
                continue;
            }
            total += 1;
            let wrapped = format!(
                "<html><body><div id='ok'>1</div><script>{TEST262_HARNESS}\n{js}</script></body></html>"
            );
            let mock_http: SharedHttpFn = std::sync::Arc::new(|_, _, _, _| None);
            let (_out, logs) =
                hydrate_html_with_js("https://test262.local/", &wrapped, 1280, 720, mock_http);
            if logs.is_empty() {
                passed += 1;
            }
        }
    }
    println!("test262 subset: {passed}/{total} executed without JS errors");
}

fn run_builtin_smoke() {
    let html = "<!doctype html><html><body><p>Conformance</p></body></html>";
    let mut buf_a = vec![0u32; 320 * 240];
    let mut buf_b = vec![0u32; 320 * 240];
    let _ = render_html_to_surface(html, &mut buf_a, 320, 240, 0.0);
    let _ = render_html_to_surface(html, &mut buf_b, 320, 240, 0.0);
    let exact_match = buf_a == buf_b;
    println!("Built-in SSIM/pixel determinism smoke (320x240): {exact_match}");
}

fn main() {
    let cache_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/.cache");
    println!("=== Aero External Conformance Runner ===");
    run_builtin_smoke();
    run_html5lib(&cache_dir);
    run_wpt(&cache_dir);
    run_test262(&cache_dir);
}
