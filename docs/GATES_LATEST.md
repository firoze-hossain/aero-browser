# Aero Browser — Ground-Truth Gates Report

- **Commit**: `f664f7b`
- **Generated At**: 2026-12-29 13:45:36 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | FAIL | 2 failed (FAIL date.toGMTString got THROW [object Error] expected Thu, 01 Jan 1970 00:00:00 GMT; FAIL canvas.Path2D got undefined expected function) | 15/15 PASS |
| `vite_module_tla` | FAIL | #app empty (TLA after fetch not resumed) | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3843/4094 (93.9%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=74ms, loop3e7_let=88ms, fib35=393ms, map5e5=1360ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=33/50, mean_ssim=0.5307, blank=25, top25_js_err=14, median_tti=3788.5ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.97 | 0.94 | 17383 | 1 | https://www.youtube.com/:1: UnhandledPromiseRejection: Error: Z |
| `02_github_home` | yes | 0.6986 | 0.98 | 0.75 | 13304 | 0 |  |
| `03_github_repo` | yes | 0.6494 | 0.08 | 0.08 | 16011 | 1 | https://github.com/rust-lang/rust:1: UnhandledPromiseRejection: TypeError: 'crea |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 6038 | 7 | https://accounts.google.com/v3/signin/:1: UnhandledPromiseRejection: Error: je |
| `05_x` | no (missing_chromium_golden) | 0.0000 | 0.92 | 1.00 | 14774 | 0 |  |
| `06_facebook` | yes | 0.2993 | 0.01 | 0.02 | 3975 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.4234 | 0.95 | 0.65 | 7595 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 608 | 2 | https://1c5c1ecf7303.e10058c8.ap-south-1.token.awswaf.com/1c5c1ecf7303/d6a7a5800 |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 296 | 0 |  |
| `10_bdjobs` | yes | 0.1687 | 0.02 | 0.01 | 8950 | 0 |  |
| `11_bbc` | yes | 0.7737 | 0.38 | 0.38 | 6814 | 28 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1868 | 2 | https://stackoverflow.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/precurs |
| `14_linkedin` | yes | 0.6336 | 0.00 | 0.64 | 7138 | 6 | https://www.linkedin.com/:1: UnhandledPromiseRejection: TypeError: Cannot read p |
| `15_netflix_login` | yes | 0.1244 | 0.97 | 0.07 | 9271 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 1682 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.93 | 0.98 | 2542 | 2 | https://www.bing.com/rp/2VmHFioGUnE5ruu37rFXL9h9muU.br.js:1: TypeError: 'toGMTSt |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 10014 | 2 | https://assets.twitch.tv/assets/polyfills-59a738c19bc31e79c29f.js:1: ReferenceEr |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 17605 | 0 |  |
| `20_notion` | yes | 0.6477 | 0.99 | 0.80 | 4945 | 0 |  |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 3950 | 0 |  |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.44 | 0.93 | 1804 | 0 |  |
| `23_prothom_alo` | yes | 0.2547 | 0.73 | 0.49 | 1278 | 1 | https://assets.prothomalo.com/prothomalo/assets/app-6a85ed89239a8bec0d95.js:1: T |
| `24_daraz` | yes | 0.3105 | 0.43 | 0.10 | 3627 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4464 | 0.89 | 0.02 | 2113 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 12338 | 20 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 732 | 1 | https://mvnrepository.com:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_pag |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 4608 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 1389 | 0 |  |
| `30_hacker_news` | yes | 0.6586 | 0.16 | 0.17 | 1581 | 0 |  |
| `31_rust_lang` | yes | 0.4673 | 0.61 | 0.51 | 1787 | 0 |  |
| `32_docs_rs` | yes | 0.5722 | 0.87 | 0.81 | 540 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1123 | 1 | https://crates.io/:1: UnhandledPromiseRejection: ReferenceError: i is not define |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 2543 | 14 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7745 | 0.91 | 0.89 | 190 | 1 | https://example.org:443/s.js:1: TypeError: Cannot read properties of undefined ( |
| `36_pypi` | yes | 0.4554 | 0.11 | 0.11 | 1672 | 1 | https://pypi.org/static/js/warehouse.a0d00f85.js:1: TypeError: Cannot read prope |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 1206 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 13930 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 4159 | 0 |  |
| `40_netlify` | yes | 0.3760 | 0.97 | 0.18 | 13490 | 6 | https://www.netlify.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrustedT |
| `41_openai` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `42_anthropic` | yes | 0.5074 | 0.41 | 0.53 | 6015 | 0 |  |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 7207 | 2 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6489 | 0.53 | 0.76 | 3076 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 15630 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.2711 | 0.45 | 0.27 | 1146 | 4 | https://www.mozilla.org/media/js/site.c6d6f1fa36a4.js:1: TypeError: Cannot read  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 899 | 1 | https://www.w3.org:443/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ra |
| `48_ietf` | yes | 0.1961 | 0.12 | 0.14 | 1381 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3895 | 0.03 | 0.02 | 389 | 0 |  |
| `50_medium` | yes | 0.6296 | 0.90 | 0.65 | 12354 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: TypeError: Cann |
