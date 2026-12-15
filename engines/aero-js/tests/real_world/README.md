Real-world library corpus for AeroJS. Each `<lib>.test.js` is appended to the library's UMD build and the output is compared with Node.
Run: ./run_real_world_libs.sh <path-to-aero-js-cli>. 17 libraries (11 small + typescript, babel, mathjs, handlebars, three, prettier). Put this folder at engines/aero-js/tests/real_world/ and wire it into CI.
