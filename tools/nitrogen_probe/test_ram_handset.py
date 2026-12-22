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


def run(kernel, phys, package=None):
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
        relocated = phys != original
        dtb = 0x84000000 if relocated else 0x48000000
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
            if phys + raw.stat().st_size > dtb:
                raise RuntimeError("relocated Image touches FDT")
            lines.extend([f"restore {raw} binary {phys:#x}", f"set $pc = {phys:#x}", f"set $x0 = {dtb:#x}"])
        lines.extend([f"if $x0 != {dtb:#x}", "disconnect", "quit 1", "end", f"restore {tree} binary {dtb:#x}",
                 f"hbreak *{phys + loader['reset']:#x}", f"hbreak *{milestone:#x}",
                 *(f"hbreak *{call:#x}" for call in calls), f"hbreak *{base + sym[prefix + 'interrupts::init']:#x}",
                 "continue", f'printf "MILESTONE %d\\n", $pc == {milestone:#x}',
                 f'printf "POOL %d\\n", *(unsigned char*){base + sym["kernel::frames::READY"]:#x}'])
        for name in values:
            kind = "unsigned char" if name in ("acpi::SMC", "acpi::PSCI", "cpu::ONLINE") else "unsigned long long"
            lines.append(f'printf "{name} %llu\\n", (unsigned long long)*({kind}*){base + sym[prefix+name]:#x}')
        lines.extend([f"if $pc == {milestone:#x}", "continue", "end",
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
                             stdout=sp.PIPE, stderr=sp.STDOUT, text=True, timeout=35)
                elapsed = time.monotonic() - start
                print(log.stdout)
                log.check_returncode()
                for line in ["MILESTONE 1", "POOL 1", *(f"{k} {v}" for k, v in values.items()), "SMC 1", "MASKED 1"]:
                    if line not in log.stdout.splitlines():
                        raise RuntimeError(f"missing {line}")
                if elapsed < 11.5:
                    raise RuntimeError("short milestone")
                print(f"PASS handset tree, Image at {phys:#x}, one of eight CPUs, stopped before SMC in {elapsed:.2f} s")
            finally:
                if guest.poll() is None:
                    guest.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kernel", type=Path)
    parser.add_argument("--package", type=Path, help="test the Image and tree in this local Android v0 package")
    args = parser.parse_args()
    data = args.package.read_bytes() if args.package is not None else None
    if data is not None:
        print(f"Android v0 package SHA-256 {hashlib.sha256(data).hexdigest()}")
    for address in (0x40080000, 0x80080000, 0x80201000):
        run(args.kernel, address, data)
