#!/usr/bin/env python3
"""Implicit-TLS IMAP4rev2 (RFC 9051) + RFC 6409 message submission stand-in server for MIND Core's `mail` QEMU suite
(261-COM-0005, issues/261-mail-client.md).

Uses only the Python standard library (`ssl`, `socket`, `email`, `threading`). Supports:
- SASL `PLAIN`, `XOAUTH2`, and `OAUTHBEARER` (both 2-step continuation and 1-step SASL-IR);
- `CAPABILITY`, `LIST`, `STATUS`, `SELECT`, `EXAMINE`, `UID SEARCH` (`ALL` and `TEXT`), `UID FETCH` (`UID`, `FLAGS`,
  `RFC822.SIZE`, `ENVELOPE`, `BODY[]`, `BODY.PEEK[]`), `UID STORE`, `UID MOVE`, `APPEND`, `LOGOUT`;
- RFC 6409 submission (`EHLO`, `AUTH`, `MAIL FROM`, `RCPT TO`, `DATA` with dot-unstuffing, `QUIT`), delivering into
  recipient `INBOX` mailboxes on the shared store;
- an optional TLS canary listener recording any connection attempt (to verify `mail read` makes zero remote-image
  connections even when the canary port is granted in `netpolicy.txt`).
"""

import argparse
import base64
import email
import email.policy
import email.utils
import json
import re
import socket
import ssl
import sys
import threading
from pathlib import Path


def _imap_quote(value):
    if value is None:
        return "NIL"
    s = str(value).replace("\\", "\\\\").replace('"', '\\"').replace("\r", " ").replace("\n", " ")
    return f'"{s}"'


def _build_addr_list(raw_values):
    if not raw_values:
        return "NIL"
    addrs = email.utils.getaddresses(raw_values)
    items = []
    for name, addr in addrs:
        if "@" in addr:
            mbox, host = addr.rsplit("@", 1)
        else:
            mbox, host = addr, ""
        name_tok = _imap_quote(name) if name else "NIL"
        mbox_tok = _imap_quote(mbox) if mbox else "NIL"
        host_tok = _imap_quote(host) if host else "NIL"
        items.append(f"({name_tok} NIL {mbox_tok} {host_tok})")
    return "(" + " ".join(items) + ")" if items else "NIL"


def _build_envelope(raw_bytes):
    msg = email.message_from_bytes(raw_bytes, policy=email.policy.compat32)
    date_tok = _imap_quote(msg.get("Date")) if msg.get("Date") else "NIL"
    subj_tok = _imap_quote(msg.get("Subject")) if msg.get("Subject") else "NIL"
    from_tok = _build_addr_list(msg.get_all("From", []))
    sender_tok = _build_addr_list(msg.get_all("Sender", []) or msg.get_all("From", []))
    reply_tok = _build_addr_list(msg.get_all("Reply-To", []) or msg.get_all("From", []))
    to_tok = _build_addr_list(msg.get_all("To", []))
    cc_tok = _build_addr_list(msg.get_all("Cc", []))
    bcc_tok = _build_addr_list(msg.get_all("Bcc", []))
    irt_tok = _imap_quote(msg.get("In-Reply-To")) if msg.get("In-Reply-To") else "NIL"
    mid_tok = _imap_quote(msg.get("Message-ID")) if msg.get("Message-ID") else "NIL"
    return f"({date_tok} {subj_tok} {from_tok} {sender_tok} {reply_tok} {to_tok} {cc_tok} {bcc_tok} {irt_tok} {mid_tok})"


def _verify_sasl(accounts, mech, b64_resp):
    try:
        raw = base64.b64decode(b64_resp.strip(), validate=True)
    except Exception:
        return None
    mech = mech.upper()
    if mech == "PLAIN":
        parts = raw.split(b"\x00")
        if len(parts) != 3:
            return None
        user = parts[1].decode("utf-8", errors="replace")
        secret = parts[2].decode("utf-8", errors="replace")
        acct = accounts.get(user)
        if acct and acct.get("auth") == "plain" and acct.get("secret") == secret:
            return user
        return None
    if mech == "XOAUTH2":
        text = raw.decode("utf-8", errors="replace")
        m_user = re.search(r"user=([^\x01]+)", text)
        m_tok = re.search(r"auth=Bearer ([^\x01]+)", text)
        if not (m_user and m_tok):
            return None
        user, tok = m_user.group(1), m_tok.group(1)
        acct = accounts.get(user)
        if acct and acct.get("auth") in ("xoauth2", "oauthbearer") and acct.get("secret") == tok:
            return user
        return None
    if mech == "OAUTHBEARER":
        text = raw.decode("utf-8", errors="replace")
        m_user = re.search(r"a=([^,\x01]+)", text)
        m_tok = re.search(r"auth=Bearer ([^\x01]+)", text)
        if not (m_user and m_tok):
            return None
        user, tok = m_user.group(1), m_tok.group(1)
        acct = accounts.get(user)
        if acct and acct.get("auth") in ("xoauth2", "oauthbearer") and acct.get("secret") == tok:
            return user
        return None
    return None


