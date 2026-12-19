"""Packaging checks and timed guest resets on QEMU virt (100005-MOB-0083)."""
import gzip
import hashlib
import json
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time
import unittest
import zlib

import build


def qemu_reset(path):
    with tempfile.TemporaryDirectory() as tmp:
        monitor = str(Path(tmp) / "monitor")
        command = ["qemu-system-aarch64", "-machine", "virt,virtualization=on", "-cpu", "cortex-a53",
                   "-accel", "tcg", "-m", "256M", "-display", "none", "-serial", "none",
                   "-no-reboot", "-S", "-qmp", f"unix:{monitor},server=on,wait=off", "-kernel", path]
        with subprocess.Popen(command) as vm, socket.socket(socket.AF_UNIX) as channel:
            try:
                deadline = time.monotonic() + 5
                while True:
                    try:
                        channel.connect(monitor)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        if vm.poll() is not None or time.monotonic() > deadline:
                            raise
                        time.sleep(.02)
                channel.settimeout(18)
                with channel.makefile("rb") as stream:
                    if "QMP" not in json.loads(stream.readline()):
                        raise RuntimeError("missing monitor greeting")
                    channel.sendall(b'{"execute":"qmp_capabilities"}\n')
                    if "return" not in json.loads(stream.readline()):
                        raise RuntimeError("monitor setup failed")
                    start = time.monotonic()
                    channel.sendall(b'{"execute":"cont"}\n')
                    for line in stream:
                        msg = json.loads(line)
                        if msg.get("event") == "SHUTDOWN":
                            return msg["data"]["reason"], time.monotonic() - start
                        if "error" in msg:
                            raise RuntimeError(msg)
                    raise RuntimeError("missing guest shutdown event")
            finally:
                if vm.poll() is None:
                    vm.kill()


class TimerTest(unittest.TestCase):
    def test_reject_unbounded(self):
        for seconds in (0, -1, 10, 65535):
            with self.assertRaises(ValueError):
                build.timer(seconds)

    def test_layout(self):
        for seconds in (3, 9):
            img = build.boot_image(seconds)
            magic, size, addr, rsize, *other = struct.unpack_from("<8s10I", img)
            self.assertEqual((magic, addr), (b"ANDROID!", 0x8000))
            self.assertEqual(other, [0x1000000, 0, 0xf00000, 0x100, 4096, 0, 0x14000148])
            kernel = img[4096:4096 + size]
            start = ((size + 4095) // 4096 + 1) * 4096
            ramdisk = img[start:start + rsize]
            self.assertEqual(len(img), start + ((rsize + 4095) // 4096) * 4096)
            payload = kernel + struct.pack("<I", size) + ramdisk + struct.pack("<II", rsize, 0)
            self.assertEqual(img[576:608], hashlib.sha1(payload, usedforsecurity=False).digest() + bytes(12))
            self.assertEqual(gzip.decompress(ramdisk)[110:].rstrip(b"\0"), b"TRAILER!!!")
            reader = zlib.decompressobj(31)
            flat = reader.decompress(kernel)
            self.assertTrue(reader.eof)
            self.assertEqual(flat, build.timer(seconds))
            self.assertEqual(flat[56:60], b"ARM\x64")
            self.assertEqual(struct.unpack_from("<3Q", flat, 8), (0x80000, len(flat), 10))
            tree = reader.unused_data
            self.assertEqual(struct.unpack_from(">II", tree), (0xd00dfeed, len(tree)))
            with tempfile.TemporaryDirectory() as tmp:
                dtb = Path(tmp) / "nitrogen.dtb"
                dtb.write_bytes(tree)
                for node, prop, fmt, value in [
                        ("/", "qcom,msm-id", "x", "159 0"), ("/", "qcom,board-id", "x", "20 0"),
                        ("/", "qcom,pmic-id", "x", "1001b 101011a 0 0 1001b 201011a 0 0"),
                        ("/psci", "method", "s", "smc"), ("/memory", "reg", "x", "0 0 0 0")]:
                    data = subprocess.check_output(["fdtget", "-t", fmt, dtb, node, prop], text=True)
                    self.assertEqual(data.strip(), value)

    def test_psci_reset(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Image"
            for seconds in (3, 9):
                with self.subTest(seconds=seconds):
                    path.write_bytes(build.timer(seconds))
                    reason, elapsed = qemu_reset(path)
                    print(f"{seconds}s guest: {reason} after {elapsed:.3f}s")
                    self.assertEqual(reason, "guest-reset")
                    self.assertGreaterEqual(elapsed, seconds - .2)
                    self.assertLess(elapsed, seconds + 4)


if __name__ == "__main__":
    unittest.main()
