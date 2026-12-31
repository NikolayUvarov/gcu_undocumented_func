# 000-APP-0393 — Keys sent over the serial line are kept while a program is busy

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** `KRN`, "Room in a program's input queue" in [requests-KRN](requests-KRN.md) · **Roadmap:** track G (user services) · **Constitution:** MC-12.1, MC-12.3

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

## Related

- [000-KRN-0188](../issues-done/000-KRN-0188-typed-characters-lost-under-load.done), the same one step earlier.
