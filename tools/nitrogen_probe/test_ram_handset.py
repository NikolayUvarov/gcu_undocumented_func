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


def run(kernel, phys, package=None, edge=None, initrd=None, timer=False, stuck=False):
    if stuck and not timer:
        raise ValueError("RWP injection requires the timer trial")
    delay = 30 if stuck else 18 if timer else 12
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        raw = ram_image.prepare(kernel, out, virt=False)
        tree = out / "handset.dtb"
        sp.run(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                "-o", tree, build.HERE / "nitrogen-board.dts"], check=True)
        if package is not None:
            image, dtb = unpack_trial(package, raw.read_bytes(), tree.read_bytes())
            raw.write_bytes(image)
            tree.write_bytes(dtb)
        loader = symbols(out / "ram-loader.elf")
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
        sym = symbols(kernel)
        # LLVM can inline acpi::reset and specialize the delay. Check the actual instruction and elapsed time.
        disasm = sp.check_output(["aarch64-linux-gnu-objdump", "-d", kernel], text=True)
        calls = [base + int(x, 16) for x in re.findall(r"^\s*([a-f0-9]+):\s+d4000003\s+smc", disasm, re.M)]
        if not calls:
            raise RuntimeError("kernel without SMC")
        milestone = base + sym[prefix + "cpu::milestone_reset"]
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
        if reject:
            # Stop on either target. A later reset from inside the kernel does not qualify.
            lines.extend([f"hbreak *{base:#x}", "continue",
                          f'printf "LOADER RESET %d\\n", $pc == {phys + loader["reset"]:#x}', "disconnect"])
        else:
            controller = base + sym[prefix + "interrupts::init"]
            stop = controller if timer else milestone
            lines.extend([f"hbreak *{milestone:#x}",
                          *(f"hbreak *{call:#x}" for call in calls), f"hbreak *{base + sym[prefix + 'interrupts::init']:#x}",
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
                if stuck:
                    # Give the first wait a read-only RWP value in unused guest RAM instead of the distributor.
                    wait = base + sym[prefix + "interrupts::wait_gic"]
                    lines.extend([f"hbreak *{wait:#x}", "continue",
                                  f"if $pc != {wait:#x} || $x0 != 0x08000000 || ($x1 & 0xffffffff) != 0x80000003 || ($x2 & 0xffffffff) != 0",
                                  "disconnect", "quit 1", "end", "set {unsigned int}0x47ffe000 = 0x80000000",
                                  "set $x0 = 0x47ffe000"])
                lines.append("continue")
                ticks = base + sym[prefix + "interrupts::TICKS"]
                lines.append(f'printf "TICK %d\\n", *(unsigned long long*){ticks:#x} != 0')
                # Only the multi-outcome timer build takes seconds in x0.
                lines.append(f'printf "DELAY %llu\\n", (unsigned long long)$x0')
            lines.extend([f'printf "MILESTONE %d\\n", $pc == {milestone:#x}',
                          "python import time; milestone_time = time.monotonic()",
                          f"if $pc == {milestone:#x}", "continue", "end",
                          'python print("WAIT", time.monotonic() - milestone_time)',
                          'printf "SMC %d\\n", ($pc == ' + " || $pc == ".join(map(hex, calls)) + ") && $x0 == 0x84000009",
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
                log = sp.run(["gdb-multiarch", "-nx", "-batch", "-x", commands],
                             stdout=sp.PIPE, stderr=sp.STDOUT, text=True, timeout=delay + 23)
                elapsed = time.monotonic() - start
                print(log.stdout)
                log.check_returncode()
                if reject:
                    if "LOADER RESET 1" not in log.stdout.splitlines():
                        raise RuntimeError(f"{reason} reached the kernel or did not reset")
                    print(f"PASS loader reset before kernel entry, Image at {phys:#x}, {reason}")
                    return
                extra = [f"DELAY {delay}", f"TICK {int(not stuck)}"] if timer else []
                for line in ["ENTRY 1", "MILESTONE 1", *extra, "POOL 1", *(f"{k} {v}" for k, v in values.items()), "SMC 1", "MASKED 1"]:
                    if line not in log.stdout.splitlines():
                        raise RuntimeError(f"missing {line}")
                wait = float(next(line[5:] for line in log.stdout.splitlines() if line.startswith("WAIT ")))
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
    parser.add_argument("--timer", action="store_true", help="run the packaged timer kernel with virt MMIO and a stuck RWP control")
    args = parser.parse_args()
    if args.timer and not args.package:
        parser.error("--timer requires the exact Android package")
    data = args.package.read_bytes() if args.package is not None else None
    if data is not None:
        print(f"Android v0 package SHA-256 {hashlib.sha256(data).hexdigest()}")
    for address in (0x40080000, 0x80080000, 0x80201000):
        run(args.kernel, address, data, timer=args.timer)
    if args.timer:
        run(args.kernel, 0x40080000, data, timer=True, stuck=True)
    if args.guard:
        for offset in (0, 4096):
            run(args.kernel, None, data, edge=offset, timer=args.timer)
    if args.initrd_guard:
        for width in (32, 64):
            for offset in (0, -1):
                run(args.kernel, 0x80201000, data, initrd=(offset, width, False), timer=args.timer)
        run(args.kernel, 0x80201000, data, initrd=(0, 64, True), timer=args.timer)
