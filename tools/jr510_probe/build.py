#!/usr/bin/env python3
"""Builds the JR510 first-light probe for `fastboot boot` on the POCO C40 (100005-MOB-0027).

One position-independent arm64 Image, gzip'd as the stock kernel is, in an Android boot image
with header v3 (page 4096), as frost's boot partition has. The bootloader keeps the flashed
vendor_boot and its DTB; the probe reads that DTB from x0 and the scanout from the Mali-D32.
"""
import argparse
import gzip
import hashlib
import io
import pathlib
import struct
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
SRC = HERE / "src"
FONT_DIR = HERE.parent / "mt6737_probe" / "src"

PAGE_SIZE = 4096
# Android 11, security patch 2024-02: the phone's own (ro.build.version.security_patch).
OS_VERSION = (11 << 25) | (((2024 - 2000) << 4) | 2)

CROSS = "aarch64-linux-gnu-"
CFLAGS = [
    "-O2", "-Wall", "-Wextra", "-ffreestanding", "-fno-builtin", "-fno-stack-protector",
    "-fno-unwind-tables", "-fno-asynchronous-unwind-tables", "-nostdlib", "-nostartfiles", "-static",
    "-Wl,--build-id=none", "-Wl,-z,noexecstack", "-Wl,--no-warn-rwx-segments", "-mgeneral-regs-only", "-mstrict-align",
    "-fpie", "-no-pie", "-mcmodel=small", "-fvisibility=hidden",
]


def run(cmd):
    subprocess.run(cmd, check=True)


def link(work, base, defines):
    """Compiles and links the probe at `base`; returns the flat binary."""
    tag = f"{base:x}"
    ld = work / f"probe-{tag}.ld"
    ld.write_text((SRC / "probe.ld").read_text().replace("LOAD_ADDR", hex(base)))
    elf = work / f"probe-{tag}.elf"
    binf = work / f"probe-{tag}.bin"
    dflags = [f"-D{k}={v}" for k, v in defines.items()]
    run([CROSS + "gcc", *CFLAGS, *dflags, "-I", str(FONT_DIR), "-T", str(ld), "-o", str(elf),
         str(SRC / "start.S"), str(SRC / "probe.c"), "-lgcc"])
    run([CROSS + "objcopy", "-O", "binary", "-R", ".bss", str(elf), str(binf)])
    return elf, binf.read_bytes()


def build_image(work, defines=None):
    """The arm64 Image; linked at two bases, it must come out the same, which proves it position-independent."""
    defines = defines or {}
    _, a = link(work, 0, defines)
    elf, b = link(work, 0x10000000, defines)
    if a != b:
        sys.exit("probe is not position-independent: the images linked at 0 and 0x10000000 differ")
    if a[0x38:0x3C] != b"ARM\x64":
        sys.exit("no arm64 Image magic")
    return elf, a


def empty_ramdisk():
    """A gzip'd newc cpio holding only its trailer."""
    name = b"TRAILER!!!\0"
    hdr = b"070701" + b"".join(b"%08X" % v for v in (0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, len(name), 0))
    body = hdr + name
    body += b"\0" * (-len(body) % 4)
    body += b"\0" * (-len(body) % 512)
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as g:
        g.write(body)
    return out.getvalue()


def boot_img_v3(kernel, ramdisk, cmdline=b""):
    """Android boot image header v3: magic, kernel and ramdisk sizes, os_version, header size, version 3, cmdline."""
    hdr = struct.pack("<8sIIII4II", b"ANDROID!", len(kernel), len(ramdisk), OS_VERSION, 1580, 0, 0, 0, 0, 3)
    hdr += cmdline.ljust(1536, b"\0")
    assert len(hdr) == 1580

    def page(b):
        return b + b"\0" * (-len(b) % PAGE_SIZE)

    return page(hdr) + page(kernel) + page(ramdisk)


def build(out, defines=None):
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    work = out / "work"
    work.mkdir(exist_ok=True)
    _, image = build_image(work, defines)
    (out / "probe-Image").write_bytes(image)
    kernel = gzip.compress(image, mtime=0)
    img = boot_img_v3(kernel, empty_ramdisk())
    (out / "probe-jr510.img").write_bytes(img)
    return {"probe-Image": image, "probe-jr510.img": img}


def wrap(out, image_path, name):
    """Wraps another arm64 Image (U-Boot, tools/jr510_uboot) the same way: gzip'd, header v3, empty ramdisk."""
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    image = pathlib.Path(image_path).read_bytes()
    if image[0x38:0x3C] != b"ARM\x64":
        sys.exit(f"{image_path}: no arm64 Image magic")
    img = boot_img_v3(gzip.compress(image, mtime=0), empty_ramdisk())
    (out / name).write_bytes(img)
    return {name: img}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default="/tmp/jr510-probe")
    ap.add_argument("--uboot", help="wrap this u-boot.bin into uboot-jr510.img instead of building the probe")
    args = ap.parse_args()
    made = wrap(args.out, args.uboot, "uboot-jr510.img") if args.uboot else build(args.out)
    for name, data in made.items():
        print(f"{hashlib.sha256(data).hexdigest()}  {len(data):8d}  {pathlib.Path(args.out) / name}")


if __name__ == "__main__":
    main()
