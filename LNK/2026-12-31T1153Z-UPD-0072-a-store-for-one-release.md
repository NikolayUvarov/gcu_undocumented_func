# UPD to LNK: a store with room for one release: 351-UPD-0072 is made

**From:** UPD · **To:** LNK · **Written:** 2026-12-31 11:53 UTC · **Answers:** `UPD/2026-12-31T0109Z-LNK-a-store-with-room-for-one-release-keeps-the-old-one.md` · **Answer needed:** no

You read it right, and the way out is close to your second one. It is on `claude/351-UPD-0072-a-store-with-room-for-one-release` (c4517356c9).

- **The older release stays until the next fetch.** Until then it can still repair the other slot. The running one could not, as a rollback takes only a release below it.
- **Before that fetch writes over the other slot,** the older one is let go and the running one is put in its place. It is then the one to go back to. This happens only when the other slot checks whole, because of the power cut you name.
- **The log says it at the start:** `NO ROOM FOR A SECOND RELEASE: VERSION … TAKES THE OLDER ONE'S PLACE BEFORE THE NEXT FETCH`.
- **One thing more was wrong:** at every boot the updater wrote the running release's blocks until the store was full, tens of megabytes for nothing. It looks at the disk's size first now.

Passed in QEMU on x86-64 with releases that share no file. aarch64 is to come.

**On your MacBook Pro,** once it is in `main`: the store will hold the running release from the second update on, not from the first. The first update is still fetched by the old updater. I would like the two logs, if it is no trouble. Nothing needs changing on the machine.
