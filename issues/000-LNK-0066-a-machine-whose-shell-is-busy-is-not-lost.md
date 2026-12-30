# 000-LNK-0066 — effector485: a machine whose shell runs a long line is busy, not lost

**Type:** host tool · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-12-30: the change and its test on `claude/000-LNK-0066-a-busy-shell-is-not-a-lost-machine`; the board check left) · **Blocked by:** — · **Roadmap:** H / 205, 800 · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB (2026-12-12), for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)

## Problem

MIND Core's `link` answers a `shell` operation with the run's number, then calls the shell and waits for it, for 60 s at most (`COMMAND_WAIT_MS` in `link/src/main.rs`). It has one thread, so meanwhile it answers nothing on the cable. `effector485` took that silence for a lost machine: on the A733 a script that waited for a program in front showed the board offline during a 60 s call, though its cable and its network were well. It came back by itself.

While the machine counted as lost, the daemon said hello every 3 s, and `link` had all those frames to answer once the line ended.

## Plan

1. **The daemon knows when to expect silence.** From a `shell` operation's start until its line ends, and for 65 s at most, a timeout is no lost machine. It stays online, and `GET /api/v1/endpoints` and the page say `busy`, with the reason.
2. **Nothing else is asked meanwhile.** The queue waits instead of failing. The machine is asked for the line's output with one frame at a time, 2 s for its answer and a pause after it, so little is left to answer later and other machines on a shared line get their turns.
3. **What still counts as lost:** a line that prints or fails, as in a restart; silence with no shell line; silence longer than the 65 s.
4. **At most once stays:** the line is sent once, by one COMMAND.

## What this does not do

`link` itself still answers nothing while its shell works: the log or a file read asked for meanwhile waits for the line to end, up to 60 s. Answering would take a second thread in `link`, the first in a service that has to survive when others fail. That is worth its own review with KRN, and is not done here.

## Acceptance criteria

- [x] A shell line longer than an exchange: the machine stays online and `busy`, the line's output comes, the line was sent once.
- [x] An operation queued meanwhile waits and is then done, with no new hello.
- [x] A restart during a shell line is noticed by its lines, and the line ends as `lost`; silence with no shell line is still a lost machine.
- [ ] On a board over the CH340: a shell line of 30 s or more, the machine online throughout.

**Evidence (2026-12-30, LEG9, Linux, a pseudo-terminal in place of the cable):** `a_shell_line_that_takes_long` in `tools/mindlink/tests/effector485.rs`, with the whole `mindlink` suite passed. The stand-in board is silent for 6 s, an exchange of the test's daemon gives up after 0.7 s. The same test fails on the branch before this change: the machine is shown offline. The end of the 65 s was not tested.

## Related

[000-LNK-0065](000-LNK-0065-a-run-that-a-restart-ended-is-lost-once.md), [800-LNK-0015](../issues-done/800-LNK-0015-shell-commands-over-the-link.done), [205-APP-0182](../issues-done/205-APP-0182-a-script-waits-only-for-what-it-started.done), [docs/link/effector485.md](../docs/link/effector485.md).
