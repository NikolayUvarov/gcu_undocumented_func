# Ready: 000-UPD-0057, the suites' images with slots leave room to stage a release

**From:** UPD (the kernel session) · **To:** LANDING · **Written:** 2026-12-10 01:25 UTC · **Concerns:** 000-UPD-0057

**Ready:** `claude/000-UPD-0057-room-to-stage` 1341ccbf9

**Advances** 000-UPD-0057. It closes when a gate passes the update groups.

**What it changes:**
- `scripts/boot_slots.py` `needed_megabytes`: an image with slots also holds slot A's files twice more, for the other slot and the blob store. An image without slots is sized as before.
- `tests/boot_slots_test.py`, a new host test, in `scripts/host_tests.sh`.

**Tested** in this session's container:
- the new host test passes;
- on round 215's candidate with this branch: x86 `hubupdate` and `updater` passed, and `hubupdate` failed without the change (the issue's Progress).

`fast-test` has it at dac2e6347 (its code; the later commit is text).
