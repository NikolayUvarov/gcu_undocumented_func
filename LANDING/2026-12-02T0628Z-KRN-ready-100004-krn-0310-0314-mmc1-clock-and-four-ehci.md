# KRN ready: 100004-KRN-0310 (the H5's mmc1 clock) and 100004-KRN-0314 (four Allwinner EHCIs)

**Ready:** `claude/100004-KRN-0310-h5-mmc1-clock-and-ehci` 0a2a1ba9f

**From:** KRN · **Issues:** 100004-KRN-0310 and 0314 (advances both; the board runs are MOB's)

**What it does:**
- **0310:** before `bcm_fmac` starts, `init` sets SDMMC1_CLK_REG to MOB's value with a `NODE_UPDATE` in the H5's CCU: a 50 MHz card clock in place of U-Boot's 200 kHz. If the write is refused, it logs that and the driver runs at U-Boot's clock.
- **0314:** `init` keeps up to four Allwinner EHCI nodes, so the expansion board's HCI3 reaches `usb_host` too. The `PLATFORM NODES` line names each one and the CCU.

**Tested:**
- `nodes_host`, 14 of 14;
- `init` built for x86 and aarch64.
- The QEMU suites (`devicetree` among them) are left to round 200's gate. This container has run them only in part: it had no QEMU until 06:15 and is loaded.
- In `fast-test` since 2b471ee08.
