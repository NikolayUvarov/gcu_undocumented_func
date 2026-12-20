"""Exercise the exact nitrogen SDCC2 MMIO sequence in Unicorn 2, without a handset."""
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MEM_WRITE
from unicorn.arm64_const import UC_ARM64_REG_X17, UC_ARM64_REG_X19, UC_ARM64_REG_W1, UC_ARM64_REG_W2, UC_ARM64_REG_PC

import build

CODE, GCC, SD = 0x80000000, 0x114000, 0xc084000
AHB, APPS = GCC + 8, GCC + 4
OFF = 0x80000000
CAP, PRESENT, POWER = SD + 0x40, SD + 0x24, SD + 0x29


class RegisterModel(unittest.TestCase):
    @classmethod
    def locate(cls):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Image"
            path.write_bytes(cls.image)
            text = subprocess.check_output(["aarch64-linux-gnu-objdump", "-D", "-b", "binary",
                                            "-m", "aarch64", "--start-address=64", path], text=True)

        def offset(insn):
            match, = re.findall(r"^\s*([0-9a-f]+):\s+[0-9a-f]+\s+" + insn, text, re.M)
            return CODE + int(match, 16)

        cls.end = offset(r"umull\s+x2, w1, w2")
        cls.reset = offset(r"mov\s+w0, #0x9\b")

        return offset


class SourceTest(RegisterModel):
    build_image = staticmethod(build.source_image)

    @classmethod
    def setUpClass(cls):
        cls.image = cls.build_image()
        cls.start = cls.locate()(r"mov\s+x5, #0x4000\b")

    def check(self, regs, delay, drift=None):
        cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        cpu.mem_map(CODE, 4096)
        cpu.mem_write(CODE, self.image)
        cpu.mem_map(GCC, 4096)
        seen = []

        def observe(vm, op, addr, width, value, _):
            self.assertNotEqual(op, UC_MEM_WRITE)
            self.assertEqual(width, 4)
            key = addr - GCC
            val = regs[key] ^ int(key == drift and key in seen)
            seen.append(key)
            vm.mem_write(addr, val.to_bytes(4, 'little'))

        cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, observe)
        cpu.emu_start(self.start, self.end, count=170)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), self.end)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_W2), delay)
        if delay != 6:
            self.assertEqual(seen, list(regs) + list(reversed(regs)))

    def test_source_profiles(self):
        for cfg, m, n, d, delay in [(0, 0, 0, 0, 24), (1, 1, 1, 1, 24),
                                   (0x2017, 1, 252, 251, 48), (0x201f, 3, 233, 230, 42),
                                   (0x2017, 1, 252, 0, 36), (0x2117, 1, 252, 251, 30),
                                   (0x102017, 1, 252, 251, 30)]:
            self.check({4: OFF, 8: OFF, 16: OFF, 20: cfg, 24: m, 28: n, 32: d}, delay)

    def test_source_refusals(self):
        regs = {4: OFF, 8: OFF, 16: OFF, 20: 0x2017, 24: 1, 28: 252, 32: 251}
        for key in regs:
            self.check(regs, 6, key)
            self.check(regs | {key: 0xffffffff}, 6)
        for key in (4, 8):
            self.check(regs | {key: 1}, 12)
        for cmd in (0, OFF | 1, OFF | 16):
            self.check(regs | {16: cmd}, 18)


class GatedTest(RegisterModel):
    build_image = staticmethod(build.gated_image)

    @classmethod
    def setUpClass(cls):
        cls.image = cls.build_image()
        cls.start = cls.locate()(r"mov\s+x5, #0x4000\b")

    def run_case(self, delay, changes=None, busy=0, mismatch=0):
        regs = {4: OFF, 8: OFF, 16: OFF, 20: 0x800001, 24: 0x1255, 28: 0xcc, 32: 0x77}
        regs.update(changes or {})
        start = regs.copy()
        vm = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        vm.mem_map(CODE, 4096)
        vm.mem_write(CODE, self.image)
        vm.mem_map(GCC, 4096)
        writes = []
        loads = []

        def observe(cpu, op, addr, width, value, _):
            off = addr - GCC
            self.assertEqual(width, 4)
            self.assertIn(off, regs)
            if op == UC_MEM_WRITE:
                self.assertIn(off, (16, 20, 24, 28, 32))
                writes.append((off, value))
                regs[off] = value if off != 16 else OFF
                return
            phase = len(writes) // 5
            word = regs[off]
            if phase and busy == phase and off == 16:
                word |= 1
            if phase and mismatch == phase and off == 24:
                word ^= 1
            loads.append(off)
            cpu.mem_write(addr, word.to_bytes(4, 'little'))

        vm.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, observe)
        vm.emu_start(self.start, self.end, count=30000)
        self.assertEqual(vm.reg_read(UC_ARM64_REG_PC), self.end)
        self.assertEqual(vm.reg_read(UC_ARM64_REG_W2), delay)
        requested = [(24, 0x1201), (28, 252), (32, 251), (20, 0x802017), (16, 1)]
        restore = [(i, start[i]) for i in (24, 28, 32, 20)] + [(16, 1)]
        expected = [] if delay <= 24 else requested if busy == 1 else requested + restore
        self.assertEqual(writes, expected)
        if delay in (36, 48):
            self.assertEqual(regs, start)
        if busy:
            self.assertEqual(loads.count(16), 2 + busy - 1 + 4096)

    def test_source_program_and_restore(self):
        self.run_case(48)
        self.run_case(48, {20: 0x800000})
        self.run_case(36, mismatch=1)
        self.run_case(42, mismatch=2)

    def test_source_gates_busy_or_unsuitable(self):
        self.run_case(12, {4: 1})
        self.run_case(12, {8: 1})
        self.run_case(18, {16: OFF | 1})
        self.run_case(24, {20: 0x2017})
        self.run_case(30, busy=1)
        self.run_case(42, busy=2)


