#!/usr/bin/env python3
"""A made-up SMEM and a tree that reserves it, for `mind_wcn` in QEMU (100005-MOB-0041).

The layout is Linux's drivers/soc/qcom/smem.c (version 12: a $TOC in the range's last 4 KiB, $PRT partitions of
canary-led items), with invented contents: a global partition holding socinfo (item 137, id 494) and the GLINK
descriptor (478), and an apps-modem partition holding the SMP2P item (435). The tree is the stock tree's shape:
/memory and /reserved-memory/smem_region@88300000, no-map. Usage:
    smem_fixture.py --out DIR [--dtc PATH]   then   qemu_check.py u-boot.bin --dtb DIR/smem.dtb --load DIR/smem.bin@0x88300000
"""
import argparse
import pathlib
import shutil
import struct
import subprocess

BASE, SIZE = 0x88300000, 0x200000


def partition(size, hosts, items):
    """A $PRT partition: the 32-byte header, then each item as a 16-byte canary header and its data."""
    body = b""
    for item, data in items:
        body += struct.pack("<HHIHHI", 0xA5A5, item, len(data), 0, 0, 0) + data
    head = struct.pack("<4sHHIII12x", b"$PRT", hosts[0], hosts[1], size, 32 + len(body), size)
    return (head + body).ljust(size, b"\0")


def smem():
    img = bytearray(SIZE)
    struct.pack_into("<I", img, 64 + 7 * 4, 12 << 16)              # version[7]: 12, partitioned
    struct.pack_into("<III", img, 192, 1, 0x20000, SIZE - 0x20000)  # initialized, free offset, available
    socinfo = struct.pack("<III", 0x0000000F, 494, 0x10000) + bytes(52)
    parts = [(0x1000, 0x8000, (0xFFFE, 0xFFFE), [(137, socinfo), (478, bytes(32))]),
             (0x9000, 0x4000, (0, 1), [(435, bytes(0x48))])]
    toc = SIZE - 0x1000
    struct.pack_into("<4sII", img, toc, b"$TOC", 1, len(parts))
    for i, (off, size, hosts, items) in enumerate(parts):
        struct.pack_into("<IIIHHI", img, toc + 32 + i * 48, off, size, 0, hosts[0], hosts[1], 32)
        img[off:off + size] = partition(size, hosts, items)
    return bytes(img)


DTS = """/dts-v1/;
/ {
	#address-cells = <2>;
	#size-cells = <2>;
	compatible = "linux,dummy-virt";
	chosen { };
	memory@40000000 { device_type = "memory"; reg = <0x0 0x40000000 0x1 0x0>; };
	reserved-memory {
		#address-cells = <2>;
		#size-cells = <2>;
		ranges;
		smem_region@88300000 { no-map; reg = <0x0 0x88300000 0x0 0x200000>; };
	};
};
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", required=True)
    ap.add_argument("--dtc", default=shutil.which("dtc") or str(pathlib.Path.home() / ".cache/mind/jr510-uboot/build/scripts/dtc/dtc"))
    args = ap.parse_args()
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "smem.bin").write_bytes(smem())
    subprocess.run([args.dtc, "-q", "-I", "dts", "-O", "dtb", "-o", str(out / "smem.dtb")], input=DTS, text=True, check=True)
    print(f"{out / 'smem.bin'} {out / 'smem.dtb'}")


if __name__ == "__main__":
    main()
