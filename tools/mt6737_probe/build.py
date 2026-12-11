#!/usr/bin/env python3
"""Builds the MT6737 first-light probe images for `fastboot boot` (100005-MOB-0026).

Three Android boot images (header v0, page 2048), at the addresses this tablet's LK uses:
  probe-a32.img      AArch32 zImage with an appended DTB; paints blue.
  probe-a64.img      arm64 Image.gz with an appended DTB and bootopt 64; paints green.
  probe-a32to64.img  AArch32 zImage stub that asks the secure monitor for AArch64; green if it works.
With --uboot, also:
  uboot-a32to64.img  the same stub with U-Boot (tools/mt6737_uboot) as its AArch64 payload at UBOOT_LOAD.
"""
import argparse
import gzip
import hashlib
import json
import os
import pathlib
import shutil
import struct
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
SRC = HERE / "src"

# The K37MV1 layout (base 0x40000000): kernel +0x8000 (+0x80000 for arm64), ramdisk +0x04000000, tags +0x0E000000.
KERNEL_A32 = 0x40008000
KERNEL_A64 = 0x40080000
# U-Boot's CONFIG_TEXT_BASE in tools/mt6737_uboot: past the stub, which carries it, and below LK (0x41E00000).
UBOOT_LOAD = 0x40200000
# LK's framebuffer on the tablet (atag,videolfb, 2026-12-12): the trampoline paints its mark there before any tree is read.
FB_DEFAULT = 0xBF210000
RAMDISK_ADDR = 0x44000000
SECOND_ADDR = 0x40F00000
TAGS_ADDR = 0x4E000000
PAGE_SIZE = 2048

# Where each variant keeps its bss and stack, away from LK (0x41E00000) and the download buffer (0x45000000).
A32_BSS, A32_STACK = 0x40600000, 0x40700000
A64_BSS, A64_STACK = 0x40A00000, 0x40B00000

BOOTOPT_32 = "bootopt=64S3,32N2,32N2"
BOOTOPT_64 = "bootopt=64S3,32N2,64N2"

CROSS_A32 = os.environ.get("CROSS_A32", "arm-none-eabi-")
CROSS_A64 = os.environ.get("CROSS_A64", "aarch64-linux-gnu-")

COMMON_CFLAGS = [
    "-O2", "-Wall", "-Wextra", "-ffreestanding", "-fno-builtin", "-fno-stack-protector",
    "-fno-unwind-tables", "-fno-asynchronous-unwind-tables", "-nostdlib", "-nostartfiles", "-static",
    "-Wl,--build-id=none", "-Wl,-z,noexecstack",
]
A32_CFLAGS = ["-marm", "-march=armv7-a", "-mfloat-abi=soft", "-mno-unaligned-access", "-fno-pic"]
A64_CFLAGS = ["-mgeneral-regs-only", "-mstrict-align", "-fno-pie", "-no-pie"]


def run(cmd):
    subprocess.run(cmd, check=True)


def linker_script(out, load, bss):
    text = (SRC / "probe.ld").read_text()
    text = text.replace("LOAD_ADDR", hex(load)).replace("BSS_ADDR", hex(bss))
    out.write_text(text)
    return out


def compile_variant(work, name, cross, cflags, start, load, bss, defines):
    """Compiles start code and probe.c into an ELF and a flat binary at `load`."""
    ld = linker_script(work / f"{name}.ld", load, bss)
    elf = work / f"{name}.elf"
    binf = work / f"{name}.bin"
    dflags = [f"-D{k}={v}" for k, v in defines.items()]
    run([cross + "gcc", *COMMON_CFLAGS, *cflags, *dflags, "-T", str(ld), "-o", str(elf),
         str(SRC / start), str(SRC / "probe.c"), "-lgcc"])
    run([cross + "objcopy", "-O", "binary", str(elf), str(binf)])
    return elf, binf.read_bytes()