class RunningModel(RegisterModel):
    build_image = staticmethod(build.running_image)

    @classmethod
    def setUpClass(cls):
        cls.image = cls.build_image()
        cls.start = cls.locate()(r"mov\s+x5, #0x4000\b")

    def sample(self, delay, overrides=None, changed=None, stuck=None, settle=None, observer=None, pads=None, pull=None, clock=None, ident=None):
        regs = {4: OFF | 0x20, 8: OFF | 0x100, 16: OFF, 20: 1, 24: 3, 28: 4, 32: 5}
        before = regs.copy()
        host = {PRESENT: (4, 0x10000), SD + 0x2c: (2, 0), POWER: (1, 0), SD + 0x240: (4, 0)}
        cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        for page in (CODE, GCC, SD):
            cpu.mem_map(page, len(self.image) if page == CODE else 4096)
        cpu.mem_write(CODE, self.image)
        seen, writes = [], []
        waiting = []
        if observer is not None:
            observer(cpu)
        clock_reads = []
        pad = 0x0399b000
        pad_reads, pad_writes, clock_writes = [], [], []
        if pads is not None:
            cpu.mem_map(pad, 4096)

        extra_access = False

        def observe(vm, op, address, width, value, _):
            nonlocal extra_access
            if pads is not None and address == pad:
                self.assertEqual(width, 4)
                if op == UC_MEM_WRITE:
                    self.assertIsNotNone(pull)
                    self.assertEqual(len(writes), 7)
                    self.assertGreaterEqual(len(seen), 3 * len(host))
                    pad_writes.append(value)
                    return
                if len(pad_reads) < 2:
                    self.assertEqual(seen, list(host) * 2)
                word = pads[len(pad_reads)]
                pad_reads.append(word)
                vm.mem_write(address, word.to_bytes(4, "little"))
                return
            if ident is not None and SD <= address < SD + 4096 and (address not in host or
                    (address in (PRESENT, POWER, SD + 0x240) and extra_access)):
                extra_access = True
                self.assertEqual((len(writes), len(pad_writes)), (7, 1))
                data = ident(address - SD, width, value if op == UC_MEM_WRITE else None, clock_writes[-1])
                if op != UC_MEM_WRITE:
                    vm.mem_write(address, data.to_bytes(width, 'little'))
                return
            if address not in host and not GCC <= address < GCC + 4096 and observer is not None:
                self.assertFalse(writes or seen)
                return
            if address in host:
                self.assertTrue(all(regs[i] & (OFF | 1) == 1 for i in (4, 8)))
                if clock is not None and address == SD + 0x2c and (op == UC_MEM_WRITE or clock_writes):
                    self.assertEqual((width, len(pad_writes), len(writes)), (2, 1, 7))
                    if op == UC_MEM_WRITE:
                        self.assertGreaterEqual(len(seen), len(host) * 5)
                        if ident is not None and len(clock_writes) == 2 and value == 5:
                            self.assertEqual(clock_writes, [0, 1])
                        else:
                            self.assertFalse(value & 0x3e)
                        clock_reads.append(0)
                        clock_writes.append(value)
                        return
                    word = clock_writes[-1]
                    if word & 1:
                        word |= 2
                    clock_reads[-1] += 1
                    if callable(clock[1]):
                        word = clock[1](len(clock_writes), clock_reads[-1], word)
                    elif len(clock_writes) == clock[1]:
                        word ^= 2
                    vm.mem_write(address, word.to_bytes(2, "little"))
                    if seen[-1] == PRESENT:
                        seen.append(address)
                    return
                self.assertNotEqual(op, UC_MEM_WRITE)
                self.assertEqual([regs[i] for i in (20, 24, 28, 32)], [0x2017, 1, 252, 251])
                size, initial = host[address]
                self.assertEqual(width, size)
                word = (overrides or {}).get(address, initial)
                if pull is not None and pad_writes and address == PRESENT:
                    word = pull[seen.count(PRESENT) - 3]
                if address == changed and address in seen:
                    word ^= 1
                vm.mem_write(address, word.to_bytes(width, "little"))
                seen.append(address)
                return
            off = address - GCC
            self.assertIn(off, regs)
            self.assertEqual(width, 4)
            if op != UC_MEM_WRITE:
                word = regs[off]
                if settle and len(writes) == 9 and off == settle[0] and len(waiting) < settle[1]:
                    word ^= settle[2]
                    waiting.append(off)
                vm.mem_write(address, word.to_bytes(4, "little"))
                return
            writes.append((off, value))
            if off in (4, 8):
                self.assertEqual(value & ~1, before[off])
                if (off, value & 1) != stuck:
                    regs[off] = value & ~OFF if value & 1 else value
            else:
                self.assertEqual([regs[4], regs[8]], [before[4], before[8]])
                regs[off] = OFF if off == 16 else value

        cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, observe)
        cpu.emu_start(self.start, self.end if delay else self.reset, count=80000)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), self.end if delay else self.reset)
        if delay:
            self.assertEqual(cpu.reg_read(UC_ARM64_REG_W2), delay)
            if ident is not None or delay not in (84, 90, 96):
                self.assertEqual(regs, before)
        if settle:
            self.assertTrue(waiting)
        if clock is not None:
            self.assertEqual(clock_writes, clock[0])
        if pads is not None:
            self.assertEqual(pad_reads, pads)
        rounds = 3 if pads and len(pads) >= 2 and pads[0] == pads[1] else 2
        if pull is not None:
            self.assertEqual(pad_writes, [pads[0] | 0x1e00, (pads[-2] & ~0x1e00) | (pads[0] & 0x1e00)])
            rounds += len(pull)
        else:
            self.assertEqual(pad_writes, [])
        self.assertEqual(seen, [] if ident is None and delay == 48 else list(host) * rounds)
        phases = [(24, 1), (28, 252), (32, 251), (20, 0x2017), (16, 1), (8, before[8] | 1)]
        if stuck != (8, 1):
            phases += [(4, before[4] | 1), (4, before[4])]
        if stuck != (4, 0):
            phases += [(8, before[8])]
        if delay and (ident is not None or delay not in (84, 90, 96)):
            phases += [(24, 3), (28, 4), (32, 5), (20, 1), (16, 1)]
        self.assertEqual(writes, phases)

class RunningTest(RunningModel):
    def test_running_host(self):
        self.sample(60)
        self.sample(60, {SD + 0x2c: 0x100, POWER: 14, SD + 0x240: 0x20})
        for bit in (1, 2, 4, 8):
            self.sample(108, {SD + 0x240: bit, SD + 0x2c: 7})
        self.sample(102, {POWER: 15, SD + 0x240: 8, SD + 0x2c: 3})

    def test_distinct_host_clock_codes(self):
        delays = [60, 66, 72, 78, 114, 120, 126, 132, 138, 144, 150, 156, 162, 168, 174, 180]
        for mask, seconds in enumerate(delays):
            self.sample(seconds, {SD + 0x2c: mask | 0x100})

    def test_refuse_unstable_or_occupied_host(self):
        for reg, value in [(PRESENT, 1), (PRESENT, 2), (SD + 0x2c, 65535), (POWER, 255), (SD + 0x240, 0xffffffff)]:
            self.sample(54, {reg: value})
            self.sample(54, changed=reg)

    def test_only_restore_an_idle_root(self):
        for off, delay, delta in [(4, 84, 0x40), (8, 90, 0x40), (16, 96, OFF)]:
            self.sample(60, settle=(off, 40, delta))
            self.sample(delay, settle=(off, 5000, delta))
        self.sample(0, settle=(16, 1, 1))

    def test_gate_timeout_and_reset(self):
        for off in (4, 8):
            self.sample(48, stuck=(off, 1))
            self.sample(0, stuck=(off, 0))


class SpmiModel(RegisterModel):
    @classmethod
    def setUpClass(cls):
        cls.image = cls.build_image()
        offset = cls.locate()
        cls.start = offset(r"mov\s+x5, #0xf000\b")

    def probe(self, version, words=(), count=None, drift=None, owners=None):
        cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        core = 0x0800f000
        cpu.mem_map(CODE, 4096)
        cpu.mem_write(CODE, self.image)
        cpu.mem_map(core, 4096)
        regs = {0: version}
        if owners is not None:
            cpu.mem_map(0x0800a000, 4096)
            size, first = (512 if 0x30000000 <= version < 0x50000000 else 0), 0x800
        elif 0x20010000 <= version < 0x50000000:
            size, first = 512, 0x800
        elif 0x50000000 <= version < 0x70000000:
            regs[4] = count if count is not None else len(words)
            size, first = regs[4] & 2047, 0x900
            if size > 448:
                size = 0
        else:
            size, first = 0, 0
        for i in range(size):
            regs[first + i * 4] = words[i] if i < len(words) else 0
        for apid, word in owners or ():
            regs[0x0800a700 + apid * 4 - core] = word
        reads = []

        def sample(vm, op, addr, width, value, _):
            self.assertNotEqual(op, UC_MEM_WRITE)
            self.assertEqual(width, 4)
            key = addr - core
            self.assertIn(key, regs)
            word = regs[key] ^ int(key == drift and key in reads)
            reads.append(key)
            vm.mem_write(addr, word.to_bytes(4, 'little'))

        cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, sample)
        cpu.emu_start(self.start, self.end, count=40000)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), self.end)
        expected = []
        for k, v in regs.items():
            expected.extend([k, k])
            if k == drift or v == 0xffffffff:
                break
        self.assertEqual(reads, expected)
        return cpu.reg_read(UC_ARM64_REG_W2)


