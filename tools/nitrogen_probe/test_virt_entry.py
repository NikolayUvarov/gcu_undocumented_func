"""Run only on QEMU virt, using the regular MIND kernel and the busy fixture."""
from pathlib import Path
import subprocess
import sys
import tempfile

import build

ROOT = build.HERE.parent.parent
TARGET = "aarch64-unknown-none-softfloat"


def prepare(kernel, out):
    fixture = out / "busy.elf"
    subprocess.run(["rustc", "--edition=2021", "--target", TARGET, "--crate-type", "bin",
                    "-Copt-level=2", "-Cpanic=abort", "-Crelocation-model=pic",
                    "-Clink-arg=-T" + str(ROOT / "app/linker.ld"), "-Clink-arg=-pie",
                    "-Clink-arg=-zmax-page-size=4096", "-Clink-arg=--no-dynamic-linker",
                    "-Clink-arg=-znotext", ROOT / "tests/busy_app.rs", "-o", fixture], check=True)
    env = build.kernel_env(out, kernel.read_bytes())
    env["NITROGEN_INIT"] = str(fixture)
    elf = out / "virt"
    subprocess.run(["rustc", "--edition=2021", "--target", TARGET, "-Copt-level=s",
                    "-Cpanic=abort", "-Ccodegen-units=1", "-Clto=yes", "-Crelocation-model=pic",
                    "-Clink-arg=-no-pie", "-Clink-arg=-T" + str(build.HERE / "virt_entry.ld"),
                    "-o", elf, build.HERE / "virt_entry.rs"], env=env, check=True)
    image = out / "Image"
    subprocess.run(["aarch64-linux-gnu-objcopy", "-O", "binary", elf, image], check=True)
    return image


def run(kernel):
    with tempfile.TemporaryDirectory() as tmp:
        image = prepare(kernel, Path(tmp))
        log = Path(tmp) / "serial"
        try:
            subprocess.run(["qemu-system-aarch64", "-machine", "virt,gic-version=3,virtualization=off",
                            "-cpu", "cortex-a53", "-accel", "tcg", "-smp", "1", "-m", "256M",
                            "-nodefaults", "-net", "none", "-display", "none", "-monitor", "none",
                            "-serial", f"file:{log}", "-no-reboot", "-kernel", image], check=True, timeout=22)
        finally:
            output = log.read_text(errors="replace") if log.exists() else ""
            print(output)
        cursor = 0
        for marker in ("BOARD FROM THE DEVICE TREE: GICV3", "ENTERED AT EL1", "SLOT A ON TRIAL",
                       "INIT STARTED", "BUSY FIXTURE: NO WAIT/YIELD CALLS", "NOT CONFIRMED IN 5 S: RESTARTING",
                       "REBOOT VIA PSCI SYSTEM_RESET"):
            cursor = output.index(marker, cursor) + len(marker)
        if "KERNEL PANIC" in output or "KERNEL STOPPED" in output:
            raise RuntimeError("kernel failed")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
