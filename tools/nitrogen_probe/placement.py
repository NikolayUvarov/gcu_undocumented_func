"""Restrict the nitrogen placement experiment to the layout of MIND's AArch64 static PIE."""
import struct

LIMIT = 768 * 1024


def flatten(elf):
    if len(elf) < 64 or len(elf) > 2 * LIMIT or elf[:7] != b"\x7fELF\x02\x01\x01":
        raise ValueError("need ELF64 LE")
    header = struct.unpack_from("<HHIQQQIHHH", elf, 16)
    kind, arch, version, entry, table, _, _, size, stride, count = header
    if (kind, arch, version, entry, size, stride) != (3, 183, 1, 0, 64, 56):
        raise ValueError("need a zero-entry AArch64 PIE")
    if table != 64 or not 1 <= count <= 32 or table + count * stride > len(elf):
        raise ValueError("bad program headers")
    dynamic = None
    image = bytearray()
    files = []
    for i in range(count):
        typ, flags, off, va, pa, length, mem, align = struct.unpack_from("<II6Q", elf, table + i * stride)
        if typ == 2:
            if dynamic is not None or not length or length != mem or va % 8 or length % 16:
                raise ValueError("bad PT_DYNAMIC")
            dynamic = va, length, off
        elif typ == 1:
            if (not mem or va < len(image) or va + mem > LIMIT or length > mem or
                    off + length > len(elf) or va != pa or align != 4096 or va % align != off % align or
                    flags not in (4, 5, 6) or (not image and (va or flags != 5 or length < 4))):
                raise ValueError("bad PT_LOAD")
            files.append((va, va + length, off, flags))
            image.extend(bytes(va + mem - len(image)))
            image[va:va + length] = elf[off:off + length]
        elif typ not in (0x6474e551, 0x6474e552) or flags & 1:
            raise ValueError("unexpected program header")
    if not image or dynamic is None:
        raise ValueError("missing kernel or dynamic table")
    start, size, offset = dynamic
    if not any(lo <= start and start + size <= hi and base + start - lo == offset and flags == 6
               for lo, hi, base, flags in files):
        raise ValueError("dynamic table outside loaded data")
    tags = {}
    for tag, value in struct.iter_unpack("<QQ", image[start:start + size]):
        if tag == 0:
            break
        if tag in tags or tag in (1, 17, 18, 23, 35, 36):
            raise ValueError("unexpected dynamic tag")
        tags[tag] = value
    else:
        raise ValueError("unterminated dynamic table")
    rela, length = tags.get(7, 0), tags.get(8, 0)
    if (not rela or rela % 8 or not length or length % 24 or tags.get(9) != 24 or
            not any(lo <= rela and rela + length <= hi and flags == 4 for lo, hi, _, flags in files)):
        raise ValueError("bad RELA extent")
    previous = -8
    for dest, info, addend in struct.iter_unpack("<QQq", image[rela:rela + length]):
        if (info != 1027 or dest % 8 or dest < previous + 8 or addend < 0 or addend > len(image) or
                dest < rela + length or dest + 8 > len(image) or (dest < start + size and dest + 8 > start)):
            raise ValueError("bad RELATIVE relocation")
        previous = dest
    return bytes(image), (start, size, rela, length)
