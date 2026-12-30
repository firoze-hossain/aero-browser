# Aero Browser — Ground-Truth Gates Report

- **Commit**: `37f7de5`
- **Generated At**: 2026-12-30 17:03:23 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3887/4094 (94.9%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=80ms, loop3e7_let=104ms, fib35=564ms, map5e5=933ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=31/50, mean_ssim=0.5005, blank=21, top25_js_err=12, median_tti=7538.1ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.76 | 0.94 | 21011 | 0 |  |
| `02_github_home` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `03_github_repo` | yes | 0.4455 | 0.72 | 0.08 | 18995 | 0 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 7557 | 2 | async timer: [object Object] |
| `05_x` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `06_facebook` | yes | 0.2965 | 0.01 | 0.02 | 12990 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3724 | 0.81 | 0.65 | 15146 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 9164 | 1 | https://www.amazon.com/:1: UnhandledPromiseRejection: Error: Invalid key paramet |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 389 | 0 |  |
| `10_bdjobs` | yes | 0.2130 | 0.02 | 0.01 | 17942 | 0 |  |
| `11_bbc` | yes | 0.7068 | 0.89 | 0.38 | 15833 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1956 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.3979 | 0.68 | 0.64 | 7775 | 3 | https://platform.linkedin.com/litms/utag/homepage-guest-frontend/utag.js?cb=1798 |
| `15_netflix_login` | yes | 0.1313 | 0.97 | 0.07 | 22233 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 1918 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.86 | 0.98 | 2729 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 10250 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: '__ad |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 18104 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 6586 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 11413 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.40 | 0.93 | 4710 | 0 |  |
| `23_prothom_alo` | yes | 0.2563 | 0.71 | 0.49 | 7238 | 2 | https://www.prothomalo.com/:1: UnhandledPromiseRejection: TypeError: Cannot read |
| `24_daraz` | yes | 0.3121 | 0.40 | 0.10 | 9175 | 6 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4479 | 0.88 | 0.02 | 5970 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 10580 | 30 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1048 | 2 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 8499 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 13004 | 0 |  |
| `30_hacker_news` | yes | 0.6279 | 0.16 | 0.17 | 2395 | 0 |  |
| `31_rust_lang` | yes | 0.4695 | 0.61 | 0.51 | 13553 | 0 |  |
| `32_docs_rs` | yes | 0.6480 | 0.80 | 0.81 | 4141 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 8276 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 5279 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7438 | 0.91 | 0.89 | 3366 | 0 |  |
| `36_pypi` | yes | 0.4313 | 0.21 | 0.11 | 6114 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 3115 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 14552 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 7103 | 0 |  |
| `40_netlify` | yes | 0.3759 | 0.95 | 0.18 | 18075 | 5 | https://www.netlify.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrustedT |
| `41_openai` | no (blank_chromium_golden) | 0.0000 | 0.53 | 1.00 | 12321 | 0 |  |
| `42_anthropic` | yes | 0.4679 | 0.49 | 0.53 | 2687 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 7519 | 2 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6448 | 0.52 | 0.76 | 6486 | 0 |  |
| `45_archive_org` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `46_mozilla` | yes | 0.4183 | 0.52 | 0.27 | 2582 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 615 | 2 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.2046 | 0.17 | 0.14 | 1958 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3634 | 0.02 | 0.02 | 4639 | 0 |  |
| `50_medium` | yes | 0.6268 | 0.90 | 0.65 | 25617 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
