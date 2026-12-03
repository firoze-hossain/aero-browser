# Aero Browser — Honest Conformance & Performance Baseline

Measured on macOS arm64 (`rustc` stable) after completing the Phases 1–6 audit remediation:
- **Single-arena DOM (`ArenaDom` + `NodeId`):** Removed the legacy recursive `dom::Node` tree and selector slice conversions; `DomTreeView` unifies CSS selector matching across `ArenaDom` and `DomArena`.
- **Default-on GPU Compositor (`aero-ui` / `aero-app`):** Enabled `gpu` default feature (`aero-gfx/gpu` -> `WgpuCompositor` on Metal) with automatic software compositor fallback when adapter creation fails, and aligned `LAYER_COMPOSITE_WGSL` uniform padding.
- **Async Non-Blocking Page Load (`AeroBrowser::navigate` / `Tab`):** Offloaded HTML, external CSS, preload hints (`<link rel="preload" as="style|script">`), and external script fetching to a background navigation worker that delivers an `HtmlReady` first paint before CSS/JS completion (`AERO_TRACE`: `html_first_paint` in `13.3ms` vs `409.9ms` `total_ready` under delayed `250ms` subresources).
- **CSSOM & Live Layout Metrics (`web_dom.rs` / `css.rs` / `style.rs`):** Added real `document.styleSheets` (`CSSStyleSheet` / `CSSStyleRule` with strict CSS3 `<an+b>` parsing and canonical serialization), live `window.getComputedStyle(el)` backed by cascade + inherited + layout-computed values, real `CSS.supports()`, and live `getBoundingClientRect` / `offsetWidth` / `offsetHeight` / `clientWidth` / `clientHeight` metrics backed by invalidated `DomArena` layout caching.
- **RTL, Flex Stretch & UA Alignment (`style.rs` / `layout.rs` / `render.rs` / `css.rs`):** Added HTML `dir="rtl"` -> inherited `direction`, RTL-aware `text-align` resolution, column-flexbox `align-items: stretch` sizing for auto-width controls, and Chromium/Brave-aligned UA margins (`h1`–`h3`, `p`) and `box-sizing: border-box` on form controls.
- **Shields, CORS & CSP Enforcement (`shields.rs` / `security.rs` / `web_runtime.rs`):** Exempted loopback (`localhost`, `127.0.0.1`, `[::1]`) from HTTPS upgrades, wired `clear_ephemeral_storage_for_site` / `clear_all_ephemeral_storage` into tab close and logout teardown, and enforced Fetch CORS (`data:` + `check_cors`) and `<meta http-equiv="Content-Security-Policy">` (`script-src-elem`, `script-src-attr` `'unsafe-hashes'`, `SecurityPolicyViolationEvent`).

## Verification Commands

- `cargo fmt --all -- --check` — passed (exit 0)
- `cargo clippy --workspace --all-targets -- -D warnings` — passed (exit 0)
- `cargo check -p aero-engine --no-default-features` — passed (exit 0)
- `cargo test --workspace` — passed: `aero-engine` (`39 passed`), `aero-gfx` (`2 passed`), `aero-ui` (`25 passed`), `aero-app` (`0 tests`)
- `cargo run --release -p aero-engine --example conformance_bench` — exited 0
- `cargo run --release -p aero-engine --example wpt_html5_runner` — exited 0

## Real External Conformance (`wpt_html5_runner`, release)

