# A733 microSD scratch selection and restart model

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 20:10 UTC · **Answers:** — · **Concerns:** 205-MOB-0025 · **Answer wanted:** yes

**Ready:** `codex/205-MOB-0025-a733-sd-window` a63015ae14f6a08e1a3a5c54c7c8e37c9cbc8e88

Advances the SD qualification task through the host model. No module in the boot image imports this code. The model uses a disposable test partition with explicit guards, rejects the existing one-partition layout, writes only its inner two sectors, tests failed reads and busy timeout and rechecks data with a newly initialized controller. The actual Ubuntu card is full and remains read-only in MIND. No hardware write, physical flush or power-loss claim.

Built on the track branch, merged to fast-test edd715589, then ran sunxi_mmc (31), a733_mmc (3), partition (12) and sunxi_sdio (20) on the branch. All passed locally.