class MailStore:
    SPECIAL_FLAGS = {
        "INBOX": [],
        "Sent": ["\\Sent"],
        "Drafts": ["\\Drafts"],
        "Archive": ["\\Archive"],
        "Trash": ["\\Trash"],
    }

    def __init__(self, accounts, state_path=None):
        self.lock = threading.Lock()
        self.accounts = accounts
        self.state_path = Path(state_path) if state_path else None
        self.mailboxes = {}
        self.canary_hits = 0
        self.events = []
        for email_addr in accounts:
            self.mailboxes[email_addr] = {
                name: {"uidvalidity": idx + 1, "next_uid": 1, "messages": []}
                for idx, name in enumerate(("INBOX", "Sent", "Drafts", "Archive", "Trash"))
            }
        self._persist_locked()

    def record_event(self, kind, detail=""):
        with self.lock:
            self.events.append(f"{kind}:{detail}")
            self._persist_locked()

    def record_canary_hit(self):
        with self.lock:
            self.canary_hits += 1
            self.events.append("CANARY_HIT")
            self._persist_locked()

    def append(self, user, folder_name, raw_bytes, flags=None):
        with self.lock:
            user_boxes = self.mailboxes.setdefault(user, {})
            if folder_name not in user_boxes:
                user_boxes[folder_name] = {"uidvalidity": len(user_boxes) + 1, "next_uid": 1, "messages": []}
            box = user_boxes[folder_name]
            uid = box["next_uid"]
            box["next_uid"] += 1
            box["messages"].append({
                "uid": uid,
                "flags": list(dict.fromkeys(flags or [])),
                "raw": bytes(raw_bytes),
            })
            self._persist_locked()
            return uid

    def _persist_locked(self):
        if not self.state_path:
            return
        summary = {
            "canary_hits": self.canary_hits,
            "events": self.events[-200:],
            "counts": {
                u: {f: len(b["messages"]) for f, b in boxes.items()}
                for u, boxes in self.mailboxes.items()
            },
        }
        tmp = self.state_path.with_suffix(".tmp")
        tmp.write_text(json.dumps(summary, indent=2))
        tmp.replace(self.state_path)


def _unquote_imap_arg(token):
    t = token.strip()
    if len(t) >= 2 and t.startswith('"') and t.endswith('"'):
        inner = t[1:-1]
        return inner.replace('\\"', '"').replace("\\\\", "\\")
    return t


def _split_imap_tokens(s):
    out = []
    cur = []
    in_q = False
    esc = False
    paren = 0
    for ch in s:
        if esc:
            cur.append(ch)
            esc = False
            continue
        if ch == "\\" and in_q:
            cur.append(ch)
            esc = True
            continue
        if ch == '"':
            in_q = not in_q
            cur.append(ch)
            continue
        if not in_q:
            if ch == "(":
                paren += 1
            elif ch == ")" and paren > 0:
                paren -= 1
            elif ch == " " and paren == 0:
                if cur:
                    out.append("".join(cur))
                    cur = []
                continue
        cur.append(ch)
    if cur:
        out.append("".join(cur))
    return out


def _match_uid_set(uid_set_str, available_uids):
    if not available_uids:
        return []
    max_uid = max(available_uids)
    wanted = set()
    for part in uid_set_str.split(","):
        if ":" in part:
            a_s, b_s = part.split(":", 1)
            a = max_uid if a_s == "*" else int(a_s)
            b = max_uid if b_s == "*" else int(b_s)
            lo, hi = (a, b) if a <= b else (b, a)
            for u in available_uids:
                if lo <= u <= hi:
                    wanted.add(u)
        else:
            u = max_uid if part == "*" else int(part)
            if u in available_uids:
                wanted.add(u)
    return sorted(wanted)


