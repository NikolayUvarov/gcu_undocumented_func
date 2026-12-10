#!/usr/bin/env python3
"""Slots A and B and the boot records (351-UPD-0006, docs/update/slots.md; MC-9.1, 9.3).

A volume with slots keeps the kernel, the boot services and the signed manifest in MIND/A/ and MIND/B/, and two boot
records, MIND/BOOT0 and MIND/BOOT1, of one sector each. The bootloader follows the record with the higher sequence
number, counts a trial's tries down on the other record before the slot runs, and falls back to the other slot. Each
slot holds its own copy of the loader too, BOOTX64.EFI (BOOTAA64.EFI), which the loader at EFI/BOOT/ starts for it when
it is another file (351-UPD-0010).

Usage:
    boot_slots.py layout VOLUME OUT [--both]   OUT: VOLUME (a signed build) with its boot set, loader and applications in slot A, and
                                               in B too with --both; slot A confirmed
    boot_slots.py show VOLUME|IMAGE            the two records of a directory or a raw disk image (MBR, FAT)
    boot_slots.py stage IMAGE SLOT [--tries N] the record that boots SLOT on trial, N tries (default 3), falling back
                                               to the slot now booted
    boot_slots.py confirm IMAGE                the record that confirms the slot of the newer record
    boot_slots.py floor IMAGE [N]              the version floor the records hold (351-UPD-0024), or a record one past
                                               the newer that sets it to N, as the recovery authority would

The record is the one in bootloader/src/slots.rs: magic "MINDBOOT", format 3, sequence (u64), slot, fallback (or 0),
tries left, flags (bit 0: confirmed), the version floor (u64), the key file version (u64, 351-UPD-0029), zeros, and a
CRC-32 of the first 508 bytes; all little-endian. A record of another format is not read: the disk is written again.
The manifest in a slot is the build's own: the bootloader checks the slot's key file under the root keys built in, the
manifest against the boot keys it names, and the slot's kernel and services against the manifest by name.
"""
import os
import re
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RECORD = 512
MAGIC = b"MINDBOOT"
FORMAT = 3  # format 2 adds the version floor (351-UPD-0024), format 3 the key file version (351-UPD-0029)
FILES = ("MIND/BOOT0", "MIND/BOOT1")
SEQUENCE_LAST = 2**64 - 3  # the largest sequence a record may hold, as bootloader/src/slots.rs
# The kernel and the services the bootloader loads (BOOT_FILES in the ABI), and the manifest it checks them against.
BOOT_FILES = re.findall(r'"([\w-]+\.elf)"', re.search(r"BOOT_FILES[^=]*=\s*\[(.*?)\];", (ROOT / "common/abi.rs").read_text(), re.S)[1])
# The manifest and its signature, and the key file whose boot role signed it with the files of its root changes.
SIGNED = ("MANIFEST", "MANIFEST.SIG", "KEYS", *(f"KEYS.{i}" for i in range(1, 9)))
# The loader as a volume and its manifest hold it, and its name in a slot (351-UPD-0010).
LOADERS = {"EFI/BOOT/BOOTX64.EFI": "BOOTX64.EFI", "EFI/BOOT/BOOTAA64.EFI": "BOOTAA64.EFI"}
# A release's period for the updater, which its slot carries (351-UPD-0036, updater/src/plan.rs).
PERIOD = "period.txt"
MTOOLS_ENV = dict(os.environ, MTOOLS_SKIP_CHECK="1")


def record(sequence, slot, fallback=None, tries=0, confirmed=False, floor=0, keys=0):
    data = struct.pack("<8sIQ4BQQ", MAGIC, FORMAT, sequence, ord(slot), ord(fallback) if fallback else 0, tries, 1 if confirmed else 0, floor, keys)
    data = data.ljust(RECORD - 4, b"\0")
    return data + struct.pack("<I", zlib.crc32(data))


def other_format(data):
    """The format of a record of ours that is not format 3 (format 1 or 2), which nothing reads; None otherwise."""
    if data is None or len(data) != RECORD or data[:8] != MAGIC:
        return None
    version = struct.unpack_from("<I", data, 8)[0]
    return version if version != FORMAT else None


