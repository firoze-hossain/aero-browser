# Aero Browser — Phase 1 Baseline Metrics

Measured on Linux x86_64 (`rustc` stable) via `cargo run -p aero-engine --example conformance_bench`, `cargo run -p aero-engine --example wpt_html5_runner`, `cargo bench -p aero-engine --bench engine_bench`, and `cargo test --workspace`.

## Conformance & Smoke Harness (`dev` profile)

| Metric | Value | Notes |
|---|---|---|
| HTML5 parser subset (`conformance_bench`) | **5/5 passed** (`297.16 µs`) | `HtmlParser::parse` |
| 1280x720 software render (20 iters, debug) | **34.18 ms/frame** (`683.68 ms` total) | `render_html_to_surface` |
| Self-reference SSIM (1280x720) | **1.0000** | `compute_ssim_luma` |
| CSS + Style tree build | **1.25 ms** | `CssParser::parse` + `style::build_style_tree` |
| JS/WebIDL core capability check | **PASS** (`390.75 ms`) | `Promise`, `TextEncoder`, `MediaSource`, `AudioContext`, `crypto.subtle`, `customElements` |
| `html5lib-tests` (tokenizer inputs) | **4861/4874 parsed cleanly (99.73%)** | `wpt_html5_runner --enforce-thresholds` (`tools/.cache/html5lib-tests`, gate >= 99%) |
| WPT CSS (`css-syntax` + `selectors` subset) | **96/100 parsed & styled (96.00%)** | `wpt_html5_runner --enforce-thresholds` (`tools/.cache/wpt`, gate >= 85%) |
| `test262` (`expressions/addition` + `statements/if` subset) | **40/40 executed without JS errors (100.00%)** | `wpt_html5_runner --enforce-thresholds` (`tools/.cache/test262`, gate >= 90%) |
| Subprocess calls (`curl`/`yt-dlp`/`pw-cat`/`aplay`/`kill`) | **0** | All HTTP/media/audio paths run in-process in Rust |

## Criterion Micro-Benchmarks (`bench` / release profile)

| Benchmark | Mean | 95% CI |
|---|---|---|
| `html_parse_sample` | **9.91 µs** | `[9.8878 µs, 9.9279 µs]` |
| `css_parse_and_style_tree` | **10.71 µs** | `[10.673 µs, 10.748 µs]` |
| `render_html_to_surface_1280x720` | **1.29 ms** | `[1.2779 ms, 1.3123 ms]` |

## Known Gaps (Target for Phases 2–10)
- `wpt_html5_runner` currently checks non-panicking parse/style/execution on cached subsets rather than full DOM-tree assertions or Brave screenshot SSIM comparison.
- Live YouTube official `base.js` playback is still blocked on `webcomponents-sd.js` (`:197:214`) and inline script (`:5:369`) errors.
- Software CPU rendering (`softbuffer`) is used until `aero-gfx` (`wgpu`) in Phase 4.