def symbol(cross, elf, name):
    out = subprocess.run([cross + "nm", str(elf)], check=True, capture_output=True, text=True).stdout
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[2] == name:
            return int(parts[0], 16)
    raise KeyError(name)


def fdt(nodes):
    """Writes a flattened device tree (v17) from {path: {prop: bytes}} with one level under the root."""
    strings = bytearray()
    offsets = {}

    def name_off(name):
        if name not in offsets:
            offsets[name] = len(strings)
            strings.extend(name.encode() + b"\0")
        return offsets[name]

    def pad4(b):
        return b + b"\0" * (-len(b) % 4)

    struct_blk = bytearray()

    def begin(name):
        struct_blk.extend(struct.pack(">I", 1) + pad4(name.encode() + b"\0"))

    def prop(name, value):
        struct_blk.extend(struct.pack(">III", 3, len(value), name_off(name)) + pad4(value))

    begin("")
    for k, v in nodes[""].items():
        prop(k, v)
    for path, props in nodes.items():
        if path == "":
            continue
        begin(path)
        for k, v in props.items():
            prop(k, v)
        struct_blk.extend(struct.pack(">I", 2))
    struct_blk.extend(struct.pack(">I", 2))
    struct_blk.extend(struct.pack(">I", 9))

    off_rsv = 40
    off_struct = off_rsv + 16
    off_strings = off_struct + len(struct_blk)
    total = off_strings + len(strings)
    header = struct.pack(">10I", 0xD00DFEED, total, off_struct, off_strings, off_rsv, 17, 16, 0,
                         len(strings), len(struct_blk))
    return header + b"\0" * 16 + bytes(struct_blk) + bytes(strings)


def u32s(*vals):
    return b"".join(struct.pack(">I", v) for v in vals)


def cstr(s):
    return s.encode() + b"\0"


def appended_dtb():
    """The DTB LK needs after the kernel: /chosen and /memory, which LK fills in."""
    return fdt({
        "": {"#address-cells": u32s(2), "#size-cells": u32s(2),
             "compatible": cstr("mediatek,mt6735"), "model": cstr("MIND MT6737 probe")},
        "chosen": {"bootargs": cstr("")},
        "memory": {"device_type": cstr("memory"), "reg": u32s(0, 0x40000000, 0, 0x80000000)},
    })


def videolfb(fb_base, found, fps, vram, name):
    """LK mt6735's atag,videolfb: u64 fb_base, u32 islcmfound, fps, vram (native little-endian), then the name."""
    return struct.pack("<QIII", fb_base, found, fps, vram) + cstr(name)


def test_dtb(fb_base, vram):
    """A DTB shaped like what LK passes, for the emulator check."""
    return fdt({
        "": {"#address-cells": u32s(2), "#size-cells": u32s(2), "compatible": cstr("mediatek,mt6735")},
        "chosen": {"bootargs": cstr("console=tty0 lcm=1-test_lcm fps=6000 vram=14352384"),
                   "atag,videolfb": videolfb(fb_base, 1, 6000, vram, "test_lcm")},
        "memory": {"device_type": cstr("memory"), "reg": u32s(0, 0x40000000, 0, fb_base - 0x40000000)},
    })


def empty_ramdisk():
    """A gzip'd newc cpio with only its trailer: a well-formed ramdisk that holds nothing."""
    name = b"TRAILER!!!\0"
    hdr = b"070701" + b"".join(b"%08X" % v for v in (0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, len(name), 0))
    body = hdr + name
    body += b"\0" * (-len(body) % 4)
    body += b"\0" * (-len(body) % 512)
    return gzip.compress(body, mtime=0)


def bootimg(kernel, ramdisk, kernel_addr, cmdline, name):
    """An Android boot image, header v0, as AOSP's mkbootimg writes it."""
    sha = hashlib.sha1()
    for blob in (kernel, ramdisk, b""):
        sha.update(blob)
        sha.update(struct.pack("<I", len(blob)))
    ident = sha.digest() + b"\0" * 12
    hdr = struct.pack("<8s10I16s512s32s1024s", b"ANDROID!", len(kernel), kernel_addr, len(ramdisk),
                      RAMDISK_ADDR, 0, SECOND_ADDR, TAGS_ADDR, PAGE_SIZE, 0, 0, name.encode(),
                      cmdline.encode(), ident, b"")

    def page(b):
        return b + b"\0" * (-len(b) % PAGE_SIZE)

    return page(hdr) + page(kernel) + page(ramdisk)


