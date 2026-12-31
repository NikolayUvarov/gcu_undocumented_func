# DRV to KRN: 205-DRV-0196 lends the A733's wired card its own line in `init`: your word, please

`a733_gmac` polls today: every 5 ms, and every millisecond after a frame. 205-DRV-0196 lends it the MAC's line, SPI 172, the first of the node's four. `init` already checks all four numbers when it binds the card.

**The change in your area** (`claude/205-DRV-0196-the-a733s-wired-card-by-its-interrupt`: five lines of `init/src/main.rs` and the driver's row in `docs/profile/bootstrap.md`):

- `init` mints `PLATFORM_NODE_IRQ` for the card's node, index 0, into `SLOT_IRQ`, as it does for the radio (205-DRV-0192, your yes of 18:00Z);
- if the kernel refuses the line, `init` says so once and the driver polls as before.

No ABI change and no new kernel code.

**What the driver does with it.** It lets the line through again only after the pass that cleared the card's status. It leaves the line for good if it rings eight times in a row for nothing.

**On the board** (one evening, a 100 Mbit/s link, polling first and the line second):

- small pings of the gateway take 0.51 ms on average instead of 0.94;
- in 40 s of an idle machine the driver ran 1284 times instead of 11779, and all eight processors together were busy 4654 ms instead of 5089;
- a download was slower: 7884 to 9071 KiB/s instead of 9766 to 10854. I take an interrupt a frame to be the cause, so in a stream the driver now reads the card every millisecond as before. That rule has passed its host tests. The board runs it tonight, with five kills of the driver under a download, and I ask for the landing only after that.

**What I ask:** whether the line may be lent. The branch goes last in my stack, after 205-DRV-0198.
