#!/usr/bin/env python3
"""HTTPS (TLS 1.3) Telegram Bot API stand-in server for MIND Core's `tgtxt` QEMU suite
(253-COM-0007, issues/253-telegram-and-whatsapp-text-client.md stage 1).

Uses only Python 3 standard library modules (`http.server`, `ssl`, `email`, `json`, `threading`). Supports:
- `/bot<token>/getMe`, `/bot<token>/getUpdates` (with `offset`, `limit`, and `timeout` long-polling),
  `/bot<token>/sendMessage`, `/bot<token>/editMessageText`, `/bot<token>/sendDocument` (`multipart/form-data`),
  `/bot<token>/getFile`, and `/file/bot<token>/<file_path>`;
- `/__test/inject_update` and `/__test/arm_429` loopback helpers for `tests/qemu_smoke.py`;
- state/audit summary persisted to `--state-json` without logging the raw bot token.
"""

import argparse
import base64
import email
import email.policy
import http.server
import json
import socketserver
import ssl
import sys
import threading
import time
from pathlib import Path


class BotState:
    def __init__(self, token, bot_info, state_path):
        self.lock = threading.Condition(threading.Lock())
        self.token = token
        self.bot_info = bot_info
        self.state_path = Path(state_path)
        self.next_update_id = 100
        self.next_msg_id = 1
        self.next_file_seq = 1
        self.updates = []
        self.sent_messages = []
        self.files = {}  # file_id -> {"file_path": str, "file_name": str, "mime_type": str, "bytes": bytes}
        self.files_by_path = {}
        self.armed_429_secs = 0
        self.events = []
        self._persist_locked()

    def register_file_locked(self, file_name, mime_type, data_bytes, explicit_id=None):
        fid = explicit_id or f"doc_{self.next_file_seq}"
        self.next_file_seq += 1
        safe_name = Path(file_name).name or "file.bin"
        rel_path = f"documents/{fid}_{safe_name}"
        rec = {
            "file_id": fid,
            "file_unique_id": f"uniq_{fid}",
            "file_name": safe_name,
            "mime_type": mime_type or "application/octet-stream",
            "file_path": rel_path,
            "bytes": bytes(data_bytes),
        }
        self.files[fid] = rec
        self.files_by_path[rel_path] = rec
        return rec

    def inject_update_locked(self, payload):
        uid = self.next_update_id
        self.next_update_id += 1
        item = {"update_id": uid}
        item.update(payload)
        self.updates.append(item)
        self.events.append(f"INJECT_UPDATE:{uid}")
        self._persist_locked()
        self.lock.notify_all()
        return uid

    def _persist_locked(self):
        summary = {
            "events": self.events[-200:],
            "sent_count": len(self.sent_messages),
            "sent_messages": [
                {
                    "message_id": m["message_id"],
                    "chat_id": m["chat"]["id"],
                    "text": m.get("text", m.get("caption", "")),
                    "edited": "edit_date" in m,
                    "has_document": "document" in m,
                }
                for m in self.sent_messages
            ],
            "updates_queued": len(self.updates),
        }
        tmp = self.state_path.with_suffix(".tmp")
        tmp.write_text(json.dumps(summary, indent=2))
        tmp.replace(self.state_path)


def _parse_multipart(content_type, raw_body):
    wire = f"Content-Type: {content_type}\r\nMIME-Version: 1.0\r\n\r\n".encode("utf-8") + raw_body
    msg = email.message_from_bytes(wire, policy=email.policy.default)
    fields = {}
    files = {}
    for part in msg.iter_parts():
        if part.get_content_disposition() != "form-data":
            continue
        name = part.get_param("name", header="content-disposition")
        filename = part.get_filename()
        payload = part.get_payload(decode=True) or b""
        if not name:
            continue
        if filename is not None:
            files[name] = (filename, part.get_content_type(), payload)
        else:
            fields[name] = payload.decode("utf-8", errors="replace")
    return fields, files


class ThreadedTLSServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True


