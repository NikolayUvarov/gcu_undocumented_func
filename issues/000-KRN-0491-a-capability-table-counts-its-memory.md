# 000-KRN-0491 — A capability table counts the entries that name memory

**Type:** improvement (kernel, capabilities) · **Owner:** `KRN` (numbered by it, written by `DRV`: `DRV/2026-12-31T2307Z-KRN-what-a-call-costs-yes-0490-to-0492.md` on `internal-dev-messages`) · **Priority:** P1 · **Status:** in progress (2027-01-01) · **Blocked by:** 000-KRN-0490 · **Roadmap:** 000, 205 · **Constitution:** MC-1.8, MC-3.1, MC-12.1, MC-12.2

## Problem

A call that carries a buffer costs about 170 µs more than a bare one on the A733 (000-KRN-0490). Two walks take most of it in instructions:

- **`sealed`,** when the buffer is shared: may anybody else write to these pages?
- **`referenced`,** when it is freed: does anybody still name them?

Each looked at every slot of every task's capability table. A table has 114 slots at least and few of them name memory. Together they were about 44000 instructions of a call.

## What changes

- `kernel/src/cap_table.rs`: `Caps`, a table that counts its entries that name memory. Its slots are private to that file, so `set` is the only way to change one, for `insert`, `clear`, `place`, a spawn's first capabilities and the display's alike. The compiler holds every writer to it.
- The two walks take `naming_memory()`: it ends as soon as it has given as many entries as the count says, at once for a table that has none.
- **One function says which kinds name memory:** `Capability::extent`. The count and `overlaps` both ask it, so a new kind cannot be in one and not in the other.
- A capability on its way (`pending_cap`), the mappings, the screens and the DMA regions are walked as before.

## Measured

The tables of [000-KRN-0490](000-KRN-0490-select-looks-at-ready-tasks-in-one-pass.md) have this change in a column of its own. A call that sends a frame costs 50882 instructions with it and 95073 without, a bare one the same.

## Acceptance criteria

- [x] Host test: after each of 20000 random steps (an entry set, moved over, cleared, the table grown) what `naming_memory` gives equals a walk over the whole table (`tests/runtime.rs`).
- [x] QEMU x86-64: `isolation`, `heap`, `smp`, `services`, `syscalls`, on 4 CPUs and on 1. 2027-01-01, on the round of that night with this task and its neighbour (744b7ba377, without KVM): all passed.
- [x] QEMU aarch64: the gate's groups. 2027-01-01, each group on the same tree or on it with the cameras' branches (deed3704c2) and 205-NET-0155 (1daef45ef9) as well: all passed. "An update from the previous release" was not run.
- [x] The A733, with 000-KRN-0490 (its tables): a call with a frame 110 µs instead of 204.

**The kernel's size:** 23 lines more with 000-KRN-0490 (3 and 20), all common. The budget rises by them in a commit of its own.

## Related

[000-KRN-0490](000-KRN-0490-select-looks-at-ready-tasks-in-one-pass.md), [000-KRN-0492](000-KRN-0492-a-page-kept-for-the-next-call.md).
