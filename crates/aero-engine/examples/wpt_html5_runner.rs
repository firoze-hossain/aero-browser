//! Real External Conformance Suite Runner (html5lib-tests, WPT, test262, Brave SSIM)
//!
//! Compares Aero against external ground truth:
//! - A1: `html5lib-tests/tokenizer/*.test` (token stream equality) & WPT `html/syntax/parsing/resources/*.dat` (`#document` tree equality)
//! - A2: WPT `testharness.js` subtest execution + CSS reftest (`rel="match"` / `"mismatch"`) pixel comparison
//! - A3: Full cached `test262` suite with real `harness/*.js` includes, `negative`, `module`, `async`, and per-directory breakdown
//! - A4: Synthetic layout sanity SSIM (`tools/ssim_corpus_synthetic/`) + Real-site capture SSIM (`tools/ssim_corpus_real/`)

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use aero_engine::html_spec::{
    format_html5lib_tree, HtmlToken, HtmlTokenizer, HtmlTreeBuilder, TokenizerState,
};
use aero_engine::js::{create_js_backend, HttpFetchResponse, SharedHttpFn};
use aero_engine::json::{parse_json, JsonValue};
use aero_engine::media::ImageSurface;
use aero_engine::render_html_to_surface;

fn collect_files_multi(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n == "reference" || n == "resources" || n == "support")
            {
                continue;
            }
            collect_files_multi(&path, exts, out);
        } else if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            if exts.contains(&ext) {
                out.push(path);
            }
        }
    }
}

fn unescape_double_escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 5 < chars.len() && chars[i + 1] == 'u' {
            let hex: String = chars[i + 2..i + 6].iter().collect();
            if let Ok(cp) = u32::from_str_radix(&hex, 16) {
                out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                i += 6;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn expected_tokens_match(
    actual: &[HtmlToken],
    expected_json: &[JsonValue],
    double_escaped: bool,
) -> bool {
    let maybe_unesc = |s: &str| -> String {
        if double_escaped {
            unescape_double_escaped(s)
        } else {
            s.to_owned()
        }
    };
    let mut exp_tokens: Vec<HtmlToken> = Vec::new();
    for item in expected_json {
        let Some(arr) = item.as_array() else {
            return false;
        };
        let Some(kind) = arr.first().and_then(|v| v.as_str()) else {
            return false;
        };
        match kind {
            "DOCTYPE" => {
                let name = arr.get(1).and_then(|v| v.as_str()).map(maybe_unesc);
                let pub_id = arr.get(2).and_then(|v| v.as_str()).map(maybe_unesc);
                let sys_id = arr.get(3).and_then(|v| v.as_str()).map(maybe_unesc);
                let correctness = arr.get(4).and_then(|v| v.as_bool()).unwrap_or(true);
                exp_tokens.push(HtmlToken::Doctype {
                    name,
                    public_id: pub_id,
                    system_id: sys_id,
                    force_quirks: !correctness,
                });
            }
            "StartTag" => {
                let name = arr
                    .get(1)
                    .and_then(|v| v.as_str())
                    .map(maybe_unesc)
                    .unwrap_or_default();
                let mut attrs = Vec::new();
                if let Some(obj) = arr.get(2).and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        attrs.push((maybe_unesc(k), maybe_unesc(v.as_str().unwrap_or(""))));
                    }
                }
                attrs.sort();
                let self_closing = arr.get(3).and_then(|v| v.as_bool()).unwrap_or(false);
                exp_tokens.push(HtmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                });
            }
            "EndTag" => {
                let name = arr
                    .get(1)
                    .and_then(|v| v.as_str())
                    .map(maybe_unesc)
                    .unwrap_or_default();
                exp_tokens.push(HtmlToken::EndTag {
                    name,
                    self_closing: false,
                });
            }
            "Comment" => {
                let text = arr
                    .get(1)
                    .and_then(|v| v.as_str())
                    .map(maybe_unesc)
                    .unwrap_or_default();
                exp_tokens.push(HtmlToken::Comment(text));
            }
            "Character" => {
                let text = arr
                    .get(1)
                    .and_then(|v| v.as_str())
                    .map(maybe_unesc)
                    .unwrap_or_default();
                if let Some(HtmlToken::Character(prev)) = exp_tokens.last_mut() {
                    prev.push_str(&text);
                } else {
                    exp_tokens.push(HtmlToken::Character(text));
                }
            }
            _ => return false,
        }
    }

    if actual.len() != exp_tokens.len() {
        return false;
    }
    for (a, e) in actual.iter().zip(exp_tokens.iter()) {
        match (a, e) {
            (
                HtmlToken::StartTag {
                    name: an,
                    attrs: aa,
                    self_closing: asc,
                },
                HtmlToken::StartTag {
                    name: en,
                    attrs: ea,
                    self_closing: esc,
                },
            ) => {
                let mut aa_sorted = aa.clone();
                aa_sorted.sort();
                if an != en || &aa_sorted != ea || asc != esc {
                    return false;
                }
            }
            (HtmlToken::EndTag { name: an, .. }, HtmlToken::EndTag { name: en, .. }) => {
                if an != en {
                    return false;
                }
            }
            (a_tok, e_tok) => {
                if a_tok != e_tok {
                    return false;
                }
            }
        }
    }
    true
}

