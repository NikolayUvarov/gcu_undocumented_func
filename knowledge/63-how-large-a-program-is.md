# How large a program is, and what makes it so

What was measured for [000-APP-0368](../issues-done/000-APP-0368-smaller-programs.done) on 2026-12-30: the x86-64 image of the APP branch at 9f04acc3f, 157 programs, `nightly-2026-10-02`. Every release carries all of them, and so does every boot volume.

## What is in the files

| Part | Bytes | Of 70 590 704 |
|------|-------|-------|
| code (`.text`) | 41 743 598 | 59 % |
| read-only data (`.rodata`) | 14 504 293 | 21 % |
| **symbols (`.symtab`, `.strtab`)** | **10 036 002** | **14 %** |
| data that is changed, relocations and the rest | 4 306 811 | 6 % |

- **Nothing in the system reads the symbols.** `loader` goes by the program headers, and `mind::elf_note` by the names of the sections `.mind_request` and `.mind_about`, which stay. On a host the kernel's symbols are read by the checks under `tools/nitrogen_probe/`.
- **`rust-objcopy --strip-all`** from Rust's own toolchain (`lib/rustlib/x86_64-unknown-linux-gnu/bin/`, with `LD_LIBRARY_PATH` at the toolchain's `lib`) takes them out of all 157 files in 0.8 s: 60 496 088 bytes are left. The loaded parts are the same byte for byte. It takes AArch64 files too.

## Symbols of exactly the code that was shipped

A fault's address says nothing without symbols, so there has to be a way back.

- **Setting `strip` in another way for the whole build does not do:** with `CARGO_PROFILE_RELEASE_STRIP=none` in place of `symbols` the code of `calc` had the same length, and 2.3 of its 2.5 million bytes were others. Cargo makes the names of symbols out of the profile too, and the linker orders functions by them.
- **`cargo rustc --release --bin NAME -- -C strip=none`** gives the last step alone the other setting. The code and data are the same byte for byte as in the stripped program, and all symbols are there. Two builds of the same setting are the same as well.

## Code for size

`opt-level = "s"` with `lto = true` and `codegen-units = 1`, all files without symbols, in bytes:

| Program | `3` | `"s"`, LTO, one unit |
|---------|-----|-----|
| `write` | 8 969 736 | 7 001 584 |
| `read` | 3 954 344 | 3 311 544 |
| `calc` | 2 710 240 | 1 818 208 |
| `fm` | 2 462 720 | 2 017 472 |
| `edit` | 2 202 872 | 1 844 280 |
| `shell` | 1 210 368 | 749 992 |
| `wm` | 1 084 696 | 777 400 |

- **Other settings for `write`:** `"s"` alone 7.5 MB, `"z"` with LTO 6.2, `2` with LTO 8.8, `3` with LTO 9.4. So LTO makes code for speed larger and code for size smaller.
- **What it costs,** from the programs' own code in host tests on x86-64, the least of two or three runs (the search: one run):

| Work | `3` | `"s"`, LTO | |
|------|-----|-----|---|
| `write`: 206 real documents laid out as PDF files | 8.51 s | 9.14 s | +7 % (`"z"`: +39 %) |
| `calc`: a sheet of 500 000 cells written, read | 1.14 s, 2.27 s | 1.19 s, 2.54 s | +4 %, +12 % |
| `calc`: the same as CSV, written and read | 89 ms, 135 ms | 103 ms, 146 ms | +16 %, +8 % |
| `read`: 259 pages of real PDF files drawn | 12.6 s | 16.0 s | +27 %, single pages up to +100 % |
| `edit`: a large file searched both ways | 0.43 s | 0.86 s | +97 % |
| `edit`: a macro played over 100 000 lines | 0.92 s | 0.96 s | +4 % |

- So it suits programs that mostly choose what to do next, and not those with short loops over many bytes or dots.
- **It makes frames larger,** as more functions are put into one another. KRN read this from `shell` built with its symbols on x86-64, in bytes, the functions one above another at `reboot` (a trial of the landing queue, 15b967d0de, 2026-12-30; the message `APP/2026-12-30T1651Z-KRN-…` on `internal-dev-messages`):

| | `main` (eb8fdc7227), `3` | e1180d0a9, `"s"` with LTO | the same with MOB's list of 96 services |
|---|---|---|---|
| `shell::main` | 21 256 | 17 400 | 18 552 |
| `Shell::key` | at most 8 600 | 12 104 | 12 104 |
| `power::down` | 11 640 | 11 624 | 13 928 |
| `init::list` (`decode` in `main`) | 11 624 | 17 480 | 20 936 |
| together | at most 53 100 | 58 608 | 65 520 |

  A program's stack is 64 KiB unless its `linker.ld` asks for more (`PT_GNU_STACK`, 262-KRN-0164). Too small a one is seen as the program's end, and init starts the shell again. `shell` has 256 KiB since.
- **Not measured:** AArch64, and the machines themselves.

## Where the code of a large program comes from

In `write` (5.8 MB of code at `3`) about a quarter is the standard library's, made again for each type: sorting (some 90 copies of the stable sort, 0.7 MB) and `BTreeMap` (some 150 copies of an insertion, 0.85 MB in all). `BTreeMap::from_iter` sorts, so each map that is collected brings both. The largest function of `write` has 61 KB.

## The same data in several programs

| Data | Bytes | In |
|------|-------|-----|
| seven fonts (`mind::letters`) | 1 644 268 | `read`, `write` |
| two word lists (`mind::spell`) | 1 152 858 | `edit`, `fm`, `write` |

One copy of each would save 3.9 MB. This is not done. A program would then have to be lent a file of its own release, read it at each start into memory of its own, and say what it does without it. Shared read-only memory filled by `loader` would save the memory as well; there is no such thing yet.
