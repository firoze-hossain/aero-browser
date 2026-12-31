import os, re, subprocess, sys, threading, http.server, json

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
AERO = os.environ.get("AERO_BIN", os.path.join(ROOT, "target", "release", "aero"))

os.chdir(HERE)
sys.path.insert(0, HERE)
import functools
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def _send(self, code, body, ct='text/plain', extra=()):
        self.send_response(code); self.send_header('Content-Type', ct); self.send_header('Content-Length', str(len(body)))
        for k, v in extra: self.send_header(k, v)
        self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        p = self.path
        if p == '/bin': return self._send(200, bytes(range(256)) + b'\xff\xfe\x80', ct='application/octet-stream', extra=[('X-Test', 'abc'), ('X-Goog-Thing', '1')])
        if p == '/json': return self._send(200, b'{"a":[1,2,3],"u":"\xc3\xa9\xe2\x82\xac"}', ct='application/json; charset=utf-8')
        if p == '/404': return self._send(404, b'nope')
        if p == '/204': self.send_response(204); self.end_headers(); return
        if p == '/redir': self.send_response(302); self.send_header('Location', '/json'); self.send_header('Content-Length', '0'); self.end_headers(); return
        if p == '/echo': return self._echo(b'')
        fpath = os.path.join(HERE, (p.lstrip('/') if p != '/' else 'page.html'))
        return self._send(200, open(fpath, 'rb').read(), ct='text/html' if p.endswith('.html') or p == '/' else 'text/plain') if os.path.exists(fpath) else self._send(404, b'')
    def _echo(self, body):
        h = {k.lower(): v for k, v in self.headers.items() if k.lower() in ('content-type', 'x-a', 'x-b', 'accept', 'x-goog-visitor-id', 'x-goog-request-time')}
        self._send(200, json.dumps({'m': self.command, 'h': h, 'b': body.hex()}).encode(), ct='application/json')
    def do_POST(self):
        n = int(self.headers.get('Content-Length', 0)); self._echo(self.rfile.read(n))
    do_PUT = do_POST

srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H)
port = srv.server_address[1]
threading.Thread(target=srv.serve_forever, daemon=True).start()

subprocess.run([AERO, '--trace-url', f'http://127.0.0.1:{port}/page.html', '--dump-layout', '/tmp/ff.txt'], capture_output=True, timeout=90)
srv.shutdown()
raw = open('/tmp/ff.txt').read()
frags = re.findall(r'Inline "((?:[^"\\]|\\.)*)"', raw)
ae = ''.join(f.replace('\\"', '"').replace('\\\\', '\\') if f != '#' else '\n' for f in frags).split('\n')
ch = open(os.path.join(HERE, 'chromium.txt')).read().split('\n')
ok = 0; tot = 0
amap = {l.split(':')[0]: l for l in ae if ':' in l}
for c in ch:
    if not c: continue
    tot += 1; n = c.split(':')[0]; a = amap.get(n, '<missing>')
    if a.replace(' ', '') == c.replace(' ', ''): ok += 1; print('OK  ', c[:100])
    else: print('DIFF', c[:170]); print('  aero', a[:170])
print(f"FETCHFIX: {ok}/{tot}")
sys.exit(0 if ok == tot else 1)