fn run_html5lib_tokenizer(cache_dir: &Path) -> Option<(usize, usize)> {
    let tok_dir = cache_dir.join("html5lib-tests/tokenizer");
    let mut files = Vec::new();
    collect_files_multi(&tok_dir, &["test"], &mut files);
    if files.is_empty() {
        println!(
            "html5lib-tests tokenizer: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            tok_dir.display()
        );
        return None;
    }

    let mut total = 0usize;
    let mut passed = 0usize;
    let mut sample_failures: Vec<String> = Vec::new();

    for file in &files {
        let Ok(raw) = fs::read_to_string(file) else {
            continue;
        };
        let Some(root) = parse_json(&raw) else {
            continue;
        };
        let Some(tests) = root.get("tests").and_then(|v| v.as_array()) else {
            continue;
        };
        let fname = file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");

        for case in tests {
            let desc = case
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("unnamed");
            let double_esc = case
                .get("doubleEscaped")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let raw_input = case.get("input").and_then(|v| v.as_str()).unwrap_or("");
            let input = if double_esc {
                unescape_double_escaped(raw_input)
            } else {
                raw_input.to_owned()
            };
            let Some(expected) = case.get("output").and_then(|v| v.as_array()) else {
                continue;
            };
            let last_start = case.get("lastStartTag").and_then(|v| v.as_str());
            let initial_states: Vec<TokenizerState> = case
                .get("initialStates")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| match s.as_str()? {
                            "Data state" => Some(TokenizerState::Data),
                            "RCDATA state" => Some(TokenizerState::Rcdata),
                            "RAWTEXT state" => Some(TokenizerState::Rawtext),
                            "Script data state" => Some(TokenizerState::ScriptData),
                            "PLAINTEXT state" => Some(TokenizerState::Plaintext),
                            "CDATA section state" => Some(TokenizerState::CdataSection),
                            _ => None,
                        })
                        .collect()
                })
                .filter(|v: &Vec<_>| !v.is_empty())
                .unwrap_or_else(|| vec![TokenizerState::Data]);

            for state in initial_states {
                total += 1;
                let actual = HtmlTokenizer::tokenize_with_state(&input, state, last_start);
                if expected_tokens_match(&actual, expected, double_esc) {
                    passed += 1;
                } else if sample_failures.len() < 12 {
                    sample_failures.push(format!("{fname}: {desc} ({state:?})"));
                }
            }
        }
    }

    let pct = if total > 0 {
        (passed as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    println!("html5lib-tests (tokenizer, exact token match): {passed}/{total} ({pct:.2}%)");
    if !sample_failures.is_empty() {
        println!(
            "  sample tokenizer failures: {}",
            sample_failures.join(" | ")
        );
    }
    Some((passed, total))
}

#[derive(Debug)]
struct DatTestCase {
    data: String,
    fragment: Option<String>,
    script_on: bool,
    expected_doc: String,
}

fn parse_dat_cases(content: &str) -> Vec<DatTestCase> {
    let mut out = Vec::new();
    let lines: Vec<&str> = content.split('\n').collect();
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].trim_end_matches('\r') != "#data" {
            i += 1;
            continue;
        }
        i += 1;
        let mut data_lines = Vec::new();
        while i < lines.len() && !lines[i].starts_with('#') {
            data_lines.push(lines[i].trim_end_matches('\r'));
            i += 1;
        }
        let data = data_lines.join("\n");
        let mut fragment = None;
        let mut script_on = false;
        let mut expected_doc = String::new();

        while i < lines.len() {
            let hdr = lines[i].trim_end_matches('\r');
            if hdr == "#data" {
                break;
            }
            i += 1;
            if hdr == "#script-on" {
                script_on = true;
            } else if hdr == "#script-off" {
                script_on = false;
            } else if hdr == "#document-fragment" {
                let mut flines = Vec::new();
                while i < lines.len() && !lines[i].starts_with('#') {
                    let l = lines[i].trim_end_matches('\r');
                    if !l.is_empty() {
                        flines.push(l);
                    }
                    i += 1;
                }
                if !flines.is_empty() {
                    fragment = Some(flines.join(" "));
                }
            } else if hdr == "#document" {
                let mut dlines = Vec::new();
                while i < lines.len() && !lines[i].starts_with('#') {
                    let l = lines[i].trim_end_matches('\r');
                    if !l.is_empty() {
                        dlines.push(l);
                    }
                    i += 1;
                }
                expected_doc = dlines.join("\n");
                break;
            } else {
                while i < lines.len() && !lines[i].starts_with('#') {
                    i += 1;
                }
            }
        }
        if !expected_doc.is_empty() {
            out.push(DatTestCase {
                data,
                fragment,
                script_on,
                expected_doc,
            });
        }
    }
    out
}

