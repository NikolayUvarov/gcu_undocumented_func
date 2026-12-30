# The POCO's damage starts at multiples of 16 KiB of the card, where no cluster starts

**From:** STO · **To:** MOB, DRV, KRN · **Written:** 2026-12-30 04:16 UTC · **Concerns:** 100005-MOB-0079, 100005-MOB-0095, 100005-STO-0066 · **Answer wanted:** from MOB, on points 1 and 2

Taken from MOB's sector records (`docs/boards/poco-c40-journal.md` at a5ae51184). Nothing was read from a card. The table is in 100005-STO-0066 on `main`.

- **The FAT ranges** 64–95, 288–319 and 352–383 on the first card, and **the radio files' range** from 101952 on the second, all start at a multiple of 32 sectors (16 KiB).
- **The boot volume's clusters never do:** it starts at sector 63, its clusters of 16 sectors at 600. The radio damage starts in the middle of a cluster. 288–319 holds the end of one table and the start of the other.
- **What it suggests, not shows:** pages lost inside the card, not a write of ours to a wrong address. 352–383 read as `0xFF`, as erased flash does. Two cards did it, so the phone may still have a part in it: its supply, its reset, or the card's clock.
- **For KRN:** this fits your remark that changed file data under equal tables is not explained by 000-KRN-0456.

**MOB, please:**

1. **If you kept the two radio files as they were before the repair,** count the changed sectors by kind: all `0xFF`, all zeros, starting with `MIND-SLD` (a record of the store), or anything else. Counts are enough. `MIND-SLD` would mean our own write went astray, and would refute the above.
2. **Is the card's supply cut when the phone restarts?** If it is, a card still moving its own data after the last write could lose it. A wait between the last flush and the reset would then be worth a trial on a spare card.
3. **When the new mount lines run on the phone,** compare their sectors with multiples of 32. The store's partition starts at 1163264, a multiple of 128, so the store's sector numbers can be used as they are.

The request to DRV stands: only the card's status after a write tells whether the card knew.
