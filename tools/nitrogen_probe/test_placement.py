"""Test a local kernel ELF and exact verified placement probe without executing the kernel."""
import hashlib
from pathlib import Path
import struct
import sys
import tempfile
import unittest
import zlib

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_CODE, UC_HOOK_MEM_WRITE
from unicorn.arm64_const import UC_ARM64_REG_X0, UC_ARM64_REG_X1, UC_ARM64_REG_X4, UC_ARM64_REG_PC

import build
import placement
from test_timer import qemu_reset


class Placement(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        _, elf, image, expected = sys.argv
        payload = Path(image).read_bytes()
        if hashlib.sha256(payload).hexdigest() != expected:
            raise ValueError("unexpected boot image")
        cls.elf = Path(elf).read_bytes()
        flat, (_, _, rela, size) = placement.flatten(cls.elf)
        reader = zlib.decompressobj(31)
        length, = struct.unpack_from("<I", payload, 8)
        code = reader.decompress(payload[4096:4096 + length])
        if not reader.eof or code != build.handoff_image(True, True, True, cls.elf) or payload != build.wrap(code, True):
            raise ValueError("unexpected placement payload")
        cls.code, cls.flat = code, flat
        cls.at = code.index(flat)
        cls.relocs = list(struct.iter_unpack("<QQq", flat[rela:rela + size]))
        cls.controls = code.index(bytes.fromhex("a00038d5 011038d5 c0035fd6"), 0, cls.at)
        cls.stop = code.index(bytes.fromhex("01e03bd5"), 64, 512)
        tree = bytearray(reader.unused_data)
        reg = tree.index(struct.pack(">II", 3, 16), tree.index(b"memory\0") + 7) + 12
        if tree[reg:reg + 16] != bytes(16):
            raise ValueError("unexpected memory bank")
        struct.pack_into(">QQ", tree, reg, 0x80000000, 0x40000000)
        cls.tree = bytes(tree)

    def test_bad_elf(self):
        with self.assertRaises(ValueError):
            placement.flatten(self.elf[:63])
        for at, fmt, value in ((18, "H", 62), (24, "Q", 8), (56, "H", 65535), (64, "I", 3),
                               (68, "I", 7), (104, "Q", placement.LIMIT + 1), (120 + 16, "Q", 0)):
            bad = bytearray(self.elf)
            struct.pack_into("<" + fmt, bad, at, value)
            with self.subTest(offset=at), self.assertRaises(ValueError):
                placement.flatten(bad)
        for index, data in enumerate(([0, 1027, 8], [self.relocs[0][0], 9, 8], [self.relocs[0][0], 1027, -1])):
            bad = bytearray(self.elf)
            at = bad.index(struct.pack("<QQq", *self.relocs[0]))
            struct.pack_into("<QQq", bad, at, *data)
            with self.subTest(relocation=index), self.assertRaises(ValueError):
                placement.flatten(bad)

    def check(self, base, expected, damage="", sctlr=0):
        vm = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        dt, limit, kernel = 0x86000000, base + len(self.code), base + self.at
        vm.mem_map(base, len(self.code))
        vm.mem_map(dt, (len(self.tree) + 4095) & ~4095)
        vm.mem_write(base, self.code)
        vm.mem_write(dt, self.tree)
        vm.reg_write(UC_ARM64_REG_X0, dt)
        if damage == "digest":
            vm.mem_write(kernel, bytes([self.flat[0] ^ 1]))

        def controls(cpu, address, width, context):
            cpu.reg_write(UC_ARM64_REG_X0, 0x80000000)
            cpu.reg_write(UC_ARM64_REG_X1, sctlr)

        # The soft-float target can lower an unaligned slice copy into eight byte stores in any order.
        expected_bytes = {dest + i: b for dest, _, addend in self.relocs
                          for i, b in enumerate(struct.pack("<Q", kernel + addend))}
        observed = {}
        cleared = 0
        def write(cpu, op, address, width, value, data):
            nonlocal cleared
            if kernel <= address and address + width <= kernel + len(self.flat):
                if expected in (12, 60, 72) and len(observed) < len(expected_bytes):
                    for i in range(width):
                        pos = address - kernel + i
                        self.assertNotIn(pos, observed)
                        observed[pos] = (value >> (8 * i)) & 255
                        self.assertEqual(observed[pos], expected_bytes[pos])
                    if damage == "readback" and len(observed) == len(expected_bytes):
                        cpu.mem_write(kernel + self.relocs[0][0], bytes(8))
                else:
                    self.assertEqual((address, width, value), (kernel + cleared, 1, 0))
                    cleared += 1
                    if cleared == len(self.flat) and damage == "erase":
                        cpu.mem_write(kernel, b"!")
                return
            if limit - 65536 - 20480 <= address and address + width <= limit:
                self.assertTrue(address + width <= limit - 65536 - 4096 or address >= limit - 65536)
                return
            self.fail(f"write outside placement area at {address:#x}")

        def no_jump(*args):
            self.fail("attempt to execute the kernel")
        vm.hook_add(UC_HOOK_CODE, no_jump, begin=kernel, end=kernel + len(self.flat) - 1)
        sample = base + self.controls + 8
        vm.hook_add(UC_HOOK_CODE, controls, begin=sample, end=sample)
        vm.hook_add(UC_HOOK_MEM_WRITE, write, begin=base, end=limit-1)
        vm.mem_protect(dt, (len(self.tree) + 4095) & ~4095, 1)
        call = base + self.stop - 4
        vm.emu_start(base, call, count=100)
        self.assertEqual(vm.reg_read(UC_ARM64_REG_PC), call)
        vm.reg_write(UC_ARM64_REG_X4, 4)
        vm.emu_start(call, base + self.stop, count=100000000)
        self.assertEqual(vm.reg_read(UC_ARM64_REG_PC), base + self.stop)
        self.assertEqual(vm.reg_read(UC_ARM64_REG_X0), expected)
        if expected in (12, 60, 72):
            self.assertEqual(observed, expected_bytes)
        else:
            self.assertFalse(observed)
        self.assertEqual(cleared, 0 if expected == 24 else len(self.flat))
        if expected != 72:
            self.assertEqual(vm.mem_read(kernel, len(self.flat)), self.flat if expected == 24 else bytes(len(self.flat)))

    def test_two_bases(self):
        for base in (0x80080000, 0xa0080000):
            self.check(base, 12)

    def test_refuse_active_translation_or_cache(self):
        for bit in (0, 2, 12):
            self.check(0x80080000, 24, sctlr=1 << bit)

    def test_digest(self):
        self.check(0x80080000, 36, "digest")

    def test_readback(self):
        self.check(0x80080000, 60, "readback")

    def test_erase(self):
        self.check(0x80080000, 72, "erase")

    def test_virt(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "Image"
            path.write_bytes(self.code)
            reason, duration = qemu_reset(path, timeout=52)
            print(f"QEMU virtual firmware tree: {duration:.3f}s")
            self.assertEqual(reason, "guest-reset")
            self.assertLess(abs(duration - 24), 2)


if __name__ == "__main__":
    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Placement))
    sys.exit(0 if result.wasSuccessful() else 1)
