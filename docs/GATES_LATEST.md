# Aero Browser — Ground-Truth Gates Report

- **Commit**: `2308ec7`
- **Generated At**: 2026-12-30 00:41:12 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3847/4094 (94.0%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=58ms, loop3e7_let=103ms, fib35=391ms, map5e5=1381ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=31/50, mean_ssim=0.5166, blank=25, top25_js_err=11, median_tti=2858.4ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.75 | 0.94 | 13842 | 0 |  |
| `02_github_home` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `03_github_repo` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 6505 | 3 | async timer: [object Object] |
| `05_x` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `06_facebook` | yes | 0.2993 | 0.01 | 0.02 | 3181 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.4234 | 0.95 | 0.65 | 8383 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 842 | 2 | https://1c5c1ecf7303.e10058c8.ap-south-1.token.awswaf.com/1c5c1ecf7303/d6a7a5800 |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 559 | 0 |  |
| `10_bdjobs` | yes | 0.1694 | 0.02 | 0.01 | 7236 | 0 |  |
| `11_bbc` | yes | 0.7325 | 0.38 | 0.38 | 8324 | 28 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1042 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.6116 | 0.02 | 0.64 | 4752 | 0 |  |
| `15_netflix_login` | yes | 0.1244 | 0.97 | 0.07 | 7720 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 646 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.93 | 0.98 | 1112 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 5839 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: '__ad |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 13315 | 0 |  |
| `20_notion` | yes | 0.6477 | 0.99 | 0.80 | 2629 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 4542 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.44 | 0.93 | 1255 | 0 |  |
| `23_prothom_alo` | yes | 0.2477 | 0.72 | 0.49 | 1213 | 1 | https://assets.prothomalo.com/prothomalo/assets/app-6a85ed89239a8bec0d95.js:1: T |
| `24_daraz` | yes | 0.3105 | 0.43 | 0.10 | 8157 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4464 | 0.89 | 0.02 | 1818 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 4824 | 18 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 532 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 6182 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 2989 | 0 |  |
| `30_hacker_news` | yes | 0.6398 | 0.16 | 0.17 | 1736 | 0 |  |
| `31_rust_lang` | yes | 0.4673 | 0.61 | 0.51 | 1998 | 0 |  |
| `32_docs_rs` | yes | 0.5718 | 0.87 | 0.81 | 577 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1207 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 2843 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7438 | 0.91 | 0.89 | 1671 | 0 |  |
| `36_pypi` | yes | 0.4557 | 0.11 | 0.11 | 4009 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 1194 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 9323 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 5234 | 0 |  |
| `40_netlify` | yes | 0.3760 | 0.97 | 0.18 | 13194 | 6 | https://www.netlify.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrustedT |
| `41_openai` | no (probe_exception) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `42_anthropic` | yes | 0.5074 | 0.41 | 0.53 | 3388 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 2858 | 2 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6489 | 0.53 | 0.76 | 3400 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 23887 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.2670 | 0.45 | 0.27 | 2622 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 632 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.1961 | 0.12 | 0.14 | 708 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3607 | 0.02 | 0.02 | 808 | 0 |  |
| `50_medium` | yes | 0.6296 | 0.90 | 0.65 | 2679 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
