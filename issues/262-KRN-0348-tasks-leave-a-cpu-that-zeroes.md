# 262-KRN-0348 — The tasks of a CPU that zeroes a large block run on an idle CPU meanwhile

**Type:** kernel (`scheduler.rs`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-11) · **Blocked by:** — · **Main task:** [262](262-model-runtime-on-the-machines-full-hardware.md) · **Constitution:** MC-2.13, MC-5.6, MC-12.1

## Problem

[262-KRN-0165](../issues-done/262-KRN-0165-the-boot-cpu-keeps-its-tick-while-it-zeroes.done) left this open: the tasks of the CPU that zeroes a large block still wait for the block. `docs/profile/clocks.md` lists it as not provided.

- A program's large block (more than 64 MiB) is zeroed in 2 MiB pieces, with the lock let go and interrupts taken between them. The program stays the CPU's running task until the block is done: no task switch interrupts a system call.
- Every other task of that CPU waits meanwhile, system services included. Under QEMU a GiB takes seconds, more beside another gate lane.
- **Round 220** (2026-12-10, "aarch64: RAM, ACPI and PCI above 4 GiB", x32): `memtest big 16384 hold` zeroed its 1 GiB blocks on CPU 0. The stuck record (`logs/r220/x32-10` on x32) shows, at 183.1 s and again 1 s later:
  - `memtest` running on CPU 0, CPU 0 in EL1 with its interrupts masked, between two windows;
  - `vfs_server`, `compositor`, `virtio_net`, `tls` and others ready on CPU 0 and not run;
  - the shell waiting for `vfs_server`'s reply. Its `logs` command did not answer in the suite's 8 s, and the group failed.

  It passed when run again alone.
- Round 218's failure in the same group (a 10 ms sleep on CPU 1 that took 1853 ms while CPU 0 zeroed, on x32-2) is a sleep of another CPU, which 262-KRN-0165 covers. It is not explained by this change and is not claimed fixed; locally the same check gives 14–25 ms.

## Plan

`move_waiting` already lets an application whose wait ended run on an idle CPU while its own runs a system-band task (000-KRN-0231). `select` sends it back to its own CPU once it waits again.

1. **A mark:** `ZEROING` becomes a three-state mark per CPU: 1 while the CPU zeroes a block or revokes in steps, 2 while it takes interrupts between the pieces, 0 otherwise.
2. **The move:** while a CPU is marked, `move_waiting` moves its ready tasks of either band to an idle CPU. This includes one preempted there. Workers and the running task stay, as before.
3. **At once:** the system call that leaves a block to zero marks its CPU as readied, so the tasks already ready there move as the steps begin.
4. **No new lines:** the kernel stays at its budget of 8790 lines.

With no idle CPU, or on one CPU, the tasks still wait as before. The profile says so.

## Acceptance criteria

1. The kernel builds on x86 and aarch64 without warnings, within its line budget.
2. `big_memory_check` measures, while CPU 0 zeroes 3 GiB, how long the shell's `uptime` takes (it goes through services on CPU 0). Its bound fails without this change and passes with it, on x86 and aarch64 under QEMU, measured here.
3. The gate is green with it.
4. `docs/profile/clocks.md` states what is left: tasks wait only when no other CPU is idle.

## Progress

- **2026-12-11:** made on `claude/262-KRN-0348-tasks-leave-a-zeroing-cpu`. Checked here, under QEMU TCG with 4 CPUs and nothing else running, on `main` 293249a6e:
  - **Build and size:** the kernel builds for x86 and aarch64 without warnings, at 8790 lines of its 8790.
  - **Before and after:** the normal suite with 6 GiB, the shell's longest answer while CPU 0 zeroed 3 GiB:

    | | main's kernel | this change |
    |---|---|---|
    | x86 | 2.2 s and 3.2 s, of 3 and 4.2 s | 0.3 s and 0.2 s |
    | aarch64 | 6.5 s and 4.3 s, of 7 and 4.9 s | 0.1 s, twice |

  - **The new bound** (half the time the blocks took, at least 1 s): it fails with main's kernel on both architectures ("the shell answered in 3.2 s while 3 GiB took 4.2 s"; 4.3 s of 4.9 s). It passes with this change, and so does the whole suite.
  - **The sleep on CPU 1 meanwhile:** 14–25 ms before and after.

  These are QEMU's figures; a machine's are not measured (MC-12.1). Criteria 1, 2 and 4 are met; 3 waits for the gate.

## Related

- [262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done): large private memory, zeroed outside the lock.
- [262-KRN-0165](../issues-done/262-KRN-0165-the-boot-cpu-keeps-its-tick-while-it-zeroes.done): the boot CPU keeps its tick while it zeroes.
- 000-KRN-0231: an application runs on an idle CPU while its own runs a system-band task.
- [000-KRN-0349](000-KRN-0349-a-programs-start-beside-another-gate-lane.md): rounds 221 and 222's x86 stalls, which had another cause.
