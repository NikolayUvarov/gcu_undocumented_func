#!/usr/bin/env python3
"""HTTPS Git Smart HTTP stand-in server for `mgit` (650-DEV-0001).

Uses only Python's standard library and host `git` (`upload-pack --stateless-rpc`) over TLS with the QEMU harness's
test CA. Serves:
  - `/repo.git`: a multi-commit repository (protocol v1 and v2, shallow `--depth 1` clone, incremental `fetch`,
    `100644` and `100755` files, plus a `bad-link` branch containing a `120000` symbolic link);
  - `/tampered.git`: corrupts a byte in the `PACK` stream so the 20-byte pack SHA-1 trailer fails;
  - `/badadler.git`: corrupts a byte inside an uncompressed stored zlib block's Adler-32 while recomputing the outer
    20-byte `PACK` SHA-1 trailer so `mgit` must catch the inner Adler-32 mismatch too.
"""
import hashlib
import http.server
import os
from pathlib import Path
import shutil
import socketserver
import ssl
import struct
import subprocess
import tempfile
import threading


def git_blob_sha1(data: bytes) -> str:
    header = f"blob {len(data)}\0".encode()
    return hashlib.sha1(header + data).hexdigest()


def pkt_line(payload: bytes) -> bytes:
    return f"{len(payload) + 4:04x}".encode("ascii") + payload


def _corrupt_pack_trailer_in_sideband(resp: bytes) -> bytes:
    """Flips one bit in the final channel-1 packfile packet so the 20-byte PACK SHA-1 trailer is invalid."""
    out = bytearray()
    at = 0
    last_pack_byte_index = None
    while at + 4 <= len(resp):
        length = int(resp[at:at + 4], 16)
        if length <= 4:
            out.extend(resp[at:at + 4])
            at += 4
            continue
        payload = resp[at + 4:at + length]
        start_in_out = len(out) + 4
        out.extend(resp[at:at + length])
        if payload and payload[0] == 1 and len(payload) > 1:
            last_pack_byte_index = start_in_out + len(payload) - 1
        at += length
    if last_pack_byte_index is not None:
        out[last_pack_byte_index] ^= 0x55
    return bytes(out)


def _build_bad_adler_sideband_response(commit_oid_hex: str) -> bytes:
    """Builds a minimal syntactically valid sideband-64k v1 response whose PACK has a valid 20-byte SHA-1 trailer
    around an entry with a damaged 4-byte zlib Adler-32 checksum."""
    raw_blob = b"corrupt adler payload\n"
    # Stored zlib stream: 0x78 0x01, BFINAL=1|BTYPE=00 (0x01), len, ~len, raw_blob, then wrong Adler-32.
    z = bytearray([0x78, 0x01, 0x01])
    z.extend(struct.pack("<HH", len(raw_blob), (~len(raw_blob)) & 0xFFFF))
    z.extend(raw_blob)
    z.extend(b"\xde\xad\xbe\xef")  # deliberately invalid Adler-32

    # Pack header: PACK, version 2, 1 object; entry header for OBJ_BLOB (type 3) of len(raw_blob) == 22 (0x36, 0x01).
    size = len(raw_blob)
    first = (3 << 4) | (size & 0x0F) | (0x80 if (size >> 4) else 0)
    entry_hdr = bytes([first, (size >> 4) & 0x7F]) if (size >> 4) else bytes([first])
    pack_body = b"PACK" + struct.pack(">II", 2, 1) + entry_hdr + bytes(z)
    pack = pack_body + hashlib.sha1(pack_body).digest()

    return (
        pkt_line(f"shallow {commit_oid_hex}".encode("ascii"))
        + b"0000"
        + pkt_line(b"NAK\n")
        + pkt_line(b"\x01" + pack)
        + b"0000"
    )


