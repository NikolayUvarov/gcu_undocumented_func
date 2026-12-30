"""Stop the stock kernel just after it consumes the handset tree, before controller access."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

import build
import test_virt_entry


def symbols(elf):
    table = subprocess.check_output(["aarch64-linux-gnu-nm", "-anC", elf], text=True)
    return {name: int(address, 16) for address, name in re.findall(
        r"^([0-9a-f]+) [a-zA-Z] (.+)$", table, re.M)}


def exercise(work, kernel, image, single):
    tree = work / "board.dtb"
    source = "nitrogen-single.dts" if single else "nitrogen-board.dts"
    subprocess.run(["dtc", "-Wno-unit_address_vs_reg", "-I", "dts", "-O", "dtb",
                    "-o", tree, build.HERE / source], check=True)
    sym = symbols(kernel)
    base = symbols(work / "virt")["virt_entry::KERNEL"]
    prefix = "kernel::arch::aarch64::"
    start = base + sym[prefix + "devicetree::init"]
    values = {"board::ENTRY_EL": 1, "board::GIC_VERSION": 3,
              "board::GICD": 0x17a00000, "board::GICR": 0x17b00000,
              "board::TIMER_PPI": 19, "board::UART": 0, "board::RTC": 0,
              "acpi::SMC": 1, "acpi::PSCI": 1, "acpi::CPU_COUNT": 1 if single else 8}
    socket = work / "gdb"
    socket.unlink(missing_ok=True)
    checks = []
    for name in values:
        kind = "unsigned char" if name in ("acpi::SMC", "acpi::PSCI") else "unsigned long long"
        checks.append(f'printf "{name} %llu\\n", (unsigned long long)*({kind}*){base + sym[prefix+name]:#x}')
    commands = work / "commands"
    commands.write_text(f"""set confirm off
set architecture aarch64
target remote {socket}
hbreak *{start:#x}
continue
printf "ENTRY %llu\\n", $pc
if $pc != {start:#x} || $x0 != 0x48000000
  kill
  quit 1
end
restore {tree} binary 0x48000000
set $ret = $x30
hbreak *$ret
continue
printf "PARSED %d %d\\n", $pc == $ret, $x0 & 1
""" + "\n".join(checks) + "\nkill\n")
    with subprocess.Popen(["qemu-system-aarch64", "-machine", "virt,gic-version=3,virtualization=off",
                           "-cpu", "cortex-a53", "-accel", "tcg", "-smp", "1", "-m", "256M",
                           "-nodefaults", "-net", "none", "-display", "none", "-monitor", "none",
                           "-serial", "null", "-S", "-gdb", f"unix:{socket},server=on,wait=off",
                           "-no-reboot", "-kernel", image]) as guest:
        try:
            deadline = time.monotonic() + 5
            while not socket.exists():
                if guest.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("guest unavailable")
                time.sleep(.02)
            log = subprocess.run(["gdb-multiarch", "-nx", "-batch", "-x", commands],
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=12)
            required = [f"ENTRY {start}", "PARSED 1 1"] + [f"{name} {v}" for name, v in values.items()]
            if log.returncode or any(line not in log.stdout.splitlines() for line in required):
                raise RuntimeError(log.stdout)
            print(source, *required)
        finally:
            if guest.poll() is None:
                guest.kill()


def main(kernel):
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        image = test_virt_entry.prepare(kernel, work)
        for single in (False, True):
            exercise(work, kernel, image, single)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
