"""Run the nitrogen firmware handoff reader from a relocated arm64 Image."""
import hashlib
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_MEM_WRITE
from unicorn.arm64_const import UC_ARM64_REG_X0, UC_ARM64_REG_X4, UC_ARM64_REG_PC

import build
from test_timer import qemu_reset


class HandoffTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if len(sys.argv) not in (3, 4):
            raise ValueError("provide the verified image and SHA-256")
        cls.board = len(sys.argv) == 4 and sys.argv[3] == "--board-tree"
        image = Path(sys.argv[1]).read_bytes()
        if hashlib.sha256(image).hexdigest() != sys.argv[2]:
            raise ValueError("image mismatch")
        size = struct.unpack_from('<I', image, 8)[0]
        reader = zlib.decompressobj(31)
        cls.code = reader.decompress(image[4096:4096 + size])
        cls.dtb = reader.unused_data
        if not reader.eof or cls.code != build.handoff_image(cls.board) or image != build.wrap(cls.code, cls.board):
            raise ValueError("payload mismatch")
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "Image"
            path.write_bytes(cls.code)
            text = subprocess.check_output(["aarch64-linux-gnu-objdump", "-D", "-b", "binary", "-m",
                                            "aarch64", "--start-address=64", "--stop-address=512", path], text=True)
        def offset(insn):
            value, = re.findall(r'^\s*([0-9a-f]+):\s+[0-9a-f]+\s+' + insn, text, re.M)
            return int(value, 16)
        cls.entry = offset(r'bl\s+')
        cls.exit = offset(r'mrs\s+x1, cntfrq_el0')
        cls.reset = offset(r'mov\s+w0, #0x9\b')

    def verify(self, blob, seconds, el=4, base=0x80080000, dt=0x82000000):
        cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        cpu.mem_map(base, len(self.code))
        cpu.mem_map(dt, (len(blob) + 4095) & ~4095)
        cpu.mem_write(base, self.code)
        cpu.mem_write(dt, bytes(blob))
        cpu.reg_write(UC_ARM64_REG_X0, dt)

        def stack(vm, op, address, width, value, data):
            self.assertTrue(base + len(self.code) - 20480 <= address)
            self.assertLessEqual(address + width, base + len(self.code) - 4096)
        cpu.hook_add(UC_HOOK_MEM_WRITE, stack)
        stop = base + self.entry if seconds else base + self.reset
        cpu.emu_start(base, stop, count=200)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), stop)
        if seconds:
            cpu.reg_write(UC_ARM64_REG_X4, el)
            cpu.emu_start(stop, base + self.exit, count=2000000 if self.board else 200000)
            self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), base + self.exit)
            self.assertEqual(cpu.reg_read(UC_ARM64_REG_X0), seconds)

    def tree(self, bank="0 0x80000000 0 0x40000000", extra="", reserve=""):
        text = '/dts-v1/;\n' + reserve + '/ { #address-cells=<2>; #size-cells=<2>;\n'
        text += 'memory { device_type="memory"; reg=<' + bank + '>; };\n' + extra + '};'
        return subprocess.check_output(["dtc", "-q", "-I", "dts", "-O", "dtb"], input=text.encode())

    def test_no_bank(self):
        self.verify(self.dtb, 12)
        self.verify(self.tree('0 0 0 0'), 12)
        self.verify(self.tree('0 0x80000000 0'), 6)

    def test_bounds(self):
        self.verify(self.tree('0 0x90000000 0 0x40000000'), 18)
        self.verify(self.tree('0 0x80000000 0 0x1000000'), 24)
        self.verify(self.tree('0xffffffff 0xffff0000 0 0x1000000'), 6)
        self.verify(self.dtb[:4] + struct.pack('>I', 0x200001), 0)
        self.verify(bytes(4) + self.dtb[4:], 6)

    def test_two_addresses(self):
        self.verify(self.tree(), 36)
        self.verify(self.tree(), 42, el=8, base=0x94080000)

    def test_reservations(self):
        self.verify(self.tree(reserve='/memreserve/ 0x80080000 0x1000;\n'), 30)
        extra = 'reserved-memory { #address-cells=<2>; #size-cells=<2>; ranges; a { reg=<0 0x89000000 0 0x1000>; }; };'
        self.verify(self.tree(extra=extra), 48)
        self.verify(self.tree(extra=extra + 'gic { compatible="arm,gic-v3"; interrupt-controller; };'), 78, el=8)

    def test_board_tree(self):
        if not self.board:
            self.verify(self.dtb, 12)
            return
        def locate(blob, name):
            marker = name + bytes(1)
            return blob.index(marker) + len(marker)
        blob = bytearray(self.dtb)
        reg = blob.index(struct.pack(">III", 3, 16, 0)[:8], locate(blob, b"memory")) + 12
        self.assertEqual(blob[reg:reg + 16], bytes(16))
        blob[reg:reg + 16] = struct.pack(">QQ", 0x80000000, 0x40000000)
        self.verify(blob, 120)
        self.verify(blob, 114, el=8, base=0xa0080000)
        for before, after, expected in [
            (b"arm,gic-v3", b"arm,gic-v0", 84),
            (struct.pack(">Q", 0x17a00000), struct.pack(">Q", 0x17a10000), 90),
            (b"arm,armv8-timer", b"arm,armv9-timer", 96),
            (b"arm,psci-1.0", b"arm,psci-9.0", 96),
            (b"psci\0", b"none\0", 102),
            (struct.pack(">Q", 0x85600000), struct.pack(">Q", 0x85500000), 108),
        ]:
            # Change the first CPU's method without renaming the PSCI service node.
            start = locate(blob, b"cpu@0") if expected == 102 else 0
            pos = blob.index(before, start)
            changed = bytes(blob[:pos] + after + blob[pos + len(before):])
            self.assertNotEqual(changed, bytes(blob))
            self.verify(changed, expected)

    def test_virt(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "Image"
            path.write_bytes(self.code)
            reason, duration = qemu_reset(path, timeout=100)
            self.assertEqual(reason, 'guest-reset')
            print(f"QEMU virtual firmware tree: {duration:.3f}s")
            self.assertTrue(any(abs(duration - seconds) < 2 for seconds in (42, 54, 66, 78)))


if __name__ == "__main__":
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(HandoffTest))
    sys.exit(0 if result.wasSuccessful() else 1)
