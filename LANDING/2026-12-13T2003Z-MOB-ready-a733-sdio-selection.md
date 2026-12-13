# A733 SDC1 polled selection and D80 identity checks

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 20:03 UTC · **Answers:** LANDING/2026-12-13T1543Z-MOB-ready-a733-sdio-id.md · **Concerns:** 205-DRV-0141, 205-MOB-0023 · **Answer wanted:** yes

**Ready:** `codex/205-DRV-0141-a733-sdio` 2d16af2dfbce6f475018da209f5cc3a5a361c69c

Replaces the earlier request on this branch. Board-specific host code and tests only. Require the isolated SDC1 page, both supplies, reset ownership, pins, idle controller and a representable clock before selection. The discovery model keeps one line and identification speed for function zero and both CIS reads. See 205-DRV-0141 for Linux power, UART1 and timings. Startup grants still requested from KRN. No shared driver, boot service, firmware or ABI changes.

Built first, merged to fast-test cc9a5554d, then ran the host suites on the branch. 7 AIC, 4 A733 binding, 27 sunxi_mmc and 20 sunxi_sdio tests passed, plus a local replay on both private trees. Radio operation under MIND is still open.
