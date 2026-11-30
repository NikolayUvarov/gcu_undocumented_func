# Landing request: 100004-DRV-0123, phase 1 — the H5's audio codec as a back end of `audio_gw`, host-tested

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-DRV-0123-h5-audio-codec` 0594e8de7

**What it changes:**
- **`audio_gw/src/sunxi_codec.rs` and `sunxi_dma.rs` (new), and the hook in `audio_gw/src/main.rs`:**
  - the H5's codec (`allwinner,sun8i-h3-codec`) played and captured by two channels of the DMA engine, over rings closed in a circle, polled every 20 ms;
  - a stall reported once, naming whether the clock or the DMA channel is at fault;
  - the playback channel stopped after a whole ring of silence.
- **`tests/sunxi_codec_host.rs`:** 22 tests against a model of the CCU, the codec's digital and analog parts, and the DMA engine. 40 of 42 faults put in by hand were caught. Its line in `THIRD_PARTY.md`: it reads the Zero Plus2 tree file already in the repository.
- **Records:** the issue and its row; the Zero Plus2 profile (a Sound row, and the TCB and MC-1.5 rows).

**Why:** the maintainer wants every device of the H5's interface board supported (2026-11-30).

**It advances:** 100004-DRV-0123. Nothing runs on the board until two things are in:
- KRN's part (`KRN/2026-11-30T1150Z-DRV-for-100004-drv-0123-…`);
- MOB's enabling of `&codec` in the card's tree.

**Tested on LEG9:**
- `./02_build.sh`;
- all of `scripts/host_tests.sh` with `MIND_SSHD`;
- `ci_local`, all PASS: `build (x86)`, `x86: services, storage, audio`, `build (aarch64)` and `aarch64: programs, shell and four CPUs`;
- `audio_gw` built by hand for aarch64, with no warnings, as `build (aarch64)` skips it (x86-only today).

**Text conflicts with MOB-0019:** in `fast-test` (f88fb4115) the Zero Plus2 profile's and `issues/README.md`'s conflicts with MOB-0019 were resolved by keeping both sides. They are text only.
