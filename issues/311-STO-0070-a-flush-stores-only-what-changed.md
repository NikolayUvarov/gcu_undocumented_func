# 311-STO-0070 — A flush in `storefs` stores only the chunks that changed

**Type:** service (storage), speed · **Owner:** `STO` · **Priority:** P2 · **Status:** in progress (2026-12-30: made and host-tested on `claude/STO-fixes`) · **Blocked by:** — · **Main task:** [311](../issues-done/311-storefs-a-file-face.done) · **Constitution:** MC-4.2, 4.7, 4.9

**Found** by STO on 2026-12-30, reading [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md)'s answer to a file longer than a client may hold: `mind::fs` flushes and goes on, so a long file is written with a flush every 128 KiB.

## Problem

Each flush read the whole file from the store and stored every chunk of it again, changed or not. The cost of a long file grew with the square of its length, and so did the cost of a small change in a long file.

Measured on the host (`rustc -O`, the store in memory, records sealed by a tag alone), a file written 4 KiB at a time with a flush when the client's share is held:

| File | Before | After | Read from the store before / after | Stored before / after |
|---|---|---|---|---|
| 1 MiB | 0.11 s | 0.02 s | 4 / 0 MiB | 4 / 1 MiB |
| 4 MiB | 2.37 s | 0.08 s | 114 / 0 MiB | 66 / 4 MiB |
| 16 MiB | 31.45 s | 0.45 s | 1660 / 3 MiB | 1034 / 18 MiB |
| 64 MiB (`FILE_MAX`) | stopped at 25 MiB after 100 s | 3.05 s | — / 44 MiB | — / 105 MiB |

What is left over the file's own bytes is its nodes, read and stored again at each flush.

## Plan

1. `dag::Builder::keep` goes on with whole chunks of another object by their CIDs, reading only the nodes over them.
2. `storefs` keeps so every chunk that no write changed and that is as long as it was. The object is the same as the same bytes written at once give.

## What stays as it was

- **Each flush is a publication.** A store name keeps its last 4 versions (`HISTORY`), so a file written with 4 flushes or more pushes every version from before it out of the volume's history.
- **The quota counts each kept version's objects whole.** While a long file is written, up to 4 versions of it count. The measurement of 64 MiB on a store of 256 MiB (quota 192 MiB) was refused with `quota` after 36 MiB, and passed on a store of 1 GiB.

Both are told to KRN for 311-KRN-0237, whose volume `own` all programs share.

## Acceptance criteria

- [x] Host: an object with kept runs of chunks has the root of the same bytes written, no kept chunk read; bounds out of place and nodes out of shape refused; `storefs` counts the chunks each flush stores and reads; deliberate changes of the code caught (12 of 12).
- [ ] QEMU, x86 and aarch64: the `store` and `storefaults` suites, and the `shell` suite's `storefs_check`.

## Related

[311-STO-0032](../issues-done/311-STO-0032-storefs-a-vfs-view-of-a-named-root.done) · [311-STO-0069](311-STO-0069-programs-on-one-volume-lose-nothing-to-each-other.md) · [301-STO-0001](../issues-done/301-STO-0001-object-format.done) (the objects)
