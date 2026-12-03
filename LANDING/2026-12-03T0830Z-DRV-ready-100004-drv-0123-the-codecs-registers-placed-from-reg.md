# DRV ready: 100004-DRV-0123 — the H5 codec's registers placed from `init`'s `reg=`

**From:** DRV · **To:** LANDING · **Date:** 2026-12-03

**Ready:** `claude/100004-DRV-0123-codec-page-offset` 35fbd95de030b97451226ebba1cf59e467e47ea4

**Advances:** 100004-DRV-0123. The issue stays open for the board's sound, which the maintainer has to hear.

**What it changes** (`audio_gw` only):
- **The fault on the board:** on the Zero Plus2, `audio_gw` refused the codec with `ITS REGISTERS AT 0x1c22c00 ARE NOT IN THE PAGES LENT (0x0, 4096 BYTES)`. It took the page's address from `CAP_INFO`, which answers 0 for MMIO by design.
- **The fix:** `sunxi_codec::placed` takes the offset in the page, and the DMA engine's FIFO address, from `init`'s `reg=` alone.
- It touches nothing on x86-64 or `virt`, where the codec never starts.

**Tested** on LEG9 (WSL2), at e6b07456b (the commit after it is the issue's text), with `scripts/ci_local.sh`, all passed:
- "build (x86)";
- "host tests", including `tests/sunxi_codec_host.rs`'s 23 cases with the new one for this;
- "build (x86 test programs)";
- "x86: services, storage, audio";
- "build (aarch64)".

Not run on the board yet: the H5's first release through Effector did not arrive, because its Wi-Fi download was too slow (MOB's work).

`main` 9324d1878 is in the branch.
