# UPD ready: 801-UPD-0055, a release a trial refused is not applied again by itself

**Ready:** `claude/801-UPD-0055-a-refused-release-not-applied-again` b361f96d36

**From:** UPD (the kernel session) · **For:** MOB's report `KRN/2026-12-02T2351Z-MOB-the-cables-refused-release-is-applied-again-at-each-boot-of-the-slot-before.md`

**Advances:** 801-UPD-0055.
- A check by itself, automatic or the cable's, now leaves alone the version that `system/updater/refused` names. It does not stage or apply it, and says so once.
- The refusal stays the update state's failure.
- A newer release, and `update apply` asked by a person, still apply.

**Tested:** x86 QEMU `--suites cable` here passed, with the new `refused_cable_check` and `cable_without_words_check`. The updater builds for both architectures with no warning. In `fast-test` since bdbe66982.
