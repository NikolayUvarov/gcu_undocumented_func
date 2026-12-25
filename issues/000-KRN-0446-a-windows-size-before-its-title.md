# 000-KRN-0446 — A window's size is written before its title

**Type:** libmind, `windows` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** G / 000 · **Constitution:** MC-2.11

**Asked by:** APP, for 000-APP-0302

## Problem

- `mind::windowed::open` and `Window::open` make a window with its whole room, then write its title and then its size. A manager that looks in between sees a titled window as large as its room, and places it so.
- `wm` waits a second at most for a new window without a title, and takes a title for the sign that the size is the program's.

## Plan

1. The size first, then the title, in both functions.
2. The order must hold between CPUs: a release fence before the title is written, an acquire fence after it is read.
3. The broker's `list` reads the size before the title as well: the other way round there too.

## Acceptance criteria

- [ ] A manager that reads the title and then the size, from the surface or from the broker's `list`, never has a program's title with the room's size.
- [ ] The window suites pass on both architectures.

## Progress, 2026-12-24

Made on `claude/000-KRN-0446-a-windows-size-before-its-title`; the host tests of the surface pass, and the whole `wm` suite on x86-64 (QEMU 8.2.2, 4 CPUs, 25 checks). aarch64 is left.

## Related

[000-KRN-0447](000-KRN-0447-a-program-asks-before-its-window-closes.md), on the same branch.
