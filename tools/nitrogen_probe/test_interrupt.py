"""Run real GIC probe instructions and check MMIO against modeled register values."""
import hashlib
from pathlib import Path
import struct
import sys
import zlib

from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_HOOK_MEM_READ, UC_HOOK_CODE, UC_PROT_READ
from unicorn.arm64_const import UC_ARM64_REG_X0, UC_ARM64_REG_X4, UC_ARM64_REG_PC

import build


def exercise(code, tree, expected, offsets, *, d=15, frames=None, waker=0, sre=1, features=1, boot=0, pulses=None, initial=0, enabled=False, enables=0, fires=True,
             ppi=False, daif=0x3c0, active=0, reject=False, latch=False, stuck=False, rwp=False, dist_ctl=18, iid=0x43b,
             busy_after=False, altered=False, banked=False, changed=False):
    base, dt = 0x80080000, 0x84000000
    dist, redist = 0x17a00000, 0x17b00000
    cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    cpu.mem_map(base, len(code))
    cpu.mem_write(base, code)
    cpu.mem_map(dt, (len(tree) + 4095) & ~4095, UC_PROT_READ)
    cpu.mem_write(dt, tree)
    cpu.mem_map(dist, 65536, UC_PROT_READ)
    cpu.mem_write(dist + 4, struct.pack('<I', d))
    reads, writes, errors = [], [], []
    mask = 1 << 19
    gate = enables
    pending = dist + 0x200 if banked else redist + 0x10200
    if banked:
        cpu.mem_write(dist, struct.pack("<I", dist_ctl))
    if ppi:
        cpu.mem_write(dist, struct.pack("<I", dist_ctl))
        mmio = {0: 8 if rwp else 0, 4: iid, 8: 16, 12: 0, 20: 0, 0x10300: active, 0x10200: initial}

        def read(vm, address, width, data):
            if address == 0x10100:
                return gate | (1 if altered and gate & mask else 0)
            if address not in mmio:
                errors.append(("read", address))
            return mmio.get(address, 0)

        def store(vm, address, width, value, data):
            nonlocal gate
            offset = address - 0x10000
            if width != 4 or value != mask or offset not in (0x100, 0x180, 0x280):
                errors.append(("write", address, width, value))
                return
            writes.append(offset)
            if offset == 0x100 and not reject:
                gate |= mask
                if busy_after:
                    mmio[0] = 8
            if offset == 0x180 and busy_after:
                mmio[0] = 0
            if offset == 0x180 and not stuck:
                gate &= ~mask
            if offset == 0x280:
                mmio[0x10200] = 0
        cpu.mmio_map(redist, 1048576, read, None, store, None)
    else:
        cpu.mem_map(redist, 1048576, UC_PROT_READ)
        for off, value in (frames or {0: 16}).items():
            cpu.mem_write(redist + off + 8, struct.pack('<Q', value))
            cpu.mem_write(redist + off + 20, struct.pack('<I', waker))
        cpu.mem_write(pending, struct.pack("<I", initial))
        cpu.mem_write(pending - 0x100, struct.pack("<I", enables))

    def record(vm, op, address, width, value, data):
        reads.append((address, width))
    cpu.hook_add(UC_HOOK_MEM_READ, record, begin=dist, end=redist + 1048575)
    registers = {0xd5380400: features << 24, 0xd53800a0: 0x80000000 | boot,
                 0xd53be000: 19200000, 0xd538cca0: sre, 0xd5381000: 0}
    if ppi:
        registers[0xd53b4220] = daif
    pulse = 0
    ctl = int(enabled)
    cval = 651203

    def signal(vm, line):
        if ppi:
            mmio[0x10200] = line
        else:
            vm.mem_write(pending, struct.pack("<I", line))
            if changed:
                vm.mem_write(dist, struct.pack("<I", dist_ctl | 16))

    def sample(vm, addr, width, data):
        nonlocal pulse, ctl, cval
        insn, = struct.unpack("<I", vm.mem_read(addr, 4))
        op, index = insn & ~31, insn & 31
        value = 0 if index == 31 else vm.reg_read(UC_ARM64_REG_X0 + index)
        if op == 0xd51be320:
            ctl = value
            if value == 1:
                if cval != 892000 or (ppi and gate != enables | mask):
                    raise ValueError("wrong deadline")
                signal(vm, pulses[pulse])
                pulse += 1
            elif not latch:
                signal(vm, initial)
        elif op == 0xd51be340:
            cval = value
        else:
            value = {**registers, 0xd53be320: 5 if ctl and fires else ctl, 0xd53be340: cval,
                     0xd53be040: (892000 if fires else 1600000) if ctl else 700000}[op]
            vm.reg_write(UC_ARM64_REG_X0 + index, value)
        vm.reg_write(UC_ARM64_REG_PC, addr + 4)
    ops = set(registers)
    if pulses is not None:
        ops.update((0xd53be040, 0xd51be320, 0xd51be340, 0xd53be320, 0xd53be340))
    for i in range(4096, len(code) - 3, 4):
        if struct.unpack_from("<I", code, i)[0] & ~31 in ops:
            cpu.hook_add(UC_HOOK_CODE, sample, begin=base+i, end=base+i)
    stop = base + code.index(bytes.fromhex("01e03bd5"), 64, 512)
    cpu.reg_write(UC_ARM64_REG_X0, dt)
    cpu.emu_start(base, stop - 4, count=100)
    cpu.reg_write(UC_ARM64_REG_X4, 4)
    cpu.emu_start(stop - 4, stop, count=2000000)
    if errors:
        raise RuntimeError(errors[:4])
    wanted = [] if offsets is None else [(dist + 4, 4)] + [(redist + i, 8 if i % 65536 == 8 else 4) for i in offsets]
    if pulses is not None:
        if (pulse, ctl, cval) != (len(pulses), int(enabled), 651203):
            raise RuntimeError("unexpected timer state")
        if ppi:
            if not enabled and daif == 0x3c0:
                wanted += [(redist, 4)] * (4096 if rwp else 1)
                affinity = not dist_ctl & (1 << 31) and bool(dist_ctl & 16)
                if not rwp:
                    wanted.append((dist, 4))
                    if affinity:
                        wanted.append((redist + 4, 4))
                if not rwp and affinity and iid not in (0, 0xffffffff):
                    wanted += [(pending - 0x100, 4)]
                    if enables & mask == 0:
                        wanted.append((pending + 0x100, 4))
                        if not active & mask:
                            wanted.append((pending, 4))
            if writes:
                want_writes = [0x100] + [0x280 for line in pulses if latch and line == mask] + [0x180]
                if writes != want_writes or gate != (enables | mask if stuck else enables):
                    raise RuntimeError((writes, want_writes, gate))
                wanted += [(redist, 4)] * (4096 if busy_after else 1)
                if not busy_after:
                    wanted.append((pending - 0x100, 4))
                if not (reject or busy_after or altered):
                    wanted.append((pending, 4))
        elif banked:
            wanted.append((dist, 4))
            if dist_ctl & 0x80000013 == 0 and not enabled:
                wanted.append((pending, 4))
        elif not enabled:
            wanted.append((pending, 4))
        for line in pulses:
            samples = (1 if line != initial else 64) if fires else 0
            wanted += [(pending, 4)] * (samples + 1)
            if banked and latch:
                wanted += [(pending, 4)] * 65535
                if line ^ initial == 1 << 19:
                    wanted.append((pending, 4))
            if ppi:
                if latch and line == mask:
                    wanted.append((pending + 0x100, 4))
                wanted.append((pending, 4))
            if fires and line == initial:
                wanted.append((pending - 0x100, 4))
        if banked and dist_ctl & 0x80000013 == 0:
            wanted.append((dist, 4))
        if ppi and writes:
            wanted += [(redist, 4), (pending - 0x100, 4)]
            if not stuck:
                wanted += [(pending + 0x100, 4), (pending, 4)]
    if (cpu.reg_read(UC_ARM64_REG_PC), cpu.reg_read(UC_ARM64_REG_X0), reads) != (stop, expected, wanted):
        raise RuntimeError((cpu.reg_read(UC_ARM64_REG_PC), cpu.reg_read(UC_ARM64_REG_X0), reads[:24], expected, wanted[:24]))
    detail = f"{len(writes)} checked PPI writes" if ppi else "no controller writes"
    print(f"EL1 result {expected}, {len(reads)} reads, {detail}")


