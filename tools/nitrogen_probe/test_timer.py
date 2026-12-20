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


def qemu_reset(path, clocks=None, timeout=28):
    with tempfile.TemporaryDirectory() as tmp:
        monitor = str(Path(tmp) / "monitor")
        command = ["qemu-system-aarch64", "-machine", "virt,virtualization=on", "-cpu", "cortex-a53",
                   "-accel", "tcg", "-m", "256M", "-display", "none", "-serial", "none",
                   "-no-reboot", "-S", "-qmp", f"unix:{monitor},server=on,wait=off", "-kernel", path]
        if clocks is not None:
            registers = Path(tmp) / "clocks"
            registers.write_bytes(struct.pack("<III", 0, clocks[1], clocks[0]))
            command += ["-device", f"loader,file={registers},addr=0x44000000,force-raw=on"]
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
                channel.settimeout(timeout)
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

    def test_combined_layout(self):
        image = build.lines_image()
        self.assertEqual(len(image), 8192)
        self.assertEqual(struct.unpack_from("<Q", image, 16)[0], len(image))
        for addr in range(4096, 6144, 128):
            branch, = struct.unpack_from("<I", image, addr)
            self.assertEqual(branch >> 26, 5)
            target = addr + ((branch & 0x03ffffff) - (1 << 26)) * 4
            self.assertTrue(64 <= target < 4096)
            self.assertEqual(struct.unpack_from("<I", image, target)[0], 0x52800120)
        package = build.wrap(image)
        size, = struct.unpack_from("<I", package, 8)
        self.assertEqual(zlib.decompress(package[4096:4096+size], 31), image)

    def test_map_abort(self):
        for image in (build.assemble("SDC2_MAP=1", "MAP_FAULT_TEST=1"), build.map_image(), build.owner_image()):
            self.assertEqual(len(image), 4096)
            for addr in range(2048, 4096, 128):
                branch, = struct.unpack_from("<I", image, addr)
                self.assertEqual(branch >> 26, 5)
                delta = (branch & 0x03ffffff) - (1 << 26)
                target = addr + delta * 4
                self.assertTrue(64 <= target < 2048)
                self.assertEqual(struct.unpack_from("<I", image, target)[0], 0x52800120)
            with tempfile.TemporaryDirectory() as tmp:
                path = Path(tmp) / "Image"
                path.write_bytes(image)
                reason, elapsed = qemu_reset(path)
                self.assertEqual(reason, "guest-reset")
                self.assertLess(elapsed, 1.5)

    def test_clock_image(self):
        raw = build.clock_image()
        self.assertEqual(raw[56:60], b"ARM\x64")
        img = build.wrap(raw)
        size = struct.unpack_from("<I", img, 8)[0]
        self.assertEqual(zlib.decompress(img[4096:4096+size], 31), raw)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Image"
            path.write_bytes(raw)
            disassembly = subprocess.check_output(
                ["aarch64-linux-gnu-objdump", "-D", "-b", "binary", "-m", "aarch64",
                 "--start-address=64", path], text=True)
            self.assertRegex(disassembly, r"mov\s+x5, #0x4000")
            self.assertRegex(disassembly, r"movk\s+x5, #0x11, lsl #16")
            self.assertNotRegex(disassembly, r"\s(st\w+|cas\w*|swp\w*)\s")
            self.assertEqual(disassembly.count("[x5,"), 4)

    def test_sdc2_clocks(self):
        off, on = 0x80000000, 1
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Image"
            path.write_bytes(build.assemble("SDC2_GCC=0x44000000"))
            for ahb, apps, expected in [(0, off, 0), (on, on | off, 0), (off, off, 3),
                                        (on, off, 9), (off, on, 15), (on, on, 21)]:
                with self.subTest(ahb=ahb, apps=apps):
                    reason, elapsed = qemu_reset(path, (ahb, apps))
                    print(f"SDC2 model: {expected}s, {reason} after {elapsed:.3f}s", flush=True)
                    self.assertEqual(reason, "guest-reset")
                    self.assertGreaterEqual(elapsed, expected - .2)
                    self.assertLess(elapsed, expected + (1.5 if not expected else 4))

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
