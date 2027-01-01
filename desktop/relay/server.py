#!/usr/bin/env python3
"""TRT Home remote API: passes commands from the phone app to home, and status back.

Deploy it on a server that the phone and home can both reach (for example a Coolify subdomain
with HTTPS). Nothing here talks to the TV: two "agents" at home connect out to this server and
do the work:
  - "tvapp": the TRT Home app on the LG TV (with trt-remote.js added), for the app itself;
  - "mac":   the TRT Home desktop app, for the TV (power, volume, inputs, remote keys) and as a
             stand-in for app commands when the TV app isn't connected.
Standard library only. Settings: REMOTE_TOKEN (required, at least 16 characters), PORT (8080).
"""
import hmac
import json
import os
import sys
import threading
import time
import uuid
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

TOKEN = os.environ.get("REMOTE_TOKEN", "")
PORT = int(os.environ.get("PORT", "8080"))
AGENTS = ("tvapp", "mac")
ONLINE_SECONDS = 45          # an agent polls at least every 25 s
WAIT_FOR_RESULT = 6.0        # the phone waits this long for "done"
MAX_BODY = 64 * 1024
MAX_QUEUE = 50

lock = threading.Condition()
seen = {name: 0.0 for name in AGENTS}
status = {name: {} for name in AGENTS}
queues = {name: deque() for name in AGENTS}
results = {}                 # id -> {"agent", "cmd", "done", "ok", "message", "at"}


def online(name):
    return time.time() - seen[name] < ONLINE_SECONDS


def route(cmd):
    """Which agent should do this: app commands go to the TV app when it's connected."""
    if cmd.startswith("app.") and online("tvapp"):
        return "tvapp"
    if online("mac"):
        return "mac"
    if cmd.startswith("app.") and seen["tvapp"]:
        return None
    return None


class Handler(BaseHTTPRequestHandler):
    server_version = "trt-remote/1"

    def log_message(self, fmt, *args):
        sys.stderr.write("%s %s\n" % (self.command, urlparse(self.path).path))

    def cors(self):
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type")
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")

    def reply(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.cors()
        self.end_headers()
        self.wfile.write(data)

    def allowed(self):
        given = self.headers.get("Authorization", "")
        if given.startswith("Bearer "):
            given = given[7:]
        else:
            given = parse_qs(urlparse(self.path).query).get("token", [""])[0]
        return bool(TOKEN) and hmac.compare_digest(given.encode(), TOKEN.encode())

    def body(self):
        n = int(self.headers.get("Content-Length") or 0)
        if n > MAX_BODY:
            raise ValueError("too big")
        raw = self.rfile.read(n) if n else b"{}"
        data = json.loads(raw or b"{}")
        if not isinstance(data, dict):
            raise ValueError("expected an object")
        return data

    def do_OPTIONS(self):
        self.send_response(204)
        self.cors()
        self.send_header("Access-Control-Max-Age", "86400")
        self.end_headers()

    def do_GET(self):
        url = urlparse(self.path)
        if url.path == "/health":
            return self.reply(200, {"ok": True})
        if not self.allowed():
            return self.reply(401, {"error": "wrong or missing token"})
        if url.path == "/api/status":
            with lock:
                agents = {n: {"online": online(n), "seen_ago": round(time.time() - seen[n]) if seen[n] else None,
                              "status": status[n]} for n in AGENTS}
            return self.reply(200, {"agents": agents, "time": time.time()})
        if url.path == "/api/agent/poll":
            q = parse_qs(url.query)
            name = q.get("agent", [""])[0]
            if name not in AGENTS:
                return self.reply(400, {"error": "unknown agent"})
            wait = min(max(float(q.get("wait", ["25"])[0]), 0), 30)
            end = time.time() + wait
            with lock:
                seen[name] = time.time()
                while not queues[name] and time.time() < end:
                    lock.wait(end - time.time())
                seen[name] = time.time()
                commands = list(queues[name])
                queues[name].clear()
            return self.reply(200, {"commands": commands})
        if url.path.startswith("/api/result/"):
            with lock:
                r = results.get(url.path.rsplit("/", 1)[-1])
            return self.reply(200 if r else 404, r or {"error": "unknown"})
        self.reply(404, {"error": "not found"})

    def do_POST(self):
        url = urlparse(self.path)
        if not self.allowed():
            return self.reply(401, {"error": "wrong or missing token"})
        try:
            data = self.body()
        except (ValueError, json.JSONDecodeError) as error:
            return self.reply(400, {"error": str(error)})
        if url.path == "/api/command":
            cmd = str(data.get("cmd", ""))[:64]
            if not cmd:
                return self.reply(400, {"error": "missing cmd"})
            with lock:
                agent = route(cmd)
                if agent is None:
                    return self.reply(503, {"error": "Nothing at home is connected: open TRT Home on the TV or the Mac"})
                if len(queues[agent]) >= MAX_QUEUE:
                    queues[agent].popleft()
                rid = uuid.uuid4().hex[:12]
                queues[agent].append({"id": rid, "cmd": cmd, "arg": data.get("arg")})
                results[rid] = {"id": rid, "agent": agent, "cmd": cmd, "done": False, "at": time.time()}
                lock.notify_all()
                end = time.time() + WAIT_FOR_RESULT
                while not results[rid]["done"] and time.time() < end:
                    lock.wait(end - time.time())
                for old in [k for k, v in results.items() if time.time() - v["at"] > 300]:
                    del results[old]
                return self.reply(200, dict(results[rid]))
        if url.path == "/api/agent/report":
            name = data.get("agent")
            if name not in AGENTS:
                return self.reply(400, {"error": "unknown agent"})
            with lock:
                seen[name] = time.time()
                if isinstance(data.get("status"), dict):
                    status[name] = data["status"]
                for r in data.get("results") or []:
                    if isinstance(r, dict) and r.get("id") in results:
                        results[r["id"]].update(done=True, ok=bool(r.get("ok", True)),
                                                message=str(r.get("message", ""))[:300])
                lock.notify_all()
            return self.reply(200, {"ok": True})
        self.reply(404, {"error": "not found"})


def main():
    if len(TOKEN) < 16:
        sys.exit("Set REMOTE_TOKEN to a secret of at least 16 characters.")
    server = ThreadingHTTPServer(("0.0.0.0", PORT), Handler)
    server.daemon_threads = True
    print("TRT Home remote API on port %d" % PORT, flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