class MapTest(SpmiModel):
    build_image = staticmethod(build.map_image)

    def test_page_limits_and_versions(self):
        for version, slots, delay in [(0x20010000, 512, 30), (0x30000000, 512, 36), (0x50000000, 448, 42)]:
            with self.subTest(version=version):
                words = [0x8034100] + [0] * (slots - 2) + [0x34401]
                self.assertEqual(self.probe(version, words), delay)
                self.assertEqual(self.probe(version, words, drift=0xffc), 12)
        for version in [0, 0x2000ffff, 0x70000000]:
            self.assertEqual(self.probe(version), 6)
        for count in [0, 449, 512, 2047]:
            self.assertEqual(self.probe(0x50000000, count=count), 12)

    def test_stability_and_presence(self):
        for bad in [0, 4, 0x900]:
            self.assertEqual(self.probe(0x50000000, [0], drift=bad), 12)
        self.assertEqual(self.probe(0xffffffff), 12)
        self.assertEqual(self.probe(0x50000000, [0x34100, 0x34400, 0xffffffff]), 12)
        self.assertEqual(self.probe(0x50000000, [0x24100, 0x24400]), 18)
        self.assertEqual(self.probe(0x50000000, [0x34400, 0x34400]), 24)
        self.assertEqual(self.probe(0x50000000, [0x34100, 0x34400], count=0x80000002), 42)


class OwnerTest(SpmiModel):
    build_image = staticmethod(build.owner_image)

    def test_two_owners_in_either_order(self):
        for first, second in [(0, 510), (311, 18)]:
            words = [0] * 512
            words[first], words[second] = 0x8034100, 0x34401
            for l2, l5, delay in [(1, 7, 24), (8, 1, 30), (7, 0, 36), (0, 0x100, 42)]:
                owners = [(first, l2), (second, l5)]
                self.assertEqual(self.probe(0x30000000, words, owners=owners), delay)
            for apid in [first, second]:
                drift = 0x0800a700 + apid * 4 - 0x0800f000
                self.assertEqual(self.probe(0x4fffffff, words, drift=drift, owners=owners), 12)
            self.assertEqual(self.probe(0x30000000, words, owners=[(first, 0xffffffff)]), 12)

    def test_owners_not_read_for_wrong_version_ambiguous_or_reserved_ids(self):
        for version in [0, 0x2fffffff, 0x50000000, 0x70000000]:
            self.assertEqual(self.probe(version, owners=[]), 6)
        a, b = 0x34100, 0x34400
        for words in [[], [a], [b], [a, b, b], [a, b, a], [a] + [0] * 510 + [b], [b] + [0] * 510 + [a]]:
            self.assertEqual(self.probe(0x30000000, words, owners=[]), 18)
        self.assertEqual(self.probe(0x30000000, [a, b], drift=0xffc, owners=[]), 12)


class ReaderModel(SpmiModel):
    offsets = [(0, 4), (1, 4), (0, 70), (0, 70), (1, 70), (1, 70)]

    def exercise(self, responses, delay, apids=(0, 510), words=None, version=0x30000000, host=None):
        core = 0x0800f000
        if host is None:
            cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
            cpu.mem_map(CODE, len(self.image))
            cpu.mem_write(CODE, self.image)
        else:
            cpu = host
        cpu.mem_map(core, 4096)
        cpu.mem_write(core, version.to_bytes(4, 'little'))
        if words is None:
            words = {apids[0]: 0x34100, apids[1]: 0x34400}
        for i, word in words.items():
            cpu.mem_write(core + 0x800 + 4 * i, word.to_bytes(4, 'little'))
        l2, l5 = (0x09400000 + i * 0x8000 for i in apids)
        for addr in (l2, l5):
            cpu.mem_map(addr, 4096)
        expected = []
        self.assertLessEqual(len(responses), len(self.offsets))
        for (index, offset), reply in zip(self.offsets, responses):
            addr = (l2, l5)[index]
            expected.append((True, addr, 0x08000000 | (offset << 4) | int(offset == 0x40)))
            if isinstance(reply, tuple):
                status, count = reply
                expected.extend([(False, addr + 8, status)] * count)
            else:
                expected.extend([(False, addr + 8, 0), (False, addr + 8, 1), (False, addr + 24, reply)])
        events = iter(expected)

        def observe(vm, op, addr, width, value, _):
            if host is not None and (addr == 0x0399b000 or GCC <= addr < GCC + 4096 or SD <= addr < SD + 4096):
                self.assertIsNone(next(events, None))
                return
            self.assertEqual(width, 4)
            if core <= addr < core + 4096:
                self.assertNotEqual(op, UC_MEM_WRITE)
                return
            write, target, data = next(events)
            self.assertEqual((op == UC_MEM_WRITE, addr), (write, target))
            if write:
                self.assertEqual(value, data)
            else:
                vm.mem_write(addr, data.to_bytes(4, 'little'))

        cpu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, observe)
        if host is not None:
            return
        cpu.emu_start(self.start, self.end, count=75000)
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_PC), self.end)
        self.assertIsNone(next(events, None))
        self.assertEqual(cpu.reg_read(UC_ARM64_REG_W2), delay)


class SetpointTest(ReaderModel):
    build_image = staticmethod(build.setpoint_image)
    offsets = [(0, 4), (0, 5), (1, 4), (1, 5)] + [
        (channel, offset) for channel in (0, 1) for offset in (70, 70, 64, 64)
    ]

    def test_voltage_pair(self):
        for io, card, delay in [(2952, 2952, 48), (1800, 2952, 42), (2800, 2952, 54), (2952, 2800, 36)]:
            self.exercise([4, 0x47, 4, 0x49, 128, 128, io, io, 128, 128, card, card], delay, (510, 0))

    def test_incompatible_disabled_or_inconsistent(self):
        types = [4, 0x46, 4, 0x49]
        self.exercise([4, 0x4d], 24)
        self.exercise([4, 0x47, 4, 0x71], 24)
        self.exercise(types + [0, 0], 30)
        for a, b in [(1800, 2952), (0, 0), (2950, 2950), (3552, 3552)]:
            self.exercise(types + [128, 128, a, b], 30)
        self.exercise(types + [128, 128, 1800, 1800, 128, 128, (5, 1)], 30)
        self.exercise([], 18, words={0: 0x34100, 511: 0x34400})


class LinesTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.lines_image)
    offsets = SetpointTest.offsets

    @classmethod
    def setUpClass(cls):
        cls.image = cls.build_image()
        cls.start = cls.locate()(r"mov\s+x5, #0xf000\b")

    def test_supply_guard_before_gcc(self):
        for io, card in [(2952, 2960), (2960, 2952), (1800, 2960)]:
            self.exercise([4, 0x47, 4, 0x49, 128, 128, io, io, 128, 128, card, card], 36)
        self.exercise([4, 0x47, 4, 0x49, 128, 0], 30)
        self.exercise([(5, 1)], 24)
        self.exercise([], 18, words={})

    def test_paired_line_samples(self):
        def connect(cpu):
            self.exercise([4, 0x47, 4, 0x49, 128, 128, 2960, 2960, 128, 128, 2960, 2960], None, host=cpu)
        initial = {SD + 0x2c: 3, PRESENT: 0x01f00000}
        for expected, changes in [(66, {SD + 0x2c: 7}), (60, {POWER: 1}), (60, {SD + 0x240: 2}),
                                  (72, {SD + 0x2c: 0x13}), (78, {SD + 0x2c: 0x23})]:
            self.sample(expected, initial | changes, observer=connect)
        for clk, base in [(3, 102), (0x103, 126), (0x203, 150), (0x43, 150), (0xffc3, 150)]:
            for offset, lines in enumerate([0xf, 0x1e, 0x11, 0x1f]):
                self.sample(base + offset * 6, {SD + 0x2c: clk, PRESENT: lines << 20}, observer=connect)
        self.sample(54, initial, changed=PRESENT, observer=connect)


class BiasTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.bias_image)
    offsets = SetpointTest.offsets

    def test_pad_and_clock_combinations(self):
        def connect(cpu):
            self.exercise([4, 0x47, 4, 0x49, 128, 128, 2960, 2960, 128, 128, 2960, 2960], None, host=cpu)
        base = {SD + 0x2c: 0x203, PRESENT: 0x00f00000}
        for pads, seconds in [(0, 108), (0x1800, 120), (0x600, 132), (0x1fe4, 144), (0x1e00, 144)]:
            for high in (0, 1):
                self.sample(seconds + 6 * high, base | {PRESENT: base[PRESENT] | high << 24},
                            observer=connect, pads=[pads, pads])
        self.sample(102, base, observer=connect, pads=[0xffffffff])
        self.sample(102, base, observer=connect, pads=[0, 1])
        self.sample(66, base | {SD + 0x2c: 7}, observer=connect, pads=[])
        self.sample(60, base | {POWER: 1}, observer=connect, pads=[])

    def test_no_tlmm_on_supply_failure(self):
        self.exercise([4, 0x47, 4, 0x49, 128, 128, 2960, 2960, 128, 128, 2952, 2952], 36)


class PullTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.pull_image)
    offsets = SetpointTest.offsets

    def connect(self, cpu):
        self.exercise([4, 0x47, 4, 0x49, 128, 128, 2960, 2960, 128, 128, 2960, 2960], None, host=cpu)

    def test_pull_and_restore(self):
        base = {SD + 0x2c: 0x203, PRESENT: 0}
        old = 0x2304
        want = old | 0x1e00
        for code, values in [(126, [0, 0]), (132, [0x1100000] * 2), (138, [0x1f00000] * 2),
                             (120, [1]), (120, [0, 0x1f00000])]:
            self.sample(code, base, observer=self.connect, pads=[old, old, want, want, want, old], pull=values)
        self.sample(114, base, observer=self.connect, pads=[old, old, old, old, old], pull=[])
        self.sample(114, base, observer=self.connect, pads=[old, old, want, old, old, old], pull=[])
        self.sample(144, base, observer=self.connect, pads=[old, old, want, want, want, want], pull=[0, 0])
        self.sample(144, base, observer=self.connect, pads=[old, old, want, want, want ^ 4, old ^ 4], pull=[0, 0])

    def test_refuse_unexpected_state(self):
        base = {SD + 0x2c: 0x203, PRESENT: 0}
        for old in (0, 0x1fe4, 0x1801, 0x601):
            self.sample(108, base, observer=self.connect, pads=[old, old])
        self.sample(108, base | {PRESENT: 0x1000000}, observer=self.connect, pads=[1, 1])
        self.sample(102, base, observer=self.connect, pads=[1, 2])
        self.sample(60, base | {POWER: 1}, observer=self.connect, pads=[])
        self.sample(66, base | {SD + 0x2c: 7}, observer=self.connect, pads=[])
        self.exercise([4, 0x47, 4, 0x49, 128, 128, 1800, 1800, 128, 128, 2960, 2960], 36)


class InternalTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.internal_image)
    offsets = SetpointTest.offsets

    def connect(self, cpu):
        self.exercise([4, 0x47, 4, 0x49, 128, 128, 2960, 2960, 128, 128, 2960, 2960], None, host=cpu)

    def test_internal_clock_restore(self):
        good = 0x1f00000
        for clk in (3, 0x103, 0xffc3):
            base = {SD + 0x2c: clk, PRESENT: 0}
            normal = [0, 1, 0, clk & ~2]
            for code, stuck, sequence, last in [(162, 0, normal, [good]), (156, 0, normal, [0]),
                    (138, 1, [0, 0, clk & ~2], []), (150, 2, normal, []),
                    (168, 3, normal[:-1], [good]), (168, 4, normal, [good])]:
                self.sample(code, base, observer=self.connect, pads=[1, 1, 0x1e01, 0x1e01, 0x1e01, 1],
                            pull=[good, good] + last, clock=(sequence, stuck))

    def test_internal_clock_guard(self):
        base = {SD + 0x2c: 0x103, PRESENT: 0}
        self.sample(132, base, observer=self.connect, pads=[1, 1, 0x1e01, 0x1e01, 0x1e01, 1],
                    pull=[0x1000000] * 2, clock=([], 0))
        self.sample(66, base | {SD + 0x2c: 7}, observer=self.connect, pads=[], clock=([], 0))
        self.sample(60, base | {POWER: 1}, observer=self.connect, pads=[], clock=([], 0))


class SettleTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.settle_image)
    offsets = SetpointTest.offsets

    def run_clock(self, code, sequence, model, ready=True, rate=1):
        good = 0x1f00000

        def connect(cpu):
            InternalTest.connect(self, cpu)
            cpu.reg_write(UC_ARM64_REG_W1, rate)

        self.sample(code, {SD + 0x2c: 0x203, PRESENT: 0}, observer=connect,
                    pads=[1, 1, 0x1e01, 0x1e01, 0x1e01, 1],
                    pull=[good, good] + ([good] if ready else []), clock=(sequence, model))

    def test_slow_stable(self):
        seen = []

        def deferred(stage, count, word):
            if stage in (2, 4) and count <= 12:
                seen.append(stage)
                return word ^ 2
            return word

        self.run_clock(162, [0, 1, 0, 0x201], deferred, rate=19200000)
        self.assertEqual(seen, [2] * 12 + [4] * 12)

    def test_stop_classification(self):
        for word, code, restore in [(1, 168, []), (7, 168, []), (0x202, 174, [0x201]), (2, 180, [0x201])]:
            self.run_clock(code, [0, 1, 0] + restore, lambda n, i, val: word if n == 3 else val)

    def test_restore_classification(self):
        for value, code in [(3, 186), (0x201, 192)]:
            self.run_clock(code, [0, 1, 0, 0x201], lambda n, i, val: value if n == 4 else val)

    def test_initial_stop_and_start(self):
        self.run_clock(138, [0, 0, 0x201], 1, False)
        self.run_clock(150, [0, 1, 0, 0x201], 2, False)
        self.run_clock(180, [0, 0, 0x201], lambda n, i, val: 2 if n < 3 else val, False)


class CycleTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.cycle_image)
    offsets = SetpointTest.offsets
    run_clock = SettleTest.run_clock

    def test_stable_during_either_stop(self):
        for flags, code in [(0, 162), (1, 198), (2, 204), (3, 210)]:
            def model(stage, count, word):
                asserted = (stage == 1 and flags & 1) or (stage == 3 and flags & 2)
                return 2 if asserted else word

            self.run_clock(code, [0, 1, 0, 0x201], model)

    def test_disabled_status_must_repeat(self):
        self.run_clock(138, [0, 0, 0x201], lambda n, i, v: (2 if i == 1 else 3) if n == 1 else v, False)
        self.run_clock(168, [0, 1, 0], lambda n, i, v: 3 if n == 3 else v)
        self.run_clock(174, [0, 1, 0, 0x201], lambda n, i, v: 0x202 if n == 3 else v)

    def test_stable_at_stop_cannot_mask_a_bad_start_or_restore(self):
        self.run_clock(150, [0, 1, 0, 0x201], lambda n, i, v: 2 if n in (1, 3) else v & ~2 if n == 2 else v, False)
        self.run_clock(192, [0, 1, 0, 0x201], lambda n, i, v: 2 if n in (1, 3) else v & ~2 if n == 4 else v)


def scripted_counter(self, cpu, counter_hz):
    InternalTest.connect(self, cpu)
    cpu.reg_write(UC_ARM64_REG_W1, counter_hz)
    # Model CNTVCT at one millisecond per read, independent of emulator and host speed.
    ticks = 0

    def tick(vm, address, size, reg):
        nonlocal ticks
        ticks += counter_hz // 1000
        vm.reg_write(reg, ticks)
        vm.reg_write(UC_ARM64_REG_PC, address + size)

    for off in range(64, self.end - CODE, 4):
        word = int.from_bytes(self.image[off:off + 4], 'little')
        if word in (0xd53be051, 0xd53be053):
            reg = UC_ARM64_REG_X17 if word == 0xd53be051 else UC_ARM64_REG_X19
            cpu.hook_add(UC_HOOK_CODE, tick, reg, begin=CODE + off, end=CODE + off)


class BusModel(ReaderModel, RunningModel):
    offsets = SetpointTest.offsets

    def bus(self, code, on=2, off=1, acks=(5, 10), initial=None, lost=0, request=True, fault=None,
            commands=None, completion=(1, 1), output=True, inhibit=False, sector=None):
        high = 0x1f00000
        regs = {0x20c: 0, 0x3e: 0, 0x2f: 0, 0x24: high, 0x29: 0, 0x240: 0, 0x244: 6}
        regs.update(initial or {})
        before = regs.copy()
        requests, replies, pulses, issued = [], [], [], []
        sequence = [0, 1, 0, 0x201]
        if commands is not None:
            if output:
                sequence[2:2] = [5, 1]
            regs.update({0x30: 0x40, 0x34: 0x20, 0x38: 0x10, 8: 0x88, 0x10: 0x1aa})
            regs.update(initial or {})
            before = regs.copy()

        mask = 0xf0001
        if sector is not None:
            mask = 0x7f0023
            regs.update({4: 128, 6: 7, 12: 0, 0x28: 0, 0x2e: 8})
            regs.update(initial or {})
            before = regs.copy()

        def access(offset, width, val, clock):
            if sector is not None and offset == 0x2f and val is not None:
                self.assertEqual((clock, width, val, issued[-1], regs[0x24]), (5, 1, 2, 2, high | 1))
                self.reset_count += 1
                if not self.stuck:
                    regs[0x24] = high
                return
            if sector is not None and sector.handles(offset):
                self.assertEqual((clock, requests, replies), (5, [13], [5]))
                return sector.access(offset, width, val, regs, issued)
            self.assertEqual(width, {0x3e: 2, 0x2f: 1, 0x29: 1, 14: 2}.get(offset, 4))
            if commands is not None and offset in (8, 14, 0x10, 0x30, 0x34, 0x38):
                self.assertEqual((requests, replies, regs[0x29], regs[0x240]), ([13], [5], 13, 0))
                if val is None:
                    if offset == 0x10:
                        if sector is not None:
                            return sector.response(issued[-1])
                        self.assertEqual(issued, [0, 8])
                    return regs[offset]
                if offset == 14:
                    self.assertEqual((clock, regs[0x34], regs[0x38], regs[0x30]), (5, mask | 0x20, 0, 0x40))
                    if sector is not None:
                        regs[0x30] |= sector.command(val, regs)
                    else:
                        self.assertEqual((val, regs[8]), [(0, 0), (0x81a, 0x1aa)][len(issued)])
                        regs[0x30] |= completion[len(issued)]
                    issued.append(val >> 8)
                elif offset == 0x30:
                    if sector is None:
                        self.assertEqual(val, regs[offset] & mask)
                    else:
                        self.assertTrue(val and val == (val & regs[offset] & mask))
                    regs[offset] &= ~val
                    if not regs[offset] & 0xffff0000:
                        regs[offset] &= ~0x8000
                else:
                    self.assertIn(offset, (8, 0x34, 0x38))
                    regs[offset] = val
                return
            if clock != 1:
                self.assertIn(offset, (0x24, 0x29, 0x240, 0x3e, 0x2f) if sector is not None else (0x24, 0x29, 0x240))
                self.assertEqual((clock, requests, replies, val), (5, [13], [5], None))
            if offset == 0x24 and issued and len(issued) == inhibit:
                return high | 1
            if val is None:
                if offset == fault and requests == [13]:
                    return regs[offset] ^ 1
                if fault == 'mask' and offset == 0x244 and len(requests) == 2:
                    return 0
                return regs[offset]
            self.assertIn(offset, (0x29, 0x244, 0x248, 0x24c))
            if offset == 0x29:
                self.assertEqual(regs[0x244], 15)
                self.assertEqual(val, [13, 0][len(requests)])
                requests.append(val)
                regs[offset] = val
                regs[0x240] |= on if val else off
            elif offset == 0x244:
                self.assertIn(val, (15, before[offset]))
                regs[offset] = val
            elif offset == 0x248:
                self.assertEqual(val, regs[0x240])
                self.assertTrue(0 < val < 16)
                pulses.append(val)
                if len(pulses) > lost:
                    regs[0x240] &= ~val
            else:
                self.assertEqual(regs[0x240], 0)
                replies.append(val)

        self.sample(code, {SD + 0x2c: 0x203, PRESENT: 0},
                    observer=lambda cpu: scripted_counter(self, cpu, 19200000),
                    pads=[1, 1, 0x1e01, 0x1e01, 0x1e01, 1], pull=[high] * 3,
                    clock=(sequence, None), ident=access)
        self.assertEqual(issued, commands or [])
        self.assertEqual(requests, [13, 0] if request else [])
        self.assertEqual(replies, list(acks))
        if sector is not None and (sector.stuck or sector.r2_busy == 2):
            self.assertEqual(regs[0x24], high | sector.r2_busy)
            before[0x24] |= sector.r2_busy
        self.assertEqual(regs, before)
        return pulses


