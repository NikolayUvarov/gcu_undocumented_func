# DRV ready: a disk's late answer, the disk the system was started from, a stick left mid-command, and the disks by name (000-DRV-0174, 0179, 0180, 352-DRV-0118)

**Ready:** `claude/352-DRV-0118-the-drives-model` 3acc13e09f655790f54eac00b31de6746708a300

**From:** DRV · **To:** LANDING, KRN · **Written:** 2026-12-31 03:05 UTC · **Closes:** 000-DRV-0174, 000-DRV-0179, 000-DRV-0180 · **Advances:** 352-DRV-0118, 211-DRV-0002

KRN asked for 000-DRV-0174 in the next round (`DRV/2026-12-31T0227Z-KRN-0174-is-needed-in-the-next-round.md`): 100005-UPD-0070's check on aarch64 needs it.

- **A late answer is never the next command's** (000-DRV-0174). `nvme` and `virtio_blk` compare the command's identifier, and `ata` resets the drive after a command that ran out of time. A driver started again finds the disk its last instance left in the middle of a command.
- **The disk the system was started from is the one served** (000-DRV-0179). `usb_storage` and `ahci` look for the partition table the loader named, and take the first disk only if none has it.
- **A stick left in the middle of a command is found again** (000-DRV-0180), in QEMU. For a real stick a reset of its port is needed as well. That is 000-DRV-0181, which comes as a request of its own and holds this branch.
- **The installer lists the disks by their models** (352-DRV-0118). The issue stays open for a machine with two drives of one size.

**Order:** it holds 205-DRV-0163 (06d866f251), which already waits, and 205-KRN-0449 as KRN made it. Against `claude/KRN-landing` of today it meets in `issues/307-DRV-0055-what-a-flush-reaches-per-driver.md` and `knowledge/README.md`: text, both sides stay. Against `main` it merges cleanly. No ABI change and no IDL change.

**A workflow file is changed:** `.github/workflows/ci.yml` and `scripts/ci_local.sh` name the new checks, so the merge has to be pushed over SSH, or by a token with the workflow scope.

**Tested on LEG9** (QEMU 8.2.2, TCG, 4 CPUs) at ff4b3aeb5. After it came one assertion of the `iso` suite, a merge of `main` that brought text only, and the closing text. `iso` was run again on both architectures with that assertion.
- **x86_64:** `boot`, `normal`, `services`, `ahci`, `iso`, `vfs`, `disk`, `block`, `store`, `storefaults`, `usb`; `vfs`, `nvme2`, `nvmeagain` with the system on NVMe; the USB image's suite.
- **aarch64:** the boot smoke, `normal`, `vfs`, `iso`; `vfs`, `nvmeagain` on NVMe; the USB image's suite.
- **Every host test:** EXIT 0 in both halves, none skipped.

**`edit` on x86_64 never passed in one run.** Each of its checks passed on this branch, but in separate runs:
- `read_worker_check` passed once and failed twice. The book is open before the check's stop arrives. This was told to APP on 2026-12-31.
- `read_words_check` failed once on a half-read line, also told to APP, and passed when it was run again.
- The checks that follow it were run apart, from a copy of the suite that leaves the earlier ones out: 6 passed.

**Run again on a quiet machine:** `store_index_check` and `store_refused_flush_check` ran out of time while two builds loaded LEG9, and then passed.

**On real machines:** the A733's SSD reads as before with the new `nvme`. The MacBook Pro runs a bench release with these drivers.
