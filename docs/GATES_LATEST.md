# Aero Browser — Ground-Truth Gates Report

- **Commit**: `598c90d`
- **Generated At**: 2026-12-29 12:46:30 UTC
- **Generator**: `bash tools/run_all_gates.sh`

## Gate Summary

| Gate | Status | Measured | Target |
|---|---|---|---|
| `engine_repros.js` | FAIL | 4 failed (FAIL date.toGMTString got THROW [object Error] expected Thu, 01 Jan 1970 00:00:00 GMT; FAIL canvas.Path2D got undefined expected function; FAIL class.privateIn got THROW [object Error] expected true,false) | 15/15 PASS |
| `vite_module_tla` | FAIL | #app empty (TLA after fetch not resumed) | `<h1>Hello world</h1>` rendered |
| `fetch_battery` | PASS | 4 passed, 0 failed | 0 failed |
| `real_world_libs` | PASS | 17/17 | 17/17 |
| `test262_sample200` | FAIL | 3847/4094 (94.0%) | >= 95.0% |
| `js_perf` | PASS | loop3e7_plain=61ms, loop3e7_let=103ms, fib35=435ms, map5e5=923ms | loop3e7_plain <= 150ms |
| `corpus_50` | FAIL | measurable=32/50, mean_ssim=0.5246, blank=27, top25_js_err=15, median_tti=3204.2ms | mean_ssim >= 0.90, blank=0, top25_err=0 |

## 50-Site Breakdown (`tools/corpus_50/report.json`)

| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |
|---|---|---|---|---|---|---|---|
| `01_youtube` | no (blank_chromium_golden) | 0.0000 | 0.97 | 0.94 | 18067 | 1 | https://www.youtube.com/:1: UnhandledPromiseRejection: Error: Z |
| `02_github_home` | yes | 0.6986 | 0.98 | 0.75 | 17244 | 0 |  |
| `03_github_repo` | no (aero_timeout_or_error) | 0.0000 | 1.00 | 0.08 | timeout | -1 |  |
| `04_gmail_login` | no (blank_chromium_golden) | 0.0000 | 0.49 | 0.96 | 3696 | 1 | https://www.gstatic.com/_/mss/boq-identity/_/js/k=boq-identity.AccountsSignInUi. |
| `05_x` | no (missing_chromium_golden) | 0.0000 | 0.92 | 1.00 | 14774 | 0 |  |
| `06_facebook` | yes | 0.2993 | 0.01 | 0.02 | 6758 | 1 | data:application/x-javascript; charset=utf-8;base64,Oy8qRkJfUEtHX0RFTElNKi8KCiJ1 |
| `07_wikipedia` | yes | 0.4234 | 0.95 | 0.65 | 8019 | 0 |  |
| `08_amazon` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 8030 | 2 | https://1c5c1ecf7303.e10058c8.ap-south-1.token.awswaf.com/1c5c1ecf7303/d6a7a5800 |
| `09_reddit` | no (blank_chromium_golden) | 0.0000 | 0.98 | 0.94 | 613 | 0 |  |
| `10_bdjobs` | yes | 0.1660 | 0.02 | 0.01 | 10469 | 0 |  |
| `11_bbc` | yes | 0.8052 | 0.38 | 0.38 | 4669 | 33 | https://cdn.tinypass.com/api/tinypass.min.js:1: SyntaxError: SyntaxError: Unexpe |
| `12_cnn` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `13_stackoverflow` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1643 | 1 | https://stackoverflow.com/cdn-cgi/challenge-platform/h/g/orchestrate/precursor_i |
| `14_linkedin` | yes | 0.5181 | 0.91 | 0.64 | 14266 | 0 |  |
| `15_netflix_login` | yes | 0.1244 | 0.97 | 0.07 | 28672 | 2 | https://www.netflix.com/bd/login:1: UnhandledPromiseRejection: TypeError: 'isCsp |
| `16_google_search` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.94 | 921 | 0 |  |
| `17_bing` | no (blank_chromium_golden) | 0.0000 | 0.95 | 0.98 | 1247 | 2 | https://www.bing.com/rp/2VmHFioGUnE5ruu37rFXL9h9muU.br.js:1: TypeError: 'toGMTSt |
| `18_twitch` | yes | 0.8859 | 0.07 | 0.05 | 15810 | 2 | https://assets.twitch.tv/assets/polyfills-59a738c19bc31e79c29f.js:1: ReferenceEr |
| `19_discord_login` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 14629 | 1 | https://discord.com/assets/fast-connect.5ec2da14d8732527.js:1: TypeError: Cannot |
| `20_notion` | yes | 0.6477 | 0.99 | 0.80 | 5582 | 15 | https://www.notion.com/_next/static/chunks/2rltebvoh9y-8.js:1: SyntaxError: Ille |
| `21_figma` | yes | 0.8685 | 1.00 | 0.89 | 2880 | 1 | https://www.figma.com/_netlify/_next/static/chunks/1293-9bcdee7d05c7a94e.js:1: S |
| `22_slack_login` | no (blank_chromium_golden) | 0.0000 | 0.44 | 0.93 | 2746 | 0 |  |
| `23_prothom_alo` | yes | 0.2535 | 0.71 | 0.49 | 1283 | 1 | https://assets.prothomalo.com/prothomalo/assets/app-6a85ed89239a8bec0d95.js:1: T |
| `24_daraz` | yes | 0.3105 | 0.43 | 0.10 | 7235 | 5 | https://www.daraz.com.bd/:1: TypeError: 'getAttribute' is not a function in '<an |
| `25_pathao` | yes | 0.4464 | 0.89 | 0.02 | 2333 | 1 | https://toolstatic.idesk360.com/chat/bundle.js:1: TypeError: Cannot set properti |
| `26_udemy` | no (blank_chromium_golden) | 0.0000 | 0.06 | 0.95 | 6191 | 20 | https://www.udemy.com/:1: UnhandledPromiseRejection: Error: Connection closed. |
| `27_mvnrepository` | no (blank_chromium_golden) | 0.0000 | 1.00 | 0.95 | 1224 | 1 | https://mvnrepository.com/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1 |
| `28_spring_init` | yes | 0.7224 | 1.00 | 0.82 | 3980 | 0 |  |
| `29_geeksforgeeks` | yes | 0.6416 | 1.00 | 0.35 | 1429 | 0 |  |
| `30_hacker_news` | yes | 0.6670 | 0.16 | 0.17 | 1615 | 0 |  |
| `31_rust_lang` | yes | 0.4673 | 0.61 | 0.51 | 804 | 0 |  |
| `32_docs_rs` | yes | 0.5757 | 0.87 | 0.81 | 875 | 0 |  |
| `33_crates_io` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | 1000 | 1 | https://crates.io/:1: SyntaxError: expected 'from', got LParen |
| `34_mdn` | yes | 0.2876 | 0.81 | 0.52 | 2901 | 14 | https://developer.mozilla.org/en-US/:1: UnhandledPromiseRejection: TypeError: Ca |
| `35_example_org` | yes | 0.7745 | 0.91 | 0.89 | 204 | 1 | https://example.org:443/s.js:1: TypeError: Cannot read properties of undefined ( |
| `36_pypi` | yes | 0.4556 | 0.11 | 0.11 | 3114 | 1 | https://pypi.org/static/js/warehouse.a0d00f85.js:1: TypeError: Cannot read prope |
| `37_npmjs` | no (blank_chromium_golden) | 0.0000 | 0.00 | 0.95 | 1519 | 0 |  |
| `38_cloudflare` | yes | 0.5446 | 0.18 | 0.12 | 13316 | 1 | https://www.cloudflare.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrust |
| `39_vercel` | no (blank_chromium_golden) | 0.0000 | 0.96 | 0.91 | 5110 | 1 | https://vercel.com/vc-ap-vercel-marketing/_next/static/immutable/chunks/2vu-agf2 |
| `40_netlify` | yes | 0.3760 | 0.97 | 0.18 | 13948 | 6 | https://www.netlify.com/:1: UnhandledPromiseRejection: TypeError: 'isCspTrustedT |
| `41_openai` | no (blank_chromium_golden) | 0.0000 | 1.00 | 1.00 | timeout | -1 |  |
| `42_anthropic` | yes | 0.5074 | 0.41 | 0.53 | 4813 | 1 | https://www.anthropic.com/_next/static/chunks/18ct05akze9ta.js:1: SyntaxError: I |
| `43_gitlab` | yes | 0.6649 | 0.06 | 0.04 | 1333 | 3 | https://geolocation.onetrust.com/cookieconsentpub/v1/geo/location/geofeed:1: Ref |
| `44_duckduckgo` | yes | 0.6489 | 0.53 | 0.76 | 3204 | 0 |  |
| `45_archive_org` | yes | 0.8746 | 0.97 | 0.05 | 22299 | 93 | https://archive.org/:1: UnhandledPromiseRejection: TypeError: Cannot read proper |
| `46_mozilla` | yes | 0.2711 | 0.45 | 0.27 | 978 | 4 | https://www.mozilla.org/media/js/site.c6d6f1fa36a4.js:1: TypeError: Cannot read  |
| `47_w3c` | yes | 0.6465 | 1.00 | 0.20 | 745 | 1 | https://www.w3.org/cdn-cgi/challenge-platform/h/g/orchestrate/chl_page/v1?ray=a7 |
| `48_ietf` | yes | 0.1961 | 0.12 | 0.14 | 2343 | 1 | https://www.ietf.org/static/dist/main.fbd56cfccb3b.js:1: TypeError: Cannot read  |
| `49_arxiv` | yes | 0.3895 | 0.03 | 0.02 | 411 | 0 |  |
| `50_medium` | yes | 0.6296 | 0.90 | 0.65 | 9485 | 2 | https://cdn-client.medium.com/lite/assets/chunk-DVaCdWOMkG.js:1: SyntaxError: ex |
