#!/usr/bin/env python3
"""Verify that a cross-compiled ELF64 binary satisfies every MIND Core ABI-54 loader rule:
- kernel/src/elf.rs: ELF64 little-endian ET_DYN (static PIE), EM_X86_64 (62) or EM_AARCH64 (183),
  W^X PT_LOAD segments (no PF_W | PF_X), PT_LOAD align <= 4096 without page-aligned overlap,
  executable entry inside PF_X PT_LOAD, <= 1 PT_DYNAMIC, no PT_INTERP (3), <= 1 PT_TLS (7) with
  power-of-two align <= 4096 and template inside PT_LOAD filesz, span <= IMAGE_MAX (512 MiB),
  stack <= STACK_MAX_BYTES (8 MiB);
- bootloader/src/elf_reloc.rs: terminated PT_DYNAMIC, no DT_NEEDED (1) / DT_REL (17) / DT_RELSZ (18) /
  DT_JMPREL (23) / DT_RELRSZ (35) / DT_RELR (36), and every .rela.dyn entry is NONE (0) or symbol-free
  RELATIVE (R_X86_64_RELATIVE = 8, R_AARCH64_RELATIVE = 1027);
- libmind/src/elf_note.rs: 40-byte ELF64 PT_NOTE `.mind_request` (`"MIND\\0"`, type 1, `MINDREQ2`),
  streaming arbitrary section header counts (> 64 allowed; `MINDREQ1` and legacy un-headered `.mind_request` refused by name).
"""

from __future__ import annotations
import argparse
import pathlib
import struct
import sys

PT_LOAD = 1
PT_DYNAMIC = 2
PT_INTERP = 3
PT_NOTE = 4
PT_TLS = 7
PT_GNU_EH_FRAME = 0x6474E550
PT_GNU_STACK = 0x6474E551

IMAGE_MAX = 512 * 1024 * 1024
STACK_MAX = 8 * 1024 * 1024

ARCH_MAP = {
    "x86_64": (62, 8),
    "aarch64": (183, 1027),
}


def fail(msg: str) -> None:
    raise ValueError(msg)


def align4(n: int) -> int:
    return (n + 3) & ~3


