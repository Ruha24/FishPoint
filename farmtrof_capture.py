import base64
import hashlib
import json
import os
import socket
import struct
import threading
import time
import urllib.request
from pathlib import Path

import cafe
import cafe_collect
from paths import DATA

RAW = DATA / "farmtrof" / "raw"
HOSTS = ("https://rr4farmtrof.com/", "https://www.rr4farmtrof.com/")
_seen = set()
status = {"connected": False, "captured": 0, "error": None,
          "collecting": False, "pages": 0, "posts": 0, "result": None}
current = None

COLLECT_JS = r"""
(async (maxPages, delayMs, knownIds, collectPosts = false) => {
  const known = new Set(knownIds);
  const posts = [];
  const id = (r) => r.site_post_id != null ? 'post:' + r.site_post_id : r.source_key ? 'source:' + r.source_key : r.sample_key ? 'sample:' + r.sample_key : null;
  let cursor = null, pages = 0, total = 0, knownStreak = 0;
  while (pages < maxPages) {
    const q = new URLSearchParams({ days: '0' });
    if (cursor) q.set('cursor', cursor);
    let data, res;
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        res = await fetch('/assets/data/points-page-v1.json?' + q, { cache: 'no-store', credentials: 'same-origin' });
        data = await res.json();
        if (res.ok && data && data.ok === true) break;
      } catch (e) { data = null; }
      await new Promise((r) => setTimeout(r, 5000 * (attempt + 1)));
    }
    if (!res || !res.ok || !data || data.ok !== true) return { error: (data && (data.code || data.error)) || (res && res.status) || 'network', pages, total };
    pages++; total += data.posts.length;
    window.__fishpointProgress = { pages, total };
    const fresh = data.posts.filter((r) => !known.has(id(r)));
    if (collectPosts) posts.push(...fresh);
    knownStreak = fresh.length ? 0 : knownStreak + 1;
    if (knownStreak >= 2) return { pages, total, posts, done: true, reason: 'caught-up' };
    if (!data.paging || !data.paging.has_more) return { pages, total, posts, done: true, reason: 'end' };
    cursor = data.paging.next_cursor;
    await new Promise((r) => setTimeout(r, delayMs));
  }
  return { pages, total, done: true, reason: 'limit' };
})
"""


def count():
    return len(list(RAW.glob("*.json"))) if RAW.exists() else 0


def save(url, body, kind="response"):
    if not body or len(body) < 20:
        return False
    h = hashlib.sha1((url + "|" + body).encode("utf-8", "replace")).hexdigest()[:16]
    if h in _seen:
        return False
    _seen.add(h)
    RAW.mkdir(parents=True, exist_ok=True)
    if any(RAW.glob(f"*-{h}.json")):
        return False
    (RAW / f"{int(time.time() * 1000)}-{h}.json").write_text(
        json.dumps({"url": url, "kind": kind, "body": body}, ensure_ascii=False), encoding="utf-8")
    status["captured"] = count()
    return True


