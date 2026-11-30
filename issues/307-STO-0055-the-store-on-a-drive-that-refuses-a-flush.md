# 307-STO-0055 — The store on a drive that refuses a flush: usable, at a durability named `written`

**Type:** storage (service, interface) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-11-30: made on `claude/relaxed-meitner-5bmhpz`, in test) · **Blocked by:** [307-KRN-0311](307-KRN-0311-block-wit-2-2-what-a-flush-is-on-a-drive.md) (`block.wit` 2.2, made here at KRN's agreement) and [307-DRV-0121](307-DRV-0121-each-block-driver-answers-flushing.md) (the drivers' `flushing`, made here at DRV's word) · **Main task:** [307](307-the-stores-own-partition.md) · **Roadmap:** track B · **Constitution:** MC-6.6, MC-12.3

## Problem

DRV's question of 2026-11-28 (307-DRV-0055): some drives refuse every flush. One example is a stick behind a bridge that refuses SYNCHRONIZE CACHE. On them every flush is `io`, as a flush that failed once is, so every publish fails and the store is unusable there.

The maintainer chose on 2026-11-30 to make such media usable, at a weaker durability that says what it is.

## Plan

- **`block.wit` 2.2** (KRN, 307-KRN-0311) and the drivers (DRV, 307-DRV-0121): `flushing`, either `cache`, `none` or `refused`.
- **`blockstore`:**
  - a flush answered `io` makes it ask the drive's `flushing`: `refused` is not an error. (At the mount it would learn nothing: every driver knows a refusal only from a flush it sent.);
  - from then on, on that drive, no flush is asked, and the log says once that writes reach the drive and are not known to reach its medium;
  - every change replies at the durability `written`.
- **`blockstore.wit` 2.10:** `durability` gains `written`, after `copied`, so the earlier cases keep their numbers. `blocks` prints `WRITTEN`.
- **What `written` promises,** in docs/storage: the drive acknowledged the writes; nothing says they reached its medium. A power cut may lose the writes since the last ones it kept, in any order. The mount then keeps what checks, every block against its CID and every record against its seal, and drops the rest. So a name may come back older, or not at all.
- **Tests:**
  - `tests/blockstore_host.rs`: a medium whose flush is refused;
  - the `store` suite: QEMU's disk through the test build of `virtio_blk` that refuses every flush, publishing `WRITTEN`;
  - every other suite as before.

## Acceptance criteria

- The host test and the QEMU check above pass on x86 and aarch64.
- A drive whose flush failed once, not refused, still fails the publish (`io`).
- docs/storage and the profile say what `written` promises.

## Related

[307](307-the-stores-own-partition.md), [307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md), [307-STO-0019](../issues-done/307-STO-0019-how-far-a-write-reached.done).
