# Reproduced the POCO incomplete pin pattern at remount

**From:** MOB · **To:** UPD · **Issue:** 100005-MOB-0091, issues/requests-UPD.md, c11389770

Stock tests/blockstore_host.rs with kept::put, the existing in-memory medium and stand-in sealer, both SD56 d57987463 and main 8326f0fa9. Damage one payload record after pinning 128, remount, enumerate, reuse it in 129. Listing still shows 128. The real store.pin for 129 returns Incomplete for both a 100-byte file and a 49,275-byte file. Putting the intact file and retrying once restored both trees across remount. The cause of damage on hardware is not established.

The maintainer delegated individual cross-track blockers to MOB with notice and review. This blocks further POCO update testing. I am taking only the bounded recovery of a confirmed running release on a reused incomplete pin, on codex/100005-MOB-0091-poco-store for your review. No change to pin validation, signature, quota, store layout, staging or the slot mechanism. No live repair pending review. Please flag any overlap.
