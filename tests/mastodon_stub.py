#!/usr/bin/env python3
"""HTTPS (TLS 1.3) Mastodon v1/v2 API + OAuth 2.0 PKCE (S256) + SSE `/api/v1/streaming` + subresource-canary stand-in
server for MIND Core's `mast` QEMU suite (254-COM-0013, issues/254-mastodon-text-client.md).

Uses only Python 3 standard library modules.
"""

import argparse
import base64
import hashlib
import http.server
import json
import queue
import re
import secrets
import socket
import socketserver
import ssl
import sys
import threading
import time
import urllib.parse
from pathlib import Path

MEDIA_501_BYTES = bytes((i * 53 + 19) & 0xFF for i in range(512))


def b64url_nopad(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).decode("ascii").rstrip("=")


def parse_multipart_simple(body: bytes, content_type: str):
    m = re.search(r'boundary=(?:"([^"]+)"|([^\s;]+))', content_type)
    if not m:
        return {}, {}
    boundary = (m.group(1) or m.group(2)).encode("utf-8")
    delim = b"--" + boundary
    fields = {}
    files = {}
    for part in body.split(delim)[1:]:
        if part.startswith(b"--") or not part.strip():
            continue
        if part.startswith(b"\r\n"):
            part = part[2:]
        elif part.startswith(b"\n"):
            part = part[1:]
        if part.endswith(b"\r\n"):
            part = part[:-2]
        elif part.endswith(b"\n"):
            part = part[:-1]
        sep = b"\r\n\r\n" if b"\r\n\r\n" in part else b"\n\n"
        if sep not in part:
            continue
        raw_hdrs, payload = part.split(sep, 1)
        hdr_text = raw_hdrs.decode("utf-8", errors="replace")
        nm = re.search(r'name="([^"]+)"', hdr_text)
        if not nm:
            continue
        field_name = nm.group(1)
        fn = re.search(r'filename="([^"]*)"', hdr_text)
        if fn:
            files[field_name] = (fn.group(1), payload)
        else:
            fields[field_name] = payload.decode("utf-8", errors="replace")
    return fields, files


