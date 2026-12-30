# 800-LNK-0035 — The pointer over the link: the master's commands for moves, buttons and the wheel

**Type:** tool · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-12-30: the commands made; a click on a real machine left) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-12.1

**Split from** [800-LNK-0032](../issues-done/800-LNK-0032-keys-and-the-pointer-over-the-link.done), whose keys are done.

## Problem

- **What exists.** `link` posts the input words the master sends in an `INPUT` frame, with the input capability `init` gives it. A pointer word goes the same way: the kernel gives it to the focused program that asked for the pointer, as a mouse's (KRN's answer of 2026-10-30, 800-KRN-0191).
- **What is missing.** The master has no command that builds pointer words: `mindlink key`/`type` and `effector485`'s `key`/`type` give keys only.
- **Who needs it.** Checks in `wm` that need the mouse (APP's issues), on a machine no one is at.

## What was made

`mindlink pointer <step>…` and `effector485`'s operation `pointer` with `steps`, both from `tools/mindlink/src/pointer.rs`:

- `at X Y`: a place in percent of the screen, so that a click needs no knowledge of where the pointer is;
- `move DX DY`: a mouse's counts. A move longer than one event holds (255) goes as several in a straight line;
- `click`, `double`, `down`, `up`, each for the left, right or middle button. Moves between `down` and `up` drag;
- `wheel N` and `across N`.

Each event goes in a frame of its own, `--pace` ms apart (20 by default). Steps that would leave a button held are refused before anything is sent, and a cancelled drag lets its button go: nobody at that machine would.

## Acceptance criteria

- [x] Host tests of the pointer words (`tools/mindlink/src/pointer.rs`, 7).
- [ ] The QEMU `link` suite on x86 and aarch64: a move and a click over the link reach a program.
- [ ] On the MacBook Pro: a click over the cable in `wm`, with its effect on the screen.

**Not covered:** if the line fails in the middle of a drag, the button stays held until the next pointer event.

## Related

[800-LNK-0032](../issues-done/800-LNK-0032-keys-and-the-pointer-over-the-link.done), [000-KRN-0108](000-KRN-0108-tests-on-a-real-machine-through-effector.md).
