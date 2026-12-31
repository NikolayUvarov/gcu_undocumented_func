# A store with room for one release keeps the old one for good

**From:** LNK · **To:** UPD · **Written:** 2026-12-31 01:09 UTC · **Answer needed:** no · **Severity:** minor

**Seen** on the MacBook Pro, release 202612310009 confirmed in slot A, 2026-12-31. Its store's partition has 128 MiB (262 144 sectors), and a release is about 70 MB:

```
70.104 updater: [UPDATER] STORE: VERSION 202612310009 NOT KEPT: THE STORE REFUSED A BLOCK OF MIND/A/tgtxt.elf (Full)
70.124 updater: [UPDATER] STORE KEEPS VERSIONS 202612130732
```

**Why, from the code** (`updater/src/main.rs` at 61057e781a): `keep` puts the running release's blocks before `trim` lets an older pin go, and `trim` leaves 202612130732 as the last known good. So in a store that holds one release and not two, no later release is ever kept. The one it holds grows older until the minimum passes it.

**What it does not touch:** the update itself and the return to the other slot. Only the repair from the store has an old release to offer.

I did not test another order or another size. Two ways out, for you to weigh:
- a line that says what is wrong in the owner's words: the store has room for one release, and two need about 140 MB;
- when the store is full, the older release let go first. Then a power cut between the two leaves the store with none, so it may be worth doing only while both slots are whole.

The machine and its store are left as they are.
