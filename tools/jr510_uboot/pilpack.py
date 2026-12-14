#!/usr/bin/env python3
"""Packs the POCO C40's modem image for U-Boot's `mind_pil` (100005-MOB-0042): one file to stage over fastboot.

The stock kernel's PIL (Xiaomi's frost-r-oss drivers/soc/qcom/peripheral-loader.c) loads modem.mdt's metadata, then
each loadable segment from modem.bNN at its physical address, and hands the verifier TA the segment list with
modem.sig as the signature header. This script does the reading on LEG9 so U-Boot only copies. The files are the
phone's proprietary firmware: the pack stays on the maintainer's machine (AGENTS.md section 3), never in the repository.

Usage: pilpack.py DIR OUT     (DIR holds modem.mdt, modem.sig, modem.bNN, as in the modem partition's image/)

Layout, little-endian: a 4 KiB head ("MINDPIL1", e_phnum, the segment count, the offsets and sizes of the metadata
and the signature, the region's start and size, then 32-byte segment entries: index, file size, physical address,
memory size, offset), then the metadata, the signature and each segment's bytes, each at a 4 KiB boundary.
"""
import pathlib
import struct
import sys

PT_LOAD = 1
HEAD = 4096


def align(n, a=4096):
    return (n + a - 1) // a * a


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__.split("\n\n")[2])
    src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    mdt = (src / "modem.mdt").read_bytes()
    sig = (src / "modem.sig").read_bytes()
    if mdt[:4] != b"\x7fELF" or mdt[4] != 1:
        sys.exit("modem.mdt is not a 32-bit ELF")
    phoff, = struct.unpack_from("<I", mdt, 28)
    phentsize, phnum = struct.unpack_from("<HH", mdt, 42)
    segs, lo, hi, first_align = [], None, 0, 0
    for i in range(phnum):
        p_type, p_off, p_vaddr, p_paddr, p_filesz, p_memsz, p_flags, p_align = struct.unpack_from(
            "<8I", mdt, phoff + i * phentsize)
        if p_type != PT_LOAD or not p_memsz:
            continue
        data = b""
        if p_filesz:
            data = (src / f"modem.b{i:02d}").read_bytes()
            if len(data) != p_filesz:
                sys.exit(f"modem.b{i:02d}: {len(data)} bytes, its header says {p_filesz}")
        segs.append((i, p_paddr, p_filesz, p_memsz, data))
        if lo is None or p_paddr < lo:
            lo, first_align = p_paddr, p_align
        hi = max(hi, p_paddr + p_memsz)
    hi = align(hi)
    unit = 4 << 20 if first_align >= 4 << 20 else 1 << 20 if first_align >= 1 << 20 else 4096
    region = align(hi - lo, unit)
    body, offs = bytearray(), {}

    def put(key, data):
        offs[key] = HEAD + len(body)
        body.extend(data)
        body.extend(bytes(align(len(body)) - len(body)))

    put("mdt", mdt)
    put("sig", sig)
    for i, *_rest, data in segs:
        put(i, data)
    head = bytearray(HEAD)
    struct.pack_into("<8sIIIIIIQQ", head, 0, b"MINDPIL1", phnum, len(segs), offs["mdt"], len(mdt), offs["sig"],
                     len(sig), lo, region)
    for n, (i, paddr, filesz, memsz, _data) in enumerate(segs):
        struct.pack_into("<IIQQII", head, 64 + n * 32, i, filesz, paddr, memsz, offs[i], 0)
    out.write_bytes(bytes(head) + bytes(body))
    print(f"{out}: {HEAD + len(body)} bytes, {len(segs)} segments of {phnum} headers, region {lo:#x} +{region:#x}")


if __name__ == "__main__":
    main()
