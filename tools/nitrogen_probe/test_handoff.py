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

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_MEM_WRITE, UC_HOOK_MEM_READ, UC_HOOK_CODE
from unicorn.arm64_const import UC_ARM64_REG_X0, UC_ARM64_REG_X1, UC_ARM64_REG_X4, UC_ARM64_REG_X5, UC_ARM64_REG_PC

import build
from test_timer import qemu_reset


class HandoffTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if len(sys.argv) not in (3, 4):
            raise ValueError("provide the verified image and SHA-256")
        mode = sys.argv[3] if len(sys.argv) == 4 else ""
        if mode not in ("", "--board-tree", "--scratch", "--boot-draft", "--single"):
            raise ValueError("unknown handoff mode")
        cls.single = mode == "--single"
        cls.draft = cls.single or mode == "--boot-draft"
        cls.scratch = cls.draft or mode == "--scratch"
        cls.ok = 32 if cls.single else 180 if cls.draft else 156 if cls.scratch else 120
        cls.board = bool(mode)
        image = Path(sys.argv[1]).read_bytes()
        if hashlib.sha256(image).hexdigest() != sys.argv[2]:
            raise ValueError("image mismatch")
        size = struct.unpack_from('<I', image, 8)[0]
        reader = zlib.decompressobj(31)
        cls.code = reader.decompress(image[4096:4096 + size])
        cls.dtb = reader.unused_data
        if not reader.eof or cls.code != build.handoff_image(cls.board, cls.scratch, cls.draft, single=cls.single) or image != build.wrap(cls.code, cls.board):
            raise ValueError("payload mismatch")
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "Image"
            path.write_bytes(cls.code)
            text = subprocess.check_output(["aarch64-linux-gnu-objdump", "-D", "-b", "binary", "-m",
                                            "aarch64", "--start-address=64", "--stop-address=512", path], text=True)
        def offset(insn):
            value, = re.findall(r'^\s*([0-9a-f]+):\s+[0-9a-f]+\s+' + insn, text, re.M)
            return int(value, 16)
        if cls.single:
            private = subprocess.check_output(["dtc", "-Wno-unit_address_vs_reg", "-I", "dts", "-O", "dtb",
                                               build.HERE / "nitrogen-single.dts"])
            cls.tree_offset = cls.code.index(private)
            if cls.tree_offset % 8 or private == cls.dtb:
                raise ValueError("invalid private tree")
        if cls.draft:
            instructions = bytes.fromhex("a00038d5 011038d5 c0035fd6")
            if cls.code.count(instructions) != 1:
                raise ValueError("expected MRS MPIDR_EL1, MRS SCTLR_EL1, RET")
            cls.controls = cls.code.index(instructions)
        cls.entry = offset(r'bl\s+')
        cls.exit = offset(r'mrs\s+x1, cntfrq_el0')
        cls.reset = offset(r'mov\s+w0, #0x9\b')

    def verify(self, blob, seconds, el=4, base=0x80080000, dt=0x82000000, fault="", mpidr=0x80000000, sctlr=0):
        cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        cpu.mem_map(base, len(self.code))
        limit = base + len(self.code)
        work = limit - (65536 if self.scratch else 0)
        if dt < base or dt >= limit:
            cpu.mem_map(dt, (len(blob) + 4095) & ~4095)
        cpu.mem_write(base, self.code)
        cpu.mem_write(dt, bytes(blob))
        if fault == "secondary":
            pos = self.code.index(b"disabled", self.tree_offset)
            cpu.mem_write(base + pos, b"okay" + bytes(4))
        cpu.reg_write(UC_ARM64_REG_X0, dt)

        stage = 180 if self.single and seconds == 32 else seconds
        written_values = []
        writes = []
        draft = []
        control_reads = []
        draft_read = []
        if self.draft:
            def sample(vm, address, size, data):
                control_reads.append(address)
                vm.reg_write(UC_ARM64_REG_X0, mpidr)
                vm.reg_write(UC_ARM64_REG_X1, sctlr)
            ret = base + self.controls + 8
            cpu.hook_add(UC_HOOK_CODE, sample, begin=ret, end=ret)

            def reading(vm, op, address, width, value, data):
                if draft and not draft_read:
                    draft_read.append(address)
                    if fault == "abi":
                        vm.mem_write(work + 720, bytes(4))
                    if fault == "pages":
                        vm.mem_write(work + 4096 + 16, bytes(8))
            cpu.hook_add(UC_HOOK_MEM_READ, reading, begin=work, end=work + 8191)
        if fault == "dirty":
            cpu.mem_write(work, b"!")
        def bounds(vm, op, address, width, value, data):
            if work <= address < limit:
                if len(writes) == 16384 and self.draft:
                    self.assertGreaterEqual(stage, 168)
                    self.assertLessEqual(address + width, work + 8192)
                    draft.append((address, width))
                    written_values.append(value)
                    if fault == "draft-clear" and address == work + 8192 - 8:
                        vm.mem_write(work, b"!")
                    return
                self.assertIn(stage, (144, 150, 156) if not self.draft else (144, 150, *range(162, 223, 6)))
                self.assertEqual(width, 8)
                i = len(writes) % 8192
                self.assertEqual(address, work + i * 8)
                if len(writes) < 8192:
                    self.assertEqual(value & ((1 << 64) - 1), 0xa55a0ff05aa5f00f ^ i)
                else:
                    self.assertEqual(value, 0)
                writes.append(value)
                if (fault == "readback" and len(writes) == 8192) or (fault == "clear" and len(writes) == 16384):
                    vm.mem_write(work, b"!")
                return
            self.assertTrue(work - 20480 <= address)
            self.assertLessEqual(address + width, work - 4096)
        cpu.hook_add(UC_HOOK_MEM_WRITE, bounds)
        stop = base + self.entry if seconds else base + self.reset
        cpu.emu_start(base, stop, count=200)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), stop)
        if seconds:
            cpu.reg_write(UC_ARM64_REG_X4, el)
            if fault == "pointer":
                cpu.reg_write(UC_ARM64_REG_X5, work - 4096)
            cpu.emu_start(stop, base + self.exit, count=2000000 if self.board else 200000)
            self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), base + self.exit)
            self.assertEqual(cpu.reg_read(UC_ARM64_REG_X0), seconds)
        self.assertEqual(len(writes), 16384 if stage >= 144 else 0)
        if self.draft:
            self.assertEqual(len(control_reads), int(stage >= 162))
            self.assertEqual(len(draft_read), int(stage >= 168))
            if stage >= 168:
                self.assertGreater(len(draft), 1024)
                if self.single:
                    self.assertIn(base + self.tree_offset, written_values)
                    self.assertNotIn(dt, written_values)
                self.assertEqual(draft[-1024:], [(work + i * 8, 8) for i in range(1024)])
        if writes and fault not in ("clear", "draft-clear"):
            self.assertEqual(cpu.mem_read(work, 65536), bytes(65536))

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
        self.verify(blob, self.ok)
        if self.draft:
            for bits, affinity in enumerate([0, 1, 2, 3, 0x100, 0x101, 0x102, 0x103]):
                control = 0x30d00808 | (bits & 1) | ((bits & 2) << 1) | ((bits & 4) << 10)
                if self.single:
                    self.verify(blob, 162 if affinity else self.ok, mpidr=0x81000000 | affinity, sctlr=control)
                    if bits:
                        self.verify(blob, 180 + 6 * bits, sctlr=control)
                else:
                    self.verify(blob, 180 + 6 * bits, mpidr=0x81000000 | affinity, sctlr=control)
            if self.single:
                self.verify(blob, 162, fault="secondary")
            self.verify(blob, 162, mpidr=0x80000004)
            self.verify(blob, 162, mpidr=0x180000000)
            self.verify(blob, 168, fault="abi")
            self.verify(blob, 168, fault="pages")
            self.verify(blob, 174, fault="draft-clear")
        if self.scratch:
            self.scratch_guards(blob, reg)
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

    def scratch_guards(self, blob, reg):
        end = 0x80080000 + len(self.code)
        self.verify(blob, self.ok, base=0xa0080000)
        self.verify(blob, 0, dt=end - 65536)
        self.verify(blob, 138, fault="dirty")
        self.verify(blob, 138, fault="pointer")
        self.verify(blob, 144, fault="readback")
        self.verify(blob, 150, fault="clear")
        short = bytearray(blob)
        struct.pack_into(">Q", short, reg + 8, end - 0x80000000 - 1)
        self.verify(short, 18)

        def reserve(records):
            # Insert immediately before the old terminator, preserving the exact board description.
            pos, = struct.unpack_from(">I", blob, 16)
            self.assertEqual(blob[pos:pos + 16], bytes(16))
            extra = b"".join(struct.pack(">QQ", a, n) for a, n in records)
            changed = blob[:pos] + extra + blob[pos:]
            for i in (4, 8, 12):
                struct.pack_into(">I", changed, i, struct.unpack_from(">I", blob, i)[0] + len(extra))
            return changed
        self.verify(reserve([(end, 4096)]), self.ok)
        self.verify(reserve([(end - 1, 4096)]), 30)
        self.verify(reserve([((1 << 64) - 1, 4096)]), 126)
        self.verify(reserve([(end, 4096)] * 64 + [(end - 1, 1)]), 126)

        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "test.dtb"
            path.write_bytes(blob)
            def put(*args):
                subprocess.run(["fdtput", "-t", "x", "-p", path, *args], check=True)
                return path.read_bytes()
            self.verify(put("/chosen", "linux,initrd-start", hex(end - 1)), 132)
            self.verify(put("/chosen", "linux,initrd-end", hex(end + 4096)), 132)
            self.verify(put("/chosen", "linux,initrd-start", hex(end)), self.ok)
            self.verify(put("/reserved-memory/extra", "reg", "0", hex(end), "0", "1000"), self.ok)
            self.verify(put("/reserved-memory/extra", "reg", "0", hex(end - 1), "0", "1000"), 30)
            self.verify(put("/reserved-memory/extra", "reg", "0", hex(end), "0"), 126)
            path.write_bytes(blob)
            self.verify(put("/reserved-memory/dynamic", "size", "0", "1000"), 126)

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