def parse(data):
    """The record as a dict, or None where the bootloader would ignore it."""
    if len(data) != RECORD or data[:8] != MAGIC or struct.unpack_from("<I", data, RECORD - 4)[0] != zlib.crc32(data[:RECORD - 4]):
        return None
    _, version, sequence, slot, fallback, tries, flags, floor, keys = struct.unpack_from("<8sIQ4BQQ", data)
    if version != FORMAT or chr(slot) not in "AB" or (fallback and chr(fallback) not in "AB") or flags & ~1 or any(data[40:RECORD - 4]):
        return None
    if sequence > SEQUENCE_LAST:  # a trial writes one more, and its failure one more again (351-UPD-0015)
        return None
    return {"sequence": sequence, "slot": chr(slot), "fallback": chr(fallback) if fallback else None, "tries": tries, "confirmed": bool(flags & 1),
            "floor": floor, "keys": keys}


def boot_set(volume):
    """The files of a volume that go into a slot: the kernel, the boot services it has, the manifest, the key files."""
    return [name for name in ("kernel.elf", *BOOT_FILES, *SIGNED) if (Path(volume) / name).is_file()]


def loaders(volume):
    """The loaders a volume holds at EFI/BOOT/, each (path, its name in a slot): the build's, which a slot carries too."""
    return [(path, name) for path, name in LOADERS.items() if (Path(volume) / path).is_file()]


def applications(volume):
    """A volume's applications, which go into the slot with its services (351-UPD-0023): every other *.elf at its root."""
    return sorted(p.name for p in Path(volume).glob("*.elf") if p.is_file() and p.name != "kernel.elf" and p.name not in BOOT_FILES)


def layout(volume, out, both=False, with_applications=True, with_loader=True, floor=0):
    """OUT: a copy of VOLUME with its boot set and its applications moved into slot A (and copied to B), and its loader
    copied there, slot A confirmed, the version floor `floor`; without `with_applications` they stay at the root, as in
    a slot an updater staged before 351-UPD-0023; without `with_loader` the slot holds none, as one staged before
    351-UPD-0010."""
    volume, out = Path(volume), Path(out)
    shutil.copytree(volume, out)
    moved = boot_set(volume) + ([PERIOD] if (volume / PERIOD).is_file() else []) + (applications(volume) if with_applications else [])
    for slot in ("A", "B") if both else ("A",):
        (out / "MIND" / slot).mkdir(parents=True)
        for name in moved:
            shutil.copyfile(volume / name, out / "MIND" / slot / name)
        for path, name in loaders(volume) if with_loader else []:
            shutil.copyfile(volume / path, out / "MIND" / slot / name)
    for name in moved:
        (out / name).unlink()
    (out / FILES[0]).write_bytes(record(1, "A", confirmed=True, floor=floor))
    (out / FILES[1]).write_bytes(bytes(RECORD))
    return out