def main(image, digest, mode="--interrupt"):
    if mode not in ("--interrupt", "--pending", "--ppi", "--banked"):
        raise ValueError("unexpected mode")
    ppi = mode == "--ppi"
    banked = mode == "--banked"
    pending = mode == "--pending" or ppi or banked
    payload = Path(image).read_bytes()
    if hashlib.sha256(payload).hexdigest() != digest:
        raise ValueError("unexpected boot image")
    reader = zlib.decompressobj(31)
    code = reader.decompress(payload[4096:4096 + struct.unpack_from("<I", payload, 8)[0]])
    if not reader.eof or code != build.handoff_image(True, True, True, interrupt=True, pending=pending, ppi=ppi, banked=banked) or build.wrap(code, True) != payload:
        raise ValueError("unexpected payload")
    tree = bytearray(reader.unused_data)
    reg = tree.index(struct.pack(">II", 3, 16), tree.index(b"memory\0") + 7) + 12
    exercise(code, bytes(tree), 24, None)
    struct.pack_into(">QQ", tree, reg, 0x80000000, 0x40000000)
    def check(expected, offsets, **kw):
        exercise(code, bytes(tree), expected, offsets, **kw)
    if banked:
        def bank(expected, pulses=(), dist_ctl=0, **kw):
            check(expected, [8, 20], banked=True, pulses=pulses, dist_ctl=dist_ctl, **kw)
        for busy in (1, 2, 16, 1 << 31):
            bank(90, dist_ctl=busy)
        bank(96, enabled=True)
        bank(108, initial=1 << 19)
        bank(114, initial=3 << 19)
        bank(12, [3 << 19] * 2, initial=1 << 20)
        bank(144, [0], initial=1 << 20)
        bank(54, [1 << 20], initial=1 << 20)
        bank(132, [3 << 19], initial=1 << 20, latch=True)
        bank(120, [1 << 20], latch=True)
        bank(12, [1 << 19] * 2)
        bank(18, [1 << 27] * 2)
        bank(30, [1 << 21] * 2)
        bank(42, [0], fires=False)
        bank(54, [0])
        bank(66, [0], enables=1 << 19)
        bank(102, [1 << 19] * 2, changed=True)
        bank(144, [1 << 19, 1 << 27])
        return
    if ppi:
        timer = 1 << 19
        def trial(expected, pulses=(), **kw):
            check(expected, [8, 20], ppi=True, pulses=pulses, **kw)
        trial(12, [timer, timer], enables=3)
        trial(12, [timer, timer], latch=True, enables=1 << 27)
        trial(90, daif=0)
        trial(90, enabled=True)
        trial(90, rwp=True)
        trial(102, enables=timer)
        trial(102, active=timer)
        trial(102, initial=timer)
        trial(18, dist_ctl=0)
        trial(30, dist_ctl=2)
        trial(132, dist_ctl=1 << 31)
        trial(150, iid=0)
        trial(150, iid=0xffffffff)
        trial(78, busy_after=True)
        trial(180, reject=True, dist_ctl=16)
        trial(174, reject=True)
        trial(138, altered=True)
        trial(162, [1 << 27, 1 << 27])
        trial(168, [1 << 20, 1 << 20])
        trial(114, [timer, timer], stuck=True)
        trial(42, [0], fires=False)
        trial(66, [0])
        trial(144, [timer, 1 << 27])
        return
    if pending:
        for line, expected in ((19, 12), (27, 18), (20, 30)):
            check(expected, [8, 20], pulses=[1 << line] * 2)
        check(42, [8, 20], pulses=[0], fires=False)
        check(54, [8, 20], pulses=[0], enables=1 << 27)
        check(66, [8, 20], pulses=[1 << 19, 0], enables=1 << 19)
        check(144, [8, 20], pulses=[1 << 19, 1 << 27])
        check(144, [8, 20], pulses=[(1 << 19) | (1 << 27)])
        check(108, [8, 20], pulses=[], initial=1 << 19)
        check(96, [8, 20], pulses=[], enabled=True)
        return
    check(12, [8, 20])
    check(12, [8, 0x40008, 0x40014], frames={0: (1 << 32) | 2, 0x40000: 16})
    check(36, None, features=0)
    check(36, None, boot=1)
    check(48, [], d=0)
    check(48, [], d=0xffffffff)
    check(60, [8], frames={0: (1 << 32) | 16})
    check(60, [8], frames={0: (1 << 64) - 1})
    check(60, [i + 8 for i in range(0, 0x100000, 0x20000)],
          frames={i: 1 << 32 for i in range(0, 0x100000, 0x20000)})
    check(72, [8, 20], waker=4)
    check(84, [8, 20], sre=0)


if __name__ == "__main__":
    main(*sys.argv[1:])
