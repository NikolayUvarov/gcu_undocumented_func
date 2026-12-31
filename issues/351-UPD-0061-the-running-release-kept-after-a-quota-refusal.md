# 351-UPD-0061 — The running release kept after the store refused its pin for its quota: trim first, then one more try

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-12-13: in `main` since round 241; the full store in QEMU and the MacBook's run left) · **Blocked by:** — · **Roadmap:** 351 · **Constitution:** MC-9.3, MC-12.1, MC-12.3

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

- [x] A host test of the order: with a store at its quota that holds the running release's predecessor and an older one, the older one is let go before the running one is pinned.
- [x] A QEMU check (`updatestore`): a store full at confirmation keeps the running release and the last known good; a store that stays full says so and keeps the fallback. The second half is checked since 351-UPD-0072 (x86-64, 2026-12-31). The first half since round 264, on both.
- [ ] On the MacBook, the next release's run keeps two releases, recorded with the build ID (MC-12.1).

## Progress (UPD, 2026-12-13)

- **The order:** `keep_store` lets go of the releases the store no longer keeps before it pins the running one, when that one is not in the store yet. It trims again after the pin, as before.
- **No timed retry:** the store's quota counts what each owner retains at the call, and an unpin ends a pin at once (`blockstore/src/store.rs`, `within_quota` and `unpin`). So trimming first frees the room, and a timed retry would add nothing. This replaces plan step 2.
- **The line:** a pin refused for the quota is logged as `NOT KEPT: STORE FULL, THE PIN REFUSED FOR THE UPDATER'S QUOTA`. A slot not yet confirmed never reaches `keep_store` (`may_stage`), so the two stay distinct.
- **Tests:** `tests/updater_host.rs`'s `a_trim_before_the_running_releases_pin_keeps_the_fallback` passes. The updater builds for aarch64.

**2026-12-31:** `small_store` in the `updatestore` suite (351-UPD-0072) landed in round 264 (`main` c6c937dd4091, 2026-12-31): the running release takes the older one's place before a fetch writes over its slot. It passed on both architectures. Left: the MacBook's run.

## Related

- [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done): the releases kept in the store.
- [000-UPD-0060](../issues-done/000-UPD-0060-the-store-suites-disk-grows-with-the-release.done): the same quota in the gate's suite.
