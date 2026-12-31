"""Check the POCO C40 loudspeaker description with the loader's own code, offline."""
import argparse
from hashlib import sha256
from pathlib import Path
from struct import unpack_from
import subprocess
from tempfile import TemporaryDirectory

from poco_otg import DTBO, VENDOR, selection, verified

DSP = "99d8525f806ef3d92dd86ccb446621c447cbc6bece43c8f0e03d3631854b1c27"
PARTS = {
    "adsp.bin": (14317684, "8e0653e8b70310836806989a276b21f79fc4d13676490f958ce5b6fdaeb4c100"),
    "adsp.lma": (43008, "767d1df053a4e5f283e146f7fc3f2875f72332065f88ad2193bbf7b02628b47e"),
    "adsp.sig": (4096, "8748c421f8f5ec86f91f8cad4c06b9350ae2887020b5936cac6229803aca09ce"),
}


# The four windows in the verified jlq,adsp-loader node. This grants no access to them.
WINDOWS = ((0x34000000, 0x20000), (0x34080000, 0x40000), (0x33080000, 0x40000), (0x95400000, 0x2800000))


def inspect_segments(data):
    if len(data) < 52 or data[:7] != b"\x7fELF\x01\x01\x01":
        raise ValueError("expected little-endian ELF32")
    kind, machine, version, entry, table = unpack_from("<HHIII", data, 16)
    size, count = unpack_from("<HH", data, 42)
    if (kind, machine, version, entry) != (2, 94, 1, 0x34000000) or size != 32 or table + count * size > len(data):
        raise ValueError("unexpected DSP program table")
    spans, overlaps = [], []
    for index in range(count):
        tag, offset, _, address, length, room, flags, _ = unpack_from("<8I", data, table + index * size)
        if tag != 1:
            continue
        if not room or length > room or offset + length > len(data):
            raise ValueError("invalid load extent")
        if not any(base <= address and address + room <= base + limit for base, limit in WINDOWS):
            raise ValueError("load outside the described windows")
        for a, b, _, _, prior in spans:
            if a < address + room and address < b:
                overlaps.append((prior, index, max(a, address), min(b, address + room)))
        spans.append((address, address + room, address + length, flags, index))
    if not any(a <= entry < end and flags & 1 for a, _, end, flags, _ in spans):
        raise ValueError("DSP entry outside executable data")
    return len(spans), overlaps


def check_dsp(image):
    verified(image, 15894016, DSP)
    for name, (size, digest) in PARTS.items():
        data = subprocess.check_output(["mtype", "-i", image, "::/image/" + name], timeout=15)
        if len(data) != size or sha256(data).hexdigest() != digest:
            raise ValueError("unexpected firmware member: " + name)
        if name == "adsp.bin":
            count, overlaps = inspect_segments(data)
            print(count, "load segments in the four described windows")
            if overlaps != [(25, 28, 0x96462310, 0x9646D228)]:
                raise ValueError("unrecognized DSP layout")
            print("BLOCKED: PT_LOAD 25 and 28 overlap in physical memory, no direct loading")
        print(name, size, "bytes verified")


def check_board(images, indices, work):
    table = verified(images / "dtbo.img", 25165824, DTBO)
    vendor = verified(images / "vendor_boot.img", 100663296, VENDOR)
    entries = selection(indices)
    with TemporaryDirectory() as tmp:
        base = Path(tmp) / "base"
        base.write_bytes(vendor[42844160:42844160 + 255480])
        parts = []
        for entry in entries:
            size, offset = unpack_from(">II", table, 32 + entry * 32)
            part = Path(tmp) / str(entry)
            part.write_bytes(table[offset:offset + size])
            parts.append(part)
        merged = Path(tmp) / "merged"
        tools = work / "build/scripts/dtc"
        subprocess.run([tools / "fdtoverlay", "-i", base, "-o", merged, *parts], check=True)
        test = Path(tmp) / "test"
        subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-I", work / "src/scripts/dtc/libfdt",
                        Path(__file__).with_name("test_speaker.c"), *sorted((tools / "libfdt").glob("*.o")),
                        "-o", test], check=True)
        subprocess.run([test], check=True)
        subprocess.run([test, base, "unknown"], check=True)
        print("Selected OEM overlays", indices, flush=True)
        subprocess.run([test, merged, "aw87xxx" if entries[0] == 16 else "sia8152"], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("images", type=Path, help="local RGFRUXM images directory")
    parser.add_argument("indices", help="androidboot.dtbo_idx from this phone")
    parser.add_argument("--work", type=Path, default=Path.home() / ".cache/mind/jr510-uboot")
    parser.add_argument("--dsp", type=Path, help="also check the stock FAT image with mtools")
    args = parser.parse_args()
    check_board(args.images, args.indices, args.work)
    if args.dsp:
        check_dsp(args.dsp)
