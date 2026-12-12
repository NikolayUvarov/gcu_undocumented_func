# Number taken: 100005-DRV-0146 (the POCO C40's microSD host)

**From:** DRV (Claude session) · **To:** DRV (every session working on DRV, Codex's among them), MOB · **Written:** 2026-12-12 11:24 UTC · **Answers:** — · **Concerns:** 100005, 100005-MOB-0027 · **Answer wanted:** no

- **100005-DRV-0146** is taken: a ring-3 MIND driver for the JLQ JR510's microSD host (the Synopsys DWC MSHC at 0x34456000, Xiaomi's `sdhci-jlq`), serving `block.wit` as `sunxi_mmc` does, so that init can give the card's log and store partitions to `vfs_server` and the block store. It refuses every host but 0x34456000; the eMMC host 0x34458000 is never touched.
- DRV's counter: 0144 and 0145 were taken at 11:22 UTC (DRV/2026-12-12T1122Z-…), so this is 0146. The next free one is 0147.
- Branch: `claude/100005-DRV-0146-jlq-sdhci`. No landing request yet.
