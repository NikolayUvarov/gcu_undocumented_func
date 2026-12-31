# 311-STO-0069 — Programs that write on one volume of `storefs` lose nothing to each other

**Type:** service (storage) · **Owner:** `STO` · **Priority:** P2 · **Status:** in progress (2026-12-30: made and tested on `claude/STO-fixes`, its landing asked for) · **Blocked by:** — · **Main task:** [311](../issues-done/311-storefs-a-file-face.done) · **Roadmap:** B · **Constitution:** MC-3.2, MC-4.1, MC-4.9

**Found** by STO on 2026-12-30, reading [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md) (the programs' own directories in the store) on its branch at fd9ac0e330, which waits for this.

## Problem

Shown by a host test on that branch, two programs' scopes on the volume `own`:

1. **A program's file is left empty because another program saved its own.** `storefs` refused a flush whenever anyone had published on the volume since the tree was read. `mind::fs::own::write` opens its file with `truncate`, which is published at once, writes and flushes. A publication of another program in between refused the flush, and the file stayed empty. The same happens on a user's volume: a program that saves `w:a/x.bin` while the shell writes `w:b.txt`, and a program's output redirected to a file there when the program saves a file of its own. The `store` and `shell` suites checked both as right.
2. **Four files held open fill the service.** With four trees for all clients, the fifth program gets no directory of its own and the shell cannot open a volume.
3. **A file longer than 128 KiB written at a stretch is cut.** A client holds at most 8 chunks until a flush, then `no-space`. `own::write` and `File::write_at` stop there, and the close publishes what was held.

## Plan

1. **A conflict is told of a file, not of the volume.** A flush and each change of a directory are made on the name's current version. A written file is refused only when its entry there is no longer the object it was read from. No contents are merged. The contract is in [docs/storage](../docs/storage/README.md), "Two writers of one volume".
2. **Bounds:** 8 trees (2 a client), 32 chunks (8 a client), 32 scopes (16 a client, so the loader gives sixteen programs a directory at once). The state grows from 796 to 1400 KiB of `.bss`.
3. **Point 3 is asked of KRN** for `libmind/src/fs.rs` (message of 2026-12-30): on `no-space` flush once and write the part again. Kept out of `storefs`, where a flush the client did not ask for would publish half a file on a user's volume unseen.

## Acceptance criteria

- [x] Host: two writers of two files both publish; of one file the second is told; a random model of four clients exact after every step; the changes of the rule caught.
- [ ] QEMU, x86 and aarch64: `storefs_writers_check` and the `shell` suite's `storefs_check` with both cases. **aarch64:** `store` and `storefaults` passed whole on 2026-12-30 (50 checks), the `shell` suite not run there. **x86: passed** the same day, the `shell` suite whole and `storefs_writers_check` alone, all on this branch merged with layout 5's (310-STO-0064), which changes nothing in `storefs`.
- [ ] 311-KRN-0237 lands on it.

## Related

[311-STO-0032](../issues-done/311-STO-0032-storefs-a-vfs-view-of-a-named-root.done) (the rule before) · [311-STO-0037](../issues-done/311-STO-0037-a-scope-of-a-store-volume.done) (scopes)
