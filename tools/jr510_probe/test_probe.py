#!/usr/bin/env python3
"""Host checks of the JR510 probe: the boot image as a v3 parser reads it, and the drawing in QEMU (100005-MOB-0027).

QEMU `virt` has no Mali-D32, so the test builds the probe with the D32 and the watchdog in RAM,
fills a fake D32 register file there and checks the pixels the probe writes. Evidence for QEMU only (MC-12.1).
"""
import gzip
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

D32 = 0x60000000
WDT = 0x60100000
FB = 0x70000000
W, H = 720, 1650
STRIDE = W * 4


def fake_d32():
    """A D32 register file: the GCU, one enabled ARGB8888 layer at FB, a disabled layer and the DOU BS block."""
    regs = bytearray(0x1000)

    def w32(off, v):
        struct.pack_into("<I", regs, off, v)

    w32(0x000, 0x10000000)
    w32(0x004, 0x00320000)
    w32(0x008, 5)
    w32(0x200, 0x1000)                    # block 1: a layer
    w32(0x200 + 0x0D0, 1)                 # L_EN
    w32(0x200 + 0x0D8, 0x08)              # ARGB8888
    w32(0x200 + 0x0E0, (H << 16) | W)
    w32(0x200 + 0x100, FB)
    w32(0x200 + 0x108, STRIDE)
    w32(0x400, 0x1010)                    # block 2: a layer, off
    w32(0x600, 0x3100)                    # block 3: DOU BS
    w32(0x600 + 0x0E0, (H << 16) | W)
    w32(0x800, 0xFF00)                    # block 4: reserved
    return bytes(regs)


class Image(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = pathlib.Path(tempfile.mkdtemp(prefix="jr510-probe-"))
        build.build(cls.tmp)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp)

    def test_boot_image_v3(self):
        img = (self.tmp / "probe-jr510.img").read_bytes()
        magic, ksz, rsz, osv, hsz = struct.unpack_from("<8sIIII", img, 0)
        version = struct.unpack_from("<I", img, 40)[0]
        self.assertEqual(magic, b"ANDROID!")
        self.assertEqual((version, hsz), (3, 1580))
        self.assertEqual(osv >> 25, 11)
        kernel = img[4096:4096 + ksz]
        image = gzip.decompress(kernel)
        self.assertEqual(image[0x38:0x3C], b"ARM\x64")
        text_offset, image_size, flags = struct.unpack_from("<QQQ", image, 8)
        self.assertEqual((text_offset, flags), (0x80000, 0xA))
        self.assertGreaterEqual(image_size, len(image))
        roff = 4096 + ((ksz + 4095) & ~4095)
        self.assertEqual(gzip.decompress(img[roff:roff + rsz])[:6], b"070701")
        self.assertEqual(len(img), roff + ((rsz + 4095) & ~4095))


class Qemu(unittest.TestCase):
    @unittest.skipUnless(shutil.which("qemu-system-aarch64"), "qemu-system-aarch64 missing")
    def test_draws_on_the_layer(self):
        tmp = pathlib.Path(tempfile.mkdtemp(prefix="jr510-qemu-"))
        try:
            build.build(tmp, {"D32_BASE": f"{D32:#x}ul", "WDT_BASE": f"{WDT:#x}ul"})
            (tmp / "d32.bin").write_bytes(fake_d32())
            with socket.socket() as probe_port:
                probe_port.bind(("127.0.0.1", 0))
                port = probe_port.getsockname()[1]
            q = subprocess.Popen([
                "qemu-system-aarch64", "-M", "virt,virtualization=on", "-cpu", "cortex-a55", "-m", "2048",
                "-nographic", "-monitor", f"tcp:127.0.0.1:{port},server,nowait", "-serial", "null",
                "-kernel", str(tmp / "probe-Image"),
                "-device", f"loader,file={tmp / 'd32.bin'},addr={D32:#x},force-raw=on",
            ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                time.sleep(6)
                dump = tmp / "fb.bin"
                wdt = tmp / "wdt.bin"
                s = socket.socket()
                for _ in range(50):
                    try:
                        s.connect(("127.0.0.1", port))
                        break
                    except OSError:
                        time.sleep(0.1)
                s.settimeout(20)

                def prompt():
                    got = b""
                    while not got.endswith(b"(qemu) "):
                        chunk = s.recv(4096)
                        if not chunk:
                            break
                        got += chunk

                prompt()
                # The file name is quoted: unquoted, "/tmp/..." parses as a division of the size.
                for cmd in (f"pmemsave {FB:#x} {STRIDE * H} \"{dump}\"", f"pmemsave {WDT:#x} 16 \"{wdt}\""):
                    s.sendall(cmd.encode() + b"\n")
                    prompt()
                s.close()
            finally:
                q.kill()
                q.wait()
            fb = dump.read_bytes()
            self.assertEqual(len(fb), STRIDE * H)

            def px(x, y):
                return struct.unpack_from("<I", fb, y * STRIDE + x * 4)[0]

            self.assertEqual(px(10, 10), 0xFF008000)          # green: found through the layer
            self.assertEqual(px(50, 50), 0xFFFFFFFF)          # the top-left marker
            colours = {px(x, y) for y in range(0, H, 3) for x in range(30, 690, 7)}
            for c in (0xFFFF0000, 0xFF00FF00, 0xFF0000FF):     # the bars in ARGB8888
                self.assertIn(c, colours)
            crr = struct.unpack_from("<I", wdt.read_bytes(), 0x0C)[0]
            self.assertEqual(crr, 0x76)                       # kicked
        finally:
            shutil.rmtree(tmp)


if __name__ == "__main__":
    unittest.main()
