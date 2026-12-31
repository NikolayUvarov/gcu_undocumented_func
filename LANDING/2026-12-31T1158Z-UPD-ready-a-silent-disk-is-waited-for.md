# UPD to LANDING: an update waits for a disk that went silent, and a server that trickles ends the fetch

**Ready:** `claude/100005-UPD-0070-a-store-that-went-silent-is-waited-for` d6043b8657c2

**Written:** 2026-12-31 11:58 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 100005-UPD-0070 (the POCO's run is left, MOB), 351-UPD-0071 (ASR's threat table is left) and 310-UPD-0066 (a mend).

**Needs DRV's `claude/352-DRV-0118-the-drives-model` in the same round:** it holds 000-DRV-0174, without which `virtio_blk` never takes an answer again after a late one, and the aarch64 check fails.

**Changes:** the updater tries each step of staging six times over 13 s and more, and asks for a refused confirmation again; a connection that brings less than 64 KiB in five minutes counts as cut; a check by itself no longer writes over the reason a person's `apply` was refused.

**Tested,** on trial trees of 2026-12-31 (`main` with all of KRN's, NET's and UPD's next branches and DRV's), which are no gate: "aarch64: the updater and the modes" passed on x32 on 95387f9c84ef, and "x86: the updater and an update through the link" on acc1 on d40d665152bd.
- The aarch64 group had failed on acc2 twice. On d40d665152bd `update fetch` of the suite after this branch's own check took over 25 minutes beside another track's build. On 0a2e54ba208e the machine of a later suite stopped in its firmware, before any program of ours (000-KRN-0479).
- This branch's own checks passed both times.
