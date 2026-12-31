# Aero Browser — Ground-Truth Gates Report

- **Commit**: `4c0992d`
- **Generated At**: 2026-12-31 12:27:53 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `input_events_battery` | PASS | 1 passed, 0 failed (29/29 Chromium events) | 29/29 Chromium events |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | PASS | 3895/4094 (95.1%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=62ms, loop3e7_let=79ms, fib35=517ms, map5e5=1239ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=33/50, mean_ssim=0.5176, blank=20, top25_js_err=13, median_tti=8387.1ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.76 | 0.94 | 17114 | 0 |  |
| `02_github_home` | yes | 0.6241 | 0.98 | 0.75 | 22128 | 0 |  |
| `03_github_repo` | yes | 0.4455 | 0.72 | 0.08 | 18517 | 0 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 17387 | 2 | async timer: [object Object] |
| `05_x` | no (missing_chromium_golden) | 0.0000 | 0.92 | 1.00 | 16547 | 0 |  |
| `06_facebook` | yes | 0.2965 | 0.01 | 0.02 | 11364 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3724 | 0.81 | 0.65 | 11704 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 3308 | 1 | https://www.amazon.com/:1: UnhandledPromiseRejection: Error: Invalid key paramet |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 361 | 0 |  |
| `10_bdjobs` | yes | 0.2072 | 0.02 | 0.01 | 21359 | 0 |  |
| `11_bbc` | yes | 0.7068 | 0.89 | 0.38 | 21616 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (blank_chromium_golden) | 0.0000 | 0.76 | 1.00 | 12780 | 2 | https://edition.cnn.com/:734: SyntaxError (734:210615): expected RBrace, got Ide |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1975 | 2 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.3979 | 0.68 | 0.64 | 5061 | 3 | https://platform.linkedin.com/litms/utag/homepage-guest-frontend/utag.js?cb=1798 |
| `15_netflix_login` | yes | 0.1313 | 0.97 | 0.07 | 14441 | 2 | https://assets.nflxext.com/web/ffe/wp/ui/clcs/login/client.96e3610c8748a3c266ba. |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 1700 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.86 | 0.98 | 3648 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 14896 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: value |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 24043 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 5129 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 9851 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.40 | 0.93 | 5928 | 0 |  |
| `23_prothom_alo` | yes | 0.2514 | 0.72 | 0.49 | 3731 | 2 | https://www.prothomalo.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `24_daraz` | yes | 0.3121 | 0.40 | 0.10 | 11740 | 4 | https://g.lazcdn.com/g/lazada-search-fe/lzd-searchbox/0.4.28/index.js:1: TypeErr |
| `25_pathao` | yes | 0.4479 | 0.88 | 0.02 | 4786 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 8904 | 30 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1450 | 2 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 11011 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 10708 | 0 |  |
| `30_hacker_news` | yes | 0.6589 | 0.16 | 0.17 | 2536 | 0 |  |
| `31_rust_lang` | yes | 0.4695 | 0.61 | 0.51 | 16265 | 0 |  |
| `32_docs_rs` | yes | 0.6400 | 0.80 | 0.81 | 2973 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 5618 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 7771 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7993 | 0.91 | 0.89 | 291 | 0 |  |
| `36_pypi` | yes | 0.4313 | 0.21 | 0.11 | 7040 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 3738 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 16553 | 0 |  |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 8125 | 0 |  |
| `40_netlify` | yes | 0.3759 | 0.95 | 0.18 | 19302 | 4 | https://www.netlify.com/:1: UnhandledPromiseRejection: Error: Pagefind: WASM Err |
| `41_openai` | no (blank_chromium_golden) | 0.0000 | 0.53 | 1.00 | 12321 | 0 |  |
| `42_anthropic` | yes | 0.4677 | 0.49 | 0.53 | 8649 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 19903 | 1 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6448 | 0.52 | 0.76 | 6443 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 26143 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.4183 | 0.52 | 0.27 | 5768 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 4643 | 2 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.2046 | 0.17 | 0.14 | 3616 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3634 | 0.02 | 0.02 | 4863 | 0 |  |
| `50_medium` | yes | 0.6268 | 0.90 | 0.65 | 6226 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
