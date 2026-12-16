#!/usr/bin/env python3
"""100005-MOB-0071. Run after the aarch64 build, from the integration tree only."""
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
import qemu_smoke as q  # noqa: E402


def main():
    q.IMAGE, q.BOOT_EFI = "aarch64_root", "EFI/BOOT/BOOTAA64.EFI"
    q.BOOT_DRIVE, q.BOOT_DRIVER = "VIRTIO", "virtio_blk"
    args = SimpleNamespace(arch="aarch64", cpus=4, qemu="qemu-system-aarch64",
                           aavmf_code="/usr/share/AAVMF/AAVMF_CODE.fd", aavmf_vars="/usr/share/AAVMF/AAVMF_VARS.fd")
    source = ROOT / q.IMAGE
    target = "aarch64-unknown-none-softfloat"
    with tempfile.TemporaryDirectory(prefix="smoke-panel-", dir=source) as tmp, tempfile.TemporaryDirectory() as build:
        disk = Path(tmp)
        (disk / "EFI/BOOT").mkdir(parents=True)
        for name in [*(p.name for p in source.glob("*.elf")), q.BOOT_EFI]:
            shutil.copyfile(source / name, disk / name)
        shutil.copytree(source / "voice", disk / "voice")
        for package in ("compositor", "wm"):
            subprocess.run(["cargo", "build", "--release", "--locked", "--offline", "--target", target,
                            "--target-dir", build, "--features", "panel-test"], cwd=ROOT / package, check=True)
            shutil.copyfile(Path(build) / target / "release" / package, disk / (package + ".elf"))
        (disk / "data").mkdir()
        (disk / "data/wm.conf").write_text(q.REEF_CONF + "; aquarium-intelligence = on\n")
        q.sign_manifest.sign_volume(disk)
        vm = q.VM(args, disk.relative_to(ROOT).as_posix())
        try:
            start = len(vm.log)
            vm.send("wm\n")
            vm.logged("[WM] PANEL TEST REPORT DENIED", start)
            vm.logged("[WM] AQUARIUM HELD WHILE PANEL OFF AT", start)
            vm.logged("[WM] AQUARIUM RESUMED WITHOUT CATCH-UP AT", start, timeout=110)
            text = q.ANSI.sub("", vm.log[start:]).replace("\r", "")
            samples = [list(map(int, row.split())) for row in re.findall(r"\[WM\] PANEL TEST (\d+(?: \d+){7})", text)]
            print("Held, uptime, seed, steps, frames, decisions, dropped ms, digest", samples)
            assert len(samples) == 2, text[-1500:]
            before, after = samples
            assert (before[0], after[0]) == (1, 0) and after[1] - before[1] >= 60000
            assert before[2] == 2026 and all(before[3:6]) and before[2:] == after[2:]
        finally:
            vm.close()


if __name__ == "__main__":
    main()