def find_section(data: bytes, e_shoff: int, e_shentsize: int, e_shnum: int, e_shstrndx: int, target: bytes) -> tuple[int, int] | None:
    if e_shoff == 0 or e_shentsize != 64:
        return None
    count = e_shnum
    names_idx = e_shstrndx
    if count == 0 or names_idx == 0xFFFF:
        if e_shoff + 64 > len(data):
            return None
        s0_size = struct.unpack_from("<Q", data, e_shoff + 0x20)[0]
        s0_link = struct.unpack_from("<I", data, e_shoff + 0x28)[0]
        if count == 0:
            count = s0_size
        if names_idx == 0xFFFF:
            names_idx = s0_link
    if count == 0 or count > 65535 or names_idx >= count:
        return None
    if e_shoff + count * 64 > len(data):
        fail("section header table out of bounds")
    shstr_off, shstr_size = struct.unpack_from("<QQ", data, e_shoff + names_idx * 64 + 24)
    if shstr_size == 0 or shstr_off + shstr_size > len(data):
        return None
    shstr = memoryview(data)[shstr_off : shstr_off + shstr_size]
    want_len = len(target)
    for sidx in range(count):
        sh_name, _sh_type, _sh_flags, _sh_addr, sh_offset, sh_size = struct.unpack_from(
            "<IIQQQQ", data, e_shoff + sidx * 64
        )
        if sh_name + want_len + 1 <= shstr_size:
            if shstr[sh_name : sh_name + want_len] == target and shstr[sh_name + want_len] == 0:
                return (sh_offset, sh_size)
    return None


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

    if e_phnum > 1024 or e_phoff + e_phnum * 56 > len(data):
        fail("program header table out of bounds")

    min_vaddr: int | None = None
    max_vaddr = 0
    executable_entry = False
    load_segments: list[tuple[int, int, int, int, int]] = []
    dynamic_phdrs: list[tuple[int, int]] = []
    note_phdrs: list[tuple[int, int]] = []
    tls_segments: list[tuple[int, int, int, int, int]] = []
    eh_frame_phdrs: list[tuple[int, int, int]] = []

    for idx in range(e_phnum):
        p_type, p_flags, p_offset, p_vaddr, _p_paddr, p_filesz, p_memsz, p_align = struct.unpack_from(
            "<IIQQQQQQ", data, e_phoff + idx * 56
        )
        if p_type == PT_INTERP:
            fail("ELF PT_INTERP is not supported")
        if p_type == PT_LOAD:
            if (p_flags & 3) == 3:
                fail("writable and executable PT_LOAD segment violates W^X")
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
                load_segments.append((p_vaddr, p_offset, p_filesz, p_memsz, p_flags))
            if (p_flags & 1) != 0 and p_vaddr <= e_entry < p_vaddr + p_memsz:
                executable_entry = True
        elif p_type == PT_DYNAMIC:
            dynamic_phdrs.append((p_vaddr, p_filesz))
        elif p_type == PT_NOTE:
            note_phdrs.append((p_offset, p_filesz))
        elif p_type == PT_TLS:
            tls_segments.append((p_offset, p_vaddr, p_filesz, p_memsz, p_align))
        elif p_type == PT_GNU_EH_FRAME:
            eh_frame_phdrs.append((p_offset, p_vaddr, p_filesz))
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
    if len(tls_segments) > 1:
        fail(f"expected at most 1 PT_TLS segment, found {len(tls_segments)}")
    if len(eh_frame_phdrs) > 1:
        fail(f"expected at most 1 PT_GNU_EH_FRAME segment, found {len(eh_frame_phdrs)}")
    for eh_off, eh_vaddr, eh_fsz in eh_frame_phdrs:
        if eh_fsz > 0:
            if eh_off + eh_fsz > len(data):
                fail("PT_GNU_EH_FRAME file range out of bounds")
            if not any(lv <= eh_vaddr and eh_vaddr + eh_fsz <= lv + lfsz for lv, _lo, lfsz, _lmsz, _lfl in load_segments):
                fail("PT_GNU_EH_FRAME header is not inside any PT_LOAD file range")

    page_spans: list[tuple[int, int]] = []
    for vaddr, _off, _fsz, msz, _fl in load_segments:
        ps = (vaddr - min_vaddr) & ~4095
        pe = (vaddr - min_vaddr + msz + 4095) & ~4095
        for qs, qe in page_spans:
            if ps < qe and qs < pe:
                fail("overlapping page-aligned PT_LOAD segments")
        page_spans.append((ps, pe))

    tls_memsz = 0
    if tls_segments:
        t_off, t_vaddr, t_filesz, t_memsz, t_align = tls_segments[0]
        if (t_memsz != 0 or t_align != 0) and (t_align == 0 or (t_align & (t_align - 1)) != 0 or t_align > 4096):
            fail(f"invalid PT_TLS alignment {t_align}")
        if t_filesz > t_memsz or (t_filesz > 0 and (t_vaddr % t_align) != (t_off % t_align)):
            fail("invalid PT_TLS filesz/alignment")
        if t_off + t_filesz > len(data):
            fail("PT_TLS file range out of bounds")
        if t_memsz != 0 and t_filesz > 0:
            t_end = t_vaddr + t_filesz
            if not any(lv <= t_vaddr and t_end <= lv + lfsz for lv, _lo, lfsz, _lmsz, _lfl in load_segments):
                fail("PT_TLS template is not inside any PT_LOAD file range")
        tls_memsz = t_memsz

    def read_vaddr_slice(vaddr: int, size: int) -> memoryview:
        for lv, lo, lfsz, lmsz, _lfl in load_segments:
            if lv <= vaddr and vaddr + size <= lv + lmsz:
                rel = vaddr - lv
                if rel + size <= lfsz:
                    return memoryview(data)[lo + rel : lo + rel + size]
                buf = bytearray(size)
                if rel < lfsz:
                    avail = lfsz - rel
                    buf[:avail] = data[lo + rel : lo + rel + avail]
                return memoryview(buf)
        fail(f"virtual range [{vaddr:#x}, {vaddr + size:#x}) outside PT_LOAD segments")
        raise AssertionError

    def vaddr_in_loaded(vaddr: int, size: int) -> bool:
        return any(lv <= vaddr and vaddr + size <= lv + lmsz for lv, _lo, _lfsz, lmsz, _lfl in load_segments)

    reloc_count = 0
    for dyn_vaddr, dyn_size in dynamic_phdrs:
        if dyn_size % 16 != 0:
            fail(f"invalid PT_DYNAMIC size {dyn_size}")
        dyn_view = read_vaddr_slice(dyn_vaddr, dyn_size)
        rela_addr = 0
        rela_size = 0
        rela_ent = 0
        terminated = False
        for off in range(0, dyn_size, 16):
            tag, val = struct.unpack_from("<QQ", dyn_view, off)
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
            rela_view = read_vaddr_slice(rela_addr, rela_size)
            for roff in range(0, rela_size, 24):
                r_offset, r_info, _r_addend = struct.unpack_from("<QQq", rela_view, roff)
                if r_info == 0:
                    continue
                if r_info != rel_code:
                    sym = r_info >> 32
                    rtype = r_info & 0xFFFFFFFF
                    fail(f"unsupported relocation type={rtype} sym={sym} (only symbol-free RELATIVE={rel_code} allowed)")
                if not vaddr_in_loaded(r_offset, 8):
                    fail(f"relocation target {r_offset:#x} outside PT_LOAD segments")
                if r_offset < rela_addr + rela_size and r_offset + 8 > rela_addr:
                    fail("relocation overwrites .rela.dyn")
                reloc_count += 1

    found_request: tuple[int, int, int] | None = None
    for note_off, note_len in note_phdrs:
        if note_len == 0:
            continue
        if note_len > 65536 or note_off + note_len > len(data):
            fail("invalid ELF PT_NOTE bounds")
        cursor = 0
        while cursor < note_len:
            if note_len - cursor < 12:
                fail("truncated ELF PT_NOTE header")
            pos = note_off + cursor
            if data[pos : pos + 8] == b"MINDREQ1":
                fail("obsolete MINDREQ1 request note (rebuild for MINDREQ2)")
            if data[pos : pos + 7] == b"MINDREQ":
                fail("legacy un-headered .mind_request in PT_NOTE (rebuild for ABI 53+)")
            namesz, descsz, ntype = struct.unpack_from("<III", data, pos)
            npad = align4(namesz)
            dpad = align4(descsz)
            step = 12 + npad + dpad
            if step > note_len - cursor:
                fail("truncated ELF PT_NOTE body")
            owner = data[pos + 12 : pos + 12 + namesz]
            is_mind = namesz == 5 and owner == b"MIND\x00"
            if is_mind and ntype == 1:
                if found_request is not None:
                    fail("duplicate MIND request PT_NOTE")
                raw_desc = data[pos + 12 + npad : pos + 12 + npad + descsz]
                if raw_desc[:8] == b"MINDREQ1":
                    fail("obsolete MINDREQ1 request note (rebuild for MINDREQ2)")
                if descsz != 20:
                    fail(f"malformed MIND request PT_NOTE size {descsz} (expected 20 for MINDREQ2)")
                if raw_desc[:8] != b"MINDREQ2":
                    fail(f"unsupported MIND request magic {raw_desc[:8]!r}")
                found_request = struct.unpack_from("<III", raw_desc, 8)
            elif is_mind:
                fail(f"unknown MIND PT_NOTE type {ntype}")
            cursor += step

    sh_count = e_shnum
    if sh_count == 0 and e_shoff != 0 and e_shoff + 64 <= len(data):
        sh_count = struct.unpack_from("<Q", data, e_shoff + 0x20)[0]

    if found_request is None:
        legacy = find_section(data, e_shoff, e_shentsize, e_shnum, e_shstrndx, b".mind_request")
        if legacy is not None and legacy[1] > 0:
            sec_bytes = data[legacy[0] : legacy[0] + legacy[1]]
            if sec_bytes[:8] == b"MINDREQ1":
                fail("obsolete MINDREQ1 .mind_request section without PT_NOTE (rebuild for MINDREQ2)")
            fail("legacy .mind_request section without PT_NOTE (rebuild for ABI 53+)")
        if require_request:
            fail("missing PT_NOTE .mind_request")

    req_flags, req_mem, req_more = found_request if found_request is not None else (0, 0, 0)
    return {
        "machine": e_machine,
        "span": span,
        "sections": sh_count,
        "relocations": reloc_count,
        "tls_memsz": tls_memsz,
        "request_flags": req_flags,
        "request_memory_mib": req_mem,
        "request_more": req_more,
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
            f"sections={info['sections']} relocs={info['relocations']} tls={info['tls_memsz']}B "
            f"req_flags={info['request_flags']:#x} req_mem={info['request_memory_mib']}MiB"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