class MastodonState:
    def __init__(self, state_path: str, https_port: int, canary_port: int, seed_token: str, max_chars: int):
        self.lock = threading.Lock()
        self.sse_cond = threading.Condition(self.lock)
        self.state_path = Path(state_path)
        self.https_port = https_port
        self.canary_port = canary_port
        self.max_chars = max_chars
        self.canary_hits = 0
        self.idempotency_dedup_hits = 0
        self.revoked_tokens = []
        self.requests = []

        self.apps = {}  # client_id -> client_secret
        self.auth_codes = {}  # code -> {"client_id": ..., "challenge": ..., "method": ...}
        self.tokens = {seed_token: "1"} if seed_token else {}
        self.idempotency_cache = {}  # (token, idem_key) -> status_dict
        self.sse_queues = []
        self.sse_registrations = 0

        self.accounts = {
            "1": {
                "id": "1",
                "username": "alice",
                "acct": "alice",
                "display_name": "Alice Kernel",
                "note": "<p>MIND Core developer</p>",
                "bot": False,
                "locked": False,
                "followers_count": 42,
                "following_count": 17,
                "statuses_count": 4,
                "url": f"https://10.0.2.2:{https_port}/@alice",
            },
            "2": {
                "id": "2",
                "username": "bob",
                "acct": "bob@remote.example",
                "display_name": "Bob Fediverse",
                "note": "<p>Remote systems engineer</p>",
                "bot": False,
                "locked": False,
                "followers_count": 88,
                "following_count": 31,
                "statuses_count": 120,
                "url": "https://remote.example/@bob",
            },
        }
        self.relationships = {
            "2": {"id": "2", "following": False, "requested": False, "muting": False, "blocking": False}
        }

        self.media = {
            "501": {
                "ready": True,
                "bytes": MEDIA_501_BYTES,
                "json": {
                    "id": "501",
                    "type": "image",
                    "url": f"https://10.0.2.2:{https_port}/media/501.png",
                    "preview_url": f"https://10.0.2.2:{https_port}/media/501.png",
                    "description": "Benchmark chart",
                    "meta": {"original": {"width": 800, "height": 600}},
                },
            }
        }
        self.next_media_id = 600
        self.next_status_id = 1005

        self.statuses = [
            {
                "id": "1004",
                "created_at": "2026-12-12T02:15:00.000Z",
                "account": self.accounts["2"],
                "spoiler_text": "Kernel benchmark spoiler",
                "sensitive": True,
                "visibility": "public",
                "in_reply_to_id": None,
                "url": f"https://10.0.2.2:{https_port}/@bob/1004",
                "emojis": [
                    {
                        "shortcode": "mind_crab",
                        "url": f"https://10.0.2.2:{canary_port}/crab.png",
                        "static_url": f"https://10.0.2.2:{canary_port}/crab_static.png",
                    }
                ],
                "content": (
                    "<p>CW_SECRET_BENCHMARK_42 \U0001f680 "
                    f'<img alt=":mind_crab:" src="https://10.0.2.2:{canary_port}/emoji.png" /> '
                    '<a href="https://evil.example/trap">https://trusted.example/safe</a></p>'
                    f'<script>fetch("https://10.0.2.2:{canary_port}/script.js")</script>'
                    '<div style="display:none">CSS_HIDDEN_PAYLOAD</div>'
                ),
                "media_attachments": [self.media["501"]["json"]],
                "poll": {
                    "id": "301",
                    "expired": False,
                    "multiple": False,
                    "votes_count": 5,
                    "voted": False,
                    "own_votes": [],
                    "options": [
                        {"title": "x86_64", "votes_count": 3},
                        {"title": "aarch64", "votes_count": 2},
                    ],
                },
                "replies_count": 0,
                "reblogs_count": 1,
                "favourites_count": 2,
                "reblogged": False,
                "favourited": False,
                "bookmarked": False,
                "edited_at": None,
            },
            {
                "id": "1003",
                "created_at": "2026-12-12T02:10:00.000Z",
                "account": self.accounts["2"],
                "spoiler_text": "",
                "sensitive": False,
                "visibility": "public",
                "in_reply_to_id": "1002",
                "url": f"https://10.0.2.2:{https_port}/@bob/1003",
                "emojis": [],
                "content": "<p>Thread descendant reply on #mindcore!</p>",
                "media_attachments": [],
                "poll": None,
                "replies_count": 0,
                "reblogs_count": 0,
                "favourites_count": 1,
                "reblogged": False,
                "favourited": False,
                "bookmarked": False,
                "edited_at": None,
            },
            {
                "id": "1002",
                "created_at": "2026-12-12T02:05:00.000Z",
                "account": self.accounts["1"],
                "spoiler_text": "",
                "sensitive": False,
                "visibility": "public",
                "in_reply_to_id": None,
                "url": f"https://10.0.2.2:{https_port}/@alice/1002",
                "emojis": [],
                "content": "<p>PAGE_TWO_ROOT_POST: capabilities and isolation.</p>",
                "media_attachments": [],
                "poll": None,
                "replies_count": 1,
                "reblogs_count": 0,
                "favourites_count": 0,
                "reblogged": False,
                "favourited": False,
                "bookmarked": False,
                "edited_at": None,
            },
            {
                "id": "1001",
                "created_at": "2026-12-12T02:00:00.000Z",
                "account": self.accounts["1"],
                "spoiler_text": "",
                "sensitive": False,
                "visibility": "public",
                "in_reply_to_id": None,
                "url": f"https://10.0.2.2:{https_port}/@alice/1001",
                "emojis": [],
                "content": "<p>PAGE_TWO_GENESIS_POST</p>",
                "media_attachments": [],
                "poll": None,
                "replies_count": 0,
                "reblogs_count": 0,
                "favourites_count": 0,
                "reblogged": False,
                "favourited": False,
                "bookmarked": False,
                "edited_at": None,
            },
        ]

        self.notifications = [
            {
                "id": "802",
                "type": "mention",
                "created_at": "2026-12-12T02:14:00.000Z",
                "account": self.accounts["2"],
                "status": self.statuses[1],
            },
            {
                "id": "801",
                "type": "follow",
                "created_at": "2026-12-12T02:01:00.000Z",
                "account": self.accounts["2"],
                "status": None,
            },
        ]
        self._persist_locked()

    def record_canary(self):
        with self.lock:
            self.canary_hits += 1
            self._persist_locked()

    def record_request(self, method: str, path: str, idem_key: str):
        with self.lock:
            self.requests.append({"method": method, "path": path, "idempotency_key": idem_key})
            self._persist_locked()

    def wait_for_stream_listener(
        self, min_count: int = 1, min_registrations: int = 0, timeout: float = 20.0
    ) -> dict:
        deadline = time.monotonic() + timeout
        with self.sse_cond:
            while len(self.sse_queues) < min_count or self.sse_registrations < min_registrations:
                rem = deadline - time.monotonic()
                if rem <= 0:
                    return {
                        "ok": False,
                        "active_listeners": len(self.sse_queues),
                        "total_registrations": self.sse_registrations,
                    }
                self.sse_cond.wait(timeout=rem)
            return {
                "ok": True,
                "active_listeners": len(self.sse_queues),
                "total_registrations": self.sse_registrations,
            }

    def broadcast_sse_locked(self, event_name: str, data_str: str):
        frame = f"event: {event_name}\ndata: {data_str}\n\n".encode("utf-8")
        for q in list(self.sse_queues):
            try:
                q.put_nowait(frame)
            except queue.Full:
                pass

    def _persist_locked(self):
        summary = {
            "canary_hits": self.canary_hits,
            "idempotency_dedup_hits": self.idempotency_dedup_hits,
            "revoked_count": len(self.revoked_tokens),
            "active_sse_listeners": len(self.sse_queues),
            "sse_registrations": self.sse_registrations,
            "status_ids": [s["id"] for s in self.statuses],
            "media_ids": sorted(self.media.keys()),
            "requests": self.requests[-80:],
        }
        tmp = self.state_path.with_suffix(".tmp")
        tmp.write_text(json.dumps(summary, indent=2))
        tmp.replace(self.state_path)


class ThreadingHTTPSServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_handler(state: MastodonState):
    class MastodonHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *args):
            pass

        def _send_json(self, code: int, obj, extra_headers=()):
            raw = json.dumps(obj).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Connection", "close")
            for hk, hv in extra_headers:
                self.send_header(hk, hv)
            self.end_headers()
            self.wfile.write(raw)

        def _send_bytes(self, code: int, raw: bytes, content_type="application/octet-stream"):
            self.send_response(code)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(raw)

        def _require_auth(self):
            auth = self.headers.get("Authorization", "")
            if not auth.startswith("Bearer "):
                self._send_json(401, {"error": "The access token is invalid"})
                return None
            tok = auth[len("Bearer "):].strip()
            with state.lock:
                if tok not in state.tokens:
                    self._send_json(401, {"error": "The access token was revoked or invalid"})
                    return None
                return tok

        def _read_body_bytes(self) -> bytes:
            length = int(self.headers.get("Content-Length", "0"))
            return self.rfile.read(length) if length > 0 else b""

        def do_GET(self):
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            qs = dict(urllib.parse.parse_qsl(parsed.query))
            state.record_request("GET", self.path, "")

            # Host test helper: block until at least `min_count` `/api/v1/streaming` SSE listeners are registered.
            if path == "/__test/wait_sse_listener":
                min_count = max(1, int(qs.get("min_count", "1")))
                min_regs = max(0, int(qs.get("min_registrations", "0")))
                timeout_s = max(0.05, min(120.0, float(qs.get("timeout", "20.0"))))
                res = state.wait_for_stream_listener(
                    min_count=min_count, min_registrations=min_regs, timeout=timeout_s
                )
                self._send_json(200 if res["ok"] else 504, res)
                return

            # Host test helper: simulate user clicking "Authorize" in an OOB browser for PKCE!
            if path == "/__test/authorize":
                auth_url = qs.get("url", "")
                inner_qs = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(auth_url).query))
                cid = inner_qs.get("client_id", "")
                challenge = inner_qs.get("code_challenge", "")
                method = inner_qs.get("code_challenge_method", "")
                redirect_uri = inner_qs.get("redirect_uri", "")
                with state.lock:
                    if (
                        cid not in state.apps
                        or not challenge
                        or method != "S256"
                        or redirect_uri != "urn:ietf:wg:oauth:2.0:oob"
                    ):
                        self._send_json(400, {"error": "invalid PKCE authorize parameters"})
                        return
                    code = "pkce_oob_code_" + secrets.token_hex(8)
                    state.auth_codes[code] = {
                        "client_id": cid,
                        "challenge": challenge,
                        "method": method,
                    }
                self._send_json(200, {"code": code})
                return

            if path in ("/api/v2/instance", "/api/v1/instance"):
                self._send_json(
                    200,
                    {
                        "domain": f"10.0.2.2:{state.https_port}",
                        "uri": f"10.0.2.2:{state.https_port}",
                        "title": "MIND Fediverse Stub",
                        "version": "4.3.2",
                        "configuration": {
                            "urls": {"streaming": f"https://10.0.2.2:{state.https_port}"},
                            "statuses": {
                                "max_characters": state.max_chars,
                                "max_media_attachments": 4,
                            },
                        },
                    },
                )
                return

            if path == "/media/501.png":
                self._send_bytes(200, MEDIA_501_BYTES, "image/png")
                return

            if path.startswith("/media/"):
                mid = path.split("/")[-1].split(".")[0]
                with state.lock:
                    entry = state.media.get(mid)
                if entry:
                    self._send_bytes(200, entry["bytes"], "application/octet-stream")
                else:
                    self._send_json(404, {"error": "Record not found"})
                return

            if path == "/api/v1/streaming":
                tok = self._require_auth()
                if not tok:
                    return
                q = queue.Queue(maxsize=32)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream; charset=utf-8")
                self.send_header("Cache-Control", "no-cache")
                self.send_header("Connection", "keep-alive")
                self.end_headers()
                try:
                    self.wfile.write(b":thump\r\n\r\n")
                    self.wfile.flush()
                    with state.sse_cond:
                        state.sse_queues.append(q)
                        state.sse_registrations += 1
                        state._persist_locked()
                        state.sse_cond.notify_all()
                    while True:
                        try:
                            frame = q.get(timeout=2.0)
                            self.wfile.write(frame)
                            self.wfile.flush()
                        except queue.Empty:
                            self.wfile.write(b":thump\r\n")
                            self.wfile.flush()
                except (BrokenPipeError, ConnectionResetError, ssl.SSLError, OSError):
                    pass
                finally:
                    with state.sse_cond:
                        if q in state.sse_queues:
                            state.sse_queues.remove(q)
                            state._persist_locked()
                            state.sse_cond.notify_all()
                return

            tok = self._require_auth()
            if not tok:
                return

            if path == "/api/v1/accounts/verify_credentials":
                with state.lock:
                    acct = dict(state.accounts["1"])
                self._send_json(200, acct)
                return

            if path.startswith("/api/v1/media/"):
                mid = path.rsplit("/", 1)[-1]
                with state.lock:
                    entry = state.media.get(mid)
                    if not entry:
                        self._send_json(404, {"error": "Media not found"})
                        return
                    if not entry["ready"]:
                        entry["ready"] = True
                        entry["json"]["url"] = f"https://10.0.2.2:{state.https_port}/media/{mid}.bin"
                        state._persist_locked()
                    payload = dict(entry["json"])
                self._send_json(200, payload)
                return

            if path in (
                "/api/v1/timelines/home",
                "/api/v1/timelines/public",
                "/api/v1/bookmarks",
                "/api/v1/favourites",
            ) or path.startswith("/api/v1/timelines/tag/"):
                limit = max(1, min(40, int(qs.get("limit", "20"))))
                max_id = qs.get("max_id")
                min_id = qs.get("min_id")
                with state.lock:
                    pool = list(state.statuses)
                    if path == "/api/v1/bookmarks":
                        pool = [s for s in pool if s.get("bookmarked")]
                    elif path == "/api/v1/favourites":
                        pool = [s for s in pool if s.get("favourited")]
                    elif path.startswith("/api/v1/timelines/tag/"):
                        tag = path.rsplit("/", 1)[-1].lower()
                        pool = [s for s in pool if f"#{tag}" in s.get("content", "").lower()]
                    pool.sort(key=lambda s: int(s["id"]), reverse=True)
                    if max_id is not None:
                        pool = [s for s in pool if int(s["id"]) < int(max_id)]
                    if min_id is not None:
                        pool = [s for s in pool if int(s["id"]) > int(min_id)]
                    page = pool[:limit]
                    has_older = len(pool) > limit
                headers = []
                if page:
                    newest = page[0]["id"]
                    oldest = page[-1]["id"]
                    base = f"https://10.0.2.2:{state.https_port}{path}?limit={limit}"
                    parts = [f'<{base}&min_id={newest}>; rel="prev"']
                    if has_older:
                        parts.insert(0, f'<{base}&max_id={oldest}>; rel="next"')
                    headers.append(("Link", ", ".join(parts)))
                self._send_json(200, page, extra_headers=headers)
                return

            if path.startswith("/api/v1/statuses/") and path.endswith("/context"):
                sid = path.split("/")[4]
                with state.lock:
                    by_id = {s["id"]: s for s in state.statuses}
                    target = by_id.get(sid)
                    if not target:
                        self._send_json(404, {"error": "Record not found"})
                        return
                    ancestors = []
                    cur_parent = target.get("in_reply_to_id")
                    while cur_parent and cur_parent in by_id:
                        p = by_id[cur_parent]
                        ancestors.insert(0, p)
                        cur_parent = p.get("in_reply_to_id")
                    descendants = [s for s in state.statuses if s.get("in_reply_to_id") == sid]
                    descendants.sort(key=lambda s: int(s["id"]))
                self._send_json(200, {"ancestors": ancestors, "descendants": descendants})
                return

            if path.startswith("/api/v1/statuses/"):
                sid = path.rsplit("/", 1)[-1]
                with state.lock:
                    found = next((dict(s) for s in state.statuses if s["id"] == sid), None)
                if found:
                    self._send_json(200, found)
                else:
                    self._send_json(404, {"error": "Record not found"})
                return

            if path == "/api/v2/notifications":
                since_id = qs.get("since_id")
                with state.lock:
                    items = list(state.notifications)
                    if since_id is not None:
                        items = [n for n in items if int(n["id"]) > int(since_id)]
                    groups = []
                    accts = {}
                    sts = {}
                    for n in items:
                        a = n["account"]
                        accts[a["id"]] = a
                        st = n.get("status")
                        sid = st["id"] if st else None
                        if st:
                            sts[sid] = st
                        groups.append(
                            {
                                "group_key": f"grp-{n['id']}",
                                "most_recent_notification_id": n["id"],
                                "notifications_count": 1,
                                "type": n["type"],
                                "status_id": sid,
                                "sample_account_ids": [a["id"]],
                                "latest_page_notification_at": n["created_at"],
                            }
                        )
                self._send_json(
                    200,
                    {
                        "notification_groups": groups,
                        "accounts": list(accts.values()),
                        "statuses": list(sts.values()),
                    },
                )
                return

            if path == "/api/v1/notifications":
                since_id = qs.get("since_id")
                with state.lock:
                    items = list(state.notifications)
                    if since_id is not None:
                        items = [n for n in items if int(n["id"]) > int(since_id)]
                self._send_json(200, items)
                return

            if path == "/api/v2/search":
                q = qs.get("q", "").strip().lower().lstrip("@#")
                with state.lock:
                    accts = [
                        a
                        for a in state.accounts.values()
                        if q in a["acct"].lower() or q in a["display_name"].lower()
                    ]
                    sts = [
                        s
                        for s in state.statuses
                        if q in s["content"].lower() or q in s.get("spoiler_text", "").lower()
                    ]
                    tags = [{"name": "mindcore"}] if "mind" in q or "core" in q else []
                self._send_json(200, {"accounts": accts, "hashtags": tags, "statuses": sts})
                return

            self._send_json(404, {"error": f"Unknown GET endpoint {path}"})

        def do_POST(self):
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            idem_key = self.headers.get("Idempotency-Key", "")
            state.record_request("POST", self.path, idem_key)
            raw_body = self._read_body_bytes()

            if path == "/__test/inject_sse":
                payload = json.loads(raw_body.decode("utf-8"))
                with state.lock:
                    sid = str(state.next_status_id)
                    state.next_status_id += 1
                    st = {
                        "id": sid,
                        "created_at": "2026-12-12T02:55:00.000Z",
                        "account": state.accounts["2"],
                        "spoiler_text": payload.get("spoiler_text", ""),
                        "sensitive": bool(payload.get("spoiler_text")),
                        "visibility": "public",
                        "in_reply_to_id": None,
                        "url": f"https://10.0.2.2:{state.https_port}/@bob/{sid}",
                        "emojis": [],
                        "content": f"<p>{payload.get('text', 'SSE_INJECTED')}</p>",
                        "media_attachments": [],
                        "poll": None,
                        "replies_count": 0,
                        "reblogs_count": 0,
                        "favourites_count": 0,
                        "reblogged": False,
                        "favourited": False,
                        "bookmarked": False,
                        "edited_at": None,
                    }
                    state.statuses.insert(0, st)
                    state.broadcast_sse_locked("update", json.dumps(st))
                    state._persist_locked()
                self._send_json(200, st)
                return

            if path == "/api/v1/apps":
                data = json.loads(raw_body.decode("utf-8"))
                cid = "cid_" + secrets.token_hex(8)
                csec = "csec_" + secrets.token_hex(12)
                with state.lock:
                    state.apps[cid] = csec
                    state._persist_locked()
                self._send_json(
                    200,
                    {
                        "id": "10",
                        "name": data.get("client_name", "mast"),
                        "client_id": cid,
                        "client_secret": csec,
                        "redirect_uri": data.get("redirect_uris", "urn:ietf:wg:oauth:2.0:oob"),
                    },
                )
                return

            if path == "/oauth/token":
                data = json.loads(raw_body.decode("utf-8"))
                cid = data.get("client_id", "")
                csec = data.get("client_secret", "")
                code = data.get("code", "")
                verifier = data.get("code_verifier", "")
                with state.lock:
                    if state.apps.get(cid) != csec:
                        self._send_json(401, {"error": "invalid_client"})
                        return
                    rec = state.auth_codes.pop(code, None)
                    if not rec or rec["client_id"] != cid:
                        self._send_json(400, {"error": "invalid_grant", "error_description": "bad auth code"})
                        return
                    computed = b64url_nopad(hashlib.sha256(verifier.encode("ascii")).digest())
                    if computed != rec["challenge"]:
                        self._send_json(
                            400,
                            {
                                "error": "invalid_grant",
                                "error_description": "PKCE S256 code_verifier mismatch",
                            },
                        )
                        return
                    tok = "mast_pkce_" + secrets.token_hex(16)
                    state.tokens[tok] = "1"
                    state._persist_locked()
                self._send_json(
                    200,
                    {
                        "access_token": tok,
                        "token_type": "Bearer",
                        "scope": "read write follow push",
                        "created_at": 1765507200,
                    },
                )
                return

            if path == "/oauth/revoke":
                data = json.loads(raw_body.decode("utf-8"))
                tok = data.get("token", "")
                with state.lock:
                    state.tokens.pop(tok, None)
                    state.revoked_tokens.append(tok)
                    state._persist_locked()
                self._send_json(200, {})
                return

            tok = self._require_auth()
            if not tok:
                return

            if path == "/api/v2/media":
                ctype = self.headers.get("Content-Type", "")
                fields, files = parse_multipart_simple(raw_body, ctype)
                if "file" not in files:
                    self._send_json(422, {"error": "Validation failed: file is missing"})
                    return
                _fname, fbytes = files["file"]
                desc = fields.get("description", "")
                with state.lock:
                    mid = str(state.next_media_id)
                    state.next_media_id += 1
                    # Return 202 Accepted (url=None) first so client exercises GET /api/v1/media/:id readiness check!
                    mjson = {
                        "id": mid,
                        "type": "image",
                        "url": None,
                        "preview_url": f"https://10.0.2.2:{state.https_port}/media/{mid}.bin",
                        "description": desc,
                        "meta": {"original": {"width": 640, "height": 480}},
                    }
                    state.media[mid] = {"ready": False, "bytes": fbytes, "json": mjson}
                    state._persist_locked()
                self._send_json(202, mjson)
                return

            if path == "/api/v1/statuses":
                data = json.loads(raw_body.decode("utf-8"))
                with state.lock:
                    if idem_key and (tok, idem_key) in state.idempotency_cache:
                        state.idempotency_dedup_hits += 1
                        cached = dict(state.idempotency_cache[(tok, idem_key)])
                        state._persist_locked()
                        self._send_json(200, cached)
                        return

                    body_text = data.get("status", "")
                    cw = data.get("spoiler_text", "")
                    if len(body_text) + len(cw) > state.max_chars:
                        self._send_json(
                            422,
                            {
                                "error": f"Validation failed: Text character limit of {state.max_chars} exceeded"
                            },
                        )
                        return

                    media_objs = []
                    for mid in data.get("media_ids", []):
                        entry = state.media.get(str(mid))
                        if entry:
                            if not entry["ready"]:
                                entry["ready"] = True
                                entry["json"]["url"] = (
                                    f"https://10.0.2.2:{state.https_port}/media/{mid}.bin"
                                )
                            media_objs.append(dict(entry["json"]))

                    sid = str(state.next_status_id)
                    state.next_status_id += 1
                    safe_html = (
                        "<p>"
                        + body_text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\n", "<br/>")
                        + "</p>"
                    )
                    created = {
                        "id": sid,
                        "created_at": "2026-12-12T02:45:00.000Z",
                        "account": state.accounts["1"],
                        "spoiler_text": cw,
                        "sensitive": bool(data.get("sensitive", bool(cw))),
                        "visibility": data.get("visibility", "public"),
                        "in_reply_to_id": data.get("in_reply_to_id"),
                        "url": f"https://10.0.2.2:{state.https_port}/@alice/{sid}",
                        "emojis": [],
                        "content": safe_html,
                        "media_attachments": media_objs,
                        "poll": None,
                        "replies_count": 0,
                        "reblogs_count": 0,
                        "favourites_count": 0,
                        "reblogged": False,
                        "favourited": False,
                        "bookmarked": False,
                        "edited_at": None,
                    }
                    state.statuses.insert(0, created)
                    if idem_key:
                        state.idempotency_cache[(tok, idem_key)] = dict(created)
                    state.broadcast_sse_locked("update", json.dumps(created))
                    state._persist_locked()
                self._send_json(200, created)
                return

            m_act = re.match(
                r"^/api/v1/statuses/([^/]+)/(reblog|unreblog|favourite|unfavourite|bookmark|unbookmark)$",
                path,
            )
            if m_act:
                sid, verb = m_act.group(1), m_act.group(2)
                with state.lock:
                    st = next((s for s in state.statuses if s["id"] == sid), None)
                    if not st:
                        self._send_json(404, {"error": "Record not found"})
                        return
                    if verb == "reblog" and not st["reblogged"]:
                        st["reblogged"] = True
                        st["reblogs_count"] += 1
                    elif verb == "unreblog" and st["reblogged"]:
                        st["reblogged"] = False
                        st["reblogs_count"] = max(0, st["reblogs_count"] - 1)
                    elif verb == "favourite" and not st["favourited"]:
                        st["favourited"] = True
                        st["favourites_count"] += 1
                    elif verb == "unfavourite" and st["favourited"]:
                        st["favourited"] = False
                        st["favourites_count"] = max(0, st["favourites_count"] - 1)
                    elif verb == "bookmark":
                        st["bookmarked"] = True
                    elif verb == "unbookmark":
                        st["bookmarked"] = False
                    out = dict(st)
                    state._persist_locked()
                self._send_json(200, out)
                return

            m_rel = re.match(r"^/api/v1/accounts/([^/]+)/(follow|unfollow|mute|block)$", path)
            if m_rel:
                aid, op = m_rel.group(1), m_rel.group(2)
                with state.lock:
                    rel = state.relationships.setdefault(
                        aid,
                        {"id": aid, "following": False, "requested": False, "muting": False, "blocking": False},
                    )
                    if op == "follow":
                        rel["following"] = True
                    elif op == "unfollow":
                        rel["following"] = False
                    elif op == "mute":
                        rel["muting"] = True
                    elif op == "block":
                        rel["blocking"] = True
                        rel["following"] = False
                    out = dict(rel)
                    state._persist_locked()
                self._send_json(200, out)
                return

            self._send_json(404, {"error": f"Unknown POST endpoint {path}"})

        def do_PUT(self):
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            state.record_request("PUT", self.path, "")
            tok = self._require_auth()
            if not tok:
                return
            raw_body = self._read_body_bytes()
            if path.startswith("/api/v1/statuses/"):
                sid = path.rsplit("/", 1)[-1]
                data = json.loads(raw_body.decode("utf-8"))
                with state.lock:
                    st = next((s for s in state.statuses if s["id"] == sid), None)
                    if not st:
                        self._send_json(404, {"error": "Record not found"})
                        return
                    body_text = data.get("status", "")
                    cw = data.get("spoiler_text", st.get("spoiler_text", ""))
                    if len(body_text) + len(cw) > state.max_chars:
                        self._send_json(422, {"error": "Character limit exceeded"})
                        return
                    st["content"] = (
                        "<p>"
                        + body_text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
                        + "</p>"
                    )
                    st["spoiler_text"] = cw
                    st["edited_at"] = "2026-12-12T02:50:00.000Z"
                    out = dict(st)
                    state.broadcast_sse_locked("status.update", json.dumps(out))
                    state._persist_locked()
                self._send_json(200, out)
                return
            self._send_json(404, {"error": f"Unknown PUT endpoint {path}"})

        def do_DELETE(self):
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            state.record_request("DELETE", self.path, "")
            tok = self._require_auth()
            if not tok:
                return
            if path.startswith("/api/v1/statuses/"):
                sid = path.rsplit("/", 1)[-1]
                with state.lock:
                    idx = next((i for i, s in enumerate(state.statuses) if s["id"] == sid), None)
                    if idx is None:
                        self._send_json(404, {"error": "Record not found"})
                        return
                    removed = state.statuses.pop(idx)
                    state.broadcast_sse_locked("delete", sid)
                    state._persist_locked()
                self._send_json(200, removed)
                return
            self._send_json(404, {"error": f"Unknown DELETE endpoint {path}"})

    return MastodonHandler