class BusTest(BusModel):
    build_image = staticmethod(build.bus_image)

    def test_bus_only_and_combined(self):
        self.bus(60)
        self.bus(60, on=10, off=5)

    def test_no_event(self):
        self.bus(36, on=0, off=0, acks=())
        self.bus(66, off=0, acks=(5,))

    def test_guards(self):
        for offset, value, code in [(0x3e, 8, 12), (0x2f, 1, 12), (0x20c, 0x8000, 18),
                                    (0x244, 0xffffffff, 18), (0x240, 1, 24), (0x29, 1, 24)]:
            self.bus(code, initial={offset: value}, request=False, acks=())

    def test_unexpected_events_declined(self):
        self.bus(42, on=6, acks=(10, 10))
        self.bus(42, on=4, acks=(8, 10))
        self.bus(72, off=2)

    def test_changed_state(self):
        self.bus(48, fault=0x20c, acks=(10, 10))
        self.bus(54, fault=0x29)
        self.bus(54, fault=0x24)
        self.bus(78, fault='mask')

    def test_bounded_clear(self):
        self.assertEqual(self.bus(60, lost=10), [2] * 11 + [1])
        self.assertEqual(self.bus(72, lost=11, off=0, acks=(10,)), [2] * 12)


class PoweredTest(BusModel):
    build_image = staticmethod(build.powered_image)

    def test_echo(self):
        self.bus(84, commands=[0, 8], initial={0x20c: 0x1234, 0x244: 7})
        self.bus(84, commands=[0, 8], on=10, off=5, lost=2)
        self.bus(228, commands=[0, 8], initial={0x10: 0xaa})

    def test_bus_failure_blocks_output(self):
        self.bus(36, commands=[], output=False, on=0, off=0, acks=())
        self.bus(42, commands=[], output=False, on=4, acks=(8, 10))
        self.bus(54, commands=[], output=False, fault=0x29)
        self.bus(168, commands=[], output=False, initial={0x30: 1})

    def test_failure_still_removes_request(self):
        self.bus(186, commands=[0], completion=(0,))
        self.bus(102, commands=[0], completion=(0,), inhibit=1)
        self.bus(120, commands=[0], completion=(1,), inhibit=1)
        self.bus(216, commands=[0, 8], completion=(1, 0x18000))
        self.bus(126, commands=[0, 8], completion=(1, 0), inhibit=2)

    def test_off_and_mask_failures(self):
        self.bus(66, commands=[0, 8], off=0, acks=(5,))
        self.bus(72, commands=[0, 8], off=2)
        self.bus(78, commands=[0, 8], fault='mask')


class SectorTest(BusModel):
    build_image = staticmethod(build.sector_image)
    sequence = [0, 8, 55, 41, 2, 3, 7, 13, 17]

    def handles(self, off):
        return off in (4, 6, 12, 0x20, 0x28, 0x2e)

    def access(self, off, width, val, regs, issued):
        if off == 0x20:
            self.assertEqual((width, val, issued[-1]), (4, None, 17))
            self.assertTrue(regs[0x24] & 0x800)
            self.assertLess(self.words, 256)
            self.words += 1
            if self.words in (128, 256):
                regs[0x24] &= ~0x800
                regs[0x30] |= self.finish
            return int.from_bytes(self.mbr[4 * self.words - 4:4 * self.words], 'little')
        if off == 4 and width == 4:
            self.assertIsNone(val)
            return regs[4] | (regs[6] << 16)
        self.assertEqual(width, 1 if off in (0x28, 0x2e) else 2)
        if val is None:
            return regs[off]
        self.assertIn(off, (4, 6, 12, 0x2e))
        if off == 12:
            self.assertIn(val, (0, 16))
        regs[off] = val

    def command(self, val, regs):
        cmd = val >> 8
        self.assertEqual((val, regs[8]), {
            0: (0, 0), 8: (0x81a, 0x1aa), 55: (0x371a, 0), 41: (0x2902, 0x40020000),
            2: (0x209, 0), 3: (0x31a, 0), 7: (0x71a, 0xabcd0000), 13: (0xd1a, 0xabcd0000),
            17: (0x113a, 2048 if self.words == 128 else 0)
        }[cmd])
        if cmd == 2 and self.r2 is not None:
            regs[0x24] |= self.r2_busy
            return self.r2
        if cmd == 17:
            self.assertEqual([regs[i] for i in (4, 6, 12, 0x2e)], [512, 1, 16, 14])
            if self.data == 0x21:
                regs[0x24] |= 0x800
            return self.data
        return 1

    def response(self, cmd):
        if cmd == 41 and self.busy:
            self.busy -= 1
            return 0x20000
        return self.answers[cmd]

    def sector(self, code, count=9, words=0, busy=0, data=0x21, finish=2, initial=None, inhibit=False,
               answers=None, signature=0xaa55, lba=2048, corrupt=None, r2=None, r2_busy=1, stuck=False):
        self.r2, self.r2_busy, self.stuck, self.reset_count = r2, r2_busy, stuck, 0
        self.mbr = bytearray(512)
        self.mbr[454:458] = lba.to_bytes(4, 'little')
        self.mbr[510:] = signature.to_bytes(2, 'little')
        vol = bytearray(512)
        vol[3:11] = b'EXFAT   '
        vol[64:72] = (2048).to_bytes(8, 'little')
        vol[108:110] = bytes([9, 7])
        vol[510:] = b'\x55\xaa'
        if corrupt is not None:
            vol[corrupt] ^= 1
        self.mbr.extend(vol)
        self.answers = {8: 0x1aa, 55: 32, 41: 0xc0ff8000, 3: 0xabcd0000, 7: 0x700, 13: 0x900, 17: 0x900}
        self.answers.update(answers or {})
        self.words, self.busy, self.data, self.finish = 0, busy, data, finish
        commands = self.sequence[:2] + [55, 41] * busy + self.sequence[2:count]
        if words == 256:
            commands.append(17)
        self.bus(code, commands=commands, sector=self, initial=initial, inhibit=inhibit)
        self.assertEqual(self.words, words)
        self.assertEqual(self.reset_count, int(r2 is not None and r2_busy == 1))

    def test_cmd2_recovery(self):
        for delta, event in [(0, 0), (6, 0x18000), (12, 0x28000)]:
            self.sector(108 + delta, count=5, r2=event)
            self.sector(198 + delta, count=5, r2=event, stuck=True)
        self.sector(198, count=5, r2=0, r2_busy=2)

    def test_read_one_sector(self):
        self.sector(60, words=256)
        self.sector(60, busy=3, words=256)

    def test_volume(self):
        for off in (3, 4, 7, 8, 10, 64, 67, 68, 71, 108, 109):
            self.sector(84, words=256, corrupt=off)
        self.sector(414, words=256, corrupt=511)

    def test_signature_and_partition(self):
        self.sector(414, words=128, signature=0x55aa)
        self.sector(420, words=128, lba=0x10800)
        self.sector(420, words=128, lba=0)

    def test_command_and_voltage_refusals(self):
        for off, value in [(0x28, 2), (0x28, 32), (12, 1), (0x3e, 0x1000)]:
            self.sector(216, count=2, initial={off: value})
        for code, count, cmd, value in [(90, 2, 8, 0), (246, 3, 55, 0), (270, 4, 41, 0xc1000000),
                                        (270, 4, 41, 0xc1020000), (282, 4, 41, 0x80020000),
                                        (330, 6, 3, 1), (354, 7, 7, 0x400000)]:
            self.sector(code, count=count, answers={cmd: value})

    def test_status_and_cleanup(self):
        self.sector(138, count=3, inhibit=3)
        self.sector(150, count=4, inhibit=4)
        self.sector(162, count=5, inhibit=5)
        self.sector(174, count=6, inhibit=6)
        self.sector(180, count=7, inhibit=7)
        self.sector(456, count=8, answers={13: 0x700})

    def test_data_error_timeout_and_crc(self):
        self.sector(372, data=0x18000)
        self.sector(390, data=1)
        self.sector(402, words=128, finish=0)
        self.sector(402, words=128, finish=0x208000)


