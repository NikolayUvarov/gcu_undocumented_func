# 205-APP-0182 — A script waits only for a program it started, not for one already in front

**Type:** tools (`shell/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** — · **Asked by:** MOB (`requests-APP.md`, "Link-console msh waits for an existing foreground wm", 2026-12-12) · **Roadmap:** H / 205; track G · **Constitution:** MC-12.1, MC-12.3

## Problem

On the Orange Pi 4 Pro, in link-console mode with `wm` in front, `msh ram:link/read-wm.conf.msh` run through `shell.run` never answers: the script's `cat /data/wm.conf` is a built-in, but `ShellHost::run` in `shell/src/msh.rs` waits on `shell.console.or(shell.focused)` after the command, and `focused` is `wm`, which was in front before the script began. The Link gives up after 60 s and the shell later reports a caller that gave up. After Ctrl+Z the same scripts answered in 235 and 215 ms.

## Plan

1. **Note what was in front before each command** and wait only for a program the command itself put there: a new console program or a new program in front. One already in front, `wm` or a console program, is left as it was, with its input.
2. **Judge the command's success** by that program alone, so a program already in front is never taken for the command's.

## Acceptance criteria

- A host test of the decision: a built-in with `wm` in front, an already active console, a script that starts and waits for a child, an error, an interruption, and calls after them.
- A QEMU check with `wm` in front: a script of a built-in run through `shell.run` answers at once with the file, runs once, and the next call gets its own output, not the one before; `wm` stays in front.
- The QEMU display and wm suites pass on x86-64.
- MOB's check on the A733 over the Link is MOB's.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
- `requests-LNK.md`, "Keep the Link responsive during a shell call": the Link's side.
- [000-APP-0106](000-APP-0106-the-shell-survives-a-caller-that-gave-up.md): the shell after a caller gave up.
