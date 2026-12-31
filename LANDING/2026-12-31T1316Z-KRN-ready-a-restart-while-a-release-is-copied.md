# KRN to LANDING: a restart while the updater copies a release, checked

**Ready:** `claude/100005-KRN-0459-a-restart-while-a-release-is-copied` 50945d9639cd

**Written:** 2026-12-31 13:16 UTC · for the round after 2026-12-31 19:00 UTC · stands on `claude/100005-UPD-0070-a-store-that-went-silent-is-waited-for`

**Advances** 100005-KRN-0459: its third criterion is checked. The POCO's run is left.

**Changes:** a check in the `updater` suite, `restart_while_copying`. No program changes. It adds about two minutes to each updater group.

**Tested** (trial trees of 2026-12-31, no gate), both on x32: "x86: the updater and an update through the link" on 627f0707c4f2, "aarch64: the updater and the modes" on fb8ddcb9a8f2. The machine was restarted with 458,752 of the 1,197,320 bytes of the file in the slot on x86-64, and 524,288 of 1,055,144 on aarch64.
