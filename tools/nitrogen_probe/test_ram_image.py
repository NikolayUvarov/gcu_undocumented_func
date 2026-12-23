"""Run the arm64 Image trial on QEMU virt, with no disks, radios or host USB."""
import argparse
from pathlib import Path
import struct
import subprocess as sp
import tempfile
import time

import ram_image as image

RESET = "REBOOT VIA PSCI SYSTEM_RESET"
SMP_CAP = "4 CPUS LISTED, BOOTINFO LIMITS THE KERNEL TO 1"
POOL = "RAM INIT: FRAME POOL 16 MIB, HEAP 16 MIB"
ENTRY = "EL1, MMU OFF, FDT COPIED, TWO RANGES"


def qemu(cpus, gic):
    return ["qemu-system-aarch64", "-machine", f"virt,gic-version={gic},virtualization=off",
            "-cpu", "cortex-a53", "-accel", "tcg", "-smp", str(cpus), "-m", "256M",
            "-nodefaults", "-net", "none", "-display", "none", "-monitor", "none", "-no-reboot"]


def overlap(out):
    # Add an Image overlap to a freshly generated tree, moving its structure and strings by one entry.
    path = out / "test.dtb"
    cmd = qemu(1, 3)
    cmd[2] += ",dumpdtb=" + str(path)
    sp.run(cmd, timeout=10, check=True)
    tree = bytearray(path.read_bytes())
    # Exclude QEMU's extra growth padding before passing this blob back for expansion.
    used = struct.unpack_from(">I", tree, 12)[0] + struct.unpack_from(">I", tree, 32)[0]
    del tree[used:]
    struct.pack_into(">I", tree, 4, used)
    offset = struct.unpack_from(">I", tree, 16)[0]
    for field in (4, 8, 12):
        struct.pack_into(">I", tree, field, struct.unpack_from(">I", tree, field)[0] + 16)
    tree[offset:offset] = struct.pack(">QQ", 0x40081000, 4096)
    path.write_bytes(tree)
    return path


def check(kernel, kind, cpus=4, gic=3):
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        raw = image.prepare(kernel, out, smp=kind == "smp")
        log = out / "serial"
        cmd = qemu(cpus, gic) + ["-kernel", raw, "-serial", f"file:{log}"]
        if kind == "overlap":
            cmd.extend(["-dtb", overlap(out)])
        duration = {"map": 12, "timer": 18, "stuck-return": 30}.get(kind, 0)
        start = time.monotonic()
        try:
            sp.run(cmd, check=True, timeout=duration + 18)
        finally:
            elapsed = time.monotonic() - start
            text = log.read_text(errors="replace") if log.exists() else ""
            print(text, flush=True)
        if ("KERNEL PANIC" in text) != (kind == "stuck") or "A CPU DID NOT COME ONLINE" in text:
            raise RuntimeError("kernel failure")
        if kind == "overlap":
            expected = ["REFUSED: FDT /memreserve/ overlaps Image"]
            if "MIND CORE KERNEL:" in text:
                raise RuntimeError("conflicting tree reached the kernel")
        else:
            expected = [ENTRY, f"BOARD FROM THE DEVICE TREE: GICV{gic}", "ENTERED AT EL1"]
            if cpus == 4 and kind != "smp":
                expected.append(SMP_CAP)
            if kind in ("stuck", "stuck-return"):
                # The ordinary kernel announces the queued init before interrupts::init can run it.
                if kind == "stuck":
                    expected.append("MIND CORE KERNEL: INIT STARTED")
                expected.append("GICD_CTLR DISABLE RWP AND GROUPS TIMEOUT: 0x8")
                if kind == "stuck":
                    expected += ["KERNEL PANIC", "GICV3: GICD_CTLR DISABLE RWP AND GROUPS TIMEOUT",
                                 "TRIAL: RESTARTING INTO THE FALLBACK", RESET]
                if "RAM INIT:" in text or POOL in text:
                    raise RuntimeError("started userspace despite stuck RWP")
            if duration:
                if "INIT STARTED" in text or elapsed < duration - 0.5:
                    raise RuntimeError("incorrect milestone or early return")
                if kind == "timer":
                    expected.append("MILESTONE: TIMER PPI ACKNOWLEDGED")
                expected += [f"MAP, FRAMES AND VECTORS READY, RESET IN {duration} S", RESET]
            elif kind != "stuck":
                online = "FOUR CPUS" if kind == "smp" else "ONE CPU"
                expected += ["INIT STARTED", POOL, f"RAM INIT: {online} ONLINE", "NOT CONFIRMED IN 5 S", RESET]
        at = 0
        for marker in expected:
            if marker not in text[at:]:
                raise RuntimeError(f"missing or out of sequence: {marker}")
            at = text.index(marker, at) + len(marker)
        print(f"PASS {kind}, {cpus} CPUs, GICv{gic}, {elapsed:.2f} s", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("normal", "map", "timer", "stuck", "stuck-return"):
        parser.add_argument("--" + name, type=Path)
    args = parser.parse_args()
    if not any(vars(args).values()):
        parser.error("specify at least one kernel ELF")
    if args.normal:
        for mode, cores, version in (("normal", 1, 3), ("normal", 4, 3), ("smp", 4, 3),
                                     ("smp", 4, 2), ("overlap", 1, 3)):
            check(args.normal, mode, cores, version)
    for name in ("map", "timer", "stuck", "stuck_return"):
        path = getattr(args, name)
        if path:
            check(path, name.replace("_", "-"))