class IdentifyTest(ReaderModel, RunningModel):
    build_image = staticmethod(build.identify_image)
    offsets = SetpointTest.offsets

    def identify(self, code, commands, initial=None, completion=(1, 1), clock_model=None, output=True, counter_hz=19200000, fault=None):
        high = 0x1f00000
        regs = {0x3e: 0, 0x2f: 0, 0x30: 0x40, 0x34: 0x20, 0x38: 0x10, 8: 0x88,
                0x24: high, 0x29: 0, 0x240: 0, 0x10: 0x1aa}
        regs.update(initial or {})
        before = regs.copy()
        issued = []
        restored = []
        restoring = False

        def access(off, size, val, clock):
            nonlocal restoring
            if off == 0x34 and val == before[off]:
                restoring = True
            self.assertEqual(size, {0x3e: 2, 0x2f: 1, 0x29: 1, 14: 2}.get(off, 4))
            if val is None:
                if fault and restoring and clock == 1 and issued and off == fault[0]:
                    restored.append(off)
                    if len(restored) <= fault[1]:
                        return regs[off] ^ 1
                if off == 0x10:
                    self.assertEqual(issued, [0, 8])
                return regs[off]
            self.assertIn(off, (8, 14, 0x30, 0x34, 0x38))
            if off == 14:
                self.assertEqual((clock, regs[0x34], regs[0x38], regs[0x30]), (5, 0xf0021, 0, 0x40))
                self.assertEqual((val, regs[8]), [(0, 0), (0x81a, 0x1aa)][len(issued)])
                regs[0x30] |= completion[len(issued)]
                issued.append(val >> 8)
            elif off == 0x30:
                self.assertEqual(val, regs[off] & 0xf0001)
                regs[off] &= ~val
                if not regs[off] & 0xffff0000:
                    regs[off] &= ~0x8000
            else:
                regs[off] = val

        def connect(cpu):
            scripted_counter(self, cpu, counter_hz)

        seq = [0, 1] + ([5, 1] if output else []) + [0, 0x201]
        self.sample(code, {SD + 0x2c: 0x203, PRESENT: 0}, observer=connect,
                    pads=[1, 1, 0x1e01, 0x1e01, 0x1e01, 1], pull=[high] * 3,
                    clock=(seq, clock_model), ident=access)
        self.assertEqual(issued, commands)
        self.assertEqual(regs, before)

    def test_echo_and_restore(self):
        self.identify(90, [0, 8])
        self.identify(90, [0, 8], clock_model=lambda n, i, v: 2 if n in (1, 5) else v)
        self.identify(78, [0, 8], initial={0x10: 0xaa})

    def test_refuse_incompatible_or_unclean_host(self):
        for off, word, code in [(0x3e, 8, 12), (0x2f, 1, 12), (0x30, 1, 18), (0x30, 0x18000, 18),
                                (0x34, 0xffffffff, 18), (0x38, 0xffffffff, 18)]:
            self.identify(code, [], initial={off: word}, output=False)

    def test_no_command_without_matching_status(self):
        self.identify(108, [], clock_model=lambda n, i, v: 3 if n == 3 else v)
        self.identify(114, [], clock_model=lambda n, i, v: 5 if n == 3 else v)
        self.identify(174, [], initial={0x24: 0x1f00001})
        for off, word, code in [(0x24, 0xf00000, 138), (0x29, 1, 120), (0x240, 1, 126),
                                (0x24, 0x1f00100, 132), (0x24, 0x1000000, 144), (0x24, 0x1f10000, 150)]:
            self.identify(code, [], initial={off: word})

    def test_clock_must_be_ready_twice_in_a_row(self):
        self.identify(90, [0, 8], clock_model=lambda n, i, v: 3 if n == 3 and i in (1, 3) else v)
        self.identify(108, [], clock_model=lambda n, i, v: 3 if n == 3 and i % 2 == 0 else v)
        self.identify(30, [], clock_model=lambda n, i, v: 3 if n == 3 and i % 2 else v)
        self.identify(54, [0], clock_model=lambda n, i, v: 3 if n == 3 and i > 2 else v)
        self.identify(84, [0, 8], clock_model=lambda n, i, v: 3 if n == 3 and i > 4 else v)

    def test_delayed_output_stop_requires_two_confirmations(self):
        samples = []

        def delayed(n, i, value):
            if n != 4:
                return value
            samples.append(i)
            return 7 if i in (1, 3) else value

        self.identify(90, [0, 8], clock_model=delayed, counter_hz=19200000)
        self.assertEqual(samples, [1, 2, 3, 4, 5])

    def test_command_failures(self):
        for i, result in enumerate([0, 0x18000, 0x28000]):
            self.identify(36 + 6 * i, [0], completion=(result,))
            self.identify(60 + 6 * i, [0, 8], completion=(1, result))

    def test_host_restoration_survives_posted_writes(self):
        for off, code in [(0x34, 102), (8, 162), (0x30, 168), (0x24, 378), (0x38, 180)]:
            if off != 0x38:
                self.identify(90, [0, 8], fault=(off, 3))
            self.identify(code, [0, 8], fault=(off, 1000))
        self.identify(324, [0], completion=(0,), fault=(0x24, 1000))
        self.identify(354, [0, 8], completion=(1, 0x18000), fault=(0x24, 1000))

    def test_restore_error_wins(self):
        self.identify(252, [0, 8], clock_model=lambda n, i, v: 7 if n == 4 else v)
        self.identify(228, [0, 8], completion=(1, 0x18000), clock_model=lambda n, i, v: 1 if n == 4 else v)
        self.identify(6, [0, 8], clock_model=lambda n, i, v: 3 if n == 6 else v)


class BandTest(ReaderModel):
    build_image = staticmethod(build.band_image)
    offsets = SetpointTest.offsets

    def test_comparison(self):
        pairs = [(1800, 2696, 36), (1800, 2704, 42), (2696, 3544, 48),
                 (2704, 2800, 54), (2800, 2800, 60), (2960, 2960, 66),
                 (3000, 3000, 72), (2952, 2952, 78), (3544, 3544, 78)]
        for io, card, delay in pairs:
            self.exercise([4, 0x47, 4, 0x49, 128, 128, io, io, 128, 128, card, card], delay, (510, 0))

    def test_refusal(self):
        self.exercise([4, 0x46, 4, 0x71], 24)
        prefix = [4, 0x46, 4, 0x49, 128, 128, 2800, 2800, 128, 128]
        for pair in [[2800, 2952], [3552, 3552], [(5, 1)]]:
            self.exercise(prefix + pair, 30)