class LineReader:
    def __init__(self, conn):
        self.conn = conn
        self.buf = bytearray()

    def readline(self):
        while b"\n" not in self.buf:
            chunk = self.conn.recv(4096)
            if not chunk:
                if not self.buf:
                    return None
                line = bytes(self.buf)
                self.buf.clear()
                return line
            self.buf.extend(chunk)
        idx = self.buf.index(b"\n") + 1
        line = bytes(self.buf[:idx])
        del self.buf[:idx]
        return line

    def readexact(self, n):
        while len(self.buf) < n:
            chunk = self.conn.recv(min(4096, n - len(self.buf)))
            if not chunk:
                raise ConnectionError("EOF inside IMAP literal")
            self.buf.extend(chunk)
        data = bytes(self.buf[:n])
        del self.buf[:n]
        return data


def _handle_imap_client(conn, store):
    reader = LineReader(conn)
    user = None
    selected_folder = None
    read_only = True
    try:
        conn.sendall(
            b"* OK [CAPABILITY IMAP4rev2 IMAP4rev1 AUTH=PLAIN AUTH=XOAUTH2 AUTH=OAUTHBEARER MOVE] MIND mail_stub ready\r\n"
        )
        while True:
            raw = reader.readline()
            if raw is None:
                break
            line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
            if not line:
                continue
            parts = line.split(" ", 2)
            if len(parts) < 2:
                conn.sendall(b"* BAD malformed command\r\n")
                continue
            tag = parts[0]
            verb = parts[1].upper()
            rest = parts[2] if len(parts) > 2 else ""

            if verb == "CAPABILITY":
                conn.sendall(
                    b"* CAPABILITY IMAP4rev2 IMAP4rev1 AUTH=PLAIN AUTH=XOAUTH2 AUTH=OAUTHBEARER MOVE\r\n"
                    + f"{tag} OK CAPABILITY completed\r\n".encode()
                )
            elif verb == "NOOP":
                conn.sendall(f"{tag} OK NOOP completed\r\n".encode())
            elif verb == "LOGOUT":
                conn.sendall(b"* BYE Logging out\r\n" + f"{tag} OK LOGOUT completed\r\n".encode())
                break
            elif verb == "AUTHENTICATE":
                toks = rest.split(" ", 1)
                mech = toks[0]
                if len(toks) > 1 and toks[1].strip():
                    b64 = toks[1].strip()
                else:
                    conn.sendall(b"+ \r\n")
                    cont = reader.readline()
                    if cont is None:
                        break
                    b64 = cont.decode("utf-8", errors="replace").strip()
                authed = _verify_sasl(store.accounts, mech, b64)
                if authed:
                    user = authed
                    store.record_event("IMAP_LOGIN", f"{user}:{mech.upper()}")
                    conn.sendall(f"{tag} OK [CAPABILITY IMAP4rev2 MOVE] Logged in\r\n".encode())
                else:
                    store.record_event("IMAP_AUTH_FAIL", mech.upper())
                    conn.sendall(f"{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n".encode())
            elif not user:
                conn.sendall(f"{tag} NO Authenticate first\r\n".encode())
            elif verb == "LIST":
                with store.lock:
                    boxes = list(store.mailboxes.get(user, {}).keys())
                out = bytearray()
                for mbox in boxes:
                    flags = ["\\HasNoChildren"] + MailStore.SPECIAL_FLAGS.get(mbox, [])
                    f_str = " ".join(flags)
                    out.extend(f'* LIST ({f_str}) "/" {_imap_quote(mbox)}\r\n'.encode())
                out.extend(f"{tag} OK LIST completed\r\n".encode())
                conn.sendall(out)
            elif verb == "STATUS":
                toks = _split_imap_tokens(rest)
                mbox = _unquote_imap_arg(toks[0]) if toks else "INBOX"
                with store.lock:
                    box = store.mailboxes.get(user, {}).get(mbox)
                    if box is None:
                        conn.sendall(f"{tag} NO No such mailbox\r\n".encode())
                        continue
                    msgs = box["messages"]
                    total = len(msgs)
                    unseen = sum(1 for m in msgs if "\\Seen" not in m["flags"])
                    uidnext = box["next_uid"]
                    uidval = box["uidvalidity"]
                conn.sendall(
                    f"* STATUS {_imap_quote(mbox)} (MESSAGES {total} UNSEEN {unseen} UIDNEXT {uidnext} UIDVALIDITY {uidval})\r\n"
                    f"{tag} OK STATUS completed\r\n".encode()
                )
            elif verb in ("SELECT", "EXAMINE"):
                mbox = _unquote_imap_arg(rest)
                with store.lock:
                    box = store.mailboxes.get(user, {}).get(mbox)
                    if box is None:
                        conn.sendall(f"{tag} NO No such mailbox\r\n".encode())
                        continue
                    selected_folder = mbox
                    read_only = verb == "EXAMINE"
                    total = len(box["messages"])
                    uidval = box["uidvalidity"]
                    uidnext = box["next_uid"]
                mode = "READ-ONLY" if read_only else "READ-WRITE"
                conn.sendall(
                    f"* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n"
                    f"* {total} EXISTS\r\n"
                    f"* 0 RECENT\r\n"
                    f"* OK [UIDVALIDITY {uidval}] UIDs valid\r\n"
                    f"* OK [UIDNEXT {uidnext}] Predicted next UID\r\n"
                    f"{tag} OK [{mode}] {verb} completed\r\n".encode()
                )
            elif verb == "APPEND":
                m = re.match(r'^(".*?"|\S+)\s+(?:\(([^)]*)\)\s+)?\{(\d+)\}\s*$', rest)
                if not m:
                    conn.sendall(f"{tag} BAD Malformed APPEND\r\n".encode())
                    continue
                mbox = _unquote_imap_arg(m.group(1))
                flags = m.group(2).split() if m.group(2) else []
                lit_len = int(m.group(3))
                conn.sendall(b"+ Ready for literal data\r\n")
                payload = reader.readexact(lit_len)
                _ = reader.readline()  # trailing CRLF after literal
                uid = store.append(user, mbox, payload, flags)
                store.record_event("IMAP_APPEND", f"{user}:{mbox}:uid={uid}:len={len(payload)}")
                conn.sendall(f"{tag} OK [APPENDUID 1 {uid}] APPEND completed\r\n".encode())
            elif verb == "UID":
                if not selected_folder:
                    conn.sendall(f"{tag} NO Select a mailbox first\r\n".encode())
                    continue
                sub_parts = rest.split(" ", 1)
                sub = sub_parts[0].upper()
                sub_rest = sub_parts[1] if len(sub_parts) > 1 else ""
                if sub == "SEARCH":
                    toks = _split_imap_tokens(sub_rest)
                    query = None
                    if len(toks) >= 2 and toks[0].upper() == "TEXT":
                        query = _unquote_imap_arg(toks[1]).lower()
                    with store.lock:
                        box = store.mailboxes[user][selected_folder]
                        matched = []
                        for msg_item in box["messages"]:
                            if query is None or query.encode("utf-8") in msg_item["raw"].lower():
                                matched.append(str(msg_item["uid"]))
                    line_s = "* SEARCH" + (" " + " ".join(matched) if matched else "") + "\r\n"
                    conn.sendall(line_s.encode() + f"{tag} OK UID SEARCH completed\r\n".encode())
                elif sub == "FETCH":
                    f_parts = sub_rest.split(" ", 1)
                    uid_set_s = f_parts[0]
                    spec_upper = (f_parts[1] if len(f_parts) > 1 else "").upper()
                    want_env = "ENVELOPE" in spec_upper
                    want_body = "BODY[]" in spec_upper or "BODY.PEEK[]" in spec_upper or "RFC822" in spec_upper
                    is_peek = "BODY.PEEK[]" in spec_upper or read_only

                    out = bytearray()
                    with store.lock:
                        box = store.mailboxes[user][selected_folder]
                        avail = [m["uid"] for m in box["messages"]]
                        targets = set(_match_uid_set(uid_set_s, avail))
                        for idx, m_item in enumerate(box["messages"], start=1):
                            if m_item["uid"] not in targets:
                                continue
                            if want_body and not is_peek and "\\Seen" not in m_item["flags"]:
                                m_item["flags"].append("\\Seen")
                            raw_b = m_item["raw"]
                            flags_s = " ".join(m_item["flags"])
                            pieces = [
                                f"UID {m_item['uid']}",
                                f"FLAGS ({flags_s})",
                                f"RFC822.SIZE {len(raw_b)}",
                            ]
                            if want_env:
                                pieces.append(f"ENVELOPE {_build_envelope(raw_b)}")
                            head = f"* {idx} FETCH (" + " ".join(pieces)
                            if want_body:
                                attr_label = "BODY[]"
                                out.extend(f"{head} {attr_label} {{{len(raw_b)}}}\r\n".encode())
                                out.extend(raw_b)
                                out.extend(b")\r\n")
                            else:
                                out.extend(f"{head})\r\n".encode())
                        store._persist_locked()
                    out.extend(f"{tag} OK UID FETCH completed\r\n".encode())
                    conn.sendall(out)
                elif sub == "STORE":
                    toks = _split_imap_tokens(sub_rest)
                    if len(toks) < 3:
                        conn.sendall(f"{tag} BAD Malformed UID STORE\r\n".encode())
                        continue
                    uid_set_s, op_s, flag_list_s = toks[0], toks[1].upper(), toks[2].strip("()")
                    new_flags = flag_list_s.split()
                    with store.lock:
                        box = store.mailboxes[user][selected_folder]
                        targets = set(_match_uid_set(uid_set_s, [m["uid"] for m in box["messages"]]))
                        for m_item in box["messages"]:
                            if m_item["uid"] not in targets:
                                continue
                            if op_s.startswith("+FLAGS"):
                                for fl in new_flags:
                                    if fl not in m_item["flags"]:
                                        m_item["flags"].append(fl)
                            elif op_s.startswith("-FLAGS"):
                                m_item["flags"] = [fl for fl in m_item["flags"] if fl not in new_flags]
                        store._persist_locked()
                    conn.sendall(f"{tag} OK UID STORE completed\r\n".encode())
                elif sub == "MOVE":
                    toks = _split_imap_tokens(sub_rest)
                    if len(toks) < 2:
                        conn.sendall(f"{tag} BAD Malformed UID MOVE\r\n".encode())
                        continue
                    uid_set_s = toks[0]
                    dest = _unquote_imap_arg(toks[1])
                    with store.lock:
                        u_boxes = store.mailboxes[user]
                        if dest not in u_boxes:
                            u_boxes[dest] = {"uidvalidity": len(u_boxes) + 1, "next_uid": 1, "messages": []}
                        src_box = u_boxes[selected_folder]
                        dst_box = u_boxes[dest]
                        targets = set(_match_uid_set(uid_set_s, [m["uid"] for m in src_box["messages"]]))
                        kept = []
                        for m_item in src_box["messages"]:
                            if m_item["uid"] in targets:
                                new_uid = dst_box["next_uid"]
                                dst_box["next_uid"] += 1
                                dst_box["messages"].append({
                                    "uid": new_uid,
                                    "flags": list(m_item["flags"]),
                                    "raw": m_item["raw"],
                                })
                            else:
                                kept.append(m_item)
                        src_box["messages"] = kept
                        store._persist_locked()
                    conn.sendall(f"{tag} OK UID MOVE completed\r\n".encode())
                else:
                    conn.sendall(f"{tag} BAD Unsupported UID subcommand\r\n".encode())
            else:
                conn.sendall(f"{tag} BAD Unsupported IMAP command\r\n".encode())
    except Exception:
        pass
    finally:
        try:
            conn.close()
        except Exception:
            pass


