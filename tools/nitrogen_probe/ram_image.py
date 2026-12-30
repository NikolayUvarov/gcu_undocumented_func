"""Build a self-contained trial Image. No device access or persistent install path."""
from pathlib import Path
import struct
import subprocess as sp

import build

ROOT = build.HERE.parent.parent
SRC = ROOT / "bootloader/src"
TARGET = "aarch64-unknown-none-softfloat"


def prepare(kernel, out, *, virt=True, smp=False, ram_init=False):
    if ram_init and (virt or smp):
        raise ValueError("the 57 s RAM trial requires the one-CPU handset Image")
    trial = ["--cfg", "ram_trial"] if ram_init else []
    if smp and not virt:
        raise ValueError("multiple CPUs are for QEMU only")
    init = out / "ram-init.elf"
    rust = ["rustc", "--edition=2021", "--target", TARGET, "-Cpanic=abort", "-Crelocation-model=pic"]
    sp.run(rust + ["-Copt-level=2", "-Clink-arg=-T" + str(ROOT / "app/linker.ld"), "-Clink-arg=-pie",
                   "-Clink-arg=-zmax-page-size=4096", "-Clink-arg=--no-dynamic-linker",
                   "-Clink-arg=-znotext", *trial, build.HERE / "ram_init.rs", "-o", init], check=True)
    env = build.kernel_env(out, kernel.read_bytes())
    env["NITROGEN_INIT"] = str(init)
    elf, image = out / "ram-loader.elf", out / "Image"
    sp.run(rust + ["-Copt-level=s", "-Ccodegen-units=1", "-Clto=yes", "-Clink-arg=-pie",
                   "-Clink-arg=--no-dynamic-linker", "-Clink-arg=-zmax-page-size=4096",
                   "-Clink-arg=-T" + str(SRC / "android.ld"), *(["--cfg", "virt"] if virt else []),
                   *(["--cfg", "virt_smp"] if smp else []), *trial, "-o", elf, SRC / "android.rs"], env=env, check=True)
    sp.run(["aarch64-linux-gnu-objcopy", "-O", "binary", elf, image], check=True)
    with image.open("rb") as f:
        header = f.read(64)
    if (header[56:60] != b"ARM\x64" or struct.unpack_from("<QQQ", header, 8) !=
            (0x80000, image.stat().st_size, 0xa)):
        raise ValueError("invalid Image header or incomplete workspace")
    return image
