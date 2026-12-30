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

- [x] A host test with two threads fails with the limit shared and passes with each its own (`tests/idl_host.rs`, `a_threads_timeout_and_answer_are_its_own`; the failure seen with every thread given place 0).
- [ ] A program with one thread behaves as before: the host tests and the QEMU suites on both architectures.
- [x] A program that lost no output ends no later than before: with nothing lost, the end sends no message (`tests/console_host.rs`).

## Made, on 000-LNK-0069's branch

- `libmind/src/sys.rs` `thread_index`, `libmind/src/idl/wire.rs`: the limit and the answerer by thread. The doc comments say who shares the first thread's place.
- **The suites** (LEG9, 2026-12-30, 1b77a453e): x86-64 `boot`, `normal`, `services`, `shell`, `tools`, `cable`, `link` on 4 CPUs and `smp`, `isolation`, `heap`, `services` on 1 CPU; aarch64 `normal`, `cable`, `link`. `linkupdate` passed once its list of `link`'s clients was the one of 000-KRN-0463 (fef57ed6a).
- `libmind/src/output.rs` `Lost`: the line comes before the next piece taken, and at the program's end if there is still something to say.
- **Who may meet the line.** Three programs of ours lend a console endpoint: `console` shows it to a person, `link` keeps it with the output of a run started over the cable, and `bench` reads its own child's. The shell's pipes, `>` files, `capture` and the results of Effector's `exec` read the kernel's copy of a program's output (`control::console`), which this limit does not touch: the line is never in them.

## Related

000-LNK-0069.
