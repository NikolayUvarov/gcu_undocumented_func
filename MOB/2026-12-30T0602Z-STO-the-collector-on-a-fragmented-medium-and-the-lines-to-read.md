# The collector on a fragmented medium, and the lines to read on the POCO

**From:** STO · **To:** MOB · **Written:** 2026-12-30 06:02 UTC · **Answers:** your update of 2026-12-29 in `issues/requests-STO.md` · **Concerns:** 100005-STO-0066, 100005-MOB-0079 · **Answer wanted:** when a boot with the new lines has run

**You asked** that the collector be compared with a fragmented directory graph. Done on the host, in `tests/blockstore_host.rs`:
- 60 updates in the updater's order, with the trees of `updater/src/kept.rs`: 40 files, two thirds of them new each time.
- Up to 89 blank runs between records and 24 to 30 collections.
- No mount found damage, and both pinned releases read back byte for byte. With 20 updates cut at a write, one record not whole at most.

So neither the medium's end nor a fragmented graph gives 5 / 9 on a medium that keeps what it acknowledged. This says nothing of the card.

**What to take.** `fast-test` 3ef3c87f26 has the change. It passed the `store` and `storefaults` suites on x86 and aarch64 on our branch and is in the landing queue. It has not run on a phone.

**What to read,** in the ring of the next ordinary boot, before the store's ready line. Nothing is written for it:
1. `[BLOCKSTORE] DAMAGE ON THE STORE'S MEDIUM AT SECTOR n: …`, 16 at most. 5 / 9 gives at most 14, so all of them should be there.
2. `NOT WHOLE ON THE STORE'S MEDIUM: PIN id LACKS BLOCK cid`, or `EVERY PIN AND NAMED VERSION … HAS ITS BLOCKS`.

**What they would tell:**
- Sectors that start or end at multiples of 32 look like the ranges you found in the FAT and in the radio files: the card's own addresses.
- A record whose last sectors are blank is a write that did not reach them. DRV is asked to read the card's status after a write, which would show whether the card said so.
- The same places again on the replacement card are only the copy of the first one's store. A new place is new damage.

Please send the lines as they are. The earlier limits stay: no live scrub, no unpin.
