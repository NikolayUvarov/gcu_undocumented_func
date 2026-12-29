#!/usr/bin/env python3
"""Read-only comparison of the paired frost FAT16 radio files (100005-MOB-0057)."""
import argparse
import hashlib
import os
from pathlib import Path
import stat
import struct
import sys

from sd_session import LENGTH, SECTOR, START, verify_prefix
from touch_files import RADIO


def require(ok, message):
    if not ok:
        raise ValueError(message)


def differences(read, originals):
    """Return (file, logical sector, absolute LBA) for every differing sector."""
    def sectors(lba, count):
        require(0 <= lba and 0 < count and lba + count <= START + LENGTH, "outside boot partition")
        block = read(lba * SECTOR, count * SECTOR)
        require(len(block) == count * SECTOR, "short read")
        return block

    prefix = sectors(0, START + 1)
    verify_prefix(prefix)
    boot = prefix[-SECTOR:]
    size, per, reserved, copies, entries, small = struct.unpack_from("<HBHBHH", boot, 11)
    fat_size = struct.unpack_from("<H", boot, 22)[0]
    length = struct.unpack_from("<I", boot, 32)[0]
    require((size, per, reserved, copies, entries, small, fat_size, length) ==
            (512, 16, 1, 2, 512, 0, 252, LENGTH), "unexpected paired FAT16 geometry")
    first = START + reserved
    root = first + copies * fat_size
    base = root + entries * 32 // SECTOR
    end = 2 + (START + LENGTH - base) // per
    fat = sectors(first, fat_size)
    require(fat == sectors(first + fat_size, fat_size), "FAT copies differ")
    used = set()

    def chain(cluster):
        while True:
            require(2 <= cluster < end and cluster not in used, "invalid or shared radio chain")
            used.add(cluster)
            yield base + (cluster - 2) * per
            cluster = struct.unpack_from("<H", fat, cluster * 2)[0]
            if cluster >= 0xfff8:
                return

    def entry(blocks, name, directory):
        stem, _, ext = name.upper().partition(".")
        target = (stem.ljust(8) + ext.ljust(3)).encode("ascii")
        found = None
        for i in range(0, len(blocks), 32):
            item = blocks[i:i+32]
            if not item[0]:
                break
            if item[0] == 0xe5 or item[11] & 8 or item[:11] != target:
                continue
            require(found is None and bool(item[11] & 16) == directory, "ambiguous radio path")
            found = struct.unpack_from("<HI", item, 26)
        require(found is not None, "missing radio path component " + name)
        return found

    table = sectors(root, base - root)
    for name in ("data", "firmware", "qcom", "jr510"):
        start, _ = entry(table, name, True)
        chunks = []
        for lba in chain(start):
            require(len(chunks) < 128, "oversized directory")
            chunks.append(sectors(lba, per))
        table = b"".join(chunks)
    result = []
    for name, size, digest in RADIO:
        expected = originals(name)
        require(len(expected) == size and hashlib.sha256(expected).hexdigest() == digest,
                "unverified reference " + name)
        start, length = entry(table, name, False)
        require(length == size, "wrong file length " + name)
        offset = 0
        for lba in chain(start):
            require(offset < size, "long radio chain")
            block = sectors(lba, per)
            for i in range(0, len(block), SECTOR):
                n = min(size - offset, SECTOR)
                if n <= 0:
                    break
                if block[i:i+n] != expected[offset:offset+n]:
                    result.append((name, offset // SECTOR, lba + i // SECTOR))
                offset += n
        require(offset == size, "short radio chain")
    require(prefix == sectors(0, START + 1) and fat == sectors(first, fat_size) ==
            sectors(first + fat_size, fat_size), "boot metadata changed during inspection")
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("image", type=Path, help="unmounted dedicated card or whole-disk image")
    p.add_argument("originals", type=Path, help="owner's verified JR510 firmware directory")
    args = p.parse_args()
    info = args.image.lstat()
    require(stat.S_ISBLK(info.st_mode) or stat.S_ISREG(info.st_mode), "expected disk or file")
    fd = os.open(args.image, os.O_RDONLY | os.O_NOFOLLOW | os.O_EXCL)
    try:
        require(os.path.samestat(info, os.fstat(fd)), "image changed")
        report = differences(lambda pos, count: os.pread(fd, count, pos),
                             lambda name: (args.originals / name).read_bytes())
    finally:
        os.close(fd)
    for name, index, lba in report:
        print(name, "file sector", index, "LBA", lba)
    print("radio comparison, differing sectors:", len(report))
    return int(bool(report))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError) as exc:
        sys.exit("comparison refused: " + str(exc))
