# 000-KRN-0443 — A blocked receive or interrupt wait ends when the capability it was made with goes, a send when nobody can receive it

**Type:** kernel · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-3.5

**Found by:** KRN, reading the code for [000-KRN-0428](000-KRN-0428-an-endpoints-quota-back-when-its-last-capability-goes.md)

## Problem

MC-3.5 asks that the fate of operations in progress be defined when authority goes. For a task blocked in `IPC_SEND`, `IPC_RECV` or `IRQ_WAIT` it was not: the wait went on after its capability had been revoked or dropped.

## Plan

1. A task blocked in `IPC_RECV` keeps the handle it waits with, and its wait counts only while that handle still names the endpoint with the right to read. An `IRQ_WAIT` counts while the task holds the interrupt.
2. The endpoint sweep ends every other such wait with `ERR_INVALID`, the answer a new call with that handle would get.
3. A send made before its capability went is still delivered: the `isolation` suite's case `b` holds that, and it stays. The sweep ends a send with `ERR_PEER` once no live task can receive on the endpoint, as a new send would be answered.
4. `docs/api` and the profile say so.

## Acceptance criteria

- [x] `ladybird_kernel` on x86-64 and aarch64, 4 CPUs, and on x86-64 with 1 CPU: a wait to receive ends when its capability is revoked, and when it is dropped; a wait to send ends when the endpoint's last capability is dropped.
- [x] The `isolation` suite passes as it was, case `b` included (x86-64, 4 and 1 CPUs, and under x2APIC).
- [ ] The landing gate passes.

## Tested

QEMU under TCG, on `claude/000-KRN-0434-the-image-named-by-its-spawner` 8b660d53f, which holds this change, 000-KRN-0428 and 000-KRN-0440, on x32-128: `x86: scheduling, isolation, heap` (260 s), `x86: one CPU` (287 s), `x86: x2APIC` (278 s), `x86: services, storage, audio` (1,392 s), `aarch64: programs, shell and four CPUs` (622 s).

The first version ended a send as well when its capability went, and case `b` failed there. The rule for sends above comes from that.

## Not shown

The end of an `IRQ_WAIT` is read from the code; no test covers it.

## Related

[000-KRN-0440](000-KRN-0440-a-dead-tasks-memory-goes-though-cpu-0-is-busy.md), on the same branch: the sweep runs within a bound though CPU 0 is busy.
