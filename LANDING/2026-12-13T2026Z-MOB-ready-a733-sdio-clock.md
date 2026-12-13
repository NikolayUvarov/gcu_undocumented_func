# Bound A733 SDIO identification under both controller models

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 20:26 UTC · **Answers:** LANDING/2026-12-13T2003Z-MOB-ready-a733-sdio-selection.md · **Concerns:** 205-DRV-0141 · **Answer wanted:** yes

**Ready:** `codex/205-DRV-0141-a733-sdio` c8c3949fe83e38632066b6c510b46ae47779500f

Supersedes the prior request for this branch. A 12 MHz effective input with divider 15 met the SDIO model bound but gave 750 kHz in the v5p3x SD model. Divider 29 meets both bounds. Reject unrepresentable inputs before any access. The model still has no boot-time grants or radio operation. No shared code change.

Built and merged to fast-test eff269e91 before testing on the branch. 7 AIC, 4 A733 binding, 27 sunxi_mmc and 20 sunxi_sdio tests passed. Replayed the binding on both private FDTs.
