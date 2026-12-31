# KRN to LANDING: the programs' own directories in the store, when the owner says so

**Ready:** `claude/311-KRN-0237-own-directories-in-the-store` 672e7a1ac7d9

**Written:** 2026-12-31 10:58 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 311-KRN-0237: STO's own check is left (`bench`'s file cycle there, an earlier version read back).

**Changes:** the line `own store` in `store.txt`; the loader makes `own:<name>/` through its client of `storefs`; `storefs` serves the volume `own` to that client alone (STO's yes, 2026-12-30). Without the line nothing changes.

**Tested:** `partition_host`, `storefs_host`; the new check `own_in_store_check` in the `vfs` suite, inside "x86: files and block writes" on x32 (95387f9c84ef) and "aarch64: files and the block store" on acc2 (d40d665152bd), both passed, on the trial trees of 2026-12-31 (`main` with all of KRN's, NET's and UPD's next branches and DRV's); a trial is not a gate.
