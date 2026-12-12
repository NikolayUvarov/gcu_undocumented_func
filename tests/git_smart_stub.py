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
