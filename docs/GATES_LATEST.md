# Aero Browser — Ground-Truth Gates Report

- **Commit**: `bca3562`
- **Generated At**: 2026-12-30 16:05:54 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | PASS | 15/15 PASS | 15/15 PASS |
| `vite_module_tla` | PASS | <h1>Hello world</h1> rendered | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3886/4094 (94.9%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=35ms, loop3e7_let=38ms, fib35=191ms, map5e5=456ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=33/50, mean_ssim=0.5188, blank=21, top25_js_err=15, median_tti=4577.6ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.01 | 0.94 | 13008 | 11 | https://www.youtube.com/:1: UnhandledPromiseRejection: TypeError: 'getPlayerProm |
| `02_github_home` | yes | 0.6986 | 0.98 | 0.75 | 14735 | 0 |  |
| `03_github_repo` | yes | 0.6494 | 0.08 | 0.08 | 11865 | 2 | https://github.com/rust-lang/rust:1: UnhandledPromiseRejection: ReferenceError:  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 6598 | 2 | async timer: [object Object] |
| `05_x` | no (missing_chromium_golden) | 0.0000 | 0.92 | 1.00 | 14774 | 0 |  |
| `06_facebook` | yes | 0.2993 | 0.01 | 0.02 | 4379 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.3738 | 0.81 | 0.65 | 14334 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1271 | 2 | https://1c5c1ecf7303.e10058c8.ap-south-1.token.awswaf.com/1c5c1ecf7303/d6a7a5800 |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 380 | 0 |  |
| `10_bdjobs` | yes | 0.1702 | 0.02 | 0.01 | 7957 | 0 |  |
| `11_bbc` | yes | 0.6845 | 0.85 | 0.38 | 8216 | 3 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (blank_chromium_golden) | 0.0000 | 0.76 | 1.00 | 12780 | 2 | https://edition.cnn.com/:734: SyntaxError (734:210615): expected RBrace, got Ide |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1045 | 1 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.5181 | 0.91 | 0.64 | 12682 | 3 | https://platform.linkedin.com/litms/utag/homepage-guest-frontend/utag.js?cb=1798 |
| `15_netflix_login` | yes | 0.1285 | 0.97 | 0.07 | 20888 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 883 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.93 | 0.98 | 1437 | 1 | async timer: TypeError: 'trigger' is not a function in '<anon>' pc=3 line=3 |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 6111 | 1 | https://assets.twitch.tv/assets/core-eab11cfdf134030ccc8f.js:1: TypeError: '__ad |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 13355 | 0 |  |
| `20_notion` | yes | 0.6521 | 0.98 | 0.80 | 5249 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 4776 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.44 | 0.93 | 3037 | 0 |  |
| `23_prothom_alo` | yes | 0.2521 | 0.71 | 0.49 | 1120 | 1 | https://assets.prothomalo.com/prothomalo/assets/app-6a85ed89239a8bec0d95.js:1: T |
| `24_daraz` | yes | 0.3105 | 0.43 | 0.10 | 5247 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4464 | 0.89 | 0.02 | 2042 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 5526 | 18 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 533 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 5822 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 3030 | 0 |  |
| `30_hacker_news` | yes | 0.6430 | 0.16 | 0.17 | 4921 | 0 |  |
| `31_rust_lang` | yes | 0.4526 | 0.61 | 0.51 | 3063 | 0 |  |
| `32_docs_rs` | yes | 0.5679 | 0.86 | 0.81 | 749 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1238 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 2875 | 9 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7438 | 0.91 | 0.89 | 547 | 0 |  |
| `36_pypi` | yes | 0.4558 | 0.11 | 0.11 | 3360 | 0 |  |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 1569 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 5369 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 5121 | 0 |  |
| `40_netlify` | yes | 0.3715 | 0.89 | 0.18 | 7779 | 5 | https://www.netlify.com/:1: UnhandledPromiseRejection: Error: Pagefind: WASM Err |
| `41_openai` | no (blank_chromium_golden) | 0.0000 | 0.53 | 1.00 | 7740 | 0 |  |
| `42_anthropic` | yes | 0.4679 | 0.49 | 0.53 | 4307 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 3086 | 1 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6489 | 0.53 | 0.76 | 3487 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 26143 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.2596 | 0.48 | 0.27 | 4081 | 0 |  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 711 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.1961 | 0.12 | 0.14 | 1890 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3644 | 0.02 | 0.02 | 859 | 0 |  |
| `50_medium` | yes | 0.6296 | 0.90 | 0.65 | 5165 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
