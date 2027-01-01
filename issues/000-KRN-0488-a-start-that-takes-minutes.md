# 000-KRN-0488 — A start that takes minutes works, or says what happened

**Type:** defect (`vfs_server`, `loader`) · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-3.1

**Asked by:** APP, 2026-12-31 (`issues/requests-KRN.md`): a start of `write` that took 62 to 88 s on a loaded machine ended each time with `ERROR: TASK LIMIT REACHED (QUOTA)`.

## Problem

Reproduced here with a slow disk instead of a loaded machine: QEMU 8.2.2, x86-64, TCG, 4 CPUs, AHCI, reads held to 105 KB/s through QMP after the boot. `write` (8 MB) is read for about 80 s, then the start fails with those words. The log of `vfs_server`:

```text
[    3.574] [VFS] SCOPE 0x100 FOR ram:/ (WRITABLE)
[   82.803] [VFS] SCOPE 0x100 ENDED
[   82.804] [VFS] SCOPE 0x101 FOR :/write (WRITABLE)
```

Two faults together:

1. **The scope ends before the program has it.** The shell makes a scope of the file or directory a program is given, and lends it on the launch session. The loader then reads the image. `vfs_server` ended a scope that nobody took up after 60 s, when the next scope was asked for: here the loader's own request for the program's directory. The limit was there to free the places of starts that failed, not to bound a start.
2. **The wrong reason is told.** The loader first asks the kernel for the memory that the program wants, and where that is above the loader's quota it asks again for all it has. The first refusal is `ERR_LIMIT`. The second start failed for the lent capability that was gone, but the loader told the first one's error.

## What changes

- **`vfs_server/src/unused.rs`:** a scope that nobody took up ends after 10 minutes. Where a new scope finds none of the 64 places free, the oldest that nobody took up for a minute ends and makes room. So starts that failed still never keep a new one out.
- **`loader`:** before it starts the program it looks whether what the launcher lent is still there. If not, the start is refused as unreadable ("CANNOT READ THE PROGRAM: ITS DISK DOES NOT ANSWER"), and the log says `NOT STARTED: WHAT ITS LAUNCHER LENT FOR SLOT n ENDED WHILE IT WAS READ`. A second start's own error is told, not the first's.

- **`link`** names the program it started to `vfs_server` (`adopt`, `vfs.wit` 2.5), as the loader does for a program's own directory. So the client of the files that it lent ends with the program, also one that the program never used. Before, such a client ended by the minute, and the cable's check counted on that: with the ten minutes "x86: services, storage, audio" failed in `link_fetch_check` on acc-1, eight clients of ended programs still there (0308d91da3, a trial tree, 2027-01-01). The other launchers (the shell, `fm`, `wm`, `console`) leave it at the ten minutes; nobody holds such a client any more once its program has ended, and a place is made when one is needed.

No system call and no service interface changes; `vfs.wit`'s text no longer names a minute.

**Not changed here:** `storefs` has the same minute (`storefs/src/fs.rs`), for a store volume lent to a program. That is STO's, asked for in `issues/requests-STO.md`.

## Acceptance criteria

- [x] Host: `tests/vfs_unused_host.rs`, four cases: a scope waits through 88 s and up to 10 minutes; one in use lasts as long as its task; the oldest unused of a minute makes room; one in use or just made never does.
- [x] QEMU: the start above works from the same slow disk: `write` was started 82.6 s after its command and took the next keys, where the same image without the change ended with the wrong words after 82.6 s. One run each, 2026-12-31, on a trial tree (c57194920f) with this change.
- [x] QEMU: a scope that ended while the program was read is told as said above. A build whose limit was 30 s, reads held to 170 KB/s: refused after 51 s with those words, and the loader's log named slot 7.
- [x] QEMU: the whole `link` suite with `link`'s part (x86-64, 4 CPUs, TCG, this session's container, an image of 2026-12-31 with this change, 2027-01-01): every client of an ended program is given up at the next request for one.
- [x] The gate's groups that start programs, on trial trees of the next round, 2027-01-01. With `link`'s part (c8b45eb50b): "x86: services, storage, audio", "x86: the cable with no words" and "x86: the communication clients and the agents" on acc-1; "aarch64: the link", "aarch64: an update through the link", "aarch64: the cable with no words" and both groups of git, builds and portable programs on x32-128. Before it (0308d91da3): "x86: files and block writes", "x86: the editor, tables and readers", "x86: keys, shell, tools" and "aarch64: programs, shell and four CPUs".

## Related

[000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done) (scopes that last as long as their program), [000-KRN-0134](../issues-done/000-KRN-0134-a-memory-request-above-the-loaders-quota.done) (the second start), 000-APP-0388 to 0390 (where APP saw it).
