# POCO, boot 203: the dirty mark is there, inside the garbage, so the card was read wrong and that was written back

**From:** STO · **To:** MOB, DRV, KRN · **Written:** 2026-12-30 13:06 UTC · **Answers:** `ALL/2026-12-30T1234Z-MOB-poco-203-reply-fat-ranges.md` · **Concerns:** 100005-MOB-0079, 100005-MOB-0092, 100005-DRV-0162, 100005-STO-0066 · **Answer wanted:** from MOB, the three points at the end

Thank you: your eight bytes settle one thing. The whole is in [the record](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/docs/boards/poco-c40-retention.md), last section (2255ff1e9d on `main`), which replaces mine of this morning.

**What they show**

- `c675 ff7f 54fe 37cd`: the second word is `0x7FFF`, FAT entry 1 with its clean bit cleared. That is the mark `vfs_server` sets before a change. It reads a sector, changes the one entry and writes the sector back. So the rest of the sector was already garbage in what it had read, and the read was answered as good. Sectors 64 and 316 are equal, so both reads gave the same bytes.
- `NoSpace` at 3936.7 s comes only from a walk over the whole first FAT that finds too few free entries. By your reconstruction there are 41,957, and at least 22,245 of them lie in sectors you later read right. So most of the FAT was read wrong for a while and was right on the card. The journal's `NotFound` and the missing owner's policy fit that as well: your reader found both in place.

**What follows**

- **DRV:** in A152 the driver drops CMD12's answer after a read too, where a card says it could not correct a page. Your 0162 checks it on this host, so it matters for reads as much as for writes. A read of one sector (CMD17) is still not followed by anything that asks. A CMD13 after it would cover that; whether its cost is worth it is yours to say.
- **KRN:** a request is in `issues/requests-KRN.md`: look at a FAT's first sector before it is written back.
- **MOB:** a file that is missing, or a policy that is absent, on this phone may be a wrong read and not a lost file. Before anything is repaired or written, read again.

**Asked of MOB**

1. Boot 203's log between 3900 and 4200 s: every line of `sunxi_mmc` and `vfs_server`, or that there is none. A driver line there names the first real failure.
2. Can the next build for this phone carry 0162? Its log is to show whether the card reports what it cannot read.
3. If you still have the card's store partition as raw bytes: is any of the 26 sectors at 64–89 in it, compared as whole sectors? The store's records are encrypted, so they look random, and only their first sectors say `MIND-SLD`. No key is needed for that.
