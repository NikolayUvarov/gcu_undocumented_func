"""Run the SMC build under QEMU, with the handset tree. Stop at the kernel's reset instruction."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess as sp
import struct
import tempfile
import time
import zlib

import build
import ram_image
from test_kernel_tree import symbols
from test_ram_image import qemu


def unpack_trial(package, expected, board):
    # Match the whole local v0 wrapper, including its empty ramdisk, identifier and padding.
    if package != build.wrap(expected, board=True):
        raise ValueError("package does not match the handset build")
    size = struct.unpack_from("<I", package, 8)[0]
    kernel = package[build.PAGE:build.PAGE + size]
    decoder = zlib.decompressobj(31)
    image = decoder.decompress(kernel, len(expected) + 1)
    if not decoder.eof or image != expected or decoder.unused_data != board:
        raise ValueError("Image or appended board tree differs")
    return image, decoder.unused_data


def patch_initrd(tree, end, case):
    # Simulate an ABL edit only after verifying the original package and tree.
    shift, width, partial = case
    start = end + shift
    for prop, addr in [("start", start), ("end", start + 4096)]:
        if partial and prop == "end":
            break
        cells = ["0"] if width == 64 else []
        sp.run(["fdtput", "-t", "x", tree, "/chosen", "linux,initrd-" + prop, *cells, hex(addr)], check=True)
    return f"{width}-bit initrd at Image end {shift:+d}" + (" without end" if partial else "")


def execute(ops, invalid):
    # Execute on the stopped, masked CPU. QEMU's debug stores can miss side effects.
    lines = ["set $at = $pc", "set $saved = $x0", "set $saved1 = $x1", "set $op = *(unsigned int*)$at",
             "if ($cpsr & 0x80) == 0", "disconnect", "quit 1", "end"]
    for opcode in ops:
        lines.extend([f"set {{unsigned int}}$at = {opcode:#x}", "stepi", "if $pc != $at + 4",
                      "disconnect", "quit 1", "end", "set $pc = $at"])
    lines.extend(["set {unsigned int}$at = $op", f"if ({invalid}) || *(unsigned int*)$at != $op",
                  "disconnect", "quit 1", "end", "set $x0 = $saved", "set $x1 = $saved1"])
    return lines


def inherited(case):
    if case == "sp0":
        # MSR SPSel, #0 at the very first instruction of the arm64 Image.
        return execute([0xd50040bf], "($cpsr & 15) != 4")
    if case == "split":
        # MOV x0, #2; MSR ICC_CTLR_EL1, x0; ISB; MRS x0, ICC_CTLR_EL1.
        return execute([0xd2800040, 0xd518cc80, 0xd5033fdf, 0xd538cc80], "($x0 & 2) == 0")
    if case == "physical":
        # Enable virt's physical non-secure PPI 30 on CPU 0. Read back GICR_ISENABLER0.
        lines = ["set $addr = $x1", "set $x1 = 0x080b0100"]
        lines += execute([0xd2a80000, 0xb9000020, 0xd5033f9f, 0xb9400020], "($x0 & 0x40000000) == 0")
        lines += ["set $x1 = $addr"]
        # CNTP_CVAL_EL0 = 0, CNTP_CTL_EL0 = 1. Check ISTATUS, IMASK and ENABLE.
        return lines + execute([0xd51be25f, 0xd2800020, 0xd51be220, 0xd5033fdf, 0xd53be220], "($x0 & 7) != 5")
    raise ValueError(case)


def vector_setup(base, sym, prefix, case):
    # Stop after the original GIC setup. Inject only in the VM, after checking the package.
    entry = base + sym[prefix + "interrupts::milestone_vector"]
    ticks = base + sym[prefix + "interrupts::MILESTONE_VECTOR_TICKS"]
    lines = [f"thbreak *{entry:#x}", "continue", f"if $pc != {entry:#x} || ($cpsr & 0x3c0) != 0x3c0",
             "disconnect", "quit 1", "end", "python import time; milestone_time = time.monotonic()"]
    if case == "fault":
        # UDF #0 must reach the synchronous vector before the first unmask.
        lines.append(f"set {{unsigned int}}{entry:#x} = 0")
    if case == "one":
        handler = base + sym[prefix + "interrupts::milestone_interrupt"]
        lines.extend([f"thbreak *{handler:#x}", "continue", f"if $pc != {handler:#x}", "disconnect",
                      "quit 1", "end", "set $return_pc = $x30", "thbreak *$return_pc", "continue",
                      f"if $pc != $return_pc || *(unsigned int*){ticks:#x} != 1 || ($cpsr & 0x80) == 0",
                      "disconnect", "quit 1", "end"])
    if case in ("none", "one"):
        # QEMU's debug register writes need not reach the timer. Run MSR, ISB, MRS on the stopped, masked CPU.
        lines.extend(execute([0xd51be33f, 0xd5033fdf, 0xd53be320], "($x0 & 1) != 0"))
    return lines


def board_checks(values):
    return ["ENTRY 1", "POOL 1", *(f"{k} {v}" for k, v in values.items())]


class Handset:
    """Reproduce the package once and reuse its immutable Image, tree and symbol tables."""

    def __init__(self, kernel, out, package, *, ram_init=False):
        self.raw = ram_image.prepare(kernel, out, virt=False, ram_init=ram_init)
        tree = out / "board.dtb"
        sp.run(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                "-o", tree, build.HERE / "nitrogen-board.dts"], check=True)
        self.board = tree.read_bytes()
        if package is not None:
            image, self.board = unpack_trial(package, self.raw.read_bytes(), self.board)
            self.raw.write_bytes(image)
        self.loader = symbols(out / "ram-loader.elf")
        self.sym = symbols(kernel)
        self.disasm = sp.check_output(["aarch64-linux-gnu-objdump", "-d", kernel], text=True)

    def sites(self, base, opcode):
        return [base + int(x, 16) for x in re.findall(rf"^\s*([a-f0-9]+):\s+{opcode}\s", self.disasm, re.M)]


def run(kernel, phys, package=None, edge=None, initrd=None, timer=False, stuck=False, vector=None, firmware=None, init=None):
    if firmware and ((init is None and (not package or vector != "ok")) or stuck or edge is not None or initrd is not None):
        raise ValueError("use the packaged vector or init trial for inherited state")
    timer = timer or vector is not None or init is not None
    if stuck and not timer:
        raise ValueError("RWP injection requires the timer trial")
    delay = 30 if stuck else {"ok": 27, "one": 21, "none": 24, "fault": 66}.get(vector, 18 if timer else 12)
    if init is not None:
        delay = init.delay
    observe = vector is not None and not stuck
    timed_loop = observe and vector != "fault"
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        trial = init.trial if init is not None else Handset(kernel, out, package)
        raw = trial.raw
        tree = out / "handset.dtb"
        tree.write_bytes(trial.board)
        loader = trial.loader
        original = 0x40080000
        if edge is not None:
            # The first fixed WLAN reservation begins at 0x85600000 in nitrogen-board.dts.
            phys = 0x85600000 - raw.stat().st_size + edge
        reject = edge is not None and edge > 0
        reason = f"{edge} bytes in WLAN guard" if edge is not None else ""
        if initrd is not None:
            if edge is not None:
                raise ValueError("use one guard per run")
            reason = patch_initrd(tree, phys + raw.stat().st_size, initrd)
            reject = initrd[0] < 0 or initrd[2]
        if reason:
            print(f"Synthetic reservation: {reason}", flush=True)
        relocated = phys != original
        dtb = 0x84000000 if relocated else 0x48000000
        if edge is not None:
            dtb = 0x80000000
        base = phys + loader["android::KERNEL"]
        prefix = "kernel::arch::aarch64::"
        sym = trial.sym
        # LLVM can inline acpi::reset and specialize the delay. Check the actual instruction and elapsed time.
        calls = trial.sites(base, "d4000003")  # SMC #0
        if not calls:
            raise RuntimeError("kernel without SMC")
        target = "cpu::milestone_reset_from" if timed_loop else "cpu::milestone_reset"
        milestone = None if init is not None else base + sym[prefix + target]
        values = {"board::ENTRY_EL": 1, "board::GIC_VERSION": 3, "board::TIMER_PPI": 19,
                  "board::GICD": 0x17a00000, "board::GICR": 0x17b00000,
                  "board::UART": 0, "board::RTC": 0, "acpi::SMC": 1, "acpi::PSCI": 1,
                  "acpi::CPU_COUNT": 8, "cpu::COUNT": 1, "cpu::ONLINE": 1}
        socket = out / "gdb"
        commands = out / "commands"
        # QEMU changes the supplied tree's PSCI method to HVC. Restore the original SMC tree at entry.
        lines = ["set confirm off", "set architecture aarch64", f"target remote {socket}",
                 f"hbreak *{original:#x}", "continue", f"if $pc != {original:#x} || ($cpsr & 15) != 5",
                 "disconnect", "quit 1", "end", "delete 1"]
        if relocated:
            if phys < dtb + tree.stat().st_size and phys + raw.stat().st_size > dtb:
                raise RuntimeError("relocated Image touches FDT")
            lines.extend([f"restore {raw} binary {phys:#x}", f"set $pc = {phys:#x}", f"set $x0 = {dtb:#x}"])
        lines.extend([f"if $x0 != {dtb:#x}", "disconnect", "quit 1", "end", f"restore {tree} binary {dtb:#x}",
                      f"hbreak *{phys + loader['reset']:#x}"])
        if firmware == "sp0":
            lines.extend(inherited(firmware))
        if reject:
            # Stop on either target. A later reset from inside the kernel does not qualify.
            lines.extend([f"hbreak *{base:#x}", "continue",
                          f'printf "LOADER RESET %d\\n", $pc == {phys + loader["reset"]:#x}', "disconnect"])
        else:
            controller = base + sym[prefix + "interrupts::init"]
            stop = controller if timer else milestone
            if milestone is not None:
                lines.append(f"hbreak *{milestone:#x}")
            lines.extend([*(f"hbreak *{call:#x}" for call in calls), f"thbreak *{controller:#x}",
                          "continue", f'printf "ENTRY %d\\n", $pc == {stop:#x}',
                          f'printf "POOL %d\\n", *(unsigned char*){base + sym["kernel::frames::READY"]:#x}'])
            for name in values:
                kind = "unsigned char" if name in ("acpi::SMC", "acpi::PSCI", "cpu::ONLINE") else "unsigned long long"
                lines.append(f'printf "{name} %llu\\n", (unsigned long long)*({kind}*){base + sym[prefix+name]:#x}')
            if timer:
                # Only after reading the original board values, point the emulated kernel at virt's GIC and PPI.
                lines.extend([f"if $pc != {controller:#x}", "disconnect", "quit 1", "end"])
                for name, value in (("GICD", 0x08000000), ("GICR", 0x080a0000), ("TIMER_PPI", 27)):
                    addr = base + sym[prefix + "board::" + name]
                    lines.append(f"set {{unsigned long long}}{addr:#x} = {value:#x}")
                if firmware in ("split", "physical"):
                    lines.extend(inherited(firmware))
                if stuck:
                    # Give the first wait a read-only RWP value in unused guest RAM instead of the distributor.
                    wait = base + sym[prefix + "interrupts::wait_gic"]
                    lines.extend([f"hbreak *{wait:#x}", "continue",
                                  f"if $pc != {wait:#x} || $x0 != 0x08000000 || ($x1 & 0xffffffff) != 0x80000003 || ($x2 & 0xffffffff) != 0",
                                  "disconnect", "quit 1", "end", "set {unsigned int}0x47ffe000 = 0x80000000",
                                  "set $x0 = 0x47ffe000"])
                if observe:
                    lines.extend(vector_setup(base, sym, prefix, vector))
            if init is not None:
                lines.extend(init.commands(base))
            elif timer:
                lines.append("continue")
                ticks = base + sym[prefix + "interrupts::TICKS"]
                lines.append(f'printf "TICK %d\\n", *(unsigned long long*){ticks:#x} != 0')
                if vector:
                    count = base + sym[prefix + "interrupts::MILESTONE_VECTOR_TICKS"]
                    cond = ">= 10" if timed_loop and vector == "ok" else "== 1" if vector == "one" else "== 0"
                    lines.append(f'printf "COUNT %d\\n", *(unsigned int*){count:#x} {cond}')
                arg = "$x1" if timed_loop else "$x0"
                lines.append(f'printf "DELAY %llu\\n", (unsigned long long){arg}')
            if init is None:
                lines.extend([f'printf "MILESTONE %d\\n", $pc == {milestone:#x}',
                              *([] if observe else ["python import time; milestone_time = time.monotonic()"]),
                              f"if $pc == {milestone:#x}", "continue", "end",
                              'python print("WAIT", time.monotonic() - milestone_time)'])
            lines.extend(['printf "SMC %d\\n", ($pc == ' + " || $pc == ".join(map(hex, calls)) + ") && $x0 == 0x84000009",
                          'printf "MASKED %d\\n", ($cpsr & 0x3c0) == 0x3c0', "disconnect"])
        commands.write_text("\n".join(lines) + "\n")
        cmd = qemu(1, 3) + ["-S", "-kernel", raw, "-dtb", tree, "-serial", "null",
                            "-gdb", f"unix:{socket},server=on,wait=off"]
        if relocated:
            cmd[cmd.index("-m") + 1] = "1280M"
        with sp.Popen(cmd) as guest:
            try:
                deadline = time.monotonic() + 5
                while not socket.exists():
                    if guest.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError("guest unavailable")
                    time.sleep(.02)
                start = time.monotonic()
                debugger = ["gdb-multiarch", "-nx", "-batch", "-x", commands]
                if init is not None and init.hang and not reject:
                    return init.observe_idle(debugger, guest, values)
                log = sp.run(debugger, stdout=sp.PIPE, stderr=sp.STDOUT, text=True, timeout=delay + 23)
                elapsed = time.monotonic() - start
                print(log.stdout)
                log.check_returncode()
                if reject:
                    if "LOADER RESET 1" not in log.stdout.splitlines():
                        raise RuntimeError(f"{reason} reached the kernel or did not reset")
                    print(f"PASS loader reset before kernel entry, Image at {phys:#x}, {reason}")
                    return
                tick = not stuck and vector not in ("none", "fault")
                extra = [] if init is not None else ["MILESTONE 1"]
                if timer and init is None:
                    extra.extend([f"DELAY {delay}", f"TICK {int(tick)}"])
                if vector:
                    extra.append("COUNT 1")
                for line in [*board_checks(values), *extra, "SMC 1", "MASKED 1"]:
                    if line not in log.stdout.splitlines():
                        raise RuntimeError(f"missing {line}")
                wait = float(next(line[5:] for line in log.stdout.splitlines() if line.startswith("WAIT ")))
                if init is not None and wait > delay + 2.5:
                    raise RuntimeError(f"late restart: {wait:.3f} s, expected {delay} s")
                if wait < delay - .5 or elapsed < delay - .5:
                    raise RuntimeError("short milestone")
                print(f"PASS handset tree, Image at {phys:#x}, one of eight CPUs, stopped before SMC in {elapsed:.2f} s")
            finally:
                if guest.poll() is None:
                    guest.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kernel", type=Path)
    parser.add_argument("--package", type=Path, help="test the Image and tree in this local Android v0 package")
    parser.add_argument("--guard", action="store_true", help="also check both sides of the first WLAN reservation")
    parser.add_argument("--initrd-guard", action="store_true", help="simulate firmware ramdisk bounds in /chosen")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--vector", action="store_true", help="test IRQ returns, absent or single PPI, exception and stuck RWP")
    mode.add_argument("--timer", action="store_true", help="run the packaged timer kernel with virt MMIO and a stuck RWP control")
    args = parser.parse_args()
    if (args.timer or args.vector) and not args.package:
        parser.error("--timer and --vector require the exact Android package")
    mode = dict(timer=args.timer, vector="ok" if args.vector else None)
    data = args.package.read_bytes() if args.package is not None else None
    if data is not None:
        print(f"Android v0 package SHA-256 {hashlib.sha256(data).hexdigest()}")
    for address in (0x40080000, 0x80080000, 0x80201000):
        run(args.kernel, address, data, **mode)
    if args.timer or args.vector:
        run(args.kernel, 0x40080000, data, stuck=True, **mode)
    if args.vector:
        for case in ("none", "one", "fault"):
            print(f"Vector control: {case}", flush=True)
            run(args.kernel, 0x40080000, data, vector=case)
        for case in ("sp0", "split", "physical"):
            print(f"Inherited state: {case}", flush=True)
            run(args.kernel, 0x40080000, data, vector="ok", firmware=case)
    if args.guard:
        for offset in (0, 4096):
            run(args.kernel, None, data, edge=offset, **mode)
    if args.initrd_guard:
        for width in (32, 64):
            for offset in (0, -1):
                run(args.kernel, 0x80201000, data, initrd=(offset, width, False), **mode)
        run(args.kernel, 0x80201000, data, initrd=(0, 64, True), **mode)
