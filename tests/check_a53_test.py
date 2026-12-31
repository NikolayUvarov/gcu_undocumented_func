#!/usr/bin/env python3
"""scripts/check_a53.py against instructions written by hand (000-KRN-0454): the sequence at both places of a page, with and
without an instruction between, and what is not the sequence. With an assembler and a linker for aarch64 at hand, also that
the script names just the places the linker parts, for each form of load and store (000-KRN-0462). No emulator."""
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import check_a53 as check

NOP = 0xD503201F
ADRP_X8 = 0x90000008
LDR_X0_X1 = 0xF9400020     # ldr x0, [x1]
STR_X0_X1 = 0xF9000020     # str x0, [x1]
STP_X0_X2_X1 = 0xA9000820  # stp x0, x2, [x1]
LDR_X2_X8 = 0xF9400102     # ldr x2, [x8]
STR_W2_X8 = 0xB9000502     # str w2, [x8, #4]
LDR_X2_X9 = 0xF9400122     # ldr x2, [x9]
ADD_X8_X8 = 0x91000108     # add x8, x8, #0
B_NEXT = 0x14000001
CASES = [
    ("a load through the register", 0xFF8, [ADRP_X8, LDR_X0_X1, LDR_X2_X8], True),
    ("in the page's last word", 0xFFC, [ADRP_X8, STR_X0_X1, STR_W2_X8], True),
    ("one instruction between", 0xFF8, [ADRP_X8, STP_X0_X2_X1, NOP, LDR_X2_X8], True),
    ("a vector register of the same number is loaded", 0xFF8, [ADRP_X8, 0x3DC00028, LDR_X2_X8], True),   # ldr q8, [x1]
    ("a pair of vector registers stored", 0xFF8, [ADRP_X8, 0xAD000028, LDR_X2_X8], True),                # stp q8, q0, [x1]
    ("a pair of vector registers loaded", 0xFF8, [ADRP_X8, 0xAD400028, LDR_X2_X8], False),               # ldp q8, q0, [x1]
    ("a pair loaded", 0xFF8, [ADRP_X8, 0xA94CDFF6, LDR_X2_X8], False),                                   # ldp x22, x23, [sp, #200]
    ("a prefetch whose operation has the same number", 0xFF8, [ADRP_X8, 0xF9800028, LDR_X2_X8], True),   # prfm #8, [x1]
    ("elsewhere in the page", 0xFF4, [ADRP_X8, LDR_X0_X1, LDR_X2_X8], False),
    ("no load or store after it", 0xFF8, [ADRP_X8, ADD_X8_X8, LDR_X2_X8], False),
    ("a branch between", 0xFF8, [ADRP_X8, LDR_X0_X1, B_NEXT, LDR_X2_X8], False),
    ("two instructions between", 0xFF8, [ADRP_X8, LDR_X0_X1, NOP, NOP, LDR_X2_X8], False),
    ("through another register", 0xFF8, [ADRP_X8, LDR_X0_X1, LDR_X2_X9], False),
    ("the register loaded anew", 0xFF8, [ADRP_X8, 0xF9400028, LDR_X2_X8], False),                        # ldr x8, [x1]
    ("the register written back", 0xFF8, [ADRP_X8, 0xF8408500, LDR_X2_X8], False),                       # ldr x0, [x8], #8
    ("a load from beside the code", 0xFF8, [ADRP_X8, 0x58000040, LDR_X2_X8], True),                      # ldr x0, #8
]
# Every form of load and store after the ADRP, each in a page of its own.
FORMS = ["ldr x0, [x1]", "ldr x8, [x1]", "ldrb w0, [x1, #1]!", "ldur x0, [x1, #3]", "ldr x0, [x1, x2]", "ldtr x0, [x1]", "str x0, [x1]",
         "str x0, [x8], #8", "ldr q8, [x1]", "ldr x0, there0", "ldr x8, there0", "prfm pldl1keep, [x1]", "ldxr x0, [x1]", "ldar x8, [x1]",
         "stlr x0, [x1]", "stp x0, x2, [x1]", "stp x0, x2, [x1, #16]!", "stp q0, q1, [x1], #32", "stnp x0, x2, [x1]", "ldp x0, x2, [x1]",
         "ldp x0, x2, [x1, #16]!", "ldp q0, q1, [x1]", "ldnp x0, x2, [x1]", "st1 {{v0.16b}}, [x1]", "st1 {{v0.8b, v1.8b}}, [x1], #16",
         "st1 {{v0.b}}[1], [x1]", "st1 {{v0.d}}[1], [x1], #8", "ld1 {{v0.16b}}, [x1]", "ld1 {{v0.s}}[1], [x1]", "st2 {{v0.16b, v1.16b}}, [x1]",
         "st2 {{v0.b, v1.b}}[1], [x1]", "add x0, x1, #1"]


