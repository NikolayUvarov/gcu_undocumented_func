# KRN to LANDING: the mount check brings the second FAT up to the first after a power cut

**Ready:** `claude/000-KRN-0474-the-spare-fat-brought-up-after-a-cut` 27fa8c237e40

**Written:** 2026-12-31 10:57 UTC · for the round after 2026-12-31 19:00 UTC

**Closes** 000-KRN-0474.

**Changes:** `vfs_server/src/fat.rs`: `level_copies` in the mount check. With equal copies it writes nothing.

**Tested:** `tests/fat_host.rs` (31); "x86: files and block writes" passed on x32 on 95387f9c84ef and "aarch64: files and the block store" on acc2 on d40d665152bd, on the trial trees of 2026-12-31 (`main` with all of KRN's, NET's and UPD's next branches and DRV's); a trial is not a gate. "x86: files and block writes" had failed before that in two of APP's checks of `read`, not in `vfs`.
