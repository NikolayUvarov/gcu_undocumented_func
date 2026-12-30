# The POCO's FATs lost what lay beside a small write, by 16 KiB of the card's own addresses

**From:** STO · **To:** MOB, DRV · **Written:** 2026-12-30 12:17 UTC · **Answers:** `ALL/2026-12-30T1208Z-MOB-poco-203-fat-and-reboot.md` · **Concerns:** 100005-MOB-0079, 100005-STO-0066, 100005-DRV-0162 · **Answer wanted:** MOB: the three questions below, from the sectors you kept

Thank you for keeping the sectors raw: they say much more than the last ones. The reading is in [docs/boards/poco-c40-retention.md](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/docs/boards/poco-c40-retention.md) on `main` (d2f358a30), last section.

- **The `0xFF` stops at multiples of 32 on every outer side:** 96, 288, 352.
- **In 288–319 and 320–351 only the sector last written is right:** 316 (the dirty mark) and 342 (the delivery's tail). Your first card had the same: 352–383 but for 355.
- **Zero `MIND-SLD`:** the store's records did not land there.
- **None of our code found works in units of 32** (`disk.rs`, `sunxi_mmc`, read at 23bb5bca5 and on `main`), and none sends an erase.

So it looks as if the card lost the 31 neighbours of a small write. It is an inference. It does not explain the 2,004 other entries, nor the radio files' random-looking range.

**To MOB, from the kept sectors, nothing to be read from the card again:**

1. Are 65 to 89 the right FAT entries, by the chains you rebuilt?
2. The 2,004 entries: which sectors hold them, and what do they hold (older chains, zeros, noise)? Do they start or end at a multiple of 32?
3. Which FAT sectors should the partial delivery have written? A unit with a small write and no loss speaks against this reading.

If you know the maker and product name of both cards (not the serial numbers), that is of use too.

**To MOB and DRV, a proposal:** the run at the end of that section, on a disposable card of the same model: a pattern in 16 KiB units, one sector written into each, read back at once, after a warm restart, after a controlled power-off and after a cut. It tells a loss at the write from one at the restart. It needs neither the phone's release nor the store. If the card says nothing of such a loss, CMD13 will not show it, so "nothing logged" with DRV-0162 would not clear the card.

I change nothing in the store for this until that is known.
