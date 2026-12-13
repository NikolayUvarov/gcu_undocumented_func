# 351-UPD-0061 — The running release kept after the store refused its pin for its quota: trim first, then one more try

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** 351 · **Constitution:** MC-9.3, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-13 in `requests-UPD.md`, "Retry keeping the confirmed release after quota refusal", for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md). A MacBook Pro (i7-3615QM) ran `main` e1dca78729d1. The updater's log, in seconds from boot:

- 13.364: slot A confirmed on disk, B the fallback;
- 24.975: the pin of the running 202612130732 refused with `Quota`;
- 25.012: the old 202612100703 let go; the store keeps 202612112023 only.

The boot succeeded, but the store keeps one release of the two [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done) means it to keep.

The cause, read in the code:
- `keep_store` calls `keep_running` before `trim`;
- the pin is asked while the release that `trim` is about to let go still holds its share of the quota;
- nothing tries again.

The Ryzen kept both releases with the same release.

## Plan

1. **`trim` first, then `keep_running`, then `trim` again.**
   - Trimming first is safe: `plan::keeps` keeps the last known good release (the newest below the running one) whether or not the running one is in the store yet.
   - A staged release is kept as before.
2. **One more try after a quota refusal,** after a pause of `WRITE_AGAIN_MS`, and none after that in this boot.
3. **A store that still cannot keep it says so** in one line, as `STORE FULL`, distinct from a slot not confirmed. The fallback's pin is never let go for the running release's sake.

## Acceptance criteria

- [ ] A host test of the order: with a store at its quota that holds the running release's predecessor and an older one, the older one is let go before the running one is pinned.
- [ ] A QEMU check (`updatestore`): a store full at confirmation keeps the running release and the last known good; a store that stays full says `STORE FULL` and keeps the fallback.
- [ ] On the MacBook, the next release's run keeps two releases, recorded with the build ID (MC-12.1).

## Related

- [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done): the releases kept in the store.
- [000-UPD-0060](../issues-done/000-UPD-0060-the-store-suites-disk-grows-with-the-release.done): the same quota in the gate's suite.