def zimage_end(image):
    start, end = struct.unpack_from("<II", image, 0x28)
    return end - start


def build(out, qemu_dtb=None, uboot=None):
    """Builds every image into `out`; with qemu_dtb, A32 code falls back to that DTB address when r2 is 0.

    With uboot (a u-boot.bin linked at UBOOT_LOAD), the stub carrying it is built too."""
    out.mkdir(parents=True, exist_ok=True)
    work = out / "work"
    if work.exists():
        shutil.rmtree(work)
    work.mkdir()

    a64_defs = {"STACK_TOP": hex(A64_STACK)}
    a64_elf, a64 = compile_variant(work, "payload-a64", CROSS_A64, A64_CFLAGS, "start_a64.S",
                                   KERNEL_A64, A64_BSS, a64_defs)
    assert struct.unpack_from("<I", a64, 0x38)[0] == 0x644D5241, "arm64 magic"
    (work / "payload-a64.bin").write_bytes(a64)

    a32_defs = {"VARIANT": 1, "STACK_TOP": hex(A32_STACK)}
    stub_defs = {"VARIANT": 3, "STACK_TOP": hex(A32_STACK), "A64_LOAD": hex(KERNEL_A64),
                 "PAYLOAD": '"%s"' % (work / "payload-a64.bin"), "PAYLOAD_NAME": '"PROBE"'}
    if qemu_dtb:
        a32_defs["QEMU_TEST_DTB"] = hex(qemu_dtb)
        stub_defs["QEMU_TEST_DTB"] = hex(qemu_dtb)
    a32_elf, a32 = compile_variant(work, "probe-a32", CROSS_A32, A32_CFLAGS, "start_a32.S",
                                   KERNEL_A32, A32_BSS, a32_defs)
    stub_elf, stub = compile_variant(work, "probe-a32to64", CROSS_A32, A32_CFLAGS, "start_a32.S",
                                     KERNEL_A32, A32_BSS, stub_defs)
    for img, elf in ((a32, a32_elf), (stub, stub_elf)):
        assert zimage_end(img) == len(img), "zImage end must be the file size, where LK looks for the DTB"
        assert symbol(CROSS_A32, elf, "__bss_start") >= KERNEL_A32 + len(img)
    assert KERNEL_A32 + len(stub) <= KERNEL_A64, "the stub must not overlap the place it copies the A64 code to"

    uboot_stub = None
    if uboot:
        ub = pathlib.Path(uboot).read_bytes()
        assert struct.unpack_from("<I", ub, 0)[0] >> 26 == 0b000101, "U-Boot must start with an A64 branch"
        (work / "u-boot.bin").write_bytes(ub + b"\0" * (-len(ub) % 4))
        # The secure monitor enters at KERNEL_A64, where the probe's A64 code ran on the tablet; the trampoline there
        # paints mark 1 and jumps to U-Boot.
        tramp_elf = work / "tramp-a64.elf"
        mark1 = FB_DEFAULT + (1180 * 800 + 16 + 88 * 1) * 4
        run([CROSS_A64 + "gcc", *COMMON_CFLAGS, *A64_CFLAGS, f"-DMARK1_ADDR={hex(mark1)}",
             f"-DPAYLOAD_ENTRY={hex(UBOOT_LOAD)}", f"-Wl,-Ttext={hex(KERNEL_A64)}", "-o", str(tramp_elf),
             str(SRC / "tramp_a64.S")])
        run([CROSS_A64 + "objcopy", "-O", "binary", str(tramp_elf), str(work / "tramp-a64.bin")])
        ub_defs = {"VARIANT": 3, "STACK_TOP": hex(A32_STACK), "A64_LOAD": hex(UBOOT_LOAD),
                   "PAYLOAD": '"%s"' % (work / "u-boot.bin"), "PAYLOAD_NAME": '"U-BOOT"',
                   "TRAMP_LOAD": hex(KERNEL_A64), "TRAMP": '"%s"' % (work / "tramp-a64.bin")}
        if qemu_dtb:
            ub_defs["QEMU_TEST_DTB"] = hex(qemu_dtb)
        ub_elf, uboot_stub = compile_variant(work, "uboot-a32to64", CROSS_A32, A32_CFLAGS, "start_a32.S",
                                             KERNEL_A32, A32_BSS, ub_defs)
        assert zimage_end(uboot_stub) == len(uboot_stub)
        assert symbol(CROSS_A32, ub_elf, "__bss_start") >= KERNEL_A32 + len(uboot_stub)
        assert KERNEL_A32 + len(uboot_stub) <= UBOOT_LOAD, "the stub must not overlap where it copies U-Boot to"
        # The trampoline lands inside the stub's copy of U-Boot, already copied by then: not on code or on itself.
        tramp_len = (work / "tramp-a64.bin").stat().st_size
        assert symbol(CROSS_A32, ub_elf, "a64_payload") <= KERNEL_A64, "the stub's code must end before the trampoline"
        assert symbol(CROSS_A32, ub_elf, "tramp") >= KERNEL_A64 + tramp_len, "the trampoline must not land on itself"
        assert UBOOT_LOAD + len(ub) <= A32_BSS, "U-Boot must not overlap the stub's bss and stack"

    dtb = appended_dtb()
    ramdisk = empty_ramdisk()
    a64_gz = gzip.compress(a64, mtime=0)
    images = {
        "probe-a32.img": bootimg(a32 + dtb, ramdisk, KERNEL_A32, BOOTOPT_32 + " mind_probe=a32", "mind-probe-a32"),
        "probe-a64.img": bootimg(a64_gz + dtb, ramdisk, KERNEL_A64, BOOTOPT_64 + " mind_probe=a64", "mind-probe-a64"),
        "probe-a32to64.img": bootimg(stub + dtb, ramdisk, KERNEL_A32, BOOTOPT_32 + " mind_probe=a32to64",
                                     "mind-probe-stub"),
    }
    if uboot_stub is not None:
        images["uboot-a32to64.img"] = bootimg(uboot_stub + dtb, ramdisk, KERNEL_A32,
                                              BOOTOPT_32 + " mind_probe=uboot", "mind-uboot-stub")
    manifest = {"addresses": {"kernel_a32": hex(KERNEL_A32), "kernel_a64": hex(KERNEL_A64), "uboot": hex(UBOOT_LOAD),
                              "ramdisk": hex(RAMDISK_ADDR), "tags": hex(TAGS_ADDR), "page_size": PAGE_SIZE},
                "toolchains": {}, "images": {}}
    for cross in (CROSS_A32, CROSS_A64):
        ver = subprocess.run([cross + "gcc", "--version"], check=True, capture_output=True, text=True)
        manifest["toolchains"][cross + "gcc"] = ver.stdout.splitlines()[0]
    for name, blob in images.items():
        (out / name).write_bytes(blob)
        manifest["images"][name] = {"size": len(blob), "sha256": hashlib.sha256(blob).hexdigest()}
    (out / "test.dtb").write_bytes(test_dtb(0xB0000000, 0xDB0000))
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    return manifest


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True, type=pathlib.Path, help="output directory")
    ap.add_argument("--uboot", type=pathlib.Path, help="u-boot.bin from tools/mt6737_uboot/build.sh, for uboot-a32to64.img")
    args = ap.parse_args()
    manifest = build(args.out, uboot=args.uboot)
    json.dump(manifest, sys.stdout, indent=2)
    print()


if __name__ == "__main__":
    main()