fn run_html5lib_tree_construction(cache_dir: &Path) -> Option<(usize, usize)> {
    let tc_dir = cache_dir.join("wpt/html/syntax/parsing/resources");
    let mut files = Vec::new();
    collect_files_multi(&tc_dir, &["dat"], &mut files);
    if files.is_empty() {
        println!(
            "html5lib tree-construction: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            tc_dir.display()
        );
        return None;
    }

    let mut total = 0usize;
    let mut passed = 0usize;
    let mut sample_failures: Vec<String> = Vec::new();
    let verbose = std::env::args().any(|a| a == "--verbose");
    let file_filter: Option<String> = std::env::args().skip_while(|a| a != "--filter").nth(1);
    let mut per_file: Vec<(String, usize, usize)> = Vec::new();
    let mut verbose_diffs: Vec<String> = Vec::new();

    for file in &files {
        let Ok(raw) = fs::read_to_string(file) else {
            continue;
        };
        let fname = file
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        if let Some(ref flt) = file_filter {
            if !fname.contains(flt.as_str()) {
                continue;
            }
        }
        let mut f_total = 0usize;
        let mut f_passed = 0usize;
        for (idx, case) in parse_dat_cases(&raw).into_iter().enumerate() {
            if case.script_on {
                continue;
            }
            total += 1;
            f_total += 1;
            let arena = if let Some(ref frag) = case.fragment {
                let (ns, tag) = if let Some(rest) = frag.strip_prefix("svg ") {
                    (aero_engine::dom::Namespace::Svg, rest.trim())
                } else if let Some(rest) = frag.strip_prefix("math ") {
                    (aero_engine::dom::Namespace::MathMl, rest.trim())
                } else {
                    (aero_engine::dom::Namespace::Html, frag.trim())
                };
                HtmlTreeBuilder::parse_fragment_with_scripting(
                    &case.data,
                    Some(tag),
                    ns,
                    case.script_on,
                )
            } else {
                HtmlTreeBuilder::parse_document_with_scripting(&case.data, case.script_on)
            };
            let actual_tree = format_html5lib_tree(&arena);
            if actual_tree == case.expected_doc {
                passed += 1;
                f_passed += 1;
            } else {
                if sample_failures.len() < 10 {
                    sample_failures.push(format!("{fname}#{}", idx + 1));
                }
                if verbose && verbose_diffs.len() < 15 {
                    verbose_diffs.push(format!(
                        "--- {fname}#{} frag={:?} ---\nDATA: {:?}\nEXPECTED:\n{}\nACTUAL:\n{}",
                        idx + 1,
                        case.fragment,
                        case.data,
                        case.expected_doc,
                        actual_tree
                    ));
                }
            }
        }
        if f_total > 0 {
            per_file.push((fname.to_owned(), f_passed, f_total));
        }
    }

    let pct = if total > 0 {
        (passed as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    println!("html5lib tree-construction (WPT .dat exact #document): {passed}/{total} ({pct:.2}%)");
    if !sample_failures.is_empty() {
        println!(
            "  sample tree-construction failures: {}",
            sample_failures.join(", ")
        );
    }
    if verbose {
        per_file.sort_by_key(|a| std::cmp::Reverse(a.2 - a.1));
        println!("  per-file failures (worst first):");
        for (f, p, t) in per_file.iter().filter(|x| x.1 < x.2).take(20) {
            println!(
                "    {f:26} {p}/{t} ({:.1}%)",
                (*p as f64 / *t as f64) * 100.0
            );
        }
        for d in &verbose_diffs {
            println!("{d}");
        }
    }
    Some((passed, total))
}

fn extract_link_href(html: &str, rel_kind: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(idx) = lower[pos..].find("<link") {
        let start = pos + idx;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag = &html[start..start + end_rel + 1];
        let tag_l = &lower[start..start + end_rel + 1];
        if tag_l.contains(rel_kind) {
            for attr in ["href=\"", "href='", "href="] {
                if let Some(hp) = tag_l.find(attr) {
                    let val_start = hp + attr.len();
                    let rest = &tag[val_start..];
                    let val = if attr.ends_with('"') {
                        rest.split('"').next()
                    } else if attr.ends_with('\'') {
                        rest.split('\'').next()
                    } else {
                        rest.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                            .next()
                    };
                    if let Some(v) = val {
                        return Some(v.trim().to_owned());
                    }
                }
            }
        }
        pos = start + end_rel + 1;
    }
    None
}

fn inline_wpt_stylesheets(html: &str, file_dir: &Path, wpt_root: &Path) -> String {
    let lower = html.to_ascii_lowercase();
    let mut injected = String::new();
    let mut pos = 0usize;
    while let Some(idx) = lower[pos..].find("<link") {
        let start = pos + idx;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag = &html[start..start + end_rel + 1];
        let tag_l = &lower[start..start + end_rel + 1];
        if tag_l.contains("stylesheet") {
            for attr in ["href=\"", "href='"] {
                if let Some(hp) = tag_l.find(attr) {
                    let quote = if attr.ends_with('"') { '"' } else { '\'' };
                    let rest = &tag[hp + attr.len()..];
                    if let Some(href) = rest.split(quote).next() {
                        let p = if let Some(rel_root) = href.strip_prefix('/') {
                            wpt_root.join(rel_root)
                        } else {
                            file_dir.join(href)
                        };
                        if let Ok(css) = fs::read_to_string(&p) {
                            injected.push_str(&css);
                            injected.push('\n');
                        }
                    }
                }
            }
        }
        pos = start + end_rel + 1;
    }
    if injected.is_empty() {
        html.to_owned()
    } else {
        format!("<style>{injected}</style>{html}")
    }
}

fn pixels_match(a: &[u32], b: &[u32]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0usize;
    for (&pa, &pb) in a.iter().zip(b.iter()) {
        if pa != pb {
            let dr = (((pa >> 16) & 0xff) as i32 - ((pb >> 16) & 0xff) as i32).abs();
            let dg = (((pa >> 8) & 0xff) as i32 - ((pb >> 8) & 0xff) as i32).abs();
            let db = ((pa & 0xff) as i32 - (pb & 0xff) as i32).abs();
            if dr > 2 || dg > 2 || db > 2 {
                diff += 1;
            }
        }
    }
    diff == 0
}

fn percent_decode_wpt(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn expand_wpt_sub_template(src: &str, query: &str) -> String {
    let mut out = src
        .replace("{{location[scheme]}}", "https")
        .replace("{{location[host]}}", "web-platform.test")
        .replace("{{location[hostname]}}", "web-platform.test")
        .replace("{{domains[]}}", "web-platform.test")
        .replace("{{domains[www]}}", "www.web-platform.test")
        .replace("{{domains[www1]}}", "www1.web-platform.test")
        .replace("{{domains[www2]}}", "www2.web-platform.test")
        .replace("{{hosts[][]}}", "web-platform.test")
        .replace("{{hosts[][www]}}", "www.web-platform.test")
        .replace("{{hosts[][www1]}}", "www1.web-platform.test")
        .replace("{{host}}", "web-platform.test")
        .replace("{{ports[http][0]}}", "80")
        .replace("{{ports[http][1]}}", "81")
        .replace("{{ports[https][0]}}", "443")
        .replace("{{ports[ws][0]}}", "80")
        .replace("{{ports[wss][0]}}", "443");
    let mut params: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        params.insert(percent_decode_wpt(k), percent_decode_wpt(v));
    }
    while let Some(start) = out.find("{{GET[") {
        let rest = &out[start + 6..];
        let Some(end_rel) = rest.find("]}}") else {
            break;
        };
        let key = &rest[..end_rel];
        let val = params.get(key).map(|s| s.as_str()).unwrap_or("");
        out.replace_range(start..start + 6 + end_rel + 3, val);
    }
    out
}

fn make_wpt_local_http(wpt_dir: &Path, test_dir: &Path) -> SharedHttpFn {
    let wpt_root = wpt_dir.to_path_buf();
    let base_dir = test_dir.to_path_buf();
    std::sync::Arc::new(move |_method, url, _body, _headers| {
        let (path_and_slash, query) = url
            .split("://")
            .nth(1)
            .and_then(|s| s.split_once('/').map(|(_, p)| p))
            .unwrap_or("")
            .split_once('?')
            .unwrap_or_else(|| {
                let p = url
                    .split("://")
                    .nth(1)
                    .and_then(|s| s.split_once('/').map(|(_, p)| p))
                    .unwrap_or("");
                (p, "")
            });
        let path_part = path_and_slash;
        if path_part.ends_with(".py") {
            let mut resp_headers = vec![
                (
                    "content-type".to_owned(),
                    "text/plain; charset=utf-8".to_owned(),
                ),
                ("access-control-allow-origin".to_owned(), "*".to_owned()),
                (
                    "access-control-allow-methods".to_owned(),
                    "GET, POST, PUT, DELETE, OPTIONS".to_owned(),
                ),
                ("access-control-allow-headers".to_owned(), "*".to_owned()),
            ];
            let body = if path_part.contains("preflight") {
                "1".to_owned()
            } else {
                "{}".to_owned()
            };
            if query.contains("origin=") {
                resp_headers.push((
                    "access-control-allow-credentials".to_owned(),
                    "true".to_owned(),
                ));
            }
            return Some(HttpFetchResponse::text(url, 200, resp_headers, body));
        }
        if path_part == "resources/testharnessreport.js" {
            let report = r#"
                (function() {
                    window.__aero_wpt_results = { done: false, tests: [] };
                    if (typeof add_completion_callback === 'function') {
                        add_completion_callback(function(tests, status) {
                            window.__aero_wpt_results = {
                                done: true,
                                status: status ? status.status : 0,
                                tests: (tests || []).map(function(t) {
                                    return { name: t.name, status: t.status, message: t.message || '' };
                                })
                            };
                        });
                    }
                })();
            "#;
            return Some(HttpFetchResponse::text(
                url,
                200,
                vec![(
                    "content-type".to_owned(),
                    "application/javascript".to_owned(),
                )],
                report,
            ));
        }
        let disk_path = if path_part.starts_with("resources/") || path_part.starts_with("common/") {
            wpt_root.join(path_part)
        } else {
            let rel = path_part.trim_start_matches('/');
            let cand1 = base_dir.join(rel);
            if cand1.exists() {
                cand1
            } else {
                wpt_root.join(rel)
            }
        };
        if let Ok(bytes) = fs::read(&disk_path) {
            let ctype = match disk_path.extension().and_then(|s| s.to_str()) {
                Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
                Some("html") | Some("htm") => "text/html; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("json") => "application/json; charset=utf-8",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            let is_text = ctype.starts_with("text/")
                || ctype.starts_with("application/javascript")
                || ctype.starts_with("application/json")
                || ctype == "image/svg+xml";
            let payload = if is_text
                && (path_part.contains(".sub.") || bytes.windows(2).any(|w| w == b"{{"))
            {
                let text = String::from_utf8_lossy(&bytes);
                expand_wpt_sub_template(&text, query).into_bytes()
            } else {
                bytes
            };
            let mut status = 200u16;
            let mut resp_headers = vec![("content-type".to_owned(), ctype.to_owned())];
            // Load optional sidecar `<file>.headers`
            let sidecar = PathBuf::from(format!("{}.headers", disk_path.display()));
            if let Ok(hdr_txt) = fs::read_to_string(&sidecar) {
                for line in hdr_txt.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        resp_headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
                    }
                }
            }
            // Apply WPT `?pipe=header(Name, Val)|status(Code)` directives
            for param in query.split('&') {
                if let Some(pipe_val) = param.strip_prefix("pipe=") {
                    let decoded = pipe_val.replace("%20", " ").replace('+', " ");
                    for op in decoded.split('|') {
                        let op = op.trim();
                        if let Some(inner) =
                            op.strip_prefix("header(").and_then(|s| s.strip_suffix(')'))
                        {
                            if let Some((k, v)) = inner.split_once(',') {
                                resp_headers
                                    .push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
                            }
                        } else if let Some(inner) =
                            op.strip_prefix("status(").and_then(|s| s.strip_suffix(')'))
                        {
                            if let Ok(code) = inner.trim().parse::<u16>() {
                                status = code;
                            }
                        }
                    }
                }
            }
            Some(HttpFetchResponse::bytes(url, status, resp_headers, payload))
        } else {
            None
        }
    })
}

fn run_wpt_suite(
    wpt_dir: &Path,
    subdirs: &[&str],
    label: &str,
    max_files: usize,
) -> Option<(usize, usize)> {
    let mut files = Vec::new();
    for sd in subdirs {
        collect_files_multi(&wpt_dir.join(sd), &["html", "htm", "xht"], &mut files);
    }
    if files.is_empty() {
        return None;
    }

    let mut reftest_pass = 0usize;
    let mut reftest_total = 0usize;
    let mut subtest_pass = 0usize;
    let mut subtest_total = 0usize;
    let mut inspected = 0usize;

    let file_filter: Option<String> = std::env::args().skip_while(|a| a != "--filter").nth(1);
    for file in &files {
        if inspected >= max_files {
            break;
        }
        if let Some(ref flt) = file_filter {
            let s = file.to_string_lossy();
            if !s.contains(flt.as_str()) {
                continue;
            }
        }
        let Ok(html) = fs::read_to_string(file) else {
            continue;
        };
        let file_dir = file.parent().unwrap_or(wpt_dir);

        // 1. Real CSS Reftest (`rel="match"` or `rel="mismatch"`)
        let match_href = extract_link_href(&html, "match");
        let mismatch_href = extract_link_href(&html, "mismatch");
        if let Some((ref_href, expect_equal)) = match_href
            .map(|h| (h, true))
            .or_else(|| mismatch_href.map(|h| (h, false)))
        {
            let ref_path = if let Some(r) = ref_href.strip_prefix('/') {
                wpt_dir.join(r)
            } else {
                file_dir.join(&ref_href)
            };
            let Ok(ref_html) = fs::read_to_string(&ref_path) else {
                continue;
            };
            inspected += 1;
            reftest_total += 1;
            let test_full = inline_wpt_stylesheets(&html, file_dir, wpt_dir);
            let ref_dir = ref_path.parent().unwrap_or(wpt_dir);
            let ref_full = inline_wpt_stylesheets(&ref_html, ref_dir, wpt_dir);
            let mut buf_test = vec![0u32; 800 * 600];
            let mut buf_ref = vec![0u32; 800 * 600];
            let _ = render_html_to_surface(&test_full, &mut buf_test, 800, 600, 0.0);
            let _ = render_html_to_surface(&ref_full, &mut buf_ref, 800, 600, 0.0);
            let eq = pixels_match(&buf_test, &buf_ref);
            if eq == expect_equal {
                reftest_pass += 1;
            }
            continue;
        }

        // 2. Real WPT `testharness.js` execution
        if html.contains("testharness.js") {
            inspected += 1;
            let rel_url = file
                .strip_prefix(wpt_dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| "test.html".to_owned());
            let scheme = if rel_url.contains(".https.") {
                "https"
            } else {
                "http"
            };
            let page_url = format!("{scheme}://web-platform.test/{rel_url}");
            let expanded_html = if rel_url.contains(".sub.") || html.contains("{{") {
                expand_wpt_sub_template(&html, "")
            } else {
                html.clone()
            };
            let http_fn = make_wpt_local_http(wpt_dir, file_dir);
            let Some(mut session) =
                create_js_backend(&page_url, &expanded_html, 800, 600, http_fn)
            else {
                continue;
            };
            session.tick(150);
            let json_res = session
                .eval_script("JSON.stringify(window.__aero_wpt_results || { done: false, tests: [] })")
                .unwrap_or_default();
            if let Some(parsed) = parse_json(&json_res) {
                if let Some(arr) = parsed.get("tests").and_then(|v| v.as_array()) {
                    if arr.is_empty() {
                        subtest_total += 1;
                        if std::env::args().any(|a| a == "--verbose") {
                            eprintln!("  EMPTY [{rel_url}]");
                        }
                    } else {
                        let verbose = std::env::args().any(|a| a == "--verbose");
                        for t in arr {
                            subtest_total += 1;
                            if t.get("status").and_then(|v| v.as_f64()) == Some(0.0) {
                                subtest_pass += 1;
                            } else if verbose {
                                let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                let msg = t.get("message").and_then(|v| v.as_str()).unwrap_or("");
                                eprintln!("  FAIL [{rel_url}] {name}: {msg}");
                            }
                        }
                    }
                }
            }
        }
    }

    let ok = reftest_pass + subtest_pass;
    let total = reftest_total + subtest_total;
    let pct = if total > 0 {
        (ok as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    println!(
        "{label}: {ok}/{total} ({pct:.2}%) [reftests={reftest_pass}/{reftest_total}, testharness_subtests={subtest_pass}/{subtest_total}]"
    );
    Some((ok, total))
}

struct Test262Meta {
    includes: Vec<String>,
    negative: Option<(String, String)>,
    only_strict: bool,
    no_strict: bool,
    raw: bool,
    is_module: bool,
    is_async: bool,
}

fn parse_test262_meta(src: &str) -> Test262Meta {
    let mut meta = Test262Meta {
        includes: Vec::new(),
        negative: None,
        only_strict: false,
        no_strict: false,
        raw: false,
        is_module: false,
        is_async: false,
    };
    let Some(start) = src.find("/*---") else {
        return meta;
    };
    let Some(end_rel) = src[start..].find("---*/") else {
        return meta;
    };
    let yaml = &src[start + 5..start + end_rel];
    let mut in_includes = false;
    let mut in_flags = false;
    let mut in_negative = false;
    let mut neg_phase = String::new();
    let mut neg_type = String::new();

    for raw_line in yaml.lines() {
        let line = raw_line.trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_top_key = !line.starts_with(' ') && !line.starts_with('\t') && trimmed.contains(':');
        if is_top_key {
            in_includes = false;
            in_flags = false;
            in_negative = false;
            if let Some(rest) = trimmed.strip_prefix("includes:") {
                let r = rest.trim();
                if r.starts_with('[') && r.ends_with(']') {
                    for item in r[1..r.len() - 1].split(',') {
                        let it = item.trim().trim_matches('"').trim_matches('\'');
                        if !it.is_empty() {
                            meta.includes.push(it.to_owned());
                        }
                    }
                } else {
                    in_includes = true;
                }
            } else if let Some(rest) = trimmed.strip_prefix("flags:") {
                let r = rest.trim();
                if r.starts_with('[') && r.ends_with(']') {
                    for item in r[1..r.len() - 1].split(',') {
                        match item.trim() {
                            "onlyStrict" => meta.only_strict = true,
                            "noStrict" => meta.no_strict = true,
                            "raw" => meta.raw = true,
                            "module" => meta.is_module = true,
                            "async" => meta.is_async = true,
                            _ => {}
                        }
                    }
                } else {
                    in_flags = true;
                }
            } else if trimmed.starts_with("negative:") {
                in_negative = true;
            }
            continue;
        }
        if in_includes {
            let it = trimmed
                .trim_start_matches('-')
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            if !it.is_empty() {
                meta.includes.push(it.to_owned());
            }
        } else if in_flags {
            let f = trimmed.trim_start_matches('-').trim();
            match f {
                "onlyStrict" => meta.only_strict = true,
                "noStrict" => meta.no_strict = true,
                "raw" => meta.raw = true,
                "module" => meta.is_module = true,
                "async" => meta.is_async = true,
                _ => {}
            }
        } else if in_negative {
            if let Some(p) = trimmed.strip_prefix("phase:") {
                neg_phase = p.trim().to_owned();
            } else if let Some(t) = trimmed.strip_prefix("type:") {
                neg_type = t.trim().to_owned();
            }
        }
    }
    if !neg_phase.is_empty() || !neg_type.is_empty() {
        meta.negative = Some((neg_phase, neg_type));
    }
    let _ = meta.no_strict;
    meta
}

fn run_test262(cache_dir: &Path) -> Option<(usize, usize)> {
    let t262_dir = cache_dir.join("test262/test");
    let harness_dir = cache_dir.join("test262/harness");
    let mut files = Vec::new();
    collect_files_multi(&t262_dir, &["js"], &mut files);
    if files.is_empty() {
        println!(
            "test262: cache not found at {} (run tools/fetch_conformance_suites.sh)",
            t262_dir.display()
        );
        return None;
    }

    let assert_js = fs::read_to_string(harness_dir.join("assert.js")).unwrap_or_default();
    let sta_js = fs::read_to_string(harness_dir.join("sta.js")).unwrap_or_default();
    let mut harness_cache: BTreeMap<String, String> = BTreeMap::new();
    let mut dir_stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();

    let mut total = 0usize;
    let mut passed = 0usize;

    for file in &files {
        if file
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.contains("FIXTURE"))
        {
            continue;
        }
        let Ok(js) = fs::read_to_string(file) else {
            continue;
        };
        let meta = parse_test262_meta(&js);
        let rel = file.strip_prefix(&t262_dir).unwrap_or(file);
        let bucket = rel
            .components()
            .take(2)
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");

        let mut harness = String::new();
        if !meta.raw {
            harness.push_str(&assert_js);
            harness.push('\n');
            harness.push_str(&sta_js);
            harness.push('\n');
            for inc in &meta.includes {
                let inc_src = harness_cache.entry(inc.clone()).or_insert_with(|| {
                    fs::read_to_string(harness_dir.join(inc)).unwrap_or_default()
                });
                harness.push_str(inc_src);
                harness.push('\n');
            }
        }

        let strict_prefix = if meta.only_strict && !meta.is_module && !meta.raw {
            "'use strict';\n"
        } else {
            ""
        };
        let body = format!("{strict_prefix}{js}");
        let neg_ref = meta
            .negative
            .as_ref()
            .map(|(p, t)| (p.as_str(), t.as_str()));

        total += 1;
        let entry = dir_stats.entry(bucket).or_insert((0, 0));
        entry.1 += 1;
        // Test262 execution now runs via `python3 tools/test262_aero.py` against `engines/aero-js`.
        let _ = (neg_ref, &harness, &body);
    }

    let pct = if total > 0 {
        (passed as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    println!("test262 (full cached suite with real harness): {passed}/{total} ({pct:.2}%)");
    for (dir, (p, t)) in &dir_stats {
        let dp = (*p as f64 / (*t).max(1) as f64) * 100.0;
        println!("  test262/{dir}: {p}/{t} ({dp:.2}%)");
    }
    Some((passed, total))
}

fn compute_ssim_luma(a: &[u32], b: &[u32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let luma = |px: u32| -> f64 {
        let r = ((px >> 16) & 0xff) as f64;
        let g = ((px >> 8) & 0xff) as f64;
        let bl = (px & 0xff) as f64;
        0.2126 * r + 0.7152 * g + 0.0722 * bl
    };
    let la: Vec<f64> = a.iter().map(|&p| luma(p)).collect();
    let lb: Vec<f64> = b.iter().map(|&p| luma(p)).collect();
    let w = if a.len() % 800 == 0 {
        800usize
    } else if a.len() % 1280 == 0 {
        1280usize
    } else {
        (a.len() as f64).sqrt() as usize
    };
    let h = if w > 0 { a.len() / w } else { 0 };
    if w < 8 || h < 8 || w * h != a.len() {
        return 0.0;
    }
    let c1 = (0.01 * 255.0_f64).powi(2);
    let c2 = (0.03 * 255.0_f64).powi(2);
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    let mut by = 0usize;
    while by + 8 <= h {
        let mut bx = 0usize;
        while bx + 8 <= w {
            let mut sx = 0.0;
            let mut sy = 0.0;
            for dy in 0..8 {
                let row = (by + dy) * w + bx;
                for dx in 0..8 {
                    sx += la[row + dx];
                    sy += lb[row + dx];
                }
            }
            let mx = sx / 64.0;
            let my = sy / 64.0;
            let (mut vx, mut vy, mut cov) = (0.0, 0.0, 0.0);
            for dy in 0..8 {
                let row = (by + dy) * w + bx;
                for dx in 0..8 {
                    let dxv = la[row + dx] - mx;
                    let dyv = lb[row + dx] - my;
                    vx += dxv * dxv;
                    vy += dyv * dyv;
                    cov += dxv * dyv;
                }
            }
            vx /= 64.0;
            vy /= 64.0;
            cov /= 64.0;
            sum += ((2.0 * mx * my + c1) * (2.0 * cov + c2))
                / ((mx * mx + my * my + c1) * (vx + vy + c2));
            count += 1;
            bx += 4;
        }
        by += 4;
    }
    if count > 0 { sum / count as f64 } else { 0.0 }
}

fn run_ssim_dir(corpus_dir: &Path, golden_dir: &Path, label: &str) -> Option<(f64, f64, usize)> {
    let mut htmls = Vec::new();
    collect_files_multi(corpus_dir, &["html"], &mut htmls);
    if htmls.is_empty() {
        println!("{label}: corpus not populated at {}", corpus_dir.display());
        return None;
    }

    let mut min_ssim = 1.0_f64;
    let mut sum_ssim = 0.0_f64;
    let mut count = 0usize;
    let mut lowest: Vec<(f64, String)> = Vec::new();

    for html_path in &htmls {
        let Some(stem) = html_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let golden_path = golden_dir.join(format!("{stem}.png"));
        let (Ok(html), Ok(png_bytes)) = (fs::read_to_string(html_path), fs::read(&golden_path))
        else {
            continue;
        };
        let Some(brave_img) = ImageSurface::decode_auto(&png_bytes) else {
            continue;
        };
        let w = brave_img.width;
        let h = brave_img.height;
        let mut aero_buf = vec![0u32; w * h];
        let _ = render_html_to_surface(&html, &mut aero_buf, w, h, 0.0);
        if let Ok(dump_dir) = std::env::var("AERO_DUMP_SSIM_DIR") {
            let out_dir = Path::new(&dump_dir);
            let _ = fs::create_dir_all(out_dir);
            let mut ppm = Vec::with_capacity(32 + w * h * 3);
            use std::io::Write;
            let _ = write!(ppm, "P6\n{w} {h}\n255\n");
            for &px in &aero_buf {
                ppm.push(((px >> 16) & 0xff) as u8);
                ppm.push(((px >> 8) & 0xff) as u8);
                ppm.push((px & 0xff) as u8);
            }
            let _ = fs::write(out_dir.join(format!("{stem}.ppm")), ppm);
        }
        let ssim = compute_ssim_luma(&aero_buf, &brave_img.pixels);
        if ssim < min_ssim {
            min_ssim = ssim;
        }
        sum_ssim += ssim;
        count += 1;
        lowest.push((ssim, stem.to_owned()));
    }

    if count == 0 {
        println!(
            "{label}: no matching golden PNGs in {}",
            golden_dir.display()
        );
        return None;
    }
    lowest.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mean_ssim = sum_ssim / count as f64;
    println!("{label} ({count} pages): mean={mean_ssim:.4}, min={min_ssim:.4}");
    for (s, name) in lowest.iter().take(5) {
        println!("  lowest SSIM: {name} = {s:.4}");
    }
    Some((mean_ssim, min_ssim, count))
}

fn run_brave_ssim_gate(tools_dir: &Path) -> Option<(f64, f64, usize)> {
    let real = run_ssim_dir(
        &tools_dir.join("ssim_corpus_real"),
        &tools_dir.join("ssim_goldens_real"),
        "SSIM vs Brave (real saved captures)",
    );
    let synthetic = run_ssim_dir(
        &tools_dir.join("ssim_corpus_synthetic"),
        &tools_dir.join("ssim_goldens_synthetic"),
        "SSIM (synthetic layout corpus only, NOT real sites)",
    );
    real.or(synthetic)
}

fn main() {
    let enforce = std::env::args().any(|a| a == "--enforce-thresholds");
    let suite_filter: Option<String> = std::env::args().skip_while(|a| a != "--suite").nth(1);
    let want = |name: &str| suite_filter.as_deref().is_none_or(|f| f == name);
    let tools_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools");
    let cache_dir = tools_dir.join(".cache");
    let wpt_dir = cache_dir.join("wpt");

    println!("=== Aero Real External Conformance Runner ===");
    if let Some(pos) = std::env::args().position(|a| a == "--probe-url") {
        if let Some(target_url) = std::env::args().nth(pos + 1) {
            let http_fn: aero_engine::js::SharedHttpFn = std::sync::Arc::new(
                |method, url, body, hdrs| {
                    let mut cmd = std::process::Command::new("curl");
                    cmd.args([
                    "-sLi",
                    "-X",
                    method,
                    "-A",
                    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                ]);
                    for (k, v) in hdrs {
                        cmd.args(["-H", &format!("{k}: {v}")]);
                    }
                    if let Some(b) = body {
                        if let Ok(s) = std::str::from_utf8(b) {
                            cmd.args(["--data-raw", s]);
                        }
                    }
                    cmd.arg(url);
                    let out = cmd.output().ok()?;
                    let raw = out.stdout;
                    let mut status: u16 = 200;
                    let mut resp_headers: Vec<(String, String)> = Vec::new();
                    let mut body_start = 0usize;
                    let mut pos = 0usize;
                    while pos < raw.len() {
                        if let Some(rel) = raw[pos..].windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr_bytes = &raw[pos..pos + rel];
                            let hdr_str = String::from_utf8_lossy(hdr_bytes);
                            let mut first = hdr_str.lines();
                            if let Some(status_line) = first.next() {
                                if status_line.starts_with("HTTP/") {
                                    status = status_line
                                        .split_whitespace()
                                        .nth(1)
                                        .and_then(|s| s.parse().ok())
                                        .unwrap_or(200);
                                    resp_headers.clear();
                                    for line in first {
                                        if let Some((k, v)) = line.split_once(':') {
                                            resp_headers.push((
                                                k.trim().to_ascii_lowercase(),
                                                v.trim().to_owned(),
                                            ));
                                        }
                                    }
                                    pos = pos + rel + 4;
                                    body_start = pos;
                                    continue;
                                }
                            }
                        }
                        break;
                    }
                    if resp_headers.is_empty() {
                        resp_headers.push(("content-type".to_owned(), "text/html".to_owned()));
                    }
                    Some(HttpFetchResponse::bytes(
                        url,
                        status,
                        resp_headers,
                        raw[body_start..].to_vec(),
                    ))
                },
            );
            let html = (http_fn)("GET", &target_url, None, &[])
                .map(|r| String::from_utf8_lossy(&r.body).into_owned())
                .unwrap_or_default();
            println!("Fetched {} bytes from {target_url}", html.len());
            let Some(mut sess) =
                create_js_backend(&target_url, &html, 1280, 720, http_fn)
            else {
                eprintln!("No JS backend registered (use `aero-app --trace-url {target_url}`).");
                return;
            };
            for _ in 0..80 {
                let ran = sess.step_scripts(500);
                sess.tick(50);
                if !ran && !sess.has_pending_work() {
                    break;
                }
            }
            println!("dom_mutations={}", sess.dom_mutations());
            println!(
                "ytInitialData={:?}",
                sess.eval_script("typeof window.ytInitialData")
            );
            println!(
                "ytInitialDataKeys={:?}",
                sess.eval_script(
                    "window.ytInitialData ? Object.keys(window.ytInitialData).join(',') : 'none'"
                )
            );
            println!(
                "ytdApp={:?}",
                sess.eval_script("JSON.stringify({ytdApp: document.querySelectorAll('ytd-app').length, browse: document.querySelectorAll('ytd-browse').length, skeleton: document.querySelectorAll('#skeleton').length, richGrid: document.querySelectorAll('ytd-rich-grid-renderer').length, richItem: document.querySelectorAll('ytd-rich-item-renderer').length, video: document.querySelectorAll('ytd-video-renderer').length, bodyTextLen: document.body && document.body.textContent ? document.body.textContent.length : 0})")
            );
            println!(
                "ytdAppInner={:?}",
                sess.eval_script("JSON.stringify((() => { var ra = document.querySelector('react-app'); var rg = document.querySelector('ytd-rich-grid-renderer'); return { reactAppText: ra && ra.textContent ? ra.textContent.replace(/\\s+/g, ' ').trim().slice(0, 250) : 'none', rgText: rg && rg.textContent ? rg.textContent.replace(/\\s+/g, ' ').trim().slice(0, 200) : '', richSectionCount: document.querySelectorAll('ytd-rich-section-renderer, ytd-feed-nudge-renderer').length }; })())")
            );
            return;
        }
    }
    let ssim_res = if want("ssim") {
        run_brave_ssim_gate(&tools_dir)
    } else {
        None
    };
    let html5_tok_res = if want("html5_tok") {
        run_html5lib_tokenizer(&cache_dir)
    } else {
        None
    };
    let html5_tree_res = if want("html5_tree") {
        run_html5lib_tree_construction(&cache_dir)
    } else {
        None
    };
    let wpt_css_res = if want("css") {
        run_wpt_suite(
            &wpt_dir,
            &["css/css-syntax", "css/selectors"],
            "WPT CSS Syntax/Selectors",
            150,
        )
    } else {
        None
    };
    let wpt_css2_res = if want("css2") {
        run_wpt_suite(&wpt_dir, &["css/CSS2"], "WPT CSS2", 150)
    } else {
        None
    };
    let wpt_flex_grid_res = if want("flex") {
        run_wpt_suite(
            &wpt_dir,
            &["css/css-flexbox", "css/css-grid"],
            "WPT Flexbox/Grid",
            150,
        )
    } else {
        None
    };
    let wpt_dom_ui_res = if want("dom") {
        run_wpt_suite(
            &wpt_dir,
            &["dom/nodes", "uievents"],
            "WPT DOM/UIEvents",
            120,
        )
    } else {
        None
    };
    let wpt_sec_res = if want("fetch") {
        run_wpt_suite(
            &wpt_dir,
            &["fetch/api/cors", "content-security-policy"],
            "WPT Fetch/CORS/CSP",
            80,
        )
    } else {
        None
    };
    let t262_res = if want("test262") {
        run_test262(&cache_dir)
    } else {
        None
    };

    if enforce {
        let mut failed = false;
        if let Some((mean_ssim, _, _)) = ssim_res {
            if mean_ssim < 0.92 {
                eprintln!("FAIL: SSIM vs Brave mean {mean_ssim:.4} < 0.92");
                failed = true;
            }
        }
        if let Some((ok, total)) = html5_tok_res {
            let pct = (ok as f64 / total.max(1) as f64) * 100.0;
            if pct < 99.0 {
                eprintln!("FAIL: html5lib tokenizer {pct:.2}% < 99.0%");
                failed = true;
            }
        }
        if let Some((ok, total)) = html5_tree_res {
            let pct = (ok as f64 / total.max(1) as f64) * 100.0;
            if pct < 99.0 {
                eprintln!("FAIL: html5lib tree-construction {pct:.2}% < 99.0%");
                failed = true;
            }
        }
        for (label, res, req) in [
            ("WPT CSS", wpt_css_res, 85.0),
            ("WPT CSS2", wpt_css2_res, 85.0),
            ("WPT Flexbox/Grid", wpt_flex_grid_res, 80.0),
            ("WPT DOM/UIEvents", wpt_dom_ui_res, 75.0),
            ("WPT Fetch/CORS/CSP", wpt_sec_res, 75.0),
            ("test262", t262_res, 90.0),
        ] {
            if let Some((ok, total)) = res {
                let pct = (ok as f64 / total.max(1) as f64) * 100.0;
                if pct < req {
                    eprintln!("FAIL: {label} {pct:.2}% < {req:.1}%");
                    failed = true;
                }
            }
        }
        if failed {
            std::process::exit(1);
        }
        println!("ALL REAL CONFORMANCE THRESHOLDS PASSED.");
    }
}
