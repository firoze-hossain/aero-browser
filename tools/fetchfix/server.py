import http.server, json, sys
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def _send(self,code,body,ct='text/plain',extra=()):
        self.send_response(code); self.send_header('Content-Type',ct); self.send_header('Content-Length',str(len(body)))
        for k,v in extra: self.send_header(k,v)
        self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        p=self.path
        if p=='/bin': return self._send(200,bytes(range(256))+b'\xff\xfe\x80',ct='application/octet-stream',extra=[('X-Test','abc'),('X-Goog-Thing','1')])
        if p=='/json': return self._send(200,b'{"a":[1,2,3],"u":"\xc3\xa9\xe2\x82\xac"}',ct='application/json; charset=utf-8')
        if p=='/404': return self._send(404,b'nope')
        if p=='/204': self.send_response(204); self.end_headers(); return
        if p=='/redir': self.send_response(302); self.send_header('Location','/json'); self.send_header('Content-Length','0'); self.end_headers(); return
        if p=='/echo': return self._echo(b'')
        return self._send(200,open('.'+(p if p!='/' else '/page.html'),'rb').read(),ct='text/html' if p.endswith('.html') or p=='/' else 'text/plain') if __import__('os').path.exists('.'+p) else self._send(404,b'')
    def _echo(self,body):
        h={k.lower():v for k,v in self.headers.items() if k.lower() in ('content-type','x-a','x-b','accept','x-goog-visitor-id','x-goog-request-time')}
        self._send(200,json.dumps({'m':self.command,'h':h,'b':body.hex()}).encode(),ct='application/json')
    def do_POST(self):
        n=int(self.headers.get('Content-Length',0)); self._echo(self.rfile.read(n))
    do_PUT=do_POST
http.server.ThreadingHTTPServer(('127.0.0.1',8769),H).serve_forever()