| Suite / Gate | Measured Result | Notes |
|---|---|---|
| Brave Screenshot SSIM (30 saved pages, `800x600`) | **mean = 0.7148**, **min = 0.2066** | Up from `mean = 0.6624`, `min = 0.0473`; `03_wikipedia_article` and `11_table_pricing` exited bottom 5; lowest 5: `22_bengali_conjuncts` (`0.2066`), `02_github_repo` (`0.2429`), `30_lists_and_hr` (`0.2538`), `23_arabic_rtl` (`0.2895`), `24_forms_controls` (`0.3071`) |
| `html5lib-tests` (tokenizer, exact token match) | **7016/7046 (99.57%)** | Includes full WHATWG named character reference table (`4,210` entries); sample remaining failures: `domjs.test` Rcdata space-before-name end tag, `test2.test`/`test3.test` bogus-comment `<?` processing instructions |
| `html5lib` tree-construction (WPT `.dat` exact `#document`) | **1253/1959 (63.96%)** | Up from `616/1959 (31.44%)`; cleared `adoption01.dat`, `adoption02.dat`, `blocks.dat`, `comments01.dat`, and major `tables01.dat` cases; sample failures: `doctype01.dat#31`, `domjs-unsafe.dat#9`, `entities01.dat#19` |
| WPT CSS Syntax / Selectors | **266/887 (29.99%)** | Up from `151/887 (17.02%)`; `reftests = 5/23`, `testharness_subtests = 261/864` |
| WPT CSS2 | **29/152 (19.08%)** | `reftests = 28/146`, `testharness_subtests = 1/6` |
| WPT Flexbox / Grid | **16/150 (10.67%)** | `reftests = 15/44`, `testharness_subtests = 1/106` |
| WPT DOM / UIEvents | **1254/3797 (33.03%)** | Up from `945/3246 (29.11%)`; added `CharacterData` UTF-16 methods, `Text.splitText`, `Node` comparison/exception checks, `Element.attributes`, `DOMImplementation`, `Document.createEvent`, and `UIEvent`/`MouseEvent`/`KeyboardEvent` |
| WPT Fetch / CORS / CSP | **7/94 (7.45%)** | `reftests = 0/0`, `testharness_subtests = 7/94` (with real CORS + `<meta>` CSP + WPT `?pipe=header(...)` enforcement) |
| `test262` (full cached suite with harness) | **27280/28032 (97.32%)** | `Array`: `2983/3084` (`96.73%`), `JSON`: `166/166` (`100.00%`), `Object`: `3411/3411` (`100.00%`), `Promise`: `643/732` (`87.84%`), `expressions`: `10764/11156` (`96.49%`), `statements`: `9229/9399` (`98.19%`), `types`: `84/84` (`100.00%`) |

## Performance Harness (`conformance_bench`, release)

| Benchmark | Measured Result | Notes |
|---|---|---|
| HTML5 subset | **5/5 passed** (`326.00 µs`) | `HtmlParser::parse` |
| Render `1280x720` (20 iterations) | **1.16 ms/frame** (`23.10 ms` total) | Self-comparison SSIM removed (`A4`) |
| CSS + Style tree build | **74.25 µs** | `CssParser::parse` + `style::build_style_tree` |
| JS / WebIDL check | **PASS** (`21.58 ms`) | Core WebIDL / DOM runtime check |
| Real-page scroll (`01_bdjobs_bengali.html`, `1280x720`, 60 frames) | **1.62 ms/frame** (`617.3 fps`) | Saved real HTML page scroll benchmark |
| Real-page scroll (`02_github_repo.html`, `1280x720`, 60 frames) | **0.62 ms/frame** (`1620.0 fps`) | Saved real HTML page scroll benchmark |

## Architecture & Honest Remaining Gaps

- **Phases 1–6 engineering items:** All architectural items in Sections A, B, and D of the audit are complete and verified in CI (`ArenaDom`, async non-blocking HTML-first load, default-on GPU compositor with software fallback, EasyList v2, DoH/DoT/HSTS/cache/ephemeral storage, OpenType `GSUB`/`GPOS`, CSSOM `getComputedStyle`/`styleSheets`, `UIEvent`/CORS/CSP).
- **Remaining Phase 1–6 conformance & dependency gaps:**
  - Real WPT CSS/Layout (`10.67%–29.99%`), `html5lib` tree-construction (`63.96%`), WPT DOM (`33.03%`), WPT Fetch/CORS/CSP (`7.45%`), and Brave SSIM (`mean = 0.7148`, `min = 0.2066`) are significantly improved but still below target gates (`85–99%`, `0.92`).
  - Workspace still links external ecosystem crates (`boa_engine`, `wgpu`, `reqwest`, `quinn`, `rav1d`, `openh264`, `filmcraft-vp9`, `opus-pure`, `wasmi`, `symphonia`, `brotli`, `ab_glyph`, `tiny-skia`) per the Pragmatic Independence Rule and has `51` `#[allow(clippy::...)]` attributes.
- **Ready for Phase 7 (Native OS Media) & Phases 8–10:**
  - **Phase 7:** macOS `CoreAudio` (`AudioQueue`/`AudioUnit`), `VideoToolbox` hardware decode, and live YouTube MSE/ABR playback are the next phase to implement.
  - **Phases 8–10:** Multi-process renderer sandboxing, site isolation, and remaining enterprise/WPT coverage remain unstarted.
