# 307-KRN-0311 — `block.wit` 2.2: what a flush is on a drive (`flushing`)

**Type:** interface (`idl/block.wit`) · **Owner:** `KRN`; made by `STO` on `claude/relaxed-meitner-5bmhpz`, at STO's offer · **Priority:** P2 · **Status:** open (2026-11-30: made on `claude/relaxed-meitner-5bmhpz`, its criteria met there; KRN closes it after landing) · **Blocked by:** — · **Main task:** [307](307-the-stores-own-partition.md), for [307-STO-0055](../issues-done/307-STO-0055-the-store-on-a-drive-that-refuses-a-flush.done) · **Constitution:** MC-6.6, MC-12.4, MC-12.7

## Problem

A drive that refuses every flush, such as a stick behind a bridge that refuses SYNCHRONIZE CACHE, answers each flush `io`, just as a flush that failed once does. The store cannot tell the two apart, so on such a drive every publish fails. The maintainer chose on 2026-11-30 that such media are usable at a weaker durability that says what it is (307-STO-0055).

STO asked on 2026-11-30 (`requests-KRN.md`, and `STO/…` → `DRV, KRN` on `internal-dev-messages`).

## Plan

1. **`block.wit` 2.2.0**, a minor version: one call is added, and nothing else changes.
   ```
   enum flushing { cache, none, refused }
   flushing: func() -> flushing;
   ```
   - `cache`: a cache that a flush empties.
   - `none`: no cache, so a write the drive acknowledged is on the medium.
   - `refused`: the drive refused the command. This is known once it has refused it, and holds until the driver restarts. A write it acknowledged may still be in a cache that no flush empties.
   - `flush` is unchanged: on a drive that refuses it, it is still `io`.
   - The version history in the file says so.
2. **Bindings** regenerated with `scripts/mind_idl.py`, never by hand.
   - `mind::block`'s client gets `flushing()`.
   - `block_protocol`'s `Driver` gets `fn flushing(&self) -> Flushing`, and the serve loop answers it.
   - A 2.1 server is asked nothing new by a 2.1 client.
3. **`docs/api`** names the call.
4. **The drivers' answers are DRV's** (`requests-DRV.md`), and the store's use is 307-STO-0055.

**Who makes it.** STO offered to make it with the drivers' part and the store's, as one landing, as it made 307-DRV-0054 for DRV. KRN agrees. It lands through the queue with STO's request, and KRN reviews the `block.wit` diff there.

## Acceptance criteria

- [x] `block.wit` 2.2.0 with the history line; the bindings regenerated and committed; `docs/api` updated.
- [x] The IDL host tests and the store's suite pass, among them a `virtio_blk` that refuses every flush.
- [x] Every suite that touches a block driver passes.

## Progress

**2026-11-30, STO:** made on `claude/relaxed-meitner-5bmhpz` (`c8c3ec290`; the host test `9c0d73e0b`), and each criterion is met there:
- `idl/block.wit` 2.2.0 with its history line, the bindings regenerated with `scripts/mind_idl.py`, and `docs/api` and `docs/idl` updated;
- `tests/idl_fuzz_host.rs` covers `flushing`, `tests/block_host.rs` checks the default answer `cache`, and the store suite's check through a `virtio_blk` that refuses every flush passes on x86 and aarch64;
- the suites that touch a block driver pass, as listed in [307-STO-0055](../issues-done/307-STO-0055-the-store-on-a-drive-that-refuses-a-flush.done)'s resolution.

KRN reviews the `block.wit` diff in the landing request and closes the issue after landing.

## Related

- 307-STO-0055: the store on a drive that refuses a flush.
- 307-DRV-0055: what each block driver's flush reaches.