class ObserverTest(ReaderModel):
    build_image = staticmethod(build.observer_image)

    def test_type_and_enable_reads(self):
        for first, second in [(0, 510), (228, 103)]:
            for a, b, code in [(0, 0, 36), (128, 0, 42), (0, 128, 48), (128, 128, 54)]:
                self.exercise([4, 0x21, a, a, b, b], code, (first, second))

    def test_reject_non_unique_or_reserved(self):
        self.exercise([], 6, version=0x50000000)
        self.exercise([], 12, words={99: 0xffffffff})
        for words in [{}, {0: 0x34100}, {0: 0x34100, 511: 0x34400}, {0: 0x34100, 1: 0x34400, 2: 0x34400}]:
            self.exercise([], 18, words=words)

    def test_bad_status_type_or_unstable_enable(self):
        for flag in [2, 4, 8, 3, 5, 9, 0xffffffff]:
            self.exercise([(flag, 1)], 24)
            self.exercise([4, 4, 0, 0, (flag, 1)], 30)
        self.exercise([(0, 4096)], 24)
        self.exercise([4, 3], 24)
        self.exercise([4, 4, 0xff], 30)
        self.exercise([4, 4, 0, 0, 0x80, 0], 30)


class PadTest(RegisterModel):
    @classmethod
    def setUpClass(cls):
        cls.image = build.pad_image()
        offset = cls.locate()
        cls.start = offset(r"mov\s+x5, #0x6000\b")

    def probe(self, cfg=3, level=0, pads=0x1fe4, changing=None):
        vm = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        gpio, sdc2 = 0x03936000, 0x0399b000
        for base in (CODE, gpio, sdc2):
            vm.mem_map(base, 4096)
        vm.mem_write(CODE, self.image)
        reads = []
        regs = {gpio: cfg, gpio + 4: level, sdc2: pads}

        def access(cpu, op, addr, size, value, _):
            self.assertNotEqual(op, UC_MEM_WRITE)
            self.assertIn(addr, regs)
            self.assertEqual(size, 4)
            if addr == changing and addr in reads:
                regs[addr] ^= 1
            reads.append(addr)
            cpu.mem_write(addr, regs[addr].to_bytes(4, "little"))

        vm.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, access)
        vm.hook_add(UC_HOOK_CODE, lambda cpu, *_: cpu.emu_stop(), begin=self.reset, end=self.reset)
        vm.emu_start(self.start, self.end, count=100)
        self.assertEqual(reads, [gpio, gpio + 4, sdc2] * 2)
        pc = vm.reg_read(UC_ARM64_REG_PC)
        self.assertIn(pc, (self.reset, self.end))
        return 0 if pc == self.reset else vm.reg_read(UC_ARM64_REG_W2)

    def test_modes(self):
        for level in (0, 1):
            for state, seconds in [(0x1e00, 12), (0x1fe4, 24), (0x3fe4, 24), (0, 36), (0x1fe5, 36)]:
                with self.subTest(level=level, state=state):
                    self.assertEqual(self.probe(pads=state, level=level), seconds + 6 * level)
        for cfg in (4, 32, 0x200, 0x203):
            self.assertEqual(self.probe(cfg=cfg), 6)

    def test_reject(self):
        for reg in (0x03936000, 0x03936004, 0x0399b000):
            self.assertEqual(self.probe(changing=reg), 0)
        for name in ("cfg", "level", "pads"):
            self.assertEqual(self.probe(**{name: 0xffffffff}), 0)


STATUS, VENDOR, PADS = SD + 0x240, SD + 0x20c, 0x0399b000


class RegisterTest(RegisterModel):
    extra = False

    @classmethod
    def setUpClass(cls):
        cls.image = build.power_image() if cls.extra else build.host_image()
        offset = cls.locate()
        cls.start = offset(r"mov\s+w2, #0x6\b")

    def probe(self, initial=(OFF, OFF), power=0, caps=0x07600000, present=0, stuck=0, drift=0,
              release_fault=False, status=0, vendor=0xa9c, pads=0):
        vm = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        for base in (CODE, GCC, SD):
            vm.mem_map(base, 4096)
        vm.mem_write(CODE, self.image)
        regs = {AHB: initial[0], APPS: initial[1], POWER: power, CAP: caps, PRESENT: present}
        if self.extra:
            vm.mem_map(PADS, 4096)
            regs.update({STATUS: status, VENDOR: vendor, PADS: pads})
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
            if addr not in (AHB, APPS):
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
        return vm.reg_read(UC_ARM64_REG_W2), writes, [k for k in reads if k not in (AHB, APPS)]

    def test_untouched(self):
        for state in [(1, OFF), (OFF, 1), (0, 0), (1, 1), (OFF, OFF | 1)]:
            self.assertEqual(self.probe(initial=state), (6, [], []))
        self.assertEqual(self.probe(drift=AHB), (6, [], []))

    def test_gate_timeout(self):
        self.assertEqual(self.probe(stuck=AHB), (12, [(AHB, 1), (AHB, 0)], []))
        self.assertEqual(self.probe(stuck=APPS), (12, [(AHB, 1), (APPS, 1), (APPS, 0), (AHB, 0)], []))

    def assert_samples(self, cases, sample):
        for params, result in cases:
            with self.subTest(params=params):
                self.assertEqual(self.probe(**params), (result, [(AHB, 1), (APPS, 1), (APPS, 0), (AHB, 0)],
                                                         sample * 2))

    def test_read_and_release(self):
        cases = [({}, 24), (dict(power=15), 30), (dict(power=255), 18),
                               (dict(caps=0), 18), (dict(caps=0xffffffff), 18), (dict(drift=POWER), 18),
                               (dict(present=3), 18), (dict(drift=PRESENT), 18), (dict(drift=CAP), 18),
                               (dict(initial=(OFF | 0x100, OFF | 0x200)), 24), (dict(release_fault=True), 0)]
        self.assert_samples(cases, [CAP, PRESENT, POWER])


class PowerTest(RegisterTest):
    extra = True

    def test_read_and_release(self):
        cases = [({}, 36), (dict(pads=0x2000), 36), (dict(pads=0x1fe4), 42),
                 (dict(status=16, vendor=1 << 16, pads=1), 42),
                 (dict(power=1), 24), (dict(vendor=1 << 15), 30),
                 (dict(status=4, vendor=1 << 15), 24), (dict(power=255), 18),
                 (dict(caps=0), 18), (dict(present=1), 18), (dict(release_fault=True), 0)]
        cases.extend((dict(status=1 << bit), 24) for bit in range(4))
        cases.extend(({key: 0xffffffff}, 18) for key in ("status", "vendor", "pads"))
        sample = [CAP, PRESENT, POWER, STATUS, VENDOR, PADS]
        cases.extend((dict(drift=reg), 18) for reg in sample)
        self.assert_samples(cases, sample)


if __name__ == "__main__":
    unittest.main()