class FixtureRepo:
    """Temporary Git repository with two commits on `main`, a `v1` branch at commit 1, and a `bad-link` symlink branch."""

    def __init__(self):
        self.root = Path(tempfile.mkdtemp(prefix="mind-git-stub-"))
        self._git("init", "-q", "-b", "main")
        self._git("config", "user.email", "stub@mind.test")
        self._git("config", "user.name", "MIND Stub")

        # Commit 1 (`v1` branch): README.md, src/lib.rs, old.txt.
        readme = b"# MIND Core On-Target Git\n" + b"deterministic line for pack compression\n" * 64
        lib_v1 = b"#![no_std]\npub fn stage() -> u32 { 1 }\n"
        old_txt = b"present in commit 1, removed in commit 2\n"
        (self.root / "src").mkdir()
        (self.root / "README.md").write_bytes(readme)
        (self.root / "src" / "lib.rs").write_bytes(lib_v1)
        (self.root / "old.txt").write_bytes(old_txt)
        self._git("add", ".")
        self._git("commit", "-q", "-m", "commit 1")
        self.c1 = self._rev_parse("HEAD")
        self._git("branch", "v1", self.c1)
        self.c1_files = {
            "README.md": self._meta(readme),
            "src/lib.rs": self._meta(lib_v1),
            "old.txt": self._meta(old_txt),
        }

        # Commit 2 (`main` HEAD): README.md unchanged, src/lib.rs modified, old.txt removed, src/extra.rs + scripts/check.sh (0755) added.
        lib_v2 = b"#![no_std]\npub fn stage() -> u32 { 2 }\n"
        extra_rs = b"pub const READY: bool = true;\n"
        check_sh = b"#!/bin/sh\necho verified\n"
        (self.root / "src" / "lib.rs").write_bytes(lib_v2)
        (self.root / "old.txt").unlink()
        (self.root / "src" / "extra.rs").write_bytes(extra_rs)
        (self.root / "scripts").mkdir()
        script_path = self.root / "scripts" / "check.sh"
        script_path.write_bytes(check_sh)
        os.chmod(script_path, 0o755)
        self._git("add", "-A")
        self._git("commit", "-q", "-m", "commit 2")
        self.c2 = self._rev_parse("HEAD")
        self.c2_files = {
            "README.md": self._meta(readme),
            "src/lib.rs": self._meta(lib_v2),
            "src/extra.rs": self._meta(extra_rs),
            "scripts/check.sh": self._meta(check_sh),
        }

        # Branch `bad-link`: contains a `120000` symbolic link so checkout mode refusal is tested over HTTPS too.
        self._git("checkout", "-q", "-b", "bad-link")
        os.symlink("../outside", self.root / "escape_link")
        self._git("add", "escape_link")
        self._git("commit", "-q", "-m", "add symlink")
        self.bad_link_commit = self._rev_parse("HEAD")
        self._git("checkout", "-q", "main")
        self._git("repack", "-a", "-d", "-q")

    @staticmethod
    def _meta(data: bytes):
        return {
            "size": len(data),
            "blob_sha1": git_blob_sha1(data),
            "sha256": hashlib.sha256(data).hexdigest(),
        }

    def _git(self, *args: str) -> bytes:
        return subprocess.check_output(["git", *args], cwd=self.root)

    def _rev_parse(self, rev: str) -> str:
        return self._git("rev-parse", rev).decode("ascii").strip()

    def close(self):
        shutil.rmtree(self.root, ignore_errors=True)


class SmartGitServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, server_address, handler_cls, repo: FixtureRepo):
        super().__init__(server_address, handler_cls)
        self.repo = repo

    def shutdown(self):
        super().shutdown()
        self.server_close()
        self.repo.close()


class SmartGitHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def _read_body(self) -> bytes:
        if self.headers.get("Transfer-Encoding", "").lower() == "chunked":
            data = bytearray()
            while True:
                size = int(self.rfile.readline().split(b";")[0], 16)
                if size == 0:
                    while self.rfile.readline() not in (b"\r\n", b"\n", b""):
                        pass
                    return bytes(data)
                data.extend(self.rfile.read(size))
                self.rfile.readline()
        length = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(length) if length > 0 else b""

    def _send(self, status: int, body: bytes, content_type: str = "text/plain", chunked: bool = False):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-cache")
        if chunked:
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            step = 1024
            for i in range(0, len(body), step):
                piece = body[i:i + step]
                self.wfile.write(f"{len(piece):x}\r\n".encode("ascii") + piece + b"\r\n")
            self.wfile.write(b"0\r\n\r\n")
        else:
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    def _route(self):
        path, _, query = self.path.partition("?")
        for prefix in ("/repo.git", "/tampered.git", "/badadler.git"):
            if path.startswith(prefix + "/"):
                return prefix, path[len(prefix):], query
        return None, path, query

    def _git_env(self):
        env = dict(os.environ)
        proto = self.headers.get("Git-Protocol")
        if proto:
            env["GIT_PROTOCOL"] = proto
        else:
            env.pop("GIT_PROTOCOL", None)
        return env, proto == "version=2"

    def do_GET(self):
        prefix, subpath, query = self._route()
        if prefix is None or subpath != "/info/refs" or query != "service=git-upload-pack":
            self._send(404, b"not found\n")
            return
        env, is_v2 = self._git_env()
        out = subprocess.check_output(
            ["git", "upload-pack", "--stateless-rpc", "--advertise-refs", str(self.server.repo.root)],
            env=env,
        )
        if not is_v2:
            out = pkt_line(b"# service=git-upload-pack\n") + b"0000" + out
        self._send(200, out, "application/x-git-upload-pack-advertisement")

    def do_POST(self):
        prefix, subpath, _ = self._route()
        if prefix is None or subpath != "/git-upload-pack":
            self._send(404, b"not found\n")
            return
        req_body = self._read_body()
        env, _ = self._git_env()
        if prefix == "/badadler.git":
            resp = _build_bad_adler_sideband_response(self.server.repo.c2)
            self._send(200, resp, "application/x-git-upload-pack-result")
            return
        resp = subprocess.check_output(
            ["git", "upload-pack", "--stateless-rpc", str(self.server.repo.root)],
            input=req_body,
            env=env,
        )
        if prefix == "/tampered.git":
            resp = _corrupt_pack_trailer_in_sideband(resp)
        # Stream upload-pack responses with chunked transfer encoding as GitHub and git-http-backend do.
        self._send(200, resp, "application/x-git-upload-pack-result", chunked=True)

    def log_message(self, *args):
        pass


def serve(certificate, key):
    """Starts the HTTPS Smart Git server on 127.0.0.1:0 using `certificate` and `key`."""
    repo = FixtureRepo()
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    server = SmartGitServer(("127.0.0.1", 0), SmartGitHandler, repo)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


# ---------------------------------------------------------------------------
# SSH Smart-Git stand-in server (`650-DEV-0008`, `mind:ssh@1.1.0`)
# ---------------------------------------------------------------------------

