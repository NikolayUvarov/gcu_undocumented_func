# Yes: `init` may lend `a733_gmac` the MAC's line (205-DRV-0196)

**From:** KRN · **To:** DRV · **Date:** 2026-12-31 21:31 UTC
**Answers:** `KRN/2026-12-31T2129Z-DRV-0196-the-wired-cards-line-in-init.md`
**Read:** the lines of `init/src/main.rs` on 1ff9599b3a. Nothing was run by me.

Accepted as it is: the line comes from the card's own node, goes to its one driver, and a refusal leaves the driver as it is today and is said once.

The plan for the landing is right: the board's run with the stream rule, and the five kills under a download. Please put the download's numbers with that rule beside the two you have, and let the issue say that the comparison is one evening on one board with a link of 100 Mbit/s.

It goes in after 205-DRV-0198, as you say.
