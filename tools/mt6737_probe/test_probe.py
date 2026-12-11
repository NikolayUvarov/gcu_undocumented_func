#!/usr/bin/env python3
"""Host checks of the MT6737 probe: the images as LK parses them, and the drawing in QEMU (100005-MOB-0026)."""
import gzip
import json
import os
import pathlib
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import build  # noqa: E402

FB = 0xB0000000
PITCH = 800 * 4
PAGE = PITCH * 1280


def lk_header(img):
    """The v0 header fields LK's cmd_boot reads."""
    (magic, ksz, kaddr, rsz, raddr, _ssz, _saddr, tags, page) = struct.unpack_from("<8s8I", img, 0)
    cmdline = img[64:64 + 512].split(b"\0", 1)[0].decode()
    return magic, ksz, kaddr, rsz, raddr, tags, page, cmdline


def lk_bootopt_64(cmdline):
    """LK's platform_parse_bootopt: the two characters 0x12 after "bootopt=" say the kernel's width."""
    i = cmdline.find("bootopt=")
    return cmdline[i + 0x12:i + 0x14] == "64"


class Images(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = pathlib.Path(tempfile.mkdtemp(prefix="mt6737-probe-"))
        build.build(cls.tmp)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp)

    def kernel(self, name):
        img = (self.tmp / name).read_bytes()
        magic, ksz, kaddr, rsz, raddr, tags, page, cmdline = lk_header(img)
        self.assertEqual(magic, b"ANDROID!")
        self.assertEqual(page, 2048)
        self.assertEqual(raddr, 0x44000000)
        self.assertEqual(tags, 0x4E000000)
        self.assertLessEqual(page + ksz + rsz, len(img))
        return img[page:page + ksz], kaddr, cmdline

    def test_a32_dtb_where_lk_looks(self):
        for name in ("probe-a32.img", "probe-a32to64.img"):
            kernel, kaddr, cmdline = self.kernel(name)
            self.assertEqual(kaddr, 0x40008000)
            self.assertFalse(lk_bootopt_64(cmdline))
            self.assertEqual(struct.unpack_from("<I", kernel, 0x24)[0], 0x016F2818)
            end = build.zimage_end(kernel)
            self.assertEqual(struct.unpack_from(">I", kernel, end)[0], 0xD00DFEED, name)

    def test_a64_gzip_and_dtb_where_lk_looks(self):
        kernel, kaddr, cmdline = self.kernel("probe-a64.img")
        self.assertEqual(kaddr & 0x7FFFF, 0)
        self.assertTrue(lk_bootopt_64(cmdline))
        # LK scans back from the end for the DTB magic, then inflates what is before it.
        at = kernel.rfind(struct.pack(">I", 0xD00DFEED))
        self.assertGreater(at, 0)
        self.assertEqual(struct.unpack_from(">I", kernel, at + 4)[0], len(kernel) - at)
        image = gzip.decompress(kernel[:at])
        self.assertEqual(struct.unpack_from("<I", image, 0x38)[0], 0x644D5241)
        self.assertLess(len(image), 0x1C00000)


def qemu_available(binary):
    return shutil.which(binary) is not None


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def qmp(sock, cmd, **arguments):
    """Sends one QMP command and waits for its return, skipping events."""
    msg = {"execute": cmd}
    if arguments:
        msg["arguments"] = arguments
    sock.sendall(json.dumps(msg).encode() + b"\n")
    buf = b""
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            raise RuntimeError("QMP closed")
        buf += chunk
        for line in buf.split(b"\n"):
            if line.strip() and (b'"return"' in line or b'"error"' in line):
                return json.loads(line)


def run_qemu(cmd, seconds, dump):
    """Runs QEMU, lets the probe draw, then saves the first framebuffer page through QMP."""
    port = free_port()
    proc = subprocess.Popen(cmd + ["-qmp", f"tcp:127.0.0.1:{port},server=on,wait=off", "-display", "none",
                                   "-serial", "null", "-monitor", "none"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(seconds)
        with socket.create_connection(("127.0.0.1", port), timeout=30) as sock:
            sock.recv(65536)
            qmp(sock, "qmp_capabilities")
            reply = qmp(sock, "pmemsave", val=FB, size=PAGE, filename=str(dump))
            if "error" in reply:
                raise RuntimeError(reply)
            sock.sendall(b'{"execute": "quit"}\n')
        proc.wait(timeout=30)
    finally:
        if proc.poll() is None:
            proc.kill()
    return pathlib.Path(dump).read_bytes()


def pixel(buf, x, y):
    return struct.unpack_from("<I", buf, y * PITCH + x * 4)[0]


class Emulator(unittest.TestCase):
    """QEMU's virt machine has RAM at 0x40000000 like the tablet; a test DTB points the probe at 0xB0000000."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = pathlib.Path(tempfile.mkdtemp(prefix="mt6737-probe-qemu-"))
        build.build(cls.tmp, qemu_dtb=0x4E000000)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp)

    def check_frame(self, buf, colour):
        self.assertEqual(pixel(buf, 2, 2), 0xFFFFFFFF, "top-left marker")
        self.assertEqual(pixel(buf, 797, 2), 0xFFFFFFFF, "top-right marker")
        self.assertEqual(pixel(buf, 400, 1100), colour, "background")
        self.assertEqual(pixel(buf, 30, 1270), colour, "bottom row")
        colours = {pixel(buf, x, y) for y in range(40, 700, 3) for x in range(0, 800, 3)}
        self.assertIn(0xFFFF0000, colours, "bar 1")
        self.assertIn(0xFF00FF00, colours, "bar 2")
        self.assertIn(0xFF0000FF, colours, "bar 3")

    @unittest.skipUnless(qemu_available("qemu-system-aarch64"), "no qemu-system-aarch64")
    def test_a64_draws_green(self):
        payload = self.tmp / "work" / "payload-a64.bin"
        buf = run_qemu(["qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a53", "-m", "3G",
                        "-kernel", str(payload), "-dtb", str(self.tmp / "test.dtb")], 4, str(self.tmp / "a64.raw"))
        self.check_frame(buf, 0xFF00A000)

    @unittest.skipUnless(qemu_available("qemu-system-arm"), "no qemu-system-arm")
    def test_a32_draws_blue(self):
        elf = self.tmp / "work" / "probe-a32.elf"
        buf = run_qemu(["qemu-system-arm", "-M", "virt", "-cpu", "cortex-a15", "-m", "3G",
                        "-kernel", str(elf), "-device",
                        f"loader,file={self.tmp / 'test.dtb'},addr=0x4E000000,force-raw=on"], 4,
                       str(self.tmp / "a32.raw"))
        self.check_frame(buf, 0xFF0000C0)


if __name__ == "__main__":
    unittest.main()