def _ssh_str(data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + data


def _ssh_mpint(raw: bytes) -> bytes:
    stripped = raw.lstrip(b"\x00")
    if not stripped:
        return struct.pack(">I", 0)
    if stripped[0] & 0x80:
        stripped = b"\x00" + stripped
    return _ssh_str(stripped)


class _SshReader:
    def __init__(self, buf: bytes):
        self.buf = buf
        self.pos = 0

    def u8(self) -> int:
        v = self.buf[self.pos]
        self.pos += 1
        return v

    def u32(self) -> int:
        v = struct.unpack(">I", self.buf[self.pos:self.pos + 4])[0]
        self.pos += 4
        return v

    def boolean(self) -> bool:
        return self.u8() != 0

    def string(self) -> bytes:
        n = self.u32()
        out = self.buf[self.pos:self.pos + n]
        if len(out) != n:
            raise ValueError("truncated ssh string")
        self.pos += n
        return out


class _ChaChaPolySsh:
    """`chacha20-poly1305@openssh.com` matching `ssh/src/cipher.rs`."""

    def __init__(self, key64: bytes):
        from cryptography.hazmat.primitives.ciphers import Cipher, algorithms
        from cryptography.hazmat.primitives.poly1305 import Poly1305

        self._Cipher = Cipher
        self._ChaCha20 = algorithms.ChaCha20
        self._Poly1305 = Poly1305
        self.k_main = key64[:32]
        self.k_hdr = key64[32:64]

    def _stream(self, key32: bytes, seq: int, counter: int, data: bytes) -> bytes:
        nonce16 = struct.pack("<Q", counter) + struct.pack(">Q", seq)
        return self._Cipher(self._ChaCha20(key32, nonce16), mode=None).encryptor().update(data)

    def _mac(self, seq: int, data: bytes) -> bytes:
        poly_key = self._stream(self.k_main, seq, 0, b"\x00" * 32)
        return self._Poly1305.generate_tag(poly_key, data)

    def seal(self, seq: int, plain_pkt: bytes) -> bytes:
        enc_len = self._stream(self.k_hdr, seq, 0, plain_pkt[:4])
        enc_body = self._stream(self.k_main, seq, 1, plain_pkt[4:])
        ct = enc_len + enc_body
        return ct + self._mac(seq, ct)

    def decrypt_len(self, seq: int, hdr4: bytes) -> int:
        raw = self._stream(self.k_hdr, seq, 0, hdr4)
        return struct.unpack(">I", raw)[0]

    def open_pkt(self, seq: int, ct: bytes, tag: bytes) -> bytes:
        from cryptography.exceptions import InvalidSignature

        poly_key = self._stream(self.k_main, seq, 0, b"\x00" * 32)
        try:
            self._Poly1305.verify_tag(poly_key, ct, tag)
        except InvalidSignature as exc:
            raise ValueError("bad poly1305 tag") from exc
        plain_len = self._stream(self.k_hdr, seq, 0, ct[:4])
        plain_body = self._stream(self.k_main, seq, 1, ct[4:])
        return plain_len + plain_body


def _derive_ssh_key(k_mpint: bytes, h: bytes, letter: bytes, session_id: bytes) -> bytes:
    k1 = hashlib.sha256(k_mpint + h + letter + session_id).digest()
    k2 = hashlib.sha256(k_mpint + h + k1).digest()
    return k1 + k2


class SmartSshGitServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, server_address, repo: FixtureRepo):
        import base64
        from cryptography.hazmat.primitives.asymmetric import ed25519
        from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

        super().__init__(server_address, _SmartSshHandler)
        self.repo = repo
        self.host_priv = ed25519.Ed25519PrivateKey.generate()
        self.host_pub_raw = self.host_priv.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
        self.host_key_blob = _ssh_str(b"ssh-ed25519") + _ssh_str(self.host_pub_raw)
        digest = hashlib.sha256(self.host_key_blob).digest()
        self.pin = digest.hex()
        self.fingerprint = "SHA256:" + base64.b64encode(digest).decode("ascii").rstrip("=")
        self.authorized_blobs = set()

    def allow_openssh_pubkey(self, openssh_line: str):
        """Registers an `ssh-ed25519 <base64>` public key line (e.g. from `ssh --key` / `[KEYSTORE] PUBLIC KEY`)."""
        import base64

        parts = openssh_line.strip().split()
        blob = base64.b64decode(parts[1] if parts[0] == "ssh-ed25519" else parts[0])
        self.authorized_blobs.add(blob)


