# 000-KRN-0466 — Programs without symbols in the images

**Type:** build · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** none · **Roadmap:** I · **Constitution:** MC-12.1

## Problem

APP's request of 2026-12-30, for 000-APP-0368 and round 262's answer on the size of the release. On the x86-64 image of 9f04acc3f, 157 programs take 70,590,704 bytes, and 10,036,002 of them (14 %) are `.symtab` and `.strtab`. Nothing in the system reads them: `loader` goes by the program headers, and `mind::elf_note` by the names of `.mind_request` and `.mind_about`. APP takes them out of its 33 programs with `strip = "symbols"`; the other tracks' programs hold 5.5 MB more.

## Plan

`02_build.sh` and `scripts/build_aarch64.sh` take the symbols out of each program as they copy it into the volume, before the manifest is signed, with the toolchain's own `rust-objcopy --strip-all` (0.8 s for all 157, APP's measurement). `target/` keeps the files with their symbols, for the address of a fault. The kernel keeps its own: the checks under `tools/nitrogen_probe/` read them on a host.

## Acceptance criteria

- [ ] No program in either image has a `.symtab`; the loaded parts are the same byte for byte; `.mind_request` and `.mind_about` are read as before.
- [ ] The two builds of the reproducible-build group still agree.
- [ ] The size of each release before and after is recorded here.

## Progress

**Made on `claude/000-KRN-0466-programs-without-symbols`, 2026-12-30:** `strip_symbols` in `scripts/build_jobs.sh`, called by both build scripts once every program is in the volume. It uses the pinned toolchain's `rust-objcopy` and stops the build if that is missing or fails.

**Tried on programs built before it** (MC-12.1), in the session's container:

| Image | Programs | Before | After |
|---|---|---|---|
| x86-64, 2026-12-30 06:06 UTC, with APP's 33 programs built with symbols too | 155 | 60,347,744 bytes with the kernel | 51,458,400 |
| aarch64, with the test fixtures | 162 | 61,446,488 with the kernels | 47,664,640 |

In each program the entry, every program header and every loaded byte are the same, and so is every section but `.symtab`, `.strtab` and `.comment`, which are gone. `scripts/check_a53.py` finds nothing in the aarch64 ones. An image built by the scripts themselves is still to be tested.

## Related

000-APP-0368, [docs/profile](../docs/profile/README.md).
