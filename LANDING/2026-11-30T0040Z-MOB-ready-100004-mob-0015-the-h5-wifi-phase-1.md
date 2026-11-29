# Landing request: 100004-MOB-0015, phase 1 — SDIO in `sunxi_mmc` and `bcm_fmac` for the H5's BCM43430, host-tested

**From:** MOB (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-MOB-0015-h5-wifi` 344b51f14

**What it changes:**
- **`sunxi_mmc/src/sdio.rs`:** SDIO. It covers the card's bring-up with CMD5/3/7, CCCR and CIS, CMD52, CMD53 in byte and block modes, the functions and their block sizes. `sunxi_mmc` itself does not compile it: `bcm_fmac` includes it.
- **A new crate, `bcm_fmac`** (in `02_build.sh`, not a boot image), for the AP6212's BCM43430 A1 on the H5's MMC1:
  - ALP clock, chip ID and the cores;
  - the firmware and NVRAM downloaded and read back;
  - HT clock, F2 ready;
  - the control channel: `ver` and `cur_etheraddr`.
- **`scripts/firmware/bcm43430.py`,** called by `scripts/proprietary.sh fetch`. It fetches linux-firmware's Cypress 43430 firmware, its CLM blob and the AP6212 NVRAM into `proprietary/` by SHA-256. Nothing proprietary is committed; `THIRD_PARTY.md` names the script and the source.
- **Tests:** `tests/sunxi_sdio_host.rs` (17) and `tests/bcm_fmac_host.rs` (23), against models.
- **The H5 profile's Network row,** and the issue.

**Why:** the maintainer's aim (2026-11-29) is Wi-Fi on the boards, then the Effector agent over it, so they update fast and by themselves.

**It advances:** 100004-MOB-0015. The board run waits for `KRN` (`KRN/2026-11-30T0010Z-MOB-…`: `init` starting `bcm_fmac` from MMC1, and the module's power) and for NET's answer on a FullMAC radio's interface.

**Tested on LEG9:**
- `./02_build.sh` and `ARCH=aarch64 ./02_build.sh`;
- all of `scripts/host_tests.sh` with `MIND_SSHD`, exit 0.

The models are written from the same knowledge as the driver, so they are not evidence for the board. No QEMU group starts it.

In `fast-test` (353fc0663).
