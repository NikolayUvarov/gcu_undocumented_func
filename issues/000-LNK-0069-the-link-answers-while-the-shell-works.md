# 000-LNK-0069 — `link` serves the cable while the shell runs a line, and lost output is said

**Type:** `link`, effector485, `mindlink`, libmind, tests · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — (libmind's part is [000-KRN-0467](../issues-done/000-KRN-0467-a-call-limit-of-each-threads-own.done), KRN's leave of 2026-12-30) · **Roadmap:** H / 205, 801 · **Constitution:** MC-6.1, MC-12.1, MC-12.3

**Found by:** LNK, reading `link` for [000-LNK-0067](000-LNK-0067-a-program-over-the-cable-gets-its-parser.md), for [801](801-the-bench-stays-manageable.md)

## Problem

1. `link` asks the shell to run a line from the cable in the loop that serves the cable, with a limit of 60 s. Until the shell answers, the machine answers nothing: no output of a running program, no file, no `reboot`. If the shell hangs, the one way left to a machine without a network is dead for a minute at every line. [000-LNK-0066](../issues-done/000-LNK-0066-a-machine-whose-shell-is-busy-is-not-lost.done) taught effector485 to wait that out; the machine stayed silent.
2. Programs started over the cable print to `link`. What `link` does not take within half a second the program drops, and nothing said so: a cut output looked whole. The `link` suite failed that way on a loaded machine (000-LNK-0067, evidence).

## Plan

1. **`link`** asks the shell on a thread of its own and takes the answer when it is there.
   - The shell gets one line at a time. A second line waits as a run of its own, a third is refused with BUSY.
   - A line's run is not stopped: the shell takes no word for that, and STOP answers UNSUPPORTED instead of a false "stopped".
2. **libmind's calls** keep two things for the whole program: the limit `with_timeout` sets, and who answered last (`replied_by`). With two threads that call, one's limit would end or lengthen the other's calls. Each thread gets its own (KRN's area).
3. **libmind's output** (`mind::output`, KRN's area) counts what the launcher did not take, and says it in its place before the next piece that is taken: `[N BYTES OF OUTPUT LOST HERE: NOT TAKEN]`; at the program's end too.
4. **effector485** asks only reads of a machine whose shell runs a line. What changes the machine waits for the line's end, in its order, as it did while such a machine was silent: a `reboot` queued after a line must not overtake it. A `link` from before this change is still waited for, since the cable is the way to its update.

## Acceptance criteria

- [x] `link` suite, x86-64 and aarch64: while a line of 24 s runs, `ls`, `stat`, a program with its output, `runs` and `stop` are each answered at the first try; the second line waits and gives its output, the third is refused. (LEG9, 2026-12-30, 1b77a453e: 11.2 s and 11.1 s of the line passed while all of these were answered.)
- [x] A host test shows each thread's own limit and answer, and fails with the limit shared (`tests/idl_host.rs`).
- [x] A host test shows the mark in the place of the lost output, once, and at the end (`tests/console_host.rs`).
- [x] effector485's test with a stand-in board that answers while its shell works: a read is done meanwhile; a program and a second line wait and run in their order. The test with a silent board passes as before (`tools/mindlink/tests/effector485.rs`).
- [ ] A real machine over effector485.

## Not covered

- effector485 holds a `reboot` for as long as a line runs, 60 s at most on MIND Core. `mindlink reboot` goes at once.
- A long file operation of `link` itself, such as a put's write to a slow disk, still delays its other answers and the taking of programs' output. The mark tells when that cost output.

## Related

[000-LNK-0066](../issues-done/000-LNK-0066-a-machine-whose-shell-is-busy-is-not-lost.done), [000-LNK-0067](000-LNK-0067-a-program-over-the-cable-gets-its-parser.md), 650-KRN-0355 (threads), 801-NET-0085 (`replied_by`).
