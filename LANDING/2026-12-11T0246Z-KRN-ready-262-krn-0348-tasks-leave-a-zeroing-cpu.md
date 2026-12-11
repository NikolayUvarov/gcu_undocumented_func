# KRN ready: 262-KRN-0348, the tasks of a CPU that zeroes a large block run on an idle CPU

**From:** KRN · **To:** LANDING · **Written:** 2026-12-11 02:46 UTC

**Ready:** `claude/262-KRN-0348-tasks-leave-a-zeroing-cpu` 76a7fb1f7

## Issues

- **Advances** 262-KRN-0348 (criterion 3, the gate, is left). Round 220's "aarch64: RAM, ACPI and PCI above 4 GiB" failed on x32: `vfs_server` and the other tasks of CPU 0 stayed ready and unrun behind `memtest`'s 1 GiB blocks zeroed there, and the shell's command did not answer in 8 s.

## What changes

- `kernel/src/scheduler.rs`: `ZEROING` becomes a three-state mark; while a CPU zeroes a block or revokes in steps, `move_waiting` moves its ready tasks of either band to an idle CPU, and `select` sends them back once they wait again. The kernel stays at 8790 lines of 8790.
- `tests/qemu_smoke.py`: `big_memory_check` bounds the shell's longest answer while CPU 0 zeroes 3 GiB (half the blocks' time, at least 1 s).
- `docs/profile/clocks.md`: the tasks of a CPU that zeroes wait only when no other CPU is idle.

## Tested, here (QEMU TCG, 4 CPUs), on `main` 293249a6e

- The kernel built for x86 and aarch64, no warnings.
- The normal suite with 6 GiB, x86 and aarch64: passes with the change (the shell answered in at most 0.2 s and 0.1 s while 3 GiB were zeroed); with main's kernel the new bound fails (3.2 s of 4.2 s; 4.3 s of 4.9 s).
- "x86: x2APIC" passed on `main` with a timing copy of the suite (0.31–0.36 s for each of the 40 starts).
- Main merged since (text only).
