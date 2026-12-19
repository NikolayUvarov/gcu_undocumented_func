#!/usr/bin/env python3
"""Build the Mi Max 3 RAM timer. No phone access."""

import argparse
import gzip
import hashlib
from pathlib import Path
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
PAGE = 4096
OS_VERSION = (10 << 25) | (20 << 4) | 8


def pad(data, alignment):
    return data + bytes(-len(data) % alignment)


def timer(seconds):
    if seconds not in (3, 9):
        raise ValueError("select the 3 or 9 second trial")
    with tempfile.TemporaryDirectory() as tmp:
        obj = Path(tmp) / "timer.o"
        out = Path(tmp) / "Image"
        subprocess.run(["aarch64-linux-gnu-as", "--defsym", f"WAIT_SECONDS={seconds}",
                        "-o", obj, HERE / "timer.S"], check=True)
        elf = Path(tmp) / "timer.elf"
        subprocess.run(["aarch64-linux-gnu-ld", "-Ttext=0", "-o", elf, obj], check=True)
        subprocess.run(["aarch64-linux-gnu-objcopy", "-O", "binary", "-j", ".text", elf, out], check=True)
        return out.read_bytes()


def boot_image(seconds):
    tree = subprocess.check_output(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                                    HERE / "nitrogen.dts"])
    kernel = gzip.compress(timer(seconds), mtime=0) + tree
    # An empty newc archive, with no executable or filesystem payload.
    fields = (0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 11, 0)
    trailer = b"070701" + b"".join(b"%08x" % n for n in fields) + b"TRAILER!!!\0"
    ramdisk = gzip.compress(pad(trailer, 512), mtime=0)
    # The v0 identifier covers each section followed by its unpadded size.
    ident = hashlib.sha1(usedforsecurity=False)
    for section in (kernel, ramdisk, b""):
        ident.update(section)
        ident.update(struct.pack("<I", len(section)))
    header = struct.pack("<8s10I16s512s32s1024s", b"ANDROID!", len(kernel), 0x8000,
                         len(ramdisk), 0x1000000, 0, 0xf00000, 0x100, PAGE, 0, OS_VERSION,
                         b"", b"androidboot.hardware=qcom", ident.digest(), b"")
    return pad(header, PAGE) + pad(kernel, PAGE) + pad(ramdisk, PAGE)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    images = {n: boot_image(n) for n in (3, 9)}
    args.out.mkdir(parents=True, exist_ok=False)
    for seconds, image in images.items():
        path = args.out / f"nitrogen-ram-{seconds}s.img"
        path.write_bytes(image)
        print(hashlib.sha256(image).hexdigest(), path.name)


if __name__ == "__main__":
    main()
