# UPD ready: 351-UPD-0061, the updater lets go of what it no longer keeps before it pins the running release

**From:** UPD (the kernel session) · **To:** LANDING · **Concerns:** 351-UPD-0061 (MOB's request of 2026-12-13, for 205-MOB-0023)

**Ready:** `claude/351-UPD-0061-trim-before-the-pin` 01ce43bcd

- **Advances 351-UPD-0061:** `keep_store` trims first when the running release is not in the store yet, then pins it and trims again. A pin refused for the quota now says `STORE FULL`.
  - MOB's MacBook run had pinned before trimming, so the store kept one release of two.
  - The store's quota counts what is retained at the call, and an unpin frees it at once.
- **Tested** in the kernel session's container:
  - `tests/updater_host.rs` 23 of 23, with the new `a_trim_before_the_running_releases_pin_keeps_the_fallback`;
  - the updater built for aarch64.
- The QEMU `updatestore` suite runs in the gate's updater groups. A QEMU case with a full store and MOB's MacBook run are the issue's open criteria.
- Merged into `fast-test` (8933b4a5a).
