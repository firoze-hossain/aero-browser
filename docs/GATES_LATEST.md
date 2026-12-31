# Aero Browser — Ground-Truth Gates Report

- **Commit**: `fce7db6`
- **Generated At**: 2026-12-31 12:40:02 UTC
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
| `test262_sample200` | PASS | 3897/4094 (95.2%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=41ms, loop3e7_let=47ms, fib35=267ms, map5e5=427ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=41/50, mean_ssim=0.5194, blank=21, top25_js_err=14, median_tti=8139.9ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.01 | 0.94 | 12463 | 11 | https://www.youtube.com/:1: UnhandledPromiseRejection: TypeError: 'getPlayerProm |
| `02_github_home` | no (aero_timeout_or_error) | 0.0000 | 0.98 | 0.75 | timeout | -1 |  |
| `03_github_repo` | yes | 0.6470 | 0.08 | 0.08 | 15206 | 1 | https://github.com/rust-lang/rust:1: UnhandledPromiseRejection: ReferenceError:  |
| `04_gmail_login` | yes | 0.8457 | 0.49 | 0.61 | 7801 | 2 | async timer: [object Object] |
| `05_x` | yes | 0.7127 | 0.92 | 0.80 | 4045 | 1 | https://abs.twimg.com/x-web/x-web/entry-client-logged-out-cb75b352e065c.js:1: Re |
| `06_facebook` | yes | 0.2965 | 0.01 | 0.02 | 10738 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3724 | 0.81 | 0.65 | 13368 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.91 | 1722 | 0 |  |
| `09_reddit` | yes | 0.3633 | 0.98 | 0.30 | 282 | 0 |  |
| `10_bdjobs` | yes | 0.1629 | 0.02 | 0.01 | 16074 | 0 |  |
| `11_bbc` | yes | 0.7068 | 0.89 | 0.38 | 17146 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | yes | 0.3421 | 0.98 | 0.45 | 16158 | 1 | https://edition.cnn.com/:1: Error: Cannot find module piano-newsletter.legacy |
| `13_stackoverflow` | yes | 0.3882 | 1.00 | 0.01 | 1783 | 2 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.6116 | 0.02 | 0.64 | 4116 | 0 |  |
| `15_netflix_login` | yes | 0.1313 | 0.97 | 0.07 | 10766 | 2 | https://assets.nflxext.com/web/ffe/wp/ui/clcs/login/client.96e3610c8748a3c266ba. |
| `16_google_search` | yes | 0.6199 | 1.00 | 0.06 | 1100 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.87 | 0.98 | 2265 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 6090 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: value |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 14395 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 18506 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 7390 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.40 | 0.92 | 3950 | 0 |  |
| `23_prothom_alo` | yes | 0.2379 | 0.72 | 0.49 | 8223 | 2 | https://www.prothomalo.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `24_daraz` | yes | 0.3121 | 0.40 | 0.10 | 11975 | 4 | https://g.lazcdn.com/g/lazada-search-fe/lzd-searchbox/0.4.28/index.js:1: TypeErr |
| `25_pathao` | yes | 0.4479 | 0.88 | 0.02 | 8073 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | yes | 0.3276 | 0.06 | 0.05 | 14467 | 28 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.93 | 1062 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 10430 | 0 |  |
| `29_geeksforgeeks` | no (aero_timeout_or_error) | 0.0000 | 1.00 | 0.35 | timeout | -1 |  |
| `30_hacker_news` | yes | 0.6529 | 0.16 | 0.17 | 2233 | 0 |  |
| `31_rust_lang` | yes | 0.4695 | 0.61 | 0.51 | 13210 | 0 |  |
| `32_docs_rs` | yes | 0.6359 | 0.81 | 0.81 | 2683 | 0 |  |
| `33_crates_io` | yes | 0.5006 | 1.00 | 0.03 | 6549 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 4470 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7993 | 0.91 | 0.89 | 1704 | 0 |  |
| `36_pypi` | yes | 0.4312 | 0.21 | 0.11 | 5084 | 0 |  |
| `37_npmjs` | yes | 0.4299 | 0.00 | 0.06 | 5621 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 17462 | 0 |  |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 8078 | 0 |  |
| `40_netlify` | yes | 0.3759 | 0.95 | 0.18 | 16988 | 5 | https://www.netlify.com/:1: UnhandledPromiseRejection: Error: Pagefind: WASM Err |
| `41_openai` | yes | 0.5998 | 0.53 | 0.81 | 20447 | 0 |  |
| `42_anthropic` | yes | 0.4677 | 0.49 | 0.53 | 16200 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 18565 | 1 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6448 | 0.52 | 0.76 | 10537 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 32760 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.4183 | 0.52 | 0.27 | 5154 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 2244 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.2046 | 0.17 | 0.14 | 8202 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3634 | 0.02 | 0.02 | 6476 | 0 |  |
| `50_medium` | yes | 0.6268 | 0.90 | 0.65 | 8637 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