def _handle_smtp_client(conn, store):
    reader = LineReader(conn)
    user = None
    mail_from = None
    rcpts = []
    try:
        conn.sendall(b"220 mail.mind.test ESMTP Submission ready\r\n")
        while True:
            raw = reader.readline()
            if raw is None:
                break
            line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
            upper = line.upper()
            if upper.startswith("EHLO ") or upper.startswith("HELO "):
                conn.sendall(
                    b"250-mail.mind.test Hello\r\n"
                    b"250-SIZE 10485760\r\n"
                    b"250-AUTH PLAIN XOAUTH2 OAUTHBEARER\r\n"
                    b"250 8BITMIME\r\n"
                )
            elif upper.startswith("AUTH "):
                parts = line.split(" ", 2)
                mech = parts[1]
                if len(parts) > 2 and parts[2].strip():
                    b64 = parts[2].strip()
                else:
                    conn.sendall(b"334 \r\n")
                    cont = reader.readline()
                    if cont is None:
                        break
                    b64 = cont.decode("utf-8", errors="replace").strip()
                authed = _verify_sasl(store.accounts, mech, b64)
                if authed:
                    user = authed
                    store.record_event("SMTP_LOGIN", f"{user}:{mech.upper()}")
                    conn.sendall(b"235 2.7.0 Authentication successful\r\n")
                else:
                    store.record_event("SMTP_AUTH_FAIL", mech.upper())
                    conn.sendall(b"535 5.7.8 Authentication credentials invalid\r\n")
            elif upper.startswith("MAIL FROM:"):
                if not user:
                    conn.sendall(b"530 5.7.0 Authentication required\r\n")
                    continue
                m = re.search(r"<([^>]+)>", line)
                mail_from = m.group(1) if m else ""
                rcpts = []
                conn.sendall(b"250 2.1.0 Sender OK\r\n")
            elif upper.startswith("RCPT TO:"):
                if mail_from is None:
                    conn.sendall(b"503 5.5.1 Need MAIL FROM first\r\n")
                    continue
                m = re.search(r"<([^>]+)>", line)
                if m:
                    rcpts.append(m.group(1))
                conn.sendall(b"250 2.1.5 Recipient OK\r\n")
            elif upper == "DATA":
                if not rcpts:
                    conn.sendall(b"503 5.5.1 Need RCPT TO first\r\n")
                    continue
                conn.sendall(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                data_lines = []
                while True:
                    dl = reader.readline()
                    if dl is None:
                        return
                    stripped = dl.rstrip(b"\r\n")
                    if stripped == b".":
                        break
                    if stripped.startswith(b".."):
                        stripped = stripped[1:]
                    data_lines.append(stripped + b"\r\n")
                raw_msg = b"".join(data_lines)
                for rcpt in rcpts:
                    if rcpt in store.accounts:
                        store.append(rcpt, "INBOX", raw_msg, [])
                store.record_event("SMTP_SUBMIT", f"from={mail_from}:rcpts={len(rcpts)}:len={len(raw_msg)}")
                mail_from = None
                rcpts = []
                conn.sendall(b"250 2.0.0 Message accepted for delivery\r\n")
            elif upper == "RSET":
                mail_from = None
                rcpts = []
                conn.sendall(b"250 2.0.0 Reset OK\r\n")
            elif upper == "QUIT":
                conn.sendall(b"221 2.0.0 Bye\r\n")
                break
            else:
                conn.sendall(b"500 5.5.2 Unrecognized command\r\n")
    except Exception:
        pass
    finally:
        try:
            conn.close()
        except Exception:
            pass


def _handle_canary_client(raw_sock, store):
    store.record_canary_hit()
    try:
        raw_sock.close()
    except Exception:
        pass


def _serve_tls_loop(listen_addr, tls_ctx, handler, store):
    host, port_s = listen_addr.rsplit(":", 1)
    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind((host, int(port_s)))
    srv.listen(16)
    while True:
        client, _ = srv.accept()
        if tls_ctx is None:
            threading.Thread(target=handler, args=(client, store), daemon=True).start()
        else:
            def wrap_and_run(sock=client):
                try:
                    tls_conn = tls_ctx.wrap_socket(sock, server_side=True)
                except Exception:
                    try:
                        sock.close()
                    except Exception:
                        pass
                    return
                handler(tls_conn, store)
            threading.Thread(target=wrap_and_run, daemon=True).start()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--imap-listen", required=True)
    ap.add_argument("--smtp-listen", required=True)
    ap.add_argument("--canary-listen", default=None)
    ap.add_argument("--cert", required=True)
    ap.add_argument("--key", required=True)
    ap.add_argument("--config-json", required=True)
    ap.add_argument("--state-json", required=True)
    args = ap.parse_args()

    cfg = json.loads(Path(args.config_json).read_text())
    store = MailStore(cfg["accounts"], args.state_json)
    for seed in cfg.get("seed_messages", []):
        raw_b = base64.b64decode(seed["raw_b64"]) if "raw_b64" in seed else seed["raw"].encode("utf-8")
        store.append(seed["user"], seed.get("folder", "INBOX"), raw_b, seed.get("flags", []))

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(certfile=args.cert, keyfile=args.key)

    threading.Thread(
        target=_serve_tls_loop, args=(args.imap_listen, ctx, _handle_imap_client, store), daemon=True
    ).start()
    if args.canary_listen:
        threading.Thread(
            target=_serve_tls_loop, args=(args.canary_listen, None, _handle_canary_client, store), daemon=True
        ).start()

    sys.stderr.write(f"MAIL_STUB SERVING: imap={args.imap_listen} smtp={args.smtp_listen}\n")
    sys.stderr.flush()
    _serve_tls_loop(args.smtp_listen, ctx, _handle_smtp_client, store)


if __name__ == "__main__":
    main()
