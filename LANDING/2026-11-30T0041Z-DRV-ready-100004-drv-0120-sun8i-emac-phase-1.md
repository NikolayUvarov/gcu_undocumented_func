# Landing request: 100004-DRV-0120, phase 1 — `sun8i_emac`, the Orange Pi Zero 3's Gigabit Ethernet, host-tested

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-DRV-0120-zero3-emac` 1eed6f97d

**What it changes:**
- **A new crate, `sun8i_emac`** (in USER_CRATES, built for both architectures, not a boot image). It serves `net.wit` 1.3 as `rtl8168` does, polled. It has:
  - the EMAC's reset, station address, filter and DMA;
  - MDIO, and a clause-22 PHY up to 1000BASE-T;
  - closed descriptor rings, 32-bit;
  - the link read once a second;
  - a stalled transmitter stopped.
- **`tests/sun8i_emac_host.rs`** (22): a model of the EMAC, its DMA and a PHY with a link partner, with the model's own constants. It also derives `init`'s arguments from the Zero 3's tree.
- **The issue,** and its row.

**Why:** the boards' network, for the Effector agent and automatic updates (the maintainer, 2026-11-29). The Zero 3's Wi-Fi chip has no public driver, so its Ethernet comes first.

**It advances:** 100004-DRV-0120. The board run waits for `KRN`'s part (`KRN/2026-11-30T0030Z-DRV-…`) and for 100004-KRN-0304.

**Tested on LEG9:**
- `./02_build.sh` and `ARCH=aarch64 ./02_build.sh`;
- all of `scripts/host_tests.sh` with `MIND_SSHD`, exit 0;
- the mutation check: 19 of 20 faults caught. The one missed is the order of two memory writes, which a sequential model cannot see.

There is no QEMU path: QEMU's sun8i EMAC is only in the 32-bit `orangepi-pc`.

In `fast-test` (3aebcd2de).
