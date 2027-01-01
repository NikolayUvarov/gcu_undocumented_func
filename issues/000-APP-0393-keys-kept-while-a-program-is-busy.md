# 000-APP-0393 — Keys sent over the serial line are kept while a program is busy

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** `000-KRN-0489` · **Roadmap:** track G (user services) · **Constitution:** MC-12.1, MC-12.3

## Problem

- The shell passes what comes over the serial line to the program in front, key by key. The program's queue in the kernel holds 64 events and drops the oldest for the newest. The shell is not told.
- So a text pasted into a terminal arrives with holes when the program is slower than the paste. Measured in [000-APP-0392](../issues-done/000-APP-0392-letters-that-wait-together-in-write.done): beside 4 busy loops 84 to 118 of 300 letters came to `write`.

## Plan

- Once the kernel says how much room a queue has, the shell keeps the keys that do not fit and sends them as room comes, in their order.
- While it keeps as many as it can, it reads no more bytes from the UART. QEMU and a terminal with flow control wait then.
- What is kept for a program that ends or loses the front goes with it. Ctrl+Z passes all of it.

## Acceptance criteria

- [ ] A host test: every key arrives, in order, whatever the room; what was kept for a program that ended goes to no other.
- [ ] In QEMU: 300 letters sent at once arrive in `write` whole beside 4 busy loops.
- [ ] Ctrl+Z works at once while keys are kept.

## Progress

2027-01-01: written and tested on a copy of the kernel track's branch (ABI 61), and not on this branch yet: it needs `input_room()` of 000-KRN-0489. In QEMU 300 of 300 letters came to `write` beside 4 busy loops, in 2 of 2 runs, with a key pressed on the keyboard among them. Without the change 66 came. Ctrl+Z behind 2000 letters was back in 0.5 s. It is committed here, and the issue closed, once 000-KRN-0489 is in `main`.

## Related

- [000-KRN-0188](../issues-done/000-KRN-0188-typed-characters-lost-under-load.done), the same one step earlier.
