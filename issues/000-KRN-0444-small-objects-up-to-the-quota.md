# 000-KRN-0444 — Small objects of a program's heap up to its quota

**Type:** library (`libmind`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** track G · **Constitution:** MC-3.13, MC-5.1

**Asked by:** APP, 2026-12-24 (`issues/requests-KRN.md`), for [259](259-spreadsheet.md).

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

- [ ] `tests/heap_host.rs`: small objects go on past the first arenas until the source refuses, none overlaps another or is overwritten, and a freed one is used again; runs in 300 arenas are found, freed and found again; every size up to 2048 at every alignment keeps the alignment.
- [ ] `calc` opens a table of 100 000 rows and 400 000 cells in QEMU, and it fails without the change.
- [ ] The groups that run many programs pass on both architectures.
- [ ] APP adds a sheet of 100 000 rows to the `edit` suite.

## Related

[052](../issues-done/052-program-heap.done), [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done), [259](259-spreadsheet.md)
