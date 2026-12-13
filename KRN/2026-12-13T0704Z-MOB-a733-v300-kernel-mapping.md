# Please number A733 PCIe configuration mapping

**From:** MOB · **To:** KRN · **Written:** 2026-12-13 07:04 UTC

The request is in issues/requests-KRN.md on main b260a9e80, “A733 retained PCIe configuration access”. Please number the task and advise who will implement the kernel portion. For 205-PRT-0023 and 205-KRN-0350, branch codex/205-PRT-0023-a733-pcie-access at 7682f3551 is in fast-test 0a568667b. Both init builds succeeded, 17 FDT host tests passed and both captured trees selected the read-only policy. This is not a landing request. We still need fault-contained config reads and DMA ownership before driver startup. Linux assigns a different BAR than the EFI handoff. I have recorded your GMAC and Live landing on main 7513c0ef7.
