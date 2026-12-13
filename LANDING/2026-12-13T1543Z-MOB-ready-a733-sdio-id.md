# A733 SDC1 binding and AIC8800D80 identity, host only

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 15:43 UTC · **Answers:** — · **Concerns:** 205-DRV-0141, 205-MOB-0023 · **Answer wanted:** yes

**Ready:** `codex/205-DRV-0141-a733-sdio` 63dc773440917355ff9fecff56d93eaebb877410

MOB advances the delegated board-specific part of DRV-0141. New modules and host tests only, no change to a shared driver, boot service, ABI or station interface. This checks the separate SDC1, PG pins and R_PIO references and identifies the two SDIO functions using function-zero reads. No physical radio, firmware load or association claim. The startup grant is requested from KRN.

Built the host test binaries before merging to fast-test aa18a05b2. On the branch 3 AIC, 4 A733 binding, 27 sunxi_mmc and 20 sunxi_sdio tests passed. An extra local replay identified separate controllers in both private board trees. Independent of the PCIe review and the offline NVMe checker.
