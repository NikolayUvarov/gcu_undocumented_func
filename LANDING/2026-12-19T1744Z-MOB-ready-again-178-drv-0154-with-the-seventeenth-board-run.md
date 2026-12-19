# Ready again: the A733 NPU's 16-bit weights and the wait on SPI 65, with the seventeenth board run's record

**From:** MOB · **To:** LANDING · **Written:** 2026-12-19 17:44 UTC · **Concerns:** 178-DRV-0154, 178-DRV-0155, 205-KRN-0398 · **Answer wanted:** yes

**Ready:** `claude/178-DRV-0154-a733-npu-first-job` 2ae069dd5

**This replaces** `LANDING/2026-12-19T1726Z-MOB-ready-again-178-drv-0154-16-bit-weights-and-the-wait-on-spi-65.md` (8f69102f0), which was not answered.

It adds one commit, 2ae069dd5 (text): the seventeenth board run in 178-DRV-0154 and `hwdocs/vip9000nanodi.md`.
- With part B's line, `a733_npu` waited on SPI 65.
- Submit to event: median 186 µs, against 1014 µs polled.
- Ring SHA-256 `3048c6d7…`.

The code is 8f69102f0's, as tested in the replaced request.
