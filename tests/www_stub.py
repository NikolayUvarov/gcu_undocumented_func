#!/usr/bin/env python3
"""HTTPS (TLS 1.3) + optional plain-HTTP + subresource-canary stand-in web server for MIND Core's `www` QEMU suite
(255-COM-0008, issues/255-text-web-browser.md stages 1-2).

Uses only Python 3 standard library modules (`http.server`, `ssl`, `gzip`, `urllib.parse`, `json`, `threading`).
"""

import argparse
import base64
import gzip
import http.server
import json
import socket
import socketserver
import ssl
import sys
import threading
import urllib.parse
from pathlib import Path

DOWNLOAD_BYTES = bytes((i * 37 + 11) & 0xFF for i in range(512))


class WebState:
    def __init__(self, state_path, canary_port):
        self.lock = threading.Lock()
        self.state_path = Path(state_path)
        self.canary_port = canary_port
        self.canary_hits = 0
        self.requests = []
        self.submissions = []
        self._persist_locked()

    def record_request(self, scheme, method, path, has_cookie, has_auth):
        with self.lock:
            self.requests.append(
                {
                    "scheme": scheme,
                    "method": method,
                    "path": path,
                    "has_cookie": bool(has_cookie),
                    "has_auth": bool(has_auth),
                }
            )
            self._persist_locked()

    def record_submission(self, fields):
        with self.lock:
            self.submissions.append(
                {
                    "topic": fields.get("topic", ""),
                    "token": fields.get("token", ""),
                    "has_secret": bool(fields.get("secret", "")),
                }
            )
            self._persist_locked()

    def record_canary(self):
        with self.lock:
            self.canary_hits += 1
            self._persist_locked()

    def _persist_locked(self):
        summary = {
            "canary_hits": self.canary_hits,
            "request_count": len(self.requests),
            "requests": self.requests[-100:],
            "submissions": self.submissions,
        }
        tmp = self.state_path.with_suffix(".tmp")
        tmp.write_text(json.dumps(summary, indent=2))
        tmp.replace(self.state_path)


class ThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def make_handler(state: WebState, is_https: bool):
    scheme = "https" if is_https else "http"

    class PortalHandler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *args):
            pass

        def _send(self, code, body_bytes, content_type="text/html; charset=utf-8", extra_headers=()):
            self.send_response(code)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body_bytes)))
            self.send_header("Connection", "close")
            for k, v in extra_headers:
                self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body_bytes)

        def do_GET(self):
            cookie_hdr = self.headers.get("Cookie", "")
            auth_hdr = self.headers.get("Authorization", "")
            state.record_request(scheme, "GET", self.path, cookie_hdr, auth_hdr)
            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path
            qs = dict(urllib.parse.parse_qsl(parsed.query))

            if not is_https:
                html = (
                    "<!DOCTYPE html><html><head><title>Plain HTTP Page</title></head>"
                    "<body><h1>Plain Text Notice</h1><p>Served without TLS.</p></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            if path == "/":
                cport = state.canary_port
                html = f"""<!DOCTYPE html>
<html>
<head>
  <title>MIND Test Portal \U0001f680</title>
  <link rel="stylesheet" href="https://10.0.2.2:{cport}/style.css">
  <script>fetch("https://10.0.2.2:{cport}/script.js");</script>
</head>
<body>
  <h1>MIND Web Portal</h1>
  <div style="display:none">SECRET_CSS_HIDDEN_TEXT</div>
  <p hidden>SECRET_ATTR_HIDDEN_TEXT</p>
  <noscript><p>Static HTML mode verified.</p></noscript>
  <img src="https://10.0.2.2:{cport}/pixel.png" alt="Logo">
  <ul>
    <li><a href="/docs">Documentation</a></li>
    <li><a href="/redirect">Moved Guide</a></li>
    <li><a href="/cookie">Cookie Check</a></li>
    <li><a href="/download.bin">Binary Payload</a></li>
  </ul>
  <table>
    <tr><th>Track</th><th>Program</th></tr>
    <tr><td>COM</td><td>www</td></tr>
  </table>
  <form action="/search" method="GET">
    <input type="text" name="q" value="kernel">
    <button type="submit" name="go" value="Search">Search</button>
  </form>
  <form action="/submit" method="POST">
    <input type="hidden" name="token" value="csrf42">
    <input type="text" name="topic" value="tls13">
    <input type="password" name="secret" value="pw99">
    <button type="submit" name="send" value="SendFeedback">SendFeedback</button>
  </form>
</body>
</html>"""
                self._send(200, html.encode("utf-8"))
                return

            if path == "/docs":
                doc_html = (
                    "<!DOCTYPE html><html><head><title>Gzipped Docs</title></head>"
                    "<body><h1>Compressed Guide</h1><p>Decoded gzip response body cleanly.</p>"
                    "<p><a href=\"/\">Return Home</a></p></body></html>"
                ).encode("utf-8")
                gz = gzip.compress(doc_html)
                self._send(200, gz, extra_headers=[("Content-Encoding", "gzip")])
                return

            if path == "/redirect":
                self._send(302, b"Redirecting...", "text/plain; charset=utf-8", [("Location", "/landed")])
                return

            if path == "/landed":
                html = (
                    "<!DOCTYPE html><html><head><title>Landed Page</title></head>"
                    "<body><h1>Redirect Landed</h1><p>Followed 302 redirect safely.</p></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            if path == "/cross-redirect":
                target = qs.get("to", "/")
                self._send(302, b"Cross redirect...", "text/plain; charset=utf-8", [("Location", target)])
                return

            if path == "/basic":
                expected = "Basic " + base64.b64encode(b"alice:wonder").decode("ascii")
                if auth_hdr.strip() != expected:
                    self._send(
                        401,
                        b"<html><body><h1>401 Auth Required</h1></body></html>",
                        extra_headers=[("WWW-Authenticate", 'Basic realm="MIND"')],
                    )
                else:
                    self._send(200, b"<html><body><h1>Authenticated alice</h1></body></html>")
                return

            if path == "/search":
                q = qs.get("q", "")
                safe_q = q.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
                html = (
                    f"<!DOCTYPE html><html><head><title>Search: {safe_q}</title></head>"
                    f"<body><h1>Search Results</h1><p>Query matched: {safe_q}</p></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            if path == "/cookie":
                seen = cookie_hdr if cookie_hdr else "NONE"
                safe_seen = seen.replace("&", "&amp;").replace("<", "&lt;")
                html = (
                    "<!DOCTYPE html><html><head><title>Cookie Inspector</title></head>"
                    f"<body><h1>Cookie Status</h1><p>CookieSeen: {safe_seen}</p></body></html>"
                )
                self._send(
                    200,
                    html.encode("utf-8"),
                    extra_headers=[
                        ("Set-Cookie", "mind_sid=sess_777; Path=/; Max-Age=3600; Secure; HttpOnly; SameSite=Lax")
                    ],
                )
                return

            if path == "/download.bin":
                self._send(200, DOWNLOAD_BYTES, content_type="application/octet-stream")
                return

            if path == "/large-head":
                csp = "default-src 'none'; " + " ".join(f"https://cdn{i}.wikimedia.example" for i in range(280))
                html = b"<!DOCTYPE html><html><head><title>Large CSP Head</title></head><body><p>LargeHeadOK</p></body></html>"
                self._send(200, html, extra_headers=[("Content-Security-Policy", csp)])
                return

            if path == "/upload-form":
                html = (
                    "<!DOCTYPE html><html><head><title>Multipart Upload</title></head>"
                    "<body><h1>Upload File</h1>"
                    "<form action=\"/upload-post\" method=\"POST\" enctype=\"multipart/form-data\">"
                    "<input type=\"text\" name=\"note\" value=\"draft\">"
                    "<input type=\"file\" name=\"doc\">"
                    "<button type=\"submit\" name=\"up\" value=\"Upload\">Upload</button>"
                    "</form></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            self._send(404, b"<!DOCTYPE html><html><body><h1>404 Missing Document</h1></body></html>")

        def do_POST(self):
            cookie_hdr = self.headers.get("Cookie", "")
            auth_hdr = self.headers.get("Authorization", "")
            ctype = self.headers.get("Content-Type", "")
            state.record_request(scheme, "POST", self.path, cookie_hdr, auth_hdr)
            length = int(self.headers.get("Content-Length", "0"))
            raw_bytes = self.rfile.read(length)
            raw_body = raw_bytes.decode("utf-8", errors="replace")

            if self.path == "/upload-post" and "multipart/form-data" in ctype:
                has_note = "name=\"note\"" in raw_body and "bundle42" in raw_body
                has_file = "filename=\"dl.bin\"" in raw_body and DOWNLOAD_BYTES in raw_bytes
                html = (
                    "<!DOCTYPE html><html><head><title>Upload Result</title></head>"
                    f"<body><h1>Upload Verified</h1><p>MultipartNote: {has_note} | MultipartFileExact: {has_file}</p></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            fields = dict(urllib.parse.parse_qsl(raw_body))

            if self.path == "/submit":
                state.record_submission(fields)
                topic = fields.get("topic", "").replace("&", "&amp;").replace("<", "&lt;")
                tok = fields.get("token", "").replace("&", "&amp;").replace("<", "&lt;")
                has_sec = "yes" if fields.get("secret") else "no"
                html = (
                    "<!DOCTYPE html><html><head><title>Feedback Accepted</title></head>"
                    f"<body><h1>Feedback Accepted</h1><p>SubmittedTopic: {topic} | Token: {tok} | SecretPresent: {has_sec}</p></body></html>"
                )
                self._send(200, html.encode("utf-8"))
                return

            self._send(404, b"<html><body><h1>404 Unknown POST</h1></body></html>")

    return PortalHandler


def run_canary_listener(sock: socket.socket, state: WebState):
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
    ap.add_argument("--http-listen")
    ap.add_argument("--canary-listen")
    ap.add_argument("--cert", required=True)
    ap.add_argument("--key", required=True)
    ap.add_argument("--state-json", required=True)
    args = ap.parse_args()

    canary_port = 9
    canary_sock = None
    if args.canary_listen:
        chost, cport_s = args.canary_listen.rsplit(":", 1)
        canary_port = int(cport_s)
        canary_sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        canary_sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        canary_sock.bind((chost, canary_port))
        canary_sock.listen(16)

    state = WebState(args.state_json, canary_port)
    if canary_sock is not None:
        threading.Thread(target=run_canary_listener, args=(canary_sock, state), daemon=True).start()

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(certfile=args.cert, keyfile=args.key)

    h_host, h_port = args.https_listen.rsplit(":", 1)
    https_srv = ThreadingHTTPServer((h_host, int(h_port)), make_handler(state, True))
    https_srv.socket = ctx.wrap_socket(https_srv.socket, server_side=True)
    threading.Thread(target=https_srv.serve_forever, daemon=True).start()

    if args.http_listen:
        p_host, p_port = args.http_listen.rsplit(":", 1)
        http_srv = ThreadingHTTPServer((p_host, int(p_port)), make_handler(state, False))
        threading.Thread(target=http_srv.serve_forever, daemon=True).start()

    sys.stderr.write(f"WWW_STUB SERVING: https={args.https_listen}\n")
    sys.stderr.flush()
    threading.Event().wait()


if __name__ == "__main__":
    main()
