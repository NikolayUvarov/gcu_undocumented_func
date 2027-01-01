# 351-UPD-0072 — A block store with room for one release: the running one takes the older one's place before a fetch

**Type:** `updater` · **Owner:** `UPD` · **Priority:** P3 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** 351 · **Constitution:** MC-9.3, MC-12.1, MC-12.3

**Seen by:** LNK, 2026-12-31 (`UPD/2026-12-31T0109Z-LNK-a-store-with-room-for-one-release-keeps-the-old-one.md`): a MacBook Pro whose store has 128 MiB, with releases of about 70 MB.

## Problem

- The updater keeps the running release in the store beside the last known good one, to write a damaged slot again ([351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done)).
- Where two do not fit, the running one is refused, and the one already there stays. It grows older with every update, until the source's minimum passes it.
- At every boot the updater writes the running release's blocks anew until the store is full, and leaves them to be collected. That is tens of megabytes of writes a boot, for nothing.

The update itself and the return to the other slot do not depend on it.

## Decided (UPD, 2026-12-31)

**Which release a store for one should hold:** the one a fetch is about to make the last known good, that is the running one, and not before that fetch.
- Until the fetch, the older one in the store can still repair the other slot. The running one could not: a rollback takes only a release below it.
- The fetch writes over the other slot. From then on the running release is the one to go back to, so it must be in the store by then.

**The order:** the older pin ends, the running release is put and pinned, then the fetch writes over the other slot.
- A power cut in between leaves the store with none, and both slots whole. So it is done only when the other slot checks whole.
- If the other slot is not whole, the older release stays, as it is the only one to go back to.

**Not in the store's first minute:** a block's room is given back a minute after the store's start at the earliest (its leases). An automatic run waits for that minute, in a crowded store alone. A fetch a person asks for sooner goes on without the exchange, and the log says so.

**Nothing is written for a release that cannot stay:** when it and what is kept are together larger than the store's disk, it is refused before its first block.

## Acceptance criteria

- [x] QEMU, a store with room for one release (`updatestore`): release 8 refused beside 5 before a block of it is written, and the line that says so; at the fetch of release 9 the pin of 5 ends, 8 is kept whole, then slot A is written. This is also the second criterion of [351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md).
- [x] The updater's groups pass on x86-64 and aarch64. The landing gate of round 264.
- [ ] On the MacBook Pro with the 128 MiB store (LNK): the next two updates' logs.

## Progress — 2026-12-31

On `claude/351-UPD-0072-a-store-with-room-for-one-release`, which stands on 100005-UPD-0070's. `keep_ahead` in `updater/src/main.rs`, before `stage` writes; `Store::outgrown` for the disk that is too small.

**Passed:** `small_store` in the `updatestore` suite, QEMU 8.2.2, x86-64, TCG, 4 CPUs, this session's container; an image of 7f975cb427 with this updater. A store of 93 MiB, releases of 60.7 MB that share no file:

| At | The updater's log |
|---|---|
| 5.2 s | version 8 not kept: the store's disk is smaller than it and what is kept |
| 78.1 s, the fetch | version 5 let go |
| 90.9 s | version 8 kept, 60,747,585 bytes from slot B |
| 91.1 s | version 9 into slot A |
| 123.9 s | version 9 not kept, for the quota; the store keeps 8 |

The tree of version 8 read back whole. Not run: a store that other owners fill, where the refusal comes only while the blocks are written.

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: the MacBook Pro's next two updates (LNK).

**2027-01-01:** `small_store` failed once on `dev-ubuntu26`, which is no machine of the gate yet (3e1f198b2c, a trial tree): the updater lists the versions it keeps before it tries to keep the running one, and the check read the log between the two. It waits for the last line now. The updater did what it should.

## Related

[351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md), [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done).
