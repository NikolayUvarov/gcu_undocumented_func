# 000-KRN-0467 — A call's limit of each thread's own, and lost output said

**Type:** library · **Owner:** `KRN`, made by `LNK` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-5.2, MC-12.1

## Problem

LNK's request of 2026-12-30 (`KRN/2026-12-30T1531Z-LNK-a-call-limit-of-each-threads-own.md`), for 000-LNK-0069: `link` runs a line from the cable in a thread of its own, so that the cable is served while the shell works. Two threads of one program then make IDL calls at once, and two things in `libmind` are kept once for the whole program:

1. `with_timeout`'s limit and `replied_by`'s answerer. One thread's limit ends or lengthens the other's calls, and one reads who answered the other.
2. `mind::output` drops what the launcher does not take within 500 ms and says nothing, so a cut output looks whole.

## Plan

LNK makes both and lands them with 000-LNK-0069 (KRN's leave of 2026-12-30):

- an array of `THREADS_MAX + 1` places, the place found from the stack the caller runs on, as `current_mailbox` does (`sys::thread_index`). Place 0 is the first thread's, and that of a thread `mind::thread::spawn` did not start;
- the lost bytes are counted and said in their place, before the next piece that is taken, `[N BYTES OF OUTPUT LOST HERE: NOT TAKEN]`, and at `exit`.

## Acceptance criteria

- [ ] A host test with two threads fails with the limit shared and passes with each its own.
- [ ] A program with one thread behaves as before: the host tests and the QEMU suites on both architectures.
- [ ] A program that lost no output ends no later than before.

## Related

000-LNK-0069.