class WS:
    def __init__(self, url):
        assert url.startswith("ws://")
        hostport, path = url[5:].split("/", 1)
        host, port = hostport.split(":")
        self.sock = socket.create_connection((host, int(port)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (f"GET /{path} HTTP/1.1\r\nHost: {hostport}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
               f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n")
        self.sock.sendall(req.encode())
        resp = b""
        while b"\r\n\r\n" not in resp:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise ConnectionError("handshake failed")
            resp += chunk
        if b" 101 " not in resp.split(b"\r\n", 1)[0]:
            raise ConnectionError(resp[:200].decode("latin1"))
        self.buf = resp.split(b"\r\n\r\n", 1)[1]
        self.lock = threading.Lock()
        self.sock.settimeout(None)

    def send(self, text):
        data = text.encode("utf-8")
        mask = os.urandom(4)
        n = len(data)
        head = bytes([0x81])
        if n < 126:
            head += bytes([0x80 | n])
        elif n < 65536:
            head += bytes([0x80 | 126]) + struct.pack(">H", n)
        else:
            head += bytes([0x80 | 127]) + struct.pack(">Q", n)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
        with self.lock:
            self.sock.sendall(head + mask + masked)

    def _read(self, n):
        while len(self.buf) < n:
            chunk = self.sock.recv(1 << 20)
            if not chunk:
                raise ConnectionError("closed")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def recv(self):
        parts = []
        while True:
            b1, b2 = self._read(2)
            op, n = b1 & 0x0F, b2 & 0x7F
            if n == 126:
                n = struct.unpack(">H", self._read(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._read(8))[0]
            if b2 & 0x80:
                mask = self._read(4)
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(self._read(n)))
            else:
                payload = self._read(n)
            if op == 0x8:
                raise ConnectionError("closed")
            if op == 0x9:
                continue
            parts.append(payload)
            if b1 & 0x80:
                return b"".join(parts).decode("utf-8", "replace")


class Watcher:
    def collect(self, max_pages=400, delay_ms=2500, known_ids=()):
        if status["collecting"] or cafe.status["running"] or not self.ws:
            return False
        status.update(collecting=True, pages=0, posts=0, result=None)
        expr = f"{COLLECT_JS}({int(max_pages)}, {int(delay_ms)}, {json.dumps(list(known_ids))})"
        self.call("Runtime.evaluate", {"expression": expr, "awaitPromise": True, "returnByValue": True,
                                       "userGesture": True}, ("collect", "collect"))
        threading.Thread(target=self._progress, daemon=True).start()
        return True

    def collect_cafe(self):
        if status["collecting"] or cafe.status["running"] or not self.ws:
            return False
        cafe.status.update(running=True, error=None)
        try:
            self.call("Runtime.evaluate", {"expression": cafe_collect.COLLECT, "awaitPromise": True,
                                           "returnByValue": True}, ("cafe", "cafe"))
            return True
        except OSError:
            cafe.finish(None)
            return False

    def _progress(self):
        while status["collecting"]:
            time.sleep(2)
            try:
                self.call("Runtime.evaluate", {"expression": "window.__fishpointProgress || null", "returnByValue": True},
                          ("progress", "progress"))
            except Exception:
                pass

    def __init__(self, debug_port):
        self.port = debug_port
        self.ws = None
        self.next_id = 0
        self.pending = {}
        self.requests = {}

    def call(self, method, params=None, meta=None):
        self.next_id += 1
        if meta:
            self.pending[self.next_id] = meta
        self.ws.send(json.dumps({"id": self.next_id, "method": method, "params": params or {}}))

    def find_page(self):
        for _ in range(60):
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json", timeout=3) as r:
                    targets = json.load(r)
                pages = [t for t in targets if t.get("type") == "page" and t.get("webSocketDebuggerUrl")]
                for t in pages:
                    if "rr4farmtrof" in t.get("url", ""):
                        return t["webSocketDebuggerUrl"]
                if pages:
                    return pages[0]["webSocketDebuggerUrl"]
            except Exception:
                pass
            time.sleep(1)
        return None

    def run(self):
        while True:
            url = self.find_page()
            if not url:
                status.update(connected=False)
                return
            try:
                self.ws = WS(url)
                status.update(connected=True, error=None)
                self.call("Network.enable", {"maxResourceBufferSize": 20_000_000, "maxTotalBufferSize": 100_000_000})
                self.call("Page.enable")
                while True:
                    self.handle(json.loads(self.ws.recv()))
            except Exception as e:
                status.update(connected=False, error=str(e), collecting=False)
                if cafe.status["running"]:
                    cafe.finish(None)
                self.ws = None
                time.sleep(2)

    def handle(self, msg):
        if "id" in msg:
            meta = self.pending.pop(msg["id"], None)
            res = msg.get("result") or {}
            if meta and meta[0] == "cafe":
                cafe.finish((res.get("result") or {}).get("value"))
                return
            if meta and meta[0] == "progress":
                v = (res.get("result") or {}).get("value")
                if isinstance(v, dict):
                    status.update(pages=v.get("pages", 0), posts=v.get("total", 0))
                return
            if meta and meta[0] == "collect":
                v = (res.get("result") or {}).get("value")
                exc = res.get("exceptionDetails")
                status.update(collecting=False, result=v if v else {"error": str(exc or msg.get("error"))[:300]})
                if on_collect_done:
                    threading.Thread(target=on_collect_done, daemon=True).start()
                return
            if meta and res:
                url, kind = meta
                body = res.get("body") if "body" in res else (res.get("result") or {}).get("value")
                if body and res.get("base64Encoded"):
                    try:
                        body = base64.b64decode(body).decode("utf-8", "replace")
                    except Exception:
                        body = None
                if isinstance(body, str):
                    if url.endswith("/pages/cafe_data.php"):
                        cafe.capture(body)
                    else:
                        save(url, body, kind)
            return
        method, p = msg.get("method"), msg.get("params") or {}
        if method == "Network.responseReceived":
            url = p["response"]["url"]
            rtype = p.get("type")
            clean = url.split("?", 1)[0]
            if rtype in ("XHR", "Fetch") and clean.startswith(HOSTS) and clean.endswith(
                    ("/pages/cafe_data.php", "/assets/data/points-page-v1.json")):
                self.requests[p["requestId"]] = (clean, rtype)
        elif method == "Network.loadingFinished":
            meta = self.requests.pop(p["requestId"], None)
            if meta:
                self.call("Network.getResponseBody", {"requestId": p["requestId"]}, (meta[0], meta[1].lower()))


on_collect_done = None


def start(debug_port):
    global current
    status["captured"] = count()
    current = Watcher(debug_port)
    threading.Thread(target=current.run, daemon=True).start()
