Gate for typing/search: open page.html, click #q, type "ab", ArrowLeft, "X", Backspace, Enter.
Aero must produce EXACTLY chromium_expected.txt in window.__log (event order, key, inputType, data, value@caret, submit once).
Today Aero only appends text and fires one bare 'input' event (no keydown/keypress/keyup/beforeinput, no caret, ArrowLeft ignored).
