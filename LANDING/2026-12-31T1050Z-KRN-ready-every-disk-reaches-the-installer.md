# KRN to LANDING: every disk reaches the installer on a live boot

**Ready:** `claude/352-KRN-0473-every-disk-reaches-the-installer` 4d7325a16777

**Written:** 2026-12-31 10:50 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 352-KRN-0473: DRV's `drive_models_check` with four disks at once is left, which needs DRV's 352-DRV-0118 in the same round.

**Changes:** `init` asks each driver for its disk before it gives the places, and whole disks past the third go into the places for partitions; `vfs_server` takes them there.

**Tested:** the `iso` suite on both architectures with the new check (five disks at once), in the session's container; in trials "x86: USB image", "x86: NVMe boot disk", "x86: the updater and an update through the link", which start from partitioned disks. Trial trees: d40d665152bd, 0a2e54ba208e and 95387f9c84ef (`main` with all of KRN's, NET's and UPD's next branches and DRV's, one after the other), on the gate machines, 2026-12-31. A trial is not a gate.