def text(at, words):
    code = [NOP] * 2048
    code[at // 4:at // 4 + len(words)] = words
    return struct.pack("<2048I", *code)


def elf(code, address):
    header = b"\x7fELF\2\1\1" + bytes(9) + struct.pack("<HHIQQQIHHHHHH", 3, 183, 1, 0, 64, 0, 0, 64, 56, 1, 0, 0, 0)
    return header + struct.pack("<IIQQQQQQ", 1, 5, 120, address, address, len(code), len(code), 4096) + code


def pe(code, address):
    start = 64 + 24 + 40
    header = b"MZ" + bytes(58) + struct.pack("<I", 64) + b"PE\0\0" + struct.pack("<HHIIIHH", 0xAA64, 1, 0, 0, 0, 0, 0)
    return header + b".text\0\0\0" + struct.pack("<IIIIIIHHI", len(code), address, len(code), start, 0, 0, 0, 0, 0x60000020) + code


def main():
    for name, at, words, wanted in CASES:
        for base in (0, 0x12000):
            found = check.sequences(base, text(at, words))
            assert found == ([base + at] if wanted else []), (name, [hex(a) for a in found])
        # The part's own address counts, not its place in the file.
        assert bool(check.sequences(0x7F0, text(at - 0x7F0, words))) == wanted, name
    for build in (elf, pe):
        for name, at, words, wanted in CASES[:1] + CASES[6:7]:
            found = [a for address, code in check.code(build(text(at, words), 0x3000)) for a in check.sequences(address, code)]
            assert found == ([0x3000 + at] if wanted else []), (build.__name__, name, found)
    other = elf(text(0xFF8, CASES[0][2]), 0)
    assert not list(check.code(other[:18] + b"\x3e\0" + other[20:])) and not list(check.code(b"#!/bin/sh\n"))
    with tempfile.TemporaryDirectory(prefix="check-a53-") as temp:
        bad, good, none = Path(temp, "bad.elf"), Path(temp, "good.elf"), Path(temp, "none.txt")
        bad.write_bytes(other)
        good.write_bytes(elf(text(0xFF4, CASES[0][2]), 0))
        none.write_text("no program\n")
        run = lambda *files: subprocess.run([sys.executable, ROOT / "scripts/check_a53.py", *files], capture_output=True, text=True)
        assert run(good).returncode == 0 and run(temp).returncode == 1 and "bad.elf" in run(temp).stderr
        assert run(none).returncode != 0, "a check of nothing must not pass"
        lld = linker()
        if lld:
            linked(Path(temp), lld)
    # Every aarch64 program of the tree links with the option: the shared file is there, and the build runs the check.
    shared = (ROOT / ".cargo/config.toml").read_text()
    assert "[target.aarch64-unknown-none-softfloat]" in shared and '"link-arg=--fix-cortex-a53-843419"' in shared
    assert 'scripts/check_a53.py" "$OUT"' in (ROOT / "scripts/build_aarch64.sh").read_text()
    print(f"PASS: check_a53.py: {len(CASES)} sequences by hand, ELF and PE, the tree's option" + ("" if lld else "; no linker here to try the option"))


def linker():
    found = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, cwd=ROOT) if shutil.which("rustc") else None
    tools = sorted(Path(found.stdout.strip()).glob("lib/rustlib/*/bin/rust-lld")) if found and found.returncode == 0 else []
    return tools[0] if tools else None


def linked(temp, lld):
    """rust-lld parts the forms the script names, and no other."""
    source, obj = temp / "a.rs", temp / "a.o"
    pages = "".join(f'".balign 4096", ".space 0xff8", "adrp x8, there", "{form}", "ldr x2, [x8, :lo12:there]", "ret", ' for form in FORMS)
    source.write_text('#![no_std]\n#![no_main]\ncore::arch::global_asm!(".arch_extension simd", ".section .text._start,\\"ax\\"; .balign 4096; .globl _start; _start:",\n'
                      + pages + '".balign 8; there0: .quad 1", ".data; .balign 8; there: .quad 1");\n'
                      '#[panic_handler] fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }\n')
    subprocess.run(["rustc", "--edition=2021", "--target", "aarch64-unknown-none-softfloat", "-Cpanic=abort", "--emit=obj", "-o", obj, source], check=True, cwd=ROOT)
    images = []
    for option in ([], ["--fix-cortex-a53-843419"]):
        out = temp / "linked.elf"
        subprocess.run([lld, "-flavor", "gnu", *option, "-o", out, obj], check=True)
        images.append(list(check.code(out.read_bytes())))
    (address, before), = images[0]
    named = {(at - address) // 0x2000 for at in check.sequences(address, before)}
    # A form begins its page anew, after the one before ran into the next: every second page.
    parted = {k for k in range(len(FORMS)) if struct.unpack_from("<I", images[1][0][1], 0x2000 * k + 0x1000)[0] >> 26 == 5}  # now a branch
    # rust-lld takes a load of vector register 8 for one of x8 and leaves the place: the script names it all the same.
    alone = {FORMS.index("ldr q8, [x1]")}
    assert named == parted | alone and not parted & alone, ([FORMS[k] for k in named - parted], [FORMS[k] for k in parted - named])
    left = {(at - address) // 0x2000 for part, code in images[1] for at in check.sequences(part, code)}
    assert left == alone and len(parted) == 18, (left, len(parted))


if __name__ == "__main__":
    main()
