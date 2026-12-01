"""Fake `r2 serve` for testing panel.html without a droid. Usage: mock.py <panel.html> <port>"""
import json, sys, urllib.parse
from http.server import BaseHTTPRequestHandler, HTTPServer

PANEL, PORT = sys.argv[1], int(sys.argv[2])
state = {"ok": True, "connected": True, "bluetooth": "on", "droid": "MOCK", "speed": 150, "left": 150, "right": 150, "head": 150,
         "flag": "00", "bank": 0, "track": 0, "volume": -1, "moving": False, "macro": None,
         "chip": 13, "affiliation": 1}
macros = [{"name": "spin + sound", "steps": "sl:2000:150+snd:1:3"},
          {"name": "Answer no", "steps": "hl:500:150+snd:4:0,hr:600:150,hl:600:150,hr:600:150,wait:200,hc:150"},
          {"name": "answer yes", "steps": "sr:1000:150+snd:0:2"}]
log = []

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        q = {k: v[0] for k, v in urllib.parse.parse_qs(url.query).items()}
        log.append(self.path)
        body, kind = None, "application/json"
        if url.path == "/":
            body, kind = open(PANEL, encoding="utf-8").read(), "text/html; charset=utf-8"
        elif url.path == "/status": body = state
        elif url.path == "/log": body = log[-40:]
        elif url.path == "/chip": state["chip"] = int(q["v"]); body = state
        elif url.path == "/macros": body = {"ok": True, "macros": macros, "running": state["macro"]}
        elif url.path == "/macro/save":
            macros[:] = [m for m in macros if m["name"] != q["name"]] + [{"name": q["name"], "steps": q["steps"]}]
            body = {"ok": True}
        elif url.path == "/macro/delete":
            macros[:] = [m for m in macros if m["name"] != q["name"]]; body = {"ok": True}
        elif url.path == "/macro/run": state["macro"] = q.get("name", "(test)"); body = {"ok": True, "running": state["macro"]}
        elif url.path == "/stop": state["macro"] = None; body = {"ok": True}
        elif url.path == "/speed":
            for k in ("left", "right", "head"):
                if k in q: state[k] = int(q[k])
            body = {"ok": True, **{k: state[k] for k in ("speed", "left", "right", "head")}}
        elif url.path == "/volume": state["volume"] = int(q["v"]); body = {"ok": True, "volume": state["volume"]}
        elif url.path == "/flag": state["flag"] = q["v"]; body = {"ok": True, "flag": q["v"]}
        else: body = {"ok": True}
        data = (body if isinstance(body, str) else json.dumps(body)).encode()
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

HTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
