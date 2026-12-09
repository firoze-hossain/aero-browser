Real-world library corpus for AeroJS. Each `<lib>.test.js` is appended to the library's UMD build and the output is compared with Node.
Run: ./run_real_world_libs.sh <path-to-aero-js-cli>. Put this folder at engines/aero-js/tests/real_world/ and wire it into CI. Add more libraries (react-dom, three, jquery+jsdom-free subset, lit, zod, uuid, axios, redux, etc.).
