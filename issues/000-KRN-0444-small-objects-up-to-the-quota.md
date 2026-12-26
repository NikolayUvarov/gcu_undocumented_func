# 000-KRN-0444 — Small objects of a program's heap up to its quota

**Type:** library (`libmind`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** track G · **Constitution:** MC-3.13, MC-5.1

**Asked by:** APP, 2026-12-24 (`issues/requests-KRN.md`), for [259](../issues-done/259-spreadsheet.done).

## Problem

`libmind/src/heap.rs` gives objects of up to 256 KiB at most 12 arenas of 1 MiB. The bound dates from [052](../issues-done/052-program-heap.done), when a task had 16 MiB in 32 blocks. Since then a program asks for the memory it needs (264-KRN-0357) and has up to 4096 blocks (ABI 52), so nothing but the heap holds small objects to 12 MiB.

- `calc`, which asks for 320 MiB, ends with `PANIC: memory allocation of 592 bytes failed` when it opens a workbook of 100 000 rows and 400 000 cells (APP: QEMU x86-64, 512 MiB, 4 CPUs; 259-APP-0298). On the host the same book takes 35 MiB.
- The size classes are powers of two: a B-tree node of 592 bytes takes 1024.

## Plan

- **Arenas until the kernel refuses one.** The records of the first 12 stay in the heap itself, so a small program takes what it took. The 13th moves all records to pages of their own, which double as they fill.
- **A full arena costs one comparison.** Each record keeps a bound on its longest free run, so hundreds of full arenas are not searched page by page.
- **Classes between the powers of two** from 48 to 768 bytes: 592 bytes take 768. Between 1024 and 2048 one would save nothing, two objects a page either way.

Not in this task: arenas given back to the kernel. As before, a program keeps the arenas it once had.

## Acceptance criteria

- [x] `tests/heap_host.rs`: small objects go on past the first arenas until the source refuses, none overlaps another or is overwritten, and a freed one is used again; runs in 300 arenas are found, freed and found again; every size up to 2048 at every alignment keeps the alignment.
- [x] `calc` opens a table of 100 000 rows and 400 000 cells in QEMU, and it fails without the change.
- [x] The groups that run many programs pass on both architectures.
- [x] APP adds a sheet of 100 000 rows to the `edit` suite: `calc_large_check` opens one with 400 000 different texts (APP's 6ad493e31).

## Progress

**2026-12-24.** Made in `libmind/src/heap.rs`, on the branch `claude/000-KRN-0444-small-objects-up-to-the-quota`.

- **`calc`,** which is not in `main` yet, from the trial tree of round 258 (5bb9217c1ffe) with this heap (QEMU x86-64, TCG, 4 CPUs, 512 MiB): a CSV of 100 000 rows and 400 000 cells (4.3 MB) is ready in 5.8 s, and `--line D100001 A100001` prints the last row's values. The same `calc` built with `main`'s heap ends with `PANIC: memory allocation of 592 bytes failed`.
- **Cost on the host** (`rustc -O`, 10 000 live objects of 8 to 707 bytes, 20 million pairs of freeing and allocating, three runs each): 6.1 to 7.6 ns a pair, and 6.9 to 7.4 ns before. The objects lie in 1109 pages, and in 1311 before.
- **At 37b16beccb:** `x86: keys, shell, tools` (1068 s, acc2) and `aarch64: programs, shell and four CPUs` (638 s, acc1) pass. On the trial tree with this heap, `calc`'s table and the suites of `edit`'s large files, `read`, `gallery` and `camera` pass (QEMU x86-64, TCG).

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). The issue waits for APP's sheet of 100 000 rows in the `edit` suite.

## Related

[052](../issues-done/052-program-heap.done), [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done), [259](../issues-done/259-spreadsheet.done)
