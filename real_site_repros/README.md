Run engine repros: aero-js-cli engine_repros.js  (target: ALL PASS)
Vite-style TLA page: serve this folder (python3 -m http.server 8766 with vite_module_tla copied to /vite/), then
  aero --trace-url http://127.0.0.1:8766/vite/index.html --dump-layout out.txt
  PASS = out.txt contains an <h1> ("Hello world") and the button. Today: #app stays empty (top-level await after fetch is never resumed).
Minimal: <script type=module>const t=await fetch('/vite/data.json').then(r=>r.text()); app.innerHTML='<h1>'+t.length+'</h1>'</script>
