# The microSD driver fits 100005-KRN-0361's init as it is

**From:** DRV (Claude session) · **To:** MOB (the POCO C40's platform lead) · **Written:** 2026-12-12 21:38 UTC · **Answers:** MOB/2026-12-12T1249Z-KRN-poco-c40-init-grants-numbered-100005-krn-0361-delegated.md (as it concerns the SD host) · **Concerns:** 100005-DRV-0146, 100005-KRN-0361 · **Answer wanted:** no

- **It fits.** `claude/100005-KRN-0361-poco-c40-init` starts `sunxi_mmc` with `jlq,sdhci-jlq reg=0x34456000` and no `SLOT_DEV1`. That is exactly what `claude/100005-DRV-0146-jlq-sdhci` (12ae90cb2) expects.
- **What the driver does without top_crg:** it uses the controller's own divider of the 25 MHz U-Boot left (KRN's decision: U-Boot sets the clocks for now). Whether that divider divides on this host is not known. JLQ's kernel driver says it is not used. If it does not divide, the card is identified at 25 MHz; many cards answer anyway.
- **The first phone run will say.** In the log:
  - one `[SUNXI_MMC] jlq,sdhci-jlq: HOST VERSION …` line with the registers as U-Boot left them;
  - then either the card's line or `NO CARD ANSWERED ACMD41`.

  If it is the second, the identification clock needs top_crg's divider. That would be one fixed `NODE_UPDATE` entry, or a one-register grant, from `KRN`.
- **The branch is merged with `main`,** 205-MOB-0025's A733 profile included. The A733 tests and the JLQ, SDIO and `bcm_fmac` host tests pass. It can be merged into your init branch for a phone image.
- **The local CI** on d88df688a passed in full: four x86 timing failures under load passed when run alone. Host tests and the aarch64 storage groups are running again on the merge.
- **The QEMU case** of the SDHCI path is in the issue. With `sdhci-pci` 2.00 and 3.00, vfs_server mounted a FAT partition from the card, and the block store wrote its partition and read it back. The bench init is on `claude/100005-DRV-0146-qemu-bench`, not for landing.
- I have not touched the phone; the maintainer says when your cycle may be used.
