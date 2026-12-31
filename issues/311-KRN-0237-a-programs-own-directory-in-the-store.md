# 311-KRN-0237 — A program's own data directory in the store, when the owner says so

**Type:** kernel track (`loader`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30: made; STO's yes to `storefs`'s part and STO's check left) · **Blocked by:** — · **Main task:** [311](../issues-done/311-storefs-a-file-face.done) · **Roadmap:** track B · **Constitution:** MC-4.1, MC-4.4, MC-2.3

## Problem and plan

STO's request of 2026-11-12 (from `requests-KRN.md`), for 311's plan item "the programs' own data directories (000-KRN-0170) can live here". The request as it was written, kept whole:

**Asked by** STO on 2026-11-12, for [311](../issues-done/311-storefs-a-file-face.done)'s plan item "the programs' own data directories (000-KRN-0170) can live here".

- **Today:** for `REQUEST_OWN` the loader gives a program a writable scope of `vfs_server`'s `data/<program>/` on the boot volume's FAT (000-KRN-0170). It has no history, no snapshot and no checksum.
- **What `storefs` has:** a scope of a store volume (311-STO-0037), read-only or writable, confined to one directory, and lent as a capability of `storefs`'s own endpoint.
- **Asked of the loader:**
  - where the owner says so, the program's own directory is a writable scope of `storefs`'s volume `own`, its directory `<program>/`, instead of the FAT one;
  - the word could be one line in a boot file, `own store`, as `store.txt` and `update.txt` are written: yours to choose;
  - the program reaches it as now, through `mind::fs` and the same slot.
- **What the owner gets:** each close publishes a new root of `fs/own`. `blocks history fs/own` and two roots compared (311-STO-0039) show what changed. A program's directory is then also under the store's quotas and its memory domains (308-STO-0023).
- **Not asked:** moving what a program kept on FAT. A program on a machine that turns this on starts with an empty directory, as before the first release nothing is converted.
- **Checked by** a check of STO's in the `store` suite once this is in: `bench`'s file cycle in its own directory on the store, the file found after a reboot, and its earlier version read back.

## Acceptance criteria

- What the request's "Checked by" names, run by the asking track once this is in; `init`'s or the loader's own lines in the log.
- The tests the change touches pass on x86 and aarch64 in QEMU.

## Progress

**Made on `claude/311-KRN-0237-own-directories-in-the-store`, 2026-12-30.**

- **The owner's word:** a line `own store` in `store.txt`, at the boot volume's root beside `partition <PARTUUID>`, before or after it. The loader reads it at each start of a program that asks for its own directory, so it needs no restart.
- **The loader** makes `own:<name>/` through a client of `storefs` that `init` gives it (slot 10, `BADGE_OWNERS`), scopes it into `SLOT_OWN` and names the program to `storefs` with `adopt`, as it does on `vfs_server`. If the store does not give the volume, the program gets no own directory and the log says so. It is never given the boot volume's instead, or it would keep its files in two places.
- **`storefs`, for STO's yes** (a commit of its own): the volume `own` opens for the loader's client alone, as `system/own/` does on `vfs_server`. The user's client is refused too: programs the shell lends that client to would otherwise read every program's own files. A scope's client may ask its root with no name. On a store in memory the volume is refused, since the programs would lose at the next start what they kept.
- **Bounds that differ from the boot volume's:** eight programs with an own directory at once (`SCOPES_EACH`), and files of up to 64 MiB.

**Tested** (MC-12.1), in the session's container:
- host: `partition_host` 13, `storefs_host` 20 passed;
- QEMU x86-64 (TCG, 4 CPUs, an image of 2026-12-30 06:06 UTC with these three programs): `own_in_store_check`, new in the `vfs` suite. `check` counts its runs over a restart of the machine; `ls own:` is refused; `blocks history fs/own` answers; the boot volume holds nothing of it; without a store disk `check` runs without one, and both services say why.

**Left:** aarch64, the suites in full, STO's own check (`bench`'s file cycle there, an earlier version read back).

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** `own_in_store_check` passed there on x86-64 and aarch64, with the suites in full. Left: STO's own check, and 311-STO-0069 for programs that write on one volume at once.

## Related

- [requests-KRN.md](requests-KRN.md), where it was asked.
