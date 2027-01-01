# 000-KRN-0489 — The room in a program's input queue, told to who sends the keys

**Type:** kernel (ABI 61) · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-12.4

**Asked by:** APP, 2026-12-31 (`issues/requests-KRN.md`), for 000-APP-0393.

## Problem

A task's input queue holds 64 events, and a full one drops the oldest for the newest. That is right for a keyboard, whose newest key is the one to keep. The shell also sends what comes over the serial line, and a text pasted into a terminal is a burst of hundreds. `INPUT_EVENT` answered 0 in either case, so the shell could not know that letters were lost.

APP measured it (QEMU TCG, x86-64, 300 letters sent at once to `write`): 150 to 300 arrived on a quiet machine, 84 to 118 beside four busy loops. A faster program helps, but the machine's load decides.

## What changes (ABI 61)

`INPUT_EVENT` answers how many more events the queue that the event went to takes:

| Answer | Meaning |
|---|---|
| 1 to 63 | that many more fit |
| 0 | the next one drops the oldest |
| `INPUT_ROOM_ALL` (65536) | no queue takes any: an attention key, no program in front, a pointer event the program did not ask for |

- **Asked alone:** with no byte, no word and no attention nothing is sent and nobody is woken; the answer is of the program in front. So a sender that stopped at 0 can look again.
- **`libmind`:** `dev::input_key_room` sends and answers; `dev::input_room` asks alone. `input_key` stays as it was, and every driver goes on as now.
- **Who may:** the holders of the input privilege, as before. The answer tells them how fast the program in front reads its keys, which they can also tell from what it does.

**Not a promise:** another sender, such as the keyboard, may fill the room between the answer and the next event. The oldest is dropped then, as today.

**The transition:** programs and kernel of one image have one ABI number, and `libmind` refuses another's (MC-12.4).

## Acceptance criteria

- [x] Host: `tests/input_queue_host.rs`. The room goes down with each event and up with each read; an empty event takes none; a sender that waits at 0 loses none of 300.
- [ ] QEMU: a burst over the serial line reaches a busy program whole. That needs the shell's part, 000-APP-0393 (APP), on top of this branch.
- [x] The kernel suites on x86-64 and aarch64: the gate's groups passed on trial trees of the next round with this change, 2027-01-01 (0308d91da3, c8b45eb50b, aa171671aa and 16bc576146, on acc-1, acc-2 and x32-128), "x86: scheduling, isolation, heap", "x86: one CPU", "x86: keys, shell, tools" and "aarch64: programs, shell and four CPUs" among them.

## Related

[000-KRN-0188](../issues-done/000-KRN-0188-typed-characters-lost-under-load.done) (the same one step earlier, between the UART and the shell).
