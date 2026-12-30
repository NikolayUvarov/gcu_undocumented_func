# 000-KRN-0466 — Programs without symbols in the images

**Type:** build · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** none · **Roadmap:** I · **Constitution:** MC-12.1

## Problem

APP's request of 2026-12-30, for 000-APP-0368 and round 262's answer on the size of the release. On the x86-64 image of 9f04acc3f, 157 programs take 70,590,704 bytes, and 10,036,002 of them (14 %) are `.symtab` and `.strtab`. Nothing in the system reads them: `loader` goes by the program headers, and `mind::elf_note` by the names of `.mind_request` and `.mind_about`. APP takes them out of its 33 programs with `strip = "symbols"`; the other tracks' programs hold 5.5 MB more.

## Plan

`02_build.sh` and `scripts/build_aarch64.sh` take the symbols out of each program as they copy it into the volume, before the manifest is signed, with the toolchain's own `rust-objcopy --strip-all` (0.8 s for all 157, APP's measurement). `target/` keeps the files with their symbols, for the address of a fault. The kernel keeps its own: the checks under `tools/nitrogen_probe/` read them on a host.

## Acceptance criteria

- [ ] No program in either image has a `.symtab`; the loaded parts are the same byte for byte; `.mind_request` and `.mind_about` are read as before.
- [ ] The two builds of the reproducible-build group still agree.
- [ ] The size of each release before and after is recorded here.

## Related

000-APP-0368, [docs/profile](../docs/profile/README.md).
