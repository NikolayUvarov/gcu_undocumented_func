# 000-KRN-0433 — The programs' request words in the loader's list

**Type:** `loader`, `idl` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-23) · **Blocked by:** 264-KRN-0358 (`loader.wit` 1.14 and the loader's note reader) · **Roadmap:** H / 205 · **Constitution:** MC-3.11, MC-6.3, MC-12.4

**Asked by:** APP, `KRN/2026-12-23T1257Z-APP-request-the-programs-request-words.md` on `internal-dev-messages`, for [205-APP-0193](205-APP-0193-the-pointer-ahead-of-the-background.md)

## Problem

- `wm` sorts its menu and touch launcher by each program's request word. It asks `inspect-requests` once per program, and the loader opens the program's file and reads its note each time.
- APP measured `[WM] PROGRAMS: 77 IN 8 CATEGORIES IN … MS` in QEMU (TCG, 4 CPUs): 3.5 to 7.7 s in the `hub`, `net`, `wm` and `tablet` suites, 13.6 to 49.4 s in `latency` at 3440 × 1440. That is about 30 ms a program at the least.
- Each call blocks `wm`'s loop, so a key or a pointer move that comes meanwhile waits for it. A program has one thread and `ipc` calls are synchronous, so `wm` cannot move the reads away.

## Plan

APP's first way: `list-after` answers with the words. The loader does the reading, and not on a client's time.

1. **`loader.wit`, the next minor version:** `list-after`'s record gains the first request word and whether the loader knows it yet. The older record goes, with the transition in the header (MC-12.4).
2. **The loader** reads the programs' notes between its requests, one program a turn, after its start. A page of 64 read at once would hold every launch back for about 2 s, so no call waits for a read.
3. **What a launch uses stays a fresh read.** `inspect`, `inspect-requests`, `inspect-more-requests` and the sessions read the file each time, as now. A kept word is for a menu only: a file replaced by one of the same name and size could make it stale, and no grant may rest on that (MC-3.11).
4. **A word is kept by name and size** and forgotten when a listing no longer has the pair.
5. **Measure first on 264-KRN-0358.** Its loader finds the note through the program headers and not through the section names, so a read may already be cheaper than 30 ms.

APP's part after it: `wm` takes the words from `list-after` and drops its reads a pass (`Programs::step` in `wm/src/main.rs`).

## Acceptance criteria

- [ ] `list-after` gives the words of every program on the disk, each marked as known, within a time after the start that the issue records for x86-64 and aarch64 in QEMU.
- [ ] A launch asked for while the loader reads the words starts no later than one program's read.
- [ ] Host tests: a word forgotten when its program changes size or goes; a refused note listed as known with no request, and the refusal logged once.
- [ ] `inspect-requests` on a program replaced by another of the same size answers the new file's word.

## Related

[000-KRN-0339](../issues-done/000-KRN-0339-the-loaders-list-holds-every-program.done) (`list-after`), [100005-KRN-0416](100005-KRN-0416-a-second-word-of-program-requests.md) (the note's second word).
