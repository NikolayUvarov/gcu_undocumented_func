#!/usr/bin/env python3
"""Boot the POCO Live profile on AArch64 virt against a local token-free HTTPS peer (100005-MOB-0048)."""
import argparse
import base64
import hashlib
import http.server
import json
from pathlib import Path
import sys
import tempfile
import urllib.parse

import ramvol

sys.path.insert(0, str(ramvol.ROOT / "tests"))
from effector_server import EffectorFixture  # noqa: E402
from qemu_smoke import VM  # noqa: E402


class Peer(http.server.BaseHTTPRequestHandler):
    """A token-free peer for this instance only. Reject credentials even on loopback."""

    def log_message(self, *_):
        pass

    def reply(self, data, code=200):
        body = json.dumps(data, separators=(",", ":")).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        f = self.server.fixture
        parts = urllib.parse.urlsplit(self.path)
        with f.lock:
            if "Authorization" in self.headers or parts.path != "/effector/api/commands/poll":
                f.errors.append("unexpected request or credential")
                self.reply({}, 403)
                return
            agent = urllib.parse.parse_qs(parts.query).get("agent_id", [])
            if not f.beats or agent != [f.beats[0]["agent_id"]]:
                f.errors.append("poll before heartbeat or wrong identity")
                self.reply({}, 403)
                return
            pending = [cmd for cmd in f.commands.values() if cmd["status"] == "pending"]
            if pending:
                pending[0]["status"] = "sent"
            self.reply({"commands": pending[:1], "parallel_limit": 1})

    def do_POST(self):
        f = self.server.fixture
        size = int(self.headers.get("Content-Length", "0"))
        if "Authorization" in self.headers or not 0 < size <= 2 << 20:
            f.errors.append("unexpected credential or request size")
            self.reply({}, 403)
            return
        data = json.loads(self.rfile.read(size))
        with f.changed:
            if self.path == "/effector/api/heartbeat" and data.get("agent_id"):
                f.beats.append(data)
            elif self.path == "/effector/api/commands/ack" and data.get("command_id") in f.commands:
                command = data["command_id"]
                f.results[command] = json.loads(data["result"])
            else:
                f.errors.append("unexpected POST")
                self.reply({}, 403)
                return
            self.reply({"status": "ok"})
            f.changed.notify_all()


def exercise(work, server):
    # Reuse the fixture's ephemeral TLS 1.3 certificate and command encoder.
    server.server.RequestHandlerClass = Peer
    endpoint = work / "endpoint.conf"
    endpoint.write_text(f"effector-config 1\nserver https://10.0.2.2:{server.port}/effector\n"
                        f"pin leaf:{server.leaf_pin}\ntoken none\n")
    files, tree = ramvol.payloads_from(ramvol.ROOT, work)
    ramvol.live_effector(files, endpoint, work)
    image = work / "poco.vol"
    ramvol.volume_image(files, tree, image, 1765497600, "iso")
    blank = work / "blank.img"
    blank.write_bytes(bytes(1 << 20))
    args = argparse.Namespace(arch="aarch64", qemu="qemu-system-aarch64", cpus=4,
                              aavmf_code="/usr/share/AAVMF/AAVMF_CODE.fd", aavmf_vars="/usr/share/AAVMF/AAVMF_VARS.fd")
    extra = ["-device", "virtio-scsi-pci,id=scsi", "-drive", f"file={image},format=raw,media=cdrom,readonly=on,if=none,id=cd",
             "-device", "scsi-cd,drive=cd,bus=scsi.0,bootindex=0", "-nic", "none", "-netdev", "user,id=n0",
             "-device", "virtio-net-pci,netdev=n0"]
    vm = VM(args, str(blank), raw=True, extra=extra)
    try:
        boot = vm.command("dmesg -s init", raw=True)
        for name in ("effector", "effector_gw"):
            assert f"[INIT] {name}: PRIVATE VOLATILE STATE ram:system/{name}\n" in boot
        assert "STATE: VOLATILE IN ram:system/effector_gw" in vm.command("effector status", raw=True)
        print("PASS: both Live services and private volatile state")
        with server.changed:
            assert server.changed.wait_for(lambda: server.beats or server.errors, 60), "no heartbeat"
            assert not server.errors, server.errors
            agent = server.beats[0]["agent_id"]
        print("PASS: pinned HTTPS heartbeat without an Authorization header")
        log = server.queue(agent, "collect_logs", {"path": "ring", "timeout_seconds": 60}, program="mind")
        check = server.queue(agent, "exec_v1", {"command": "update check", "timeout_seconds": 60}, program="mind")
        update = server.queue(agent, "update_agent", {"version": 6, "size": 1, "sha256": hashlib.sha256(b"x").hexdigest(),
                                                     "tries": 3, "timeout_seconds": 1800}, program="MIND Core")
        with server.changed:
            assert server.changed.wait_for(lambda: update in server.results or server.errors, 90), "no ACK"
            assert not server.errors, server.errors
            result = server.results[log]
            assert result["status"] == "completed"
            artifact = result["artifact"]
            ring = base64.b64decode(artifact["data"], validate=True)
            assert hashlib.sha256(ring).hexdigest() == artifact["sha256"]
            assert b"[INIT] MODE: MAINTENANCE" in ring
            missing = server.results[check]
            assert missing["status"] == "failed" and missing.get("error") == "no-source", missing
            assert missing["stdout"] == "no owner source configured", missing
            assert server.results[update]["status"] == "failed"
        assert "NO UPDATE ON A LIVE BOOT" in vm.command("dmesg -s effector", raw=True)
        print("PASS: ring log and checksum, no owner channel reported, refused Live update with no download")
    finally:
        vm.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="poco-live-") as directory:
        fixture = EffectorFixture().start()
        try:
            exercise(Path(directory), fixture)
        finally:
            fixture.close()
