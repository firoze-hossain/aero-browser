# Aero Browser — Ground-Truth Gates Report

- **Commit**: `fa2f089`
- **Generated At**: 2026-12-31 00:51:19 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | PASS | 3896/4094 (95.2%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=47ms, loop3e7_let=73ms, fib35=376ms, map5e5=795ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=32/50, mean_ssim=0.5037, blank=21, top25_js_err=11, median_tti=7372.2ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.76 | 0.94 | 16416 | 0 |  |
| `02_github_home` | yes | 0.6241 | 0.98 | 0.75 | 22128 | 0 |  |
| `03_github_repo` | yes | 0.4455 | 0.72 | 0.08 | 18517 | 0 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 10472 | 2 | async timer: [object Object] |
| `05_x` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `06_facebook` | yes | 0.2965 | 0.01 | 0.02 | 7810 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3724 | 0.81 | 0.65 | 11704 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1971 | 0 |  |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 313 | 0 |  |
| `10_bdjobs` | yes | 0.1632 | 0.02 | 0.01 | 15538 | 0 |  |
| `11_bbc` | yes | 0.7068 | 0.89 | 0.38 | 17395 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 2156 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.3979 | 0.68 | 0.64 | 4903 | 3 | https://platform.linkedin.com/litms/utag/homepage-guest-frontend/utag.js?cb=1798 |
| `15_netflix_login` | yes | 0.1313 | 0.97 | 0.07 | 10773 | 2 | https://assets.nflxext.com/web/ffe/wp/ui/clcs/login/client.96e3610c8748a3c266ba. |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 1491 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.86 | 0.98 | 2417 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 8401 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: value |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 14762 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 7267 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 13079 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.40 | 0.93 | 2808 | 0 |  |
| `23_prothom_alo` | yes | 0.2514 | 0.72 | 0.49 | 4693 | 2 | https://www.prothomalo.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `24_daraz` | yes | 0.3121 | 0.40 | 0.10 | 12968 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4479 | 0.88 | 0.02 | 4199 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 9600 | 29 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1374 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 12046 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 11233 | 0 |  |
| `30_hacker_news` | yes | 0.6628 | 0.16 | 0.17 | 2145 | 0 |  |
| `31_rust_lang` | yes | 0.4695 | 0.61 | 0.51 | 17647 | 0 |  |
| `32_docs_rs` | yes | 0.6491 | 0.80 | 0.81 | 2052 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 11452 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 6150 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7438 | 0.91 | 0.89 | 1571 | 0 |  |
| `36_pypi` | yes | 0.4311 | 0.21 | 0.11 | 5982 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 4521 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 16553 | 0 |  |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 7477 | 0 |  |
| `40_netlify` | yes | 0.3715 | 0.89 | 0.18 | 18361 | 4 | https://www.netlify.com/:1: UnhandledPromiseRejection: Error: Pagefind: WASM Err |
| `41_openai` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `42_anthropic` | yes | 0.4679 | 0.49 | 0.53 | 5552 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 17141 | 1 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6448 | 0.52 | 0.76 | 6399 | 0 |  |
| `45_archive_org` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `46_mozilla` | yes | 0.4183 | 0.52 | 0.27 | 4143 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 2164 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.2046 | 0.17 | 0.14 | 4670 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3634 | 0.02 | 0.02 | 8213 | 0 |  |
| `50_medium` | yes | 0.6268 | 0.90 | 0.65 | 5222 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
