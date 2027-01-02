Serve this folder (python3 -m http.server 8766), run:
  aero --trace-url http://127.0.0.1:8766/popup_geom.html --dump-layout out.txt
  aero --trace-url http://127.0.0.1:8766/api_probe.html  --dump-layout out.txt   (viewport 1280x720)
Every <p>key=value</p> in out.txt (Inline "key=value") must equal the *.chrome_1280x720.txt line. Expected Chrome values were captured from real Google Chrome.
Known failing today: popup_geom: more/ow (h 42 vs 40), shadowbtn, host (:host ignored), cw/dsw (clientHeight=56), cs width=auto, popup top 53 vs 52;
api_probe: dpr (devicePixelRatio undefined), outer, css_sup (--a, :has), dialog showPopover, io (100 vs 20), scroll (scrollHeight), vis (readyState undefined), wasm, worker (blob URL).