def needed_megabytes(source):
    """MiB an image needs for the files under `source`: each file in whole 4 KiB clusters, and, with slots, room for the
    updater to stage one more release (slot A's files again, in the other slot and in its blob store, 000-UPD-0057);
    a quarter more for FAT16's tables and directories, and 4 MiB besides; rounded up to 64 MiB."""
    clusters = lambda root: sum(-(-p.stat().st_size // 4096) * 4096 for p in Path(root).rglob("*") if p.is_file())
    data = clusters(source) + 2 * clusters(Path(source) / "MIND" / "A")
    need = (data * 5 // 4 + (4 << 20)) >> 20
    return -(-need // 64) * 64


class Image:
    """A raw disk image with an MBR and one FAT partition: files read and written through mtools."""
    def __init__(self, path):
        self.path = Path(path)
        with self.path.open("rb") as f:
            mbr = f.read(512)
        self.drive = f"{self.path}@@{struct.unpack_from('<I', mbr, 454)[0] * 512}"

    @classmethod
    def create(cls, path, source, megabytes=64):
        """An image of `megabytes` with an EFI system partition holding FAT16 and the files of `source`; larger, in steps
        of 64 MiB, when they would not fit (000-UPD-0056: a build with both slots outgrew 64 MiB)."""
        path, start = Path(path), 2048
        megabytes = max(megabytes, needed_megabytes(source))
        sectors = (megabytes << 20) // 512 - start
        with path.open("wb") as f:
            f.truncate(megabytes << 20)
            mbr = bytearray(512)
            mbr[446:462] = struct.pack("<B3sB3sII", 0x80, b"\xfe\xff\xff", 0xEF, b"\xfe\xff\xff", start, sectors)
            mbr[510:512] = b"\x55\xaa"
            f.write(mbr)
        subprocess.run(["mkfs.fat", "-F", "16", "-n", "MINDSLOTS", "--offset", str(start), "-h", str(start), str(path), str(sectors // 2)], check=True, capture_output=True)
        image = cls(path)
        subprocess.run(["mcopy", "-s", "-i", image.drive, *[str(p) for p in sorted(Path(source).iterdir())], "::"], check=True, env=MTOOLS_ENV, capture_output=True)
        return image

    def read(self, name):
        result = subprocess.run(["mtype", "-i", self.drive, f"::{name}"], capture_output=True, env=MTOOLS_ENV)
        return result.stdout if result.returncode == 0 else None

    def remove(self, name):
        subprocess.run(["mdel", "-i", self.drive, f"::{name}"], check=True, env=MTOOLS_ENV, capture_output=True)

    def write(self, name, data):
        temp = self.path.with_name(self.path.name + ".write")
        temp.write_bytes(data)
        subprocess.run(["mcopy", "-o", "-i", self.drive, str(temp), f"::{name}"], check=True, env=MTOOLS_ENV, capture_output=True)
        temp.unlink()


def raw_records(volume):
    """The two record files of a directory or an image, as bytes or None."""
    if Path(volume).is_dir():
        read = lambda name: (Path(volume) / name).read_bytes() if (Path(volume) / name).is_file() else None
    else:
        read = Image(volume).read
    return [read(name) for name in FILES]


def records(volume):
    """The two records of a directory or an image, each parsed or None."""
    return [parse(data) if data is not None else None for data in raw_records(volume)]


def floor_of(found):
    """The version floor the records hold: the newer valid one's, as the bootloader reads it; 0 with none."""
    chosen = newest(found)
    return chosen[1]["floor"] if chosen else 0


def newest(found):
    """(file index, record) of the newer valid record, or None."""
    valid = [(k, r) for k, r in enumerate(found) if r]
    return max(valid, key=lambda kr: (kr[1]["sequence"], -kr[0])) if valid else None


def write_next(image, **fields):
    """Writes a record one past the newer valid one into the other file, as the updater will, carrying its floor and
    key file version unless `floor` or `keys` is given; returns it."""
    found_all = records(image.path)
    found = newest(found_all)
    k, sequence = (found[0], found[1]["sequence"]) if found else (1, 0)
    fields.setdefault("floor", floor_of(found_all))
    fields.setdefault("keys", found[1]["keys"] if found else 0)
    image.write(FILES[1 - k], record(sequence + 1, **fields))
    return parse(image.read(FILES[1 - k]))


def main(argv):
    if argv[:1] == ["layout"] and len(argv) in (3, 4) and argv[3:] in ([], ["--both"]):
        out = layout(argv[1], argv[2], argv[3:] == ["--both"])
        print(f"SLOTS IN {out}: {', '.join(sorted(p.name for p in (out / 'MIND').iterdir() if p.is_dir()))}; SLOT A CONFIRMED")
    elif argv[:1] == ["show"] and len(argv) == 2:
        raw = raw_records(argv[1])
        found = [parse(data) if data is not None else None for data in raw]
        for name, data, r in zip(FILES, raw, found):
            print(f"{name}: {r if r else (f'FORMAT {other_format(data)}, NOT READ: WRITE THE DISK AGAIN' if other_format(data) else 'NONE OR DAMAGED')}")
        chosen = newest(found)
        print(f"NEWER: {FILES[chosen[0]]}" if chosen else "NO VALID RECORD")
        print(f"VERSION FLOOR: {floor_of(found)}")
        print(f"KEY FILE VERSION: {chosen[1]['keys'] if chosen else 0} OR ABOVE")
    elif argv[:1] == ["stage"] and len(argv) in (3, 5) and argv[2] in ("A", "B") and argv[3:4] in ([], ["--tries"]):
        image = Image(argv[1])
        current = newest(records(image.path))
        fallback = current[1]["slot"] if current and current[1]["confirmed"] else (current[1]["fallback"] if current else None)
        print(write_next(image, slot=argv[2], fallback=fallback, tries=int(argv[4]) if len(argv) == 5 else 3))
    elif argv[:1] == ["confirm"] and len(argv) == 2:
        image = Image(argv[1])
        current = newest(records(image.path))
        if not current:
            print("NO VALID RECORD")
            return 1
        print(write_next(image, slot=current[1]["slot"], fallback=current[1]["fallback"], confirmed=True))
    elif argv[:1] == ["floor"] and len(argv) in (2, 3):
        image = Image(argv[1])
        if len(argv) == 3:
            current = newest(records(image.path))
            if not current:
                print("NO VALID RECORD")
                return 1
            r = current[1]
            write_next(image, slot=r["slot"], fallback=r["fallback"], tries=r["tries"], confirmed=r["confirmed"], floor=int(argv[2]))
        print(f"VERSION FLOOR: {floor_of(records(image.path))}")
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
