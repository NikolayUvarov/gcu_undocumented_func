# 000-KRN-0441 — The check of a fragmented frame pool leaves no 48 MiB in one piece on any firmware

**Type:** test · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-12.1

**Found by:** the local run of `aarch64: programs, shell and four CPUs` in this session's container (Ubuntu 24.04), 2026-12-24

## Problem

The third part of `shared_and_segmented_images_check` (`tests/qemu_smoke.py`, suite `ladybird_kernel`, 262-KRN-0356) breaks free memory into 128 KiB holes with three `memtest fragment 140`, then starts an image with 48 MiB of `.bss` and expects a 48 MiB heap block to be refused (`CONTIGUOUS=false`).

- **It fails in the container,** aarch64, 4 CPUs, each time: `[MEMTEST] SEGMENTED MIB=48 CONTIGUOUS=true ZEROED=true RW=true`. The kernel of `main` a94c29726e failed 1 run of 1.
- **Why.** 368 MiB were free before the first holder. Each fills 140 MiB, the holes of the others first, and gives half back, so three touch 280 MiB in all. Up to 88 MiB stay untouched, and 48 MiB of them may be one piece.
- **Why it passed the gates.** Their machines (acc1 and x32 asked) have `qemu-efi-aarch64` 2022.02, the container 2024.02. Where the untouched rest lies depends on how the firmware split the memory: the check passed by that split, not by what it did itself. A gate machine with a newer Ubuntu would fail each time.

The kernel is right in both cases: it gives a block when there is one.

## Plan

Start holders until the last one left less than 48 MiB of what it found free: then no 48 MiB lie in one piece, however the memory is split. What the check expects of the image stays as it is.

## Acceptance criteria

- [x] aarch64, 4 CPUs, `qemu-efi-aarch64` 2024.02: the suite passes on `main`'s kernel, where it failed before.
- [x] The gate's machines (2022.02): `aarch64: programs, shell and four CPUs` (acc1, 643 s), `x86: scheduling, isolation, heap` (x32, 217 s) and `x86: one CPU` (x32, 266 s) pass, at 374b0b59d.

## Related

[262-KRN-0356](../issues-done/262-KRN-0356-large-images-shared-and-in-pieces.done), [000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md)
