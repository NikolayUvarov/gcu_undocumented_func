# 650-KRN-0355 — Threads in one address space, and a wait on a memory word (`futex`)

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** [650-KRN-0354](650-KRN-0354-elf-tls-and-the-thread-pointer.md) (each thread's own thread pointer) · **Roadmap:** [650](650-building-on-the-target.md) stage 2, [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) · **Constitution:** MC-3.1, MC-3.13, MC-5.1, MC-6.1, MC-12.4

**Asked by:** DEV, 2026-12-11, for 650-DEV-0002 phase B and 264; APP's part 2 of 2026-11-27 asked the same · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-KRN.md`

## Problem

- `WORKER_START` (262-KRN-0163) starts workers that run on several CPUs. They are separate tasks: a later `ALLOC`, `FREE` or `MEM_MAP` of one is not seen by the others.
- `pthread_*`, Rust's `std::thread` and `std::sync`, and Ladybird's threads all need:
  - threads that share one address space as it changes;
  - a wait on a 32-bit word in it, with an optional timeout, and a wake of N waiters.

## Plan

1. **A thread** is a schedulable context of a task. It has its own stack, registers and thread pointer (650-KRN-0354), and it shares the task's address space, capabilities and quotas.
   - A mapping made or removed by one thread holds for all of them. On every CPU that runs one, the TLB is shot down before the call returns.
   - Its stack and kernel state are charged to the task's memory quota, and its CPU time to the task's budget (MC-3.13). A task's thread count has a bound.
   - A fault in one thread ends the whole task (MC-6.1), as a fault ends a task today.
2. **The wait:** `wait(address, expected, timeout)` sleeps only while the word still holds `expected`, read atomically with the queueing. `wake(address, n)` wakes at most `n` waiters.
   - The address is the task's own; across tasks the word must be in a shared memory object. The same mechanism then serves [262-KRN-0179](262-KRN-0179-a-wait-on-a-shared-word.md).
   - A waiter's queue entry is bounded and charged, and a wake without waiters costs nothing.
3. **The ABI version goes up,** with the transition stated (MC-12.4). `WORKER_START`'s workers stay as they are.

## Acceptance criteria

- [ ] A QEMU test program on x86 and aarch64, with 4 CPUs and with 1:
  - N threads increment a counter under a mutex built on the wait;
  - the total is exact;
  - a memory mapped by one thread is read by another.
- [ ] A timed wait returns after its timeout, and a wait whose word has changed returns at once.
- [ ] A thread's fault ends the task, and its threads' memory returns to the quota.
- [ ] The scheduling, isolation and heap suites pass on 1 CPU and on 4.

## Related

- 262-KRN-0163: the workers; [262-KRN-0179](262-KRN-0179-a-wait-on-a-shared-word.md): a wait on a shared word between tasks.
