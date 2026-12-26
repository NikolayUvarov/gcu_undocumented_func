# 000-KRN-0454 — aarch64 programs linked without the Cortex-A53 erratum 843419

**Type:** toolchain · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Main task:** 205 · **Roadmap:** track H (the boards) · **Constitution:** MC-12.1, MC-12.9

**Found by:** KRN and PRT, while reviewing MOB's RAM `init` for the Mi Max 3 (100005-MOB-0083)

## Problem

- **The erratum.** On a Cortex-A53 up to r0p4 a load or store may use a wrong address when three things meet:
  - an `ADRP` lies in the last two words of a 4 KiB page;
  - a load or store follows it;
  - at once, or one instruction later, a load or store goes through the `ADRP`'s register with an unsigned immediate.
- **Who has the core:** the Orange Pi Zero Plus2 (H5) and the Orange Pi Zero 3 (H618), four Cortex-A53 each. Their revision is not in our logs. On r0p4 bit 8 of `REVIDR_EL1` says that the chip has it fixed. Linux 6.12 (`arch/arm64/kernel/cpu_errata.c`) lists neither the Mi Max 3's Kryo 260 nor the Cortex-A55 of the POCO C40.
- **What we do about it: nothing.** The linker parts such instructions with `--fix-cortex-a53-843419`. Rust passes that option for `aarch64-unknown-none`, but not for our `aarch64-unknown-none-softfloat` (seen with `rustc --print target-spec-json`, nightly-2026-10-02).
- **How many there are.** An image of 2026-12-24 (3120f522b0) holds 23 such places in 13 of its 159 programs: `parse` 8, `ask`, `blocks` and `mail` 2 each, `agent`, `dictate`, `mindvm`, `say`, `shell`, `sunxi_mmc`, `www` and two test kernels 1 each. The kernel and the loader of that image hold none, by chance: each build lays the code out anew.
- **No failure on a board is known to come from it.** QEMU does not model it.

## Plan

1. `.cargo/config.toml` at the root gives the option to every crate's aarch64 build. Cargo joins it to the crate's own flags, so no other track's file changes. The fixtures that `scripts/build_aarch64.sh` compiles with `rustc` get it there.
2. `scripts/check_a53.py` looks for the instructions in ELF and PE files. `scripts/build_aarch64.sh` runs it over the whole image and stops at one. The loader is checked too, as the linker for PE files has no such option.
3. A host test checks the script against instructions written by hand, and against what the linker makes of the sequence with and without the option.

## Not in this task

- The erratum 835769 (a multiply-accumulate after a load or store) concerns the same core. It is looked at separately, as the compiler and not the linker avoids it.
- Programs that other compilers make on or for MIND Core. `scripts/check_a53.py` can be run on them.

## Acceptance criteria

- [x] `parse`, built from `main` 2fd2bf8b14, holds two such places without the option and none with it (2026-12-25).
- [x] The host test (`tests/check_a53_test.py`) passes, and fails without the shared option or without the check in the build (2026-12-25). "host tests" passed on x32-128.
- [x] A full aarch64 image is built with the check in place, and holds none: 166 programs, the loader and the test programs included (856bd94597).
- [x] The aarch64 groups pass in a round's gate: `r261b` of 57ff620b6262 (2026-12-26). Before it, on 856bd94597: "tools" and "boot and fault containment" (x32-128), "programs, shell and four CPUs", "the board from a device tree, under U-Boot" and "the updater and the modes" (acc-2) passed.
- [ ] A Cortex-A53 board runs a system built so, with its `MIDR_EL1` and `REVIDR_EL1` recorded in `hwdocs/`. Asked of MOB for the H5 on 2026-12-25.

**Landed in round 261** (`main` 57ff620b6262, 2026-12-26). The issue waits for a Cortex-A53 board.

## Related

[knowledge/51](../knowledge/51-cortex-a53-erratum-843419.md) (what was learned), [205](205-aarch64-boards.md), 100005-MOB-0083, [000-KRN-0436](000-KRN-0436-copied-code-visible-to-instruction-fetch.md) (what QEMU does not model either).