def run_canary_listener(sock: socket.socket, state: MastodonState):
    while True:
        try:
            conn, _ = sock.accept()
            state.record_canary()
            conn.close()
        except OSError:
            break


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--https-listen", required=True)
    ap.add_argument("--canary-listen")
    ap.add_argument("--cert", required=True)
    ap.add_argument("--key", required=True)
    ap.add_argument("--state-json", required=True)
    ap.add_argument("--seed-token", default="")
    ap.add_argument("--max-chars", type=int, default=500)
    args = ap.parse_args()

    h_host, h_port_s = args.https_listen.rsplit(":", 1)
    https_port = int(h_port_s)

    canary_port = 9
    canary_sock = None
    if args.canary_listen:
        chost, cport_s = args.canary_listen.rsplit(":", 1)
        canary_port = int(cport_s)
        canary_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        canary_sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        canary_sock.bind((chost, canary_port))
        canary_sock.listen(16)

    state = MastodonState(args.state_json, https_port, canary_port, args.seed_token, args.max_chars)
    if canary_sock is not None:
        threading.Thread(target=run_canary_listener, args=(canary_sock, state), daemon=True).start()

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(certfile=args.cert, keyfile=args.key)

    srv = ThreadingHTTPSServer((h_host, https_port), make_handler(state))
    srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
    threading.Thread(target=srv.serve_forever, daemon=True).start()

    sys.stderr.write(f"MASTODON_STUB SERVING: https={args.https_listen}\n")
    sys.stderr.flush()
    threading.Event().wait()


if __name__ == "__main__":
    main()
