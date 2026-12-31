# Aero Browser — Ground-Truth Gates Report

- **Commit**: `37e145e`
- **Generated At**: 2026-12-31 13:21:46 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | fetchfix 26/26 + bridge 4 passed, 0 failed | fetchfix 26/26, 0 failed |
| `cssbat` | PASS | 1 passed, 0 failed | 0 failed |
| `input_events_battery` | PASS | 1 passed, 0 failed (29/29 Chromium events) | 29/29 Chromium events |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | PASS | 3898/4094 (95.2%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=51ms, loop3e7_let=74ms, fib35=341ms, map5e5=1054ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=43/50, mean_ssim=0.5259, blank=19, top25_js_err=14, median_tti=3955.9ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.94 | 0.94 | 15400 | 2 | https://www.youtube.com/:1: UnhandledPromiseRejection: TypeError: 'getPlayerProm |
| `02_github_home` | yes | 0.7274 | 0.74 | 0.75 | 14467 | 0 |  |
| `03_github_repo` | yes | 0.6469 | 0.08 | 0.08 | 17370 | 0 |  |
| `04_gmail_login` | yes | 0.8441 | 0.49 | 0.61 | 6946 | 2 | async timer: [object Object] |
| `05_x` | yes | 0.7127 | 0.92 | 0.80 | 3199 | 1 | https://abs.twimg.com/x-web/x-web/entry-client-logged-out-cb75b352e065c.js:1: Re |
| `06_facebook` | yes | 0.2965 | 0.01 | 0.02 | 10088 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3724 | 0.81 | 0.65 | 8862 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.91 | 782 | 1 | https://www.amazon.com/:1: UnhandledPromiseRejection: Error: Invalid key paramet |
| `09_reddit` | yes | 0.3633 | 0.98 | 0.30 | 196 | 0 |  |
| `10_bdjobs` | yes | 0.1624 | 0.02 | 0.01 | 9870 | 0 |  |
| `11_bbc` | yes | 0.7068 | 0.89 | 0.38 | 12477 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | yes | 0.3421 | 0.98 | 0.45 | 15652 | 2 | https://edition.cnn.com/:1: Error: Cannot find module piano-newsletter.legacy |
| `13_stackoverflow` | yes | 0.3882 | 1.00 | 0.01 | 1429 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.6116 | 0.02 | 0.64 | 4349 | 0 |  |
| `15_netflix_login` | yes | 0.1313 | 0.97 | 0.07 | 10432 | 2 | https://assets.nflxext.com/web/ffe/wp/ui/clcs/login/client.96e3610c8748a3c266ba. |
| `16_google_search` | yes | 0.6199 | 1.00 | 0.06 | 810 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.86 | 0.98 | 2296 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 3762 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: value |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 13201 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 4363 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 4750 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.40 | 0.92 | 2450 | 0 |  |
| `23_prothom_alo` | yes | 0.2541 | 0.71 | 0.49 | 2297 | 2 | https://www.prothomalo.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `24_daraz` | yes | 0.3121 | 0.40 | 0.10 | 5301 | 4 | https://g.lazcdn.com/g/lazada-search-fe/lzd-searchbox/0.4.28/index.js:1: TypeErr |
| `25_pathao` | yes | 0.4479 | 0.88 | 0.02 | 2159 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | yes | 0.3276 | 0.06 | 0.05 | 10483 | 22 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.93 | 457 | 2 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 5517 | 0 |  |
| `29_geeksforgeeks` | yes | 0.5728 | 0.01 | 0.35 | 5175 | 0 |  |
| `30_hacker_news` | yes | 0.6593 | 0.16 | 0.17 | 1987 | 0 |  |
| `31_rust_lang` | yes | 0.4695 | 0.61 | 0.51 | 11828 | 0 |  |
| `32_docs_rs` | yes | 0.6538 | 0.81 | 0.81 | 1856 | 0 |  |
| `33_crates_io` | yes | 0.5006 | 1.00 | 0.03 | 2371 | 1 | https://crates.io/:1: UnhandledPromiseRejection: TypeError: value is not iterabl |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 2583 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7993 | 0.91 | 0.89 | 160 | 0 |  |
| `36_pypi` | yes | 0.4312 | 0.21 | 0.11 | 2458 | 0 |  |
| `37_npmjs` | yes | 0.4299 | 0.00 | 0.06 | 1668 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 8465 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 4150 | 0 |  |
| `40_netlify` | yes | 0.3587 | 0.83 | 0.18 | 12660 | 5 | https://www.netlify.com/:1: UnhandledPromiseRejection: Error: Pagefind: WASM Err |
| `41_openai` | yes | 0.5998 | 0.53 | 0.81 | 7524 | 0 |  |
| `42_anthropic` | yes | 0.4677 | 0.49 | 0.53 | 2500 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 6893 | 1 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6448 | 0.52 | 0.76 | 3572 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 17198 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.4183 | 0.52 | 0.27 | 1837 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 394 | 2 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.2046 | 0.17 | 0.14 | 1155 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3634 | 0.02 | 0.02 | 3684 | 0 |  |
| `50_medium` | yes | 0.6268 | 0.90 | 0.65 | 3272 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
