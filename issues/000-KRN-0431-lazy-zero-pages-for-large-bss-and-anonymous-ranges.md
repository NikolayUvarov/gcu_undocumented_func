# 000-KRN-0431 — Lazy zero pages for a large `.bss` and for anonymous ranges, charged as they are touched

**Type:** kernel, ABI · **Owner:** `KRN`; LNK may make it under KRN's review · **Priority:** P2 · **Status:** open (2026-12-21) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-3.13, MC-5.1, MC-12.3, MC-12.4

**Asked by:** LNK, 2026-12-21, question 4 of the Linux-personality request ([000-KRN-0430](000-KRN-0430-linux-programs-under-a-runtime-in-their-own-task.md)). KRN's answer: yes, as a native feature first.

## Problem

- `spawn_internal` allocates and zeroes the whole span of the loaded segments (`Region::task`, then `elf.load()`'s fill).
- A Rattle program's writable segment has a file size of 0x1000 and a memory size of 0x10020000, so it costs 256 MiB of frames before its first instruction. LNK measured a peak RSS of 192 KiB for it on Linux.
- On QEMU's 512 MiB such a program cannot start, and a native program with a large `.bss` or a large anonymous range pays the same way.

## Plan

1. **Lazy pages of the image.**
   - The kernel maps the pages that hold file data eagerly.
   - Every page past a writable segment's file size, above a threshold set in `abi.rs`, is mapped on its first fault, zeroed and charged to the task.
   - `elf.rs` gets a load that fills only the eager part.
2. **A native anonymous range** for DEV's POSIX layer and 0430's runtime: a range of lazy zero pages in the task's address space.
   - It extends 264-KRN-0357's mapping table and its bounds, so it is not a second mechanism.
   - Freeing it returns its frames. `DONTNEED` keeps the range and drops its frames.
   - A range of 2 MiB or more is placed on a 2 MiB boundary. Rattle's heap keeps 2 MiB-aligned segments and otherwise maps and unmaps again for alignment: in LNK's prototype `cobscrc` made 7 mmap and 5 munmap calls, against 2 mmap on Linux.
3. **Memory stays bounded (MC-3.13).**
   - A touched page is charged to the task's memory quota when it is touched.
   - A touch past the quota ends the task with a named status. It is never a hang or a silent reclaim.
   - The status is stated in `docs/profile` beside the quota.
   - The range itself is bounded by the mapping table's charge (ABI 52).
4. **An explicit transition:** a new ABI version, with no reading of the old behaviour (AGENTS.md section 3).

## Acceptance criteria

1. A test program with a 256 MiB `.bss` starts in QEMU with 512 MiB, on x86_64 and aarch64. Its frames, read with `stat memory`, grow with the pages it touches, not with the span.
2. A program that touches past its quota ends with the named status, and every other task runs on.
3. The existing suites pass on both architectures, and the kernel budget is updated in the same commit.
