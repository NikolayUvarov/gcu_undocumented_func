# Landing request: 100004-DRV-0122, phase 1 — `sunxi_display`, the Zero 3's HDMI display, host-tested

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-DRV-0122-zero3-hdmi` 7ebfb65a8 (`main` 4e40937d5 merged)

**What it changes:**
- **A new crate, `sunxi_display`,** in `02_build.sh`. It is a program on the disk with its `mind::about!` line, not a boot image. It drives:
  - the H616's DE33 mixer 0, with one UI plane;
  - TCON TOP and TCON TV0;
  - the DesignWare HDMI controller and the H616 PHY;
  - EDID over DDC, and the mode choice (1080p60 at 148.5 MHz first).
  - It is polled.
- **`tests/sunxi_display_host.rs`:** 14 cases against a model of the five blocks. They cover EDID and DDC faults, the mode choice for seven monitors and for none, every 1080p60 register value, the step order, the PHY's lock and its faults, unplug and relight, `init`'s CCU writes, and the Zero 3's tree. 52 of 53 single changes to the driver fail the test.
- **The issue** and its row: the register map with its sources, and the request to KRN.

**Why:** the maintainer wants a screen on both boards. The Zero 3 has no GOP, as mainline U-Boot does not drive the H618's display.

**It advances:** 100004-DRV-0122. Nothing runs on the board until KRN's part (`KRN/…-DRV-for-100004-drv-0122-…`): the nodes, the region, the CCU writes and the compositor's first screen.

**Tested on LEG9:**
- `./02_build.sh`;
- all of `scripts/host_tests.sh` with `MIND_SSHD`;
- `ci_local` at 74ea22608, all PASS:
  - `build (x86)`;
  - `x86: services, storage, audio` (1100 s);
  - `build (aarch64)`;
  - `aarch64: programs, shell and four CPUs` (808 s).
- After the clean merge of `main`: the driver's host test and both builds.

In `fast-test` (9eb773fff).
