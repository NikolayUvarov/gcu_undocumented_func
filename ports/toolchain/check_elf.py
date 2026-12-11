#!/usr/bin/env python3
"""Verify that a cross-compiled ELF64 binary satisfies every MIND Core loader rule:
- kernel/src/elf.rs: ELF64 little-endian ET_DYN (static PIE), EM_X86_64 (62) or EM_AARCH64 (183),
  PT_LOAD align <= 4096, executable entry inside PF_X PT_LOAD, <= 1 PT_DYNAMIC, no PT_INTERP (3) or PT_TLS (7),
  span <= IMAGE_MAX (512 MiB), stack <= STACK_MAX_BYTES (8 MiB);
- bootloader/src/elf_reloc.rs: terminated PT_DYNAMIC, no DT_NEEDED (1) / DT_REL (17) / DT_RELSZ (18) /
  DT_JMPREL (23) / DT_RELRSZ (35) / DT_RELR (36), and every .rela.dyn entry is NONE (0) or symbol-free
  RELATIVE (R_X86_64_RELATIVE = 8, R_AARCH64_RELATIVE = 1027);
- libmind/src/process.rs: <= 64 section headers so loader finds `.mind_request` (16-byte `MINDREQ1` note).
"""

from __future__ import annotations
import argparse
import pathlib
import struct
import sys

PT_LOAD = 1
PT_DYNAMIC = 2
PT_INTERP = 3
PT_TLS = 7
PT_GNU_STACK = 0x6474E551

IMAGE_MAX = 512 * 1024 * 1024
STACK_MAX = 8 * 1024 * 1024

ARCH_MAP = {
    "x86_64": (62, 8),
    "aarch64": (183, 1027),
}


def fail(msg: str) -> None:
    raise ValueError(msg)