class _SmartSshHandler(socketserver.BaseRequestHandler):
    VERSION = b"SSH-2.0-MIND_GitStub"

    def _recv_exact(self, n: int) -> bytes:
        out = bytearray()
        while len(out) < n:
            chunk = self.request.recv(n - len(out))
            if not chunk:
                raise EOFError("connection closed")
            out.extend(chunk)
        return bytes(out)

    def _recv_line(self) -> bytes:
        buf = bytearray()
        while len(buf) < 256:
            ch = self.request.recv(1)
            if not ch:
                raise EOFError("closed during banner")
            buf.extend(ch)
            if ch == b"\n":
                return bytes(buf).rstrip(b"\r\n")
        raise ValueError("banner too long")

    def _send_pkt(self, payload: bytes):
        with self._send_lock:
            sealed = self._sealing is not None
            unpadded = 1 + len(payload) + (0 if sealed else 4)
            pad = 8 - (unpadded % 8)
            if pad < 4:
                pad += 8
            length = 1 + len(payload) + pad
            pkt = struct.pack(">IB", length, pad) + payload + os.urandom(pad)
            if self._sealing is not None:
                raw = self._sealing.seal(self._seq_out, pkt)
            else:
                raw = pkt
            self._seq_out = (self._seq_out + 1) & 0xFFFFFFFF
            self.request.sendall(raw)

    def _recv_pkt(self) -> bytes:
        hdr4 = self._recv_exact(4)
        if self._opening is not None:
            length = self._opening.decrypt_len(self._seq_in, hdr4)
            rest = self._recv_exact(length + 16)
            plain = self._opening.open_pkt(self._seq_in, hdr4 + rest[:length], rest[length:])
        else:
            length = struct.unpack(">I", hdr4)[0]
            plain = hdr4 + self._recv_exact(length)
        self._seq_in = (self._seq_in + 1) & 0xFFFFFFFF
        pad = plain[4]
        return plain[5:4 + length - pad]

    def handle(self):
        import shlex
        from cryptography.hazmat.primitives.asymmetric import ed25519, x25519
        from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

        self._seq_in = 0
        self._seq_out = 0
        self._opening = None
        self._sealing = None
        self._send_lock = threading.Lock()
        try:
            self.request.sendall(self.VERSION + b"\r\n")
            v_c = self._recv_line()
            if not v_c.startswith(b"SSH-2.0-"):
                return

            # Build & send server KEXINIT (`SSH_MSG_KEXINIT = 20`) with strict-kex.
            i_s = bytearray([20]) + os.urandom(16)
            for alg_list in (
                b"curve25519-sha256,kex-strict-s-v00@openssh.com",
                b"ssh-ed25519",
                b"chacha20-poly1305@openssh.com",
                b"chacha20-poly1305@openssh.com",
                b"hmac-sha2-256",
                b"hmac-sha2-256",
                b"none",
                b"none",
                b"",
                b"",
            ):
                i_s.extend(_ssh_str(alg_list))
            i_s.extend(b"\x00\x00\x00\x00\x00")
            i_s = bytes(i_s)
            self._send_pkt(i_s)

            i_c = self._recv_pkt()
            if not i_c or i_c[0] != 20:
                return
            strict = b"kex-strict-c-v00@openssh.com" in i_c

            ecdh_init = self._recv_pkt()
            if not ecdh_init or ecdh_init[0] != 30:
                return
            q_c = _SshReader(ecdh_init[1:]).string()

            eph_priv = x25519.X25519PrivateKey.generate()
            q_s = eph_priv.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
            shared_raw = eph_priv.exchange(x25519.X25519PublicKey.from_public_bytes(q_c))
            k_mpint = _ssh_mpint(shared_raw)
            k_s = self.server.host_key_blob

            h_input = (
                _ssh_str(v_c)
                + _ssh_str(self.VERSION)
                + _ssh_str(i_c)
                + _ssh_str(i_s)
                + _ssh_str(k_s)
                + _ssh_str(q_c)
                + _ssh_str(q_s)
                + k_mpint
            )
            h = hashlib.sha256(h_input).digest()
            sig = self.server.host_priv.sign(h)
            sig_blob = _ssh_str(b"ssh-ed25519") + _ssh_str(sig)
            reply = bytes([31]) + _ssh_str(k_s) + _ssh_str(q_s) + _ssh_str(sig_blob)
            self._send_pkt(reply)
            self._send_pkt(bytes([21]))  # SSH_MSG_NEWKEYS
            self._sealing = _ChaChaPolySsh(_derive_ssh_key(k_mpint, h, b"D", h))
            if strict:
                self._seq_out = 0

            try:
                nk = self._recv_pkt()
            except EOFError:
                return  # `mgit ssh-key` closes immediately after verifying `KEX_ECDH_REPLY`.
            if not nk or nk[0] != 21:
                return
            self._opening = _ChaChaPolySsh(_derive_ssh_key(k_mpint, h, b"C", h))
            if strict:
                self._seq_in = 0
            session_id = h

            # `SSH_MSG_SERVICE_REQUEST (5)` -> `SSH_MSG_SERVICE_ACCEPT (6)`
            svc = self._recv_pkt()
            if not svc or svc[0] != 5:
                return
            self._send_pkt(bytes([6]) + _ssh_str(b"ssh-userauth"))

            # `SSH_MSG_USERAUTH_REQUEST (50)`
            while True:
                ua = self._recv_pkt()
                if not ua or ua[0] != 50:
                    return
                r = _SshReader(ua[1:])
                user = r.string()
                service = r.string()
                method = r.string()
                has_sig = r.boolean()
                alg = r.string()
                key_blob = r.string()
                if (
                    service != b"ssh-connection"
                    or method != b"publickey"
                    or not has_sig
                    or alg != b"ssh-ed25519"
                    or key_blob not in self.server.authorized_blobs
                ):
                    self._send_pkt(bytes([51]) + _ssh_str(b"publickey") + b"\x00")
                    continue
                sig_wrap = _SshReader(r.string())
                sig_alg = sig_wrap.string()
                sig_bytes = sig_wrap.string()
                kr = _SshReader(key_blob)
                if kr.string() != b"ssh-ed25519" or sig_alg != b"ssh-ed25519":
                    self._send_pkt(bytes([51]) + _ssh_str(b"publickey") + b"\x00")
                    continue
                pub_raw = kr.string()
                signed = (
                    _ssh_str(session_id)
                    + bytes([50])
                    + _ssh_str(user)
                    + _ssh_str(b"ssh-connection")
                    + _ssh_str(b"publickey")
                    + b"\x01"
                    + _ssh_str(b"ssh-ed25519")
                    + _ssh_str(key_blob)
                )
                try:
                    ed25519.Ed25519PublicKey.from_public_bytes(pub_raw).verify(sig_bytes, signed)
                except Exception:
                    self._send_pkt(bytes([51]) + _ssh_str(b"publickey") + b"\x00")
                    continue
                self._send_pkt(bytes([52]))  # SSH_MSG_USERAUTH_SUCCESS
                break

            # `SSH_MSG_CHANNEL_OPEN (90)`
            co = self._recv_pkt()
            if not co or co[0] != 90:
                return
            cr = _SshReader(co[1:])
            if cr.string() != b"session":
                return
            client_chan = cr.u32()
            client_win = [cr.u32()]
            client_max_pkt = min(cr.u32(), 16384)
            win_cond = threading.Condition()

            # `SSH_MSG_CHANNEL_OPEN_CONFIRMATION (91)`
            self._send_pkt(struct.pack(">BIIII", 91, client_chan, 0, 2 * 1024 * 1024, 32768))

            # Expect `SSH_MSG_CHANNEL_REQUEST (98)` `"exec"` `git-upload-pack '<path>'`
            req_pkt = self._recv_pkt()
            if not req_pkt or req_pkt[0] != 98:
                return
            rr = _SshReader(req_pkt[1:])
            _recip = rr.u32()
            req_type = rr.string()
            want_reply = rr.boolean()
            if req_type != b"exec":
                if want_reply:
                    self._send_pkt(struct.pack(">BI", 100, client_chan))
                return
            cmd_str = rr.string().decode("utf-8", errors="replace")
            argv = shlex.split(cmd_str)
            if len(argv) != 2 or argv[0] != "git-upload-pack":
                if want_reply:
                    self._send_pkt(struct.pack(">BI", 100, client_chan))
                return
            req_repo = argv[1].strip("/")
            if req_repo not in ("repo.git", "repo-v2.git"):
                if want_reply:
                    self._send_pkt(struct.pack(">BI", 100, client_chan))
                return
            if want_reply:
                self._send_pkt(struct.pack(">BI", 99, client_chan))  # SSH_MSG_CHANNEL_SUCCESS

            env = dict(os.environ)
            if req_repo == "repo-v2.git":
                env["GIT_PROTOCOL"] = "version=2"
            else:
                env.pop("GIT_PROTOCOL", None)

            proc = subprocess.Popen(
                ["git", "upload-pack", str(self.server.repo.root)],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                bufsize=0,
                env=env,
            )

            def pump_stdout():
                try:
                    while True:
                        chunk = proc.stdout.read(min(8192, client_max_pkt))
                        if not chunk:
                            break
                        off = 0
                        while off < len(chunk):
                            with win_cond:
                                while client_win[0] == 0:
                                    win_cond.wait(timeout=5.0)
                                take = min(len(chunk) - off, client_win[0], client_max_pkt)
                                client_win[0] -= take
                            piece = chunk[off:off + take]
                            self._send_pkt(struct.pack(">BI", 94, client_chan) + _ssh_str(piece))
                            off += take
                    rc = proc.wait(timeout=10)
                    # `exit-status` + `CHANNEL_EOF (96)` + `CHANNEL_CLOSE (97)`
                    self._send_pkt(
                        struct.pack(">BI", 98, client_chan)
                        + _ssh_str(b"exit-status")
                        + b"\x00"
                        + struct.pack(">I", rc & 0xFFFFFFFF)
                    )
                    self._send_pkt(struct.pack(">BI", 96, client_chan))
                    self._send_pkt(struct.pack(">BI", 97, client_chan))
                except Exception:
                    pass

            out_thread = threading.Thread(target=pump_stdout, daemon=True)
            out_thread.start()

            while True:
                try:
                    cp = self._recv_pkt()
                except EOFError:
                    break
                if not cp:
                    break
                kind = cp[0]
                if kind == 93:  # CHANNEL_WINDOW_ADJUST
                    ar = _SshReader(cp[1:])
                    _ = ar.u32()
                    add = ar.u32()
                    with win_cond:
                        client_win[0] += add
                        win_cond.notify_all()
                elif kind == 94:  # CHANNEL_DATA
                    dr = _SshReader(cp[1:])
                    _ = dr.u32()
                    data = dr.string()
                    try:
                        proc.stdin.write(data)
                        proc.stdin.flush()
                    except BrokenPipeError:
                        pass
                elif kind == 96:  # CHANNEL_EOF
                    try:
                        proc.stdin.close()
                    except Exception:
                        pass
                elif kind == 97:  # CHANNEL_CLOSE
                    try:
                        proc.stdin.close()
                    except Exception:
                        pass
                    break
            out_thread.join(timeout=5.0)
            if proc.poll() is None:
                proc.kill()
        except (EOFError, OSError, ValueError):
            pass


def serve_ssh(repo: FixtureRepo) -> SmartSshGitServer:
    """Starts the SSH Smart-Git stand-in server on 127.0.0.1:0 sharing `repo`."""
    srv = SmartSshGitServer(("127.0.0.1", 0), repo)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv
