# 64 — One virtual CPU held back: what an overloaded host does to a guest, made on purpose

**Scope:** QEMU 8.2.2, x86-64 under TCG, 4 CPUs, in a Linux container (2026-12-30, 000-KRN-0277). Not tried: KVM, aarch64, a real overloaded host.

## Why

Some failures come only on an overloaded host and pass on the next run. A load of 50 is hard to make and does not say which CPU it hit. The host's scheduler does one thing to the guest: it takes a virtual CPU away for a while, and the guest's clock and its other CPUs run on. That can be done directly.

## How

Each virtual CPU is a thread of QEMU's. QMP's `query-cpus-fast` names it (`thread-id`). The process that started QEMU may trace it:

1. `ptrace(PTRACE_SEIZE, thread)`, then `ptrace(PTRACE_INTERRUPT, thread)` and `waitpid(thread, __WALL)`: that thread alone stops.
2. Sleep for as long as the CPU is to be away.
3. `ptrace(PTRACE_DETACH, thread)`: it goes on.

`HeldCpu` in `tests/qemu_smoke.py` does it from Python through `ctypes`. It needs no root where a parent may trace its child (Yama's `ptrace_scope` 0 or 1).

## What it showed

- `SIGSTOP` of the whole process is a weaker test. The clock jumps too, but every CPU stops and goes on together. With the same program and the same kernel its result changed from run to run: 774 to 2228 of 3000 lines lost in each of six rounds while another QEMU ran beside it, then 178 in one round of six, then none in five rounds of 8 stops each.
- One CPU held for 1.2 s, three times, lost 1166 to 1401 of 1500 lines in 4 rounds of 4, on the two CPUs that mattered, and none on the other two. So hold each CPU in turn: which one matters depends on where the tasks were placed at boot.
- A CPU that was idle matters as well. A task woken for it cannot start, and the kernel sees that only in a wake interrupt nobody took.
- A guest that measures patience by its clock blames the wrong party. What the machine really ran is in the ticks its CPUs took.

## In a check

Read QEMU's console while the CPU is held, or a full pipe holds the guest back as well. Give the wait after it a wide limit: the guest has lost seconds.