def make_handler(state):
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *args):
            return

        def _send_json(self, status, obj, extra_headers=None):
            body = json.dumps(obj).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Connection", "close")
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body)

        def _read_body(self):
            length = int(self.headers.get("Content-Length", "0"))
            return self.rfile.read(length) if length > 0 else b""

        def do_GET(self):
            self._dispatch("GET")

        def do_POST(self):
            self._dispatch("POST")

        def _dispatch(self, http_method):
            raw_body = self._read_body()
            path = self.path.split("?", 1)[0]

            if path == "/__test/inject_update" and http_method == "POST":
                payload = json.loads(raw_body.decode("utf-8"))
                with state.lock:
                    if "seed_file" in payload:
                        sf = payload.pop("seed_file")
                        rec = state.register_file_locked(
                            sf["file_name"], sf.get("mime_type", "application/octet-stream"),
                            base64.b64decode(sf["data_b64"]), explicit_id=sf.get("file_id")
                        )
                        if "message" in payload:
                            payload["message"]["document"] = {
                                "file_id": rec["file_id"],
                                "file_unique_id": rec["file_unique_id"],
                                "file_name": rec["file_name"],
                                "mime_type": rec["mime_type"],
                                "file_size": len(rec["bytes"]),
                            }
                    uid = state.inject_update_locked(payload)
                self._send_json(200, {"ok": True, "update_id": uid})
                return

            if path == "/__test/arm_429" and http_method == "POST":
                payload = json.loads(raw_body.decode("utf-8") or "{}")
                with state.lock:
                    state.armed_429_secs = int(payload.get("retry_after", 1))
                    state.events.append(f"ARM_429:{state.armed_429_secs}")
                    state._persist_locked()
                self._send_json(200, {"ok": True})
                return

            file_prefix = f"/file/bot{state.token}/"
            if path.startswith(file_prefix) and http_method == "GET":
                rel = path[len(file_prefix):]
                with state.lock:
                    rec = state.files_by_path.get(rel)
                    if rec:
                        state.events.append(f"DOWNLOAD:{rec['file_id']}:{len(rec['bytes'])}")
                        state._persist_locked()
                if not rec:
                    self._send_json(404, {"ok": False, "error_code": 404, "description": "Not Found"})
                    return
                data = rec["bytes"]
                self.send_response(200)
                self.send_header("Content-Type", rec["mime_type"])
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(data)
                return

            api_prefix = f"/bot{state.token}/"
            if not path.startswith(api_prefix):
                with state.lock:
                    state.events.append("AUTH_FAIL")
                    state._persist_locked()
                self._send_json(401, {"ok": False, "error_code": 401, "description": "Unauthorized"})
                return

            method = path[len(api_prefix):]
            with state.lock:
                if state.armed_429_secs > 0:
                    wait_s = state.armed_429_secs
                    state.armed_429_secs = 0
                    state.events.append(f"SERVED_429:{method}:{wait_s}")
                    state._persist_locked()
                    self._send_json(
                        429,
                        {
                            "ok": False,
                            "error_code": 429,
                            "description": f"Too Many Requests: retry after {wait_s}",
                            "parameters": {"retry_after": wait_s},
                        },
                        extra_headers={"Retry-After": str(wait_s)},
                    )
                    return

            if method == "getMe":
                with state.lock:
                    state.events.append("GET_ME")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": state.bot_info})
                return

            if method == "getUpdates":
                params = json.loads(raw_body.decode("utf-8") or "{}") if raw_body else {}
                offset = params.get("offset")
                limit = max(1, min(100, int(params.get("limit", 100))))
                timeout_s = max(0, min(30, int(params.get("timeout", 0))))
                deadline = time.monotonic() + timeout_s
                with state.lock:
                    if offset is not None:
                        state.updates = [u for u in state.updates if u["update_id"] >= int(offset)]
                    while not state.updates and time.monotonic() < deadline:
                        rem = deadline - time.monotonic()
                        if rem <= 0:
                            break
                        state.lock.wait(timeout=min(rem, 0.5))
                    batch = state.updates[:limit]
                    state.events.append(f"GET_UPDATES:offset={offset}:returned={len(batch)}")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": batch})
                return

            if method == "sendMessage":
                params = json.loads(raw_body.decode("utf-8"))
                chat_raw = params["chat_id"]
                chat_id = int(chat_raw) if str(chat_raw).lstrip("-").isdigit() else 900001
                text = params["text"]
                with state.lock:
                    mid = state.next_msg_id
                    state.next_msg_id += 1
                    msg_obj = {
                        "message_id": mid,
                        "date": int(time.time()),
                        "from": state.bot_info,
                        "chat": {"id": chat_id, "type": "private", "title": str(chat_raw)},
                        "text": text,
                    }
                    if "reply_to_message_id" in params:
                        msg_obj["reply_to_message"] = {
                            "message_id": int(params["reply_to_message_id"]),
                            "date": int(time.time()),
                            "chat": {"id": chat_id, "type": "private"},
                        }
                    state.sent_messages.append(msg_obj)
                    state.events.append(f"SEND_MESSAGE:id={mid}:chat={chat_id}:len={len(text)}")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": msg_obj})
                return

            if method == "editMessageText":
                params = json.loads(raw_body.decode("utf-8"))
                chat_raw = params["chat_id"]
                chat_id = int(chat_raw) if str(chat_raw).lstrip("-").isdigit() else 900001
                mid = int(params["message_id"])
                new_text = params["text"]
                with state.lock:
                    target = None
                    for m in state.sent_messages:
                        if m["message_id"] == mid and m["chat"]["id"] == chat_id:
                            m["text"] = new_text
                            m["edit_date"] = int(time.time())
                            target = dict(m)
                            break
                    if target is None:
                        target = {
                            "message_id": mid,
                            "date": int(time.time()),
                            "edit_date": int(time.time()),
                            "from": state.bot_info,
                            "chat": {"id": chat_id, "type": "private", "title": str(chat_raw)},
                            "text": new_text,
                        }
                        state.sent_messages.append(target)
                    state.events.append(f"EDIT_MESSAGE:id={mid}:chat={chat_id}")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": target})
                return

            if method == "sendDocument":
                ct = self.headers.get("Content-Type", "")
                fields, files = _parse_multipart(ct, raw_body)
                if "chat_id" not in fields or "document" not in files:
                    self._send_json(400, {"ok": False, "error_code": 400, "description": "Bad Request: missing document"})
                    return
                chat_raw = fields["chat_id"]
                chat_id = int(chat_raw) if str(chat_raw).lstrip("-").isdigit() else 900001
                fname, fmime, fbytes = files["document"]
                with state.lock:
                    rec = state.register_file_locked(fname, fmime, fbytes)
                    mid = state.next_msg_id
                    state.next_msg_id += 1
                    msg_obj = {
                        "message_id": mid,
                        "date": int(time.time()),
                        "from": state.bot_info,
                        "chat": {"id": chat_id, "type": "private", "title": str(chat_raw)},
                        "document": {
                            "file_id": rec["file_id"],
                            "file_unique_id": rec["file_unique_id"],
                            "file_name": rec["file_name"],
                            "mime_type": rec["mime_type"],
                            "file_size": len(fbytes),
                        },
                    }
                    if "caption" in fields:
                        msg_obj["caption"] = fields["caption"]
                    state.sent_messages.append(msg_obj)
                    state.events.append(f"SEND_DOCUMENT:id={mid}:file_id={rec['file_id']}:len={len(fbytes)}")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": msg_obj})
                return

            if method == "getFile":
                params = json.loads(raw_body.decode("utf-8"))
                fid = params.get("file_id", "")
                with state.lock:
                    rec = state.files.get(fid)
                    if rec:
                        state.events.append(f"GET_FILE:{fid}")
                        state._persist_locked()
                if not rec:
                    self._send_json(400, {"ok": False, "error_code": 400, "description": "Bad Request: invalid file_id"})
                    return
                self._send_json(
                    200,
                    {
                        "ok": True,
                        "result": {
                            "file_id": rec["file_id"],
                            "file_unique_id": rec["file_unique_id"],
                            "file_size": len(rec["bytes"]),
                            "file_path": rec["file_path"],
                        },
                    },
                )
                return

            if method == "answerCallbackQuery":
                params = json.loads(raw_body.decode("utf-8") or "{}")
                cb_id = params.get("callback_query_id", "")
                cb_text = params.get("text", "")
                with state.lock:
                    state.events.append(f"ANSWER_CALLBACK:{cb_id}:{cb_text}")
                    state._persist_locked()
                self._send_json(200, {"ok": True, "result": True})
                return

            self._send_json(404, {"ok": False, "error_code": 404, "description": f"Unknown method {method}"})

    return Handler


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--listen", required=True)
    ap.add_argument("--cert", required=True)
    ap.add_argument("--key", required=True)
    ap.add_argument("--config-json", required=True)
    ap.add_argument("--state-json", required=True)
    args = ap.parse_args()

    cfg = json.loads(Path(args.config_json).read_text())
    state = BotState(cfg["token"], cfg["bot"], args.state_json)
    with state.lock:
        for seed_file in cfg.get("seed_files", []):
            state.register_file_locked(
                seed_file["file_name"],
                seed_file.get("mime_type", "application/octet-stream"),
                base64.b64decode(seed_file["data_b64"]),
                explicit_id=seed_file.get("file_id"),
            )
        for upd in cfg.get("seed_updates", []):
            state.inject_update_locked(upd)

    host, port_s = args.listen.rsplit(":", 1)
    srv = ThreadedTLSServer((host, int(port_s)), make_handler(state))
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(certfile=args.cert, keyfile=args.key)
    srv.socket = ctx.wrap_socket(srv.socket, server_side=True)

    sys.stderr.write(f"TG_STUB SERVING: {args.listen}\n")
    sys.stderr.flush()
    srv.serve_forever()


if __name__ == "__main__":
    main()
