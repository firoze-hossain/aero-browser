# Aero Browser — Ground-Truth Gates Report

- **Commit**: `21455f7`
- **Generated At**: 2026-12-30 01:13:16 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3846/4094 (93.9%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=57ms, loop3e7_let=77ms, fib35=328ms, map5e5=714ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=32/50, mean_ssim=0.5166, blank=23, top25_js_err=11, median_tti=2809.8ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.75 | 0.94 | 14792 | 0 |  |
| `02_github_home` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `03_github_repo` | yes | 0.6494 | 0.08 | 0.08 | 14441 | 0 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 6746 | 2 | async timer: [object Object] |
| `05_x` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `06_facebook` | yes | 0.2993 | 0.01 | 0.02 | 2869 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3579 | 0.79 | 0.65 | 10736 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 882 | 2 | https://1c5c1ecf7303.e10058c8.ap-south-1.token.awswaf.com/1c5c1ecf7303/d6a7a5800 |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 284 | 0 |  |
| `10_bdjobs` | yes | 0.1689 | 0.02 | 0.01 | 6581 | 0 |  |
| `11_bbc` | yes | 0.7325 | 0.38 | 0.38 | 7138 | 28 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1918 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.6116 | 0.02 | 0.64 | 5353 | 0 |  |
| `15_netflix_login` | yes | 0.1285 | 0.97 | 0.07 | 8613 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 474 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.93 | 0.98 | 1079 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 5240 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: '__ad |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 13897 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 2015 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 5821 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.44 | 0.93 | 1554 | 0 |  |
| `23_prothom_alo` | yes | 0.2479 | 0.72 | 0.49 | 905 | 1 | https://assets.prothomalo.com/prothomalo/assets/app-6a85ed89239a8bec0d95.js:1: T |
| `24_daraz` | yes | 0.3105 | 0.43 | 0.10 | 5796 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4464 | 0.89 | 0.02 | 2284 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 3302 | 20 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 498 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 2856 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 1486 | 0 |  |
| `30_hacker_news` | yes | 0.6273 | 0.16 | 0.17 | 1579 | 0 |  |
| `31_rust_lang` | yes | 0.4526 | 0.61 | 0.51 | 2019 | 0 |  |
| `32_docs_rs` | yes | 0.5680 | 0.86 | 0.81 | 542 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1086 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 3103 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7438 | 0.91 | 0.89 | 138 | 0 |  |
| `36_pypi` | yes | 0.4558 | 0.11 | 0.11 | 3025 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 757 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 11982 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 3878 | 0 |  |
| `40_netlify` | yes | 0.3759 | 0.95 | 0.18 | 13716 | 6 | https://www.netlify.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrustedT |
| `41_openai` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `42_anthropic` | yes | 0.4679 | 0.49 | 0.53 | 1854 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 3404 | 2 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6489 | 0.53 | 0.76 | 3114 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 23228 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.2596 | 0.48 | 0.27 | 2763 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 445 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.1961 | 0.12 | 0.14 | 873 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3644 | 0.02 | 0.02 | 588 | 0 |  |
| `50_medium` | yes | 0.6296 | 0.90 | 0.65 | 2526 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
