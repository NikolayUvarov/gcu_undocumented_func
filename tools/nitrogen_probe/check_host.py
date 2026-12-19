"""Exercise the exact nitrogen SDCC2 MMIO sequence in Unicorn 2, without a handset."""
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MEM_WRITE
from unicorn.arm64_const import UC_ARM64_REG_W2, UC_ARM64_REG_PC

import build

CODE, GCC, SD = 0x80000000, 0x114000, 0xc084000
AHB, APPS = GCC + 8, GCC + 4
OFF = 0x80000000
CAP, PRESENT, POWER = SD + 0x40, SD + 0x24, SD + 0x29


class RegisterTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.image = build.host_image()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Image"
            path.write_bytes(cls.image)
            text = subprocess.check_output(["aarch64-linux-gnu-objdump", "-D", "-b", "binary",
                                            "-m", "aarch64", "--start-address=64", path], text=True)

        def offset(insn):
            match, = re.findall(r"^\s*([0-9a-f]+):\s+[0-9a-f]+\s+" + insn, text, re.M)
            return CODE + int(match, 16)

        cls.start = offset(r"mov\s+w2, #0x6\b")
        cls.end = offset(r"umull\s+x2, w1, w2")
        cls.reset = offset(r"mov\s+w0, #0x9\b")

    def probe(self, initial=(OFF, OFF), power=0, caps=0x07600000, present=0, stuck=0, drift=0, release_fault=False):
        vm = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        for base in (CODE, GCC, SD):
            vm.mem_map(base, 4096)
        vm.mem_write(CODE, self.image)
        regs = {AHB: initial[0], APPS: initial[1], POWER: power, CAP: caps, PRESENT: present}
        widths = {k: 1 if k == POWER else 4 for k in regs}
        writes, reads = [], []

        def access(cpu, op, addr, size, value, _):
            self.assertIn(addr, regs)
            self.assertEqual(size, widths[addr])
            if op == UC_MEM_WRITE:
                self.assertIn(addr, (AHB, APPS))
                index = (AHB, APPS).index(addr)
                self.assertEqual(value & ~1, initial[index] & ~1)
                writes.append((addr, value & 1))
                if value & 1:
                    regs[addr] = value if addr == stuck else value & ~OFF
                elif not release_fault or addr != APPS:
                    regs[addr] = value | OFF
                return
            if addr >= SD:
                self.assertEqual([regs[r] & (OFF | 1) for r in (AHB, APPS)], [1, 1])
            if addr == drift and addr in reads:
                regs[addr] ^= 1
            reads.append(addr)
            cpu.mem_write(addr, regs[addr].to_bytes(size, "little"))

        vm.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
        vm.hook_add(UC_HOOK_CODE, lambda cpu, *_: cpu.emu_stop(), begin=self.reset, end=self.reset)
        vm.emu_start(self.start, self.end, count=150000)
        pc = vm.reg_read(UC_ARM64_REG_PC)
        self.assertIn(pc, (self.end, self.reset))
        return vm.reg_read(UC_ARM64_REG_W2), writes, [k for k in reads if k >= SD]

    def test_untouched(self):
        for state in [(1, OFF), (OFF, 1), (0, 0), (1, 1), (OFF, OFF | 1)]:
            self.assertEqual(self.probe(initial=state), (6, [], []))
        self.assertEqual(self.probe(drift=AHB), (6, [], []))

    def test_gate_timeout(self):
        self.assertEqual(self.probe(stuck=AHB), (12, [(AHB, 1), (AHB, 0)], []))
        self.assertEqual(self.probe(stuck=APPS), (12, [(AHB, 1), (APPS, 1), (APPS, 0), (AHB, 0)], []))

    def test_read_and_release(self):
        for params, result in [({}, 24), (dict(power=15), 30), (dict(power=255), 18),
                               (dict(caps=0), 18), (dict(caps=0xffffffff), 18), (dict(drift=POWER), 18),
                               (dict(present=3), 18), (dict(drift=PRESENT), 18), (dict(drift=CAP), 18),
                               (dict(initial=(OFF | 0x100, OFF | 0x200)), 24), (dict(release_fault=True), 0)]:
            with self.subTest(params=params):
                self.assertEqual(self.probe(**params), (result, [(AHB, 1), (APPS, 1), (APPS, 0), (AHB, 0)],
                                                         [CAP, PRESENT, POWER] * 2))


if __name__ == "__main__":
    unittest.main()
