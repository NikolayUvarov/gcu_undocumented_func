#!/usr/bin/env python3
"""Refuses aarch64 programs that hold the instructions of the Cortex-A53 erratum 843419 (000-KRN-0454).

    scripts/check_a53.py FILE-OR-DIRECTORY...

The sequence: an ADRP in the last two words of a 4 KiB page, right after it a load or store of one register, a store of a
pair or an ST1, then, at once or one instruction later, a load or store with an unsigned immediate through the ADRP's
register. A load of a pair in the middle is not it (000-KRN-0462). Such an access may use a wrong address on the Orange Pi
Zero Plus2 (H5) and Zero 3 (H618). ELF and PE files are read, others passed over. A page's data
read as instructions can only name a file too many, never miss one.
"""
import struct
import sys
from pathlib import Path


def code(data):
    """(address, bytes) of each executable part of an aarch64 ELF or PE file."""
    if data[:4] == b"\x7fELF" and data[18:20] == b"\xb7\0":
        offset, = struct.unpack_from("<Q", data, 32)
        size, count = struct.unpack_from("<HH", data, 54)
        for k in range(count):
            kind, flags, at, address, _, length = struct.unpack_from("<IIQQQQ", data, offset + k * size)
            if kind == 1 and flags & 1:
                yield address, data[at:at + length]
    elif data[:2] == b"MZ" and len(data) > 64:
        header, = struct.unpack_from("<I", data, 60)
        if data[header:header + 6] != b"PE\0\0\x64\xaa":
            return
        count, = struct.unpack_from("<H", data, header + 6)
        optional, = struct.unpack_from("<H", data, header + 20)
        for k in range(count):
            section = header + 24 + optional + 40 * k
            address, length, at = struct.unpack_from("<III", data, section + 12)
            if struct.unpack_from("<I", data, section + 36)[0] & 0x2000_0000:
                yield address, data[at:at + length]


def writes(word, register):
    """Whether a load or store changes the ADRP's register, which ends the sequence. A form not known here changes nothing."""
    first, second, base = word & 31, word >> 10 & 31, word >> 5 & 31
    general = not word >> 26 & 1 and word >> 22 != 0x3E6      # neither a vector register nor a prefetch is loaded
    if word & 0x3B00_0000 == 0x3900_0000:                     # unsigned immediate
        return general and bool(word >> 22 & 3) and first == register
    if word & 0x3F40_0000 == 0x0840_0000:                     # exclusive, or with acquire
        return first == register
    if word & 0x3B00_0000 == 0x1800_0000:                     # a literal; one opcode is a prefetch
        return not word >> 26 & 1 and word >> 30 != 3 and first == register
    if word & 0x3A00_0000 == 0x2800_0000:                     # a pair, with write-back if bit 23 is set
        return general and bool(word >> 22 & 1) and register in (first, second) or bool(word >> 23 & 1) and base == register
    if word & 0x3B20_0000 == 0x3800_0000:                     # unscaled, or with write-back if bit 10 is set
        return general and bool(word >> 22 & 3) and first == register or bool(word >> 10 & 1) and base == register
    return False


def second(word):
    """Whether a load or store is one the erratum names after the ADRP: of one register (a literal, an exclusive or a
    prefetch too), STP, STNP or ST1. LDP, LDNP, LD1 to LD4 and ST2 to ST4 are not; rust-lld takes the same list."""
    if word & 0x3A00_0000 == 0x2800_0000:                     # a pair: its stores alone
        return not word >> 22 & 1
    if word & 0xBF00_0000 == 0x0C00_0000:                     # ST1 of one to four registers
        return not word >> 22 & 1 and word >> 12 & 15 in (2, 6, 7, 10)
    if word & 0xBF00_0000 == 0x0D00_0000:                     # ST1 of one lane
        return not word >> 21 & 3 and word >> 13 & 7 in (0, 2, 4)
    return word & 0x0A00_0000 == 0x0800_0000


def branches(word):
    """B, BL, CBZ, CBNZ, TBZ, TBNZ, B.cond, BR, BLR, RET, ERET."""
    return word & 0x5C00_0000 == 0x1400_0000 or word & 0xFE00_0000 in (0x5400_0000, 0xD600_0000)


def sequences(address, text):
    """The addresses of the ADRPs that start the sequence in `text`, loaded at `address`."""
    found = []
    for page in range((address & ~0xFFF) - address, len(text), 4096):
        for at in (page + 0xFF8, page + 0xFFC):
            if at < 0 or at + 12 > len(text):
                continue
            words = struct.unpack_from(f"<{min(4, (len(text) - at) // 4)}I", text, at)
            register = words[0] & 31
            if words[0] & 0x9F00_0000 != 0x9000_0000:         # ADRP
                continue
            if not second(words[1]) or writes(words[1], register):
                continue
            through = [w & 0x3B00_0000 == 0x3900_0000 and w >> 5 & 31 == register for w in words[2:]]
            if through[0] or not branches(words[2]) and any(through[1:]):
                found.append(address + at)
    return found


def main(arguments):
    files = [f for a in map(Path, arguments) for f in (sorted(a.rglob("*")) if a.is_dir() else [a]) if f.is_file()]
    programs = 0
    bad = 0
    for file in files:
        parts = list(code(file.read_bytes()))
        programs += bool(parts)
        for at in (at for address, text in parts for at in sequences(address, text)):
            print(f"{file}: the Cortex-A53 erratum 843419 at {at:#x}: linked without --fix-cortex-a53-843419?", file=sys.stderr)
            bad += 1
    if not programs:
        sys.exit("check_a53.py: no aarch64 program among the files named")
    if bad:
        sys.exit(1)
    print(f"no Cortex-A53 843419 sequence in {programs} aarch64 programs")


if __name__ == "__main__":
    main(sys.argv[1:])