def verify_elf(data: bytes, expected_arch: str | None = None, require_request: bool = True) -> dict[str, int]:
    if len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01":
        fail("not a 64-bit little-endian ELF v1 image")
    e_type, e_machine, e_version, e_entry, e_phoff, e_shoff, _e_flags, e_ehsize, e_phentsize, e_phnum, e_shentsize, e_shnum, e_shstrndx = struct.unpack_from(
        "<HHIQQQIHHHHHH", data, 16
    )
    if e_type != 3 or e_version != 1 or e_ehsize != 64 or e_phentsize != 56:
        fail(f"expected ET_DYN ELF64 (got type={e_type}, ehsize={e_ehsize}, phentsize={e_phentsize})")

    if expected_arch is not None:
        want_machine, rel_code = ARCH_MAP[expected_arch]
        if e_machine != want_machine:
            fail(f"expected machine {want_machine} ({expected_arch}), got {e_machine}")
    elif e_machine == 62:
        rel_code = 8
    elif e_machine == 183:
        rel_code = 1027
    else:
        fail(f"unsupported ELF machine {e_machine}")

    if e_phoff + e_phnum * 56 > len(data):
        fail("program header table out of bounds")

    min_vaddr: int | None = None
    max_vaddr = 0
    executable_entry = False
    dynamic_phdrs: list[tuple[int, int]] = []

    for idx in range(e_phnum):
        p_type, p_flags, p_offset, p_vaddr, _p_paddr, p_filesz, p_memsz, p_align = struct.unpack_from(
            "<IIQQQQQQ", data, e_phoff + idx * 56
        )
        if p_type in (PT_INTERP, PT_TLS):
            fail(f"unsupported segment type {p_type} (PT_INTERP/PT_TLS)")
        if p_type == PT_LOAD:
            if p_filesz > p_memsz:
                fail("PT_LOAD filesz > memsz")
            if p_align > 1 and ((p_align & (p_align - 1)) != 0 or p_align > 4096 or (p_vaddr % p_align) != (p_offset % p_align)):
                fail(f"invalid PT_LOAD alignment (align={p_align}, vaddr={p_vaddr:#x}, off={p_offset:#x})")
            if p_offset + p_filesz > len(data):
                fail("PT_LOAD file range out of bounds")
            if p_memsz != 0:
                page_base = p_vaddr & ~4095
                min_vaddr = page_base if min_vaddr is None else min(min_vaddr, page_base)
                max_vaddr = max(max_vaddr, p_vaddr + p_memsz)
            if (p_flags & 1) != 0 and p_vaddr <= e_entry < p_vaddr + p_memsz:
                executable_entry = True
        elif p_type == PT_DYNAMIC:
            dynamic_phdrs.append((p_vaddr, p_filesz))
        elif p_type == PT_GNU_STACK:
            if p_memsz > STACK_MAX:
                fail(f"PT_GNU_STACK memsz {p_memsz} > {STACK_MAX}")

    if min_vaddr is None or max_vaddr <= min_vaddr:
        fail("ELF has no non-empty PT_LOAD segments")
    span = max_vaddr - min_vaddr
    if span > IMAGE_MAX:
        fail(f"ELF image span {span} exceeds IMAGE_MAX ({IMAGE_MAX})")
    if not executable_entry:
        fail(f"entry point {e_entry:#x} is not inside an executable PT_LOAD segment")
    if len(dynamic_phdrs) > 1:
        fail(f"expected at most 1 PT_DYNAMIC segment, found {len(dynamic_phdrs)}")

    image = bytearray(span)
    for idx in range(e_phnum):
        p_type, _p_flags, p_offset, p_vaddr, _p_paddr, p_filesz, _p_memsz, _p_align = struct.unpack_from(
            "<IIQQQQQQ", data, e_phoff + idx * 56
        )
        if p_type == PT_LOAD and p_filesz > 0:
            dest = p_vaddr - min_vaddr
            image[dest : dest + p_filesz] = data[p_offset : p_offset + p_filesz]

    reloc_count = 0
    for dyn_vaddr, dyn_size in dynamic_phdrs:
        if dyn_size % 16 != 0:
            fail(f"invalid PT_DYNAMIC size {dyn_size}")
        dyn_off = dyn_vaddr - min_vaddr
        if dyn_off < 0 or dyn_off + dyn_size > len(image):
            fail("PT_DYNAMIC outside loaded image")
        rela_addr = 0
        rela_size = 0
        rela_ent = 0
        terminated = False
        for off in range(dyn_off, dyn_off + dyn_size, 16):
            tag, val = struct.unpack_from("<QQ", image, off)
            if tag == 0:
                terminated = True
                break
            if tag == 1:
                fail("DT_NEEDED shared library dependency is forbidden")
            if tag == 7:
                rela_addr = val
            elif tag == 8:
                rela_size = val
            elif tag == 9:
                rela_ent = val
            elif tag in (17, 18, 23, 35, 36) and val != 0:
                fail(f"unsupported ELF relocation dynamic tag {tag} (value={val:#x})")
        if not terminated:
            fail("unterminated PT_DYNAMIC table")
        if rela_size > 0:
            if rela_ent != 24 or rela_size % 24 != 0:
                fail(f"invalid RELA layout (ent={rela_ent}, size={rela_size})")
            rela_off = rela_addr - min_vaddr
            if rela_off < 0 or rela_off + rela_size > len(image):
                fail("DT_RELA table outside loaded image")
            for roff in range(rela_off, rela_off + rela_size, 24):
                r_offset, r_info, _r_addend = struct.unpack_from("<QQq", image, roff)
                if r_info == 0:
                    continue
                if r_info != rel_code:
                    sym = r_info >> 32
                    rtype = r_info & 0xFFFFFFFF
                    fail(f"unsupported relocation type={rtype} sym={sym} (only symbol-free RELATIVE={rel_code} allowed)")
                dest = r_offset - min_vaddr
                if dest < 0 or dest + 8 > len(image):
                    fail(f"relocation target {r_offset:#x} outside image")
                if dest < rela_off + rela_size and dest + 8 > rela_off:
                    fail("relocation overwrites .rela.dyn")
                reloc_count += 1

    if e_shnum == 0 or e_shnum > 64 or e_shentsize != 64 or e_shstrndx >= e_shnum:
        fail(f"section header count must be in 1..=64 for loader section lookup (got shnum={e_shnum})")
    if e_shoff + e_shnum * 64 > len(data):
        fail("section header table out of bounds")
    shstr_off, shstr_size = struct.unpack_from("<QQ", data, e_shoff + e_shstrndx * 64 + 24)
    shstr = data[shstr_off : shstr_off + min(shstr_size, 4096)]

    req_flags = 0
    req_mem = 0
    found_request = False
    for sidx in range(e_shnum):
        sh_name, _sh_type, _sh_flags, _sh_addr, sh_offset, sh_size = struct.unpack_from(
            "<IIQQQQ", data, e_shoff + sidx * 64
        )
        end = shstr.find(b"\x00", sh_name)
        name = shstr[sh_name:end].decode("ascii", errors="replace") if end != -1 else ""
        if name == ".mind_request":
            if sh_size != 16 or sh_offset + 16 > len(data):
                fail(f".mind_request must be 16 bytes (got {sh_size})")
            note = data[sh_offset : sh_offset + 16]
            if note[:8] != b"MINDREQ1":
                fail(f"invalid .mind_request magic {note[:8]!r}")
            req_flags, req_mem = struct.unpack_from("<II", note, 8)
            found_request = True

    if require_request and not found_request:
        fail("missing .mind_request section")

    return {
        "machine": e_machine,
        "span": span,
        "sections": e_shnum,
        "relocations": reloc_count,
        "request_flags": req_flags,
        "request_memory_mib": req_mem,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=pathlib.Path)
    ap.add_argument("--arch", choices=("x86_64", "aarch64"), default=None)
    ap.add_argument("--no-require-request", action="store_true")
    ap.add_argument("--quiet", action="store_true")
    args = ap.parse_args()
    try:
        info = verify_elf(args.elf.read_bytes(), args.arch, require_request=not args.no_require_request)
    except Exception as exc:  # noqa: BLE001
        print(f"check_elf FAIL ({args.elf}): {exc}", file=sys.stderr)
        return 1
    if not args.quiet:
        print(
            f"check_elf OK: {args.elf.name} machine={info['machine']} span={info['span']}B "
            f"sections={info['sections']} relocs={info['relocations']} "
            f"req_flags={info['request_flags']:#x} req_mem={info['request_memory_mib']}MiB"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
