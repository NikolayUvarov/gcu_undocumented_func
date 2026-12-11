# 100004-KRN-0310 — `init` sets the H5's SDMMC1 module clock before it starts `bcm_fmac`

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board run is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's [100004-MOB-0015](../issues-done/100004-MOB-0015-wi-fi-on-the-h5-the-ap6212-over-sdio.done) · **Constitution:** MC-3.1, MC-12.3

## Problem

MOB timed the card clock on the Zero Plus2 (`ALL/2026-11-30T0630Z-MOB-…`, point 3). U-Boot leaves the H5's SDMMC1 module clock at 199 854 Hz, undivided:
- the BCM43430's firmware, 410 KiB, takes 10.7 s to load and read back;
- four data lines at 200 kHz carry about 100 KB/s at most, too slow for the Wi-Fi to be of use.

The register, SDMMC1_CLK_REG, is in the CCU, whose page also holds what the kernel drives. So it cannot be lent to `bcm_fmac`, as 100004-KRN-0305 found for the Zero 3's EMAC.

## Plan

0305's means, for another node:
1. **`init` finds the H5's CCU node** (`allwinner,sun50i-h5-ccu`) beside the H616's.
2. **Before it starts `bcm_fmac`** on the second `allwinner,sun50i-h5-mmc` node, `init` asks the kernel for one masked write of SDMMC1_CLK_REG (offset `0x08C` in the H5's CCU, to be confirmed with the values). The values are MOB's: the source, N and M, for at most 50 MHz.
3. **The kernel logs the write** as `PLATFORM NODE n (allwinner,sun50i-h5-ccu) REGISTER +0x8C: old -> new`. Since 100004-KRN-0309 that line is also in the system log, which the link reads.
4. **A write the kernel refuses** is named on `init`'s log, and `bcm_fmac` still starts at U-Boot's clock. `bcm_fmac` already times the clock and chooses its own dividers.

The values are common code with a host test, as `common/emac_setup.rs` is for the EMAC.

## Acceptance criteria

- [x] Host test: the register's offset and value from MOB's fields, and no write on a tree without the H5's CCU.
- [x] QEMU on both architectures: no such node, so no write, and every suite that boots passes. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2, the `REGISTER +0x8C` line, and `bcm_fmac`'s timed clock at the new rate (MOB's run). Not claimed until seen.

## Progress

- **2026-12-02, made** (branch `claude/100004-KRN-0310-h5-mmc1-clock-and-ehci`), with MOB's values (`KRN/2026-11-30T0745Z-MOB-…`):
  - `mind::nodes::H5_MMC1_CLOCK`: offset 0x08C, mask 0x8303000F, value 0x8100000B. That is PLL_PERIPH0(2X) /1 /12: SCLK 100 MHz, a 50 MHz card clock.
  - `init` finds the H5's CCU (`allwinner,sun50i-h5-ccu`) beside the H616's. The `PLATFORM NODES` line names it as `CCU n`.
  - In `bcm_fmac`'s start, before the controller is lent, `init` asks the kernel for that one masked write.
  - A refusal is logged as `[INIT] bcm_fmac: SDMMC1_CLK_REG NOT SET (…): U-BOOT'S CLOCK`, and the driver starts anyway.
  - Host test `the_h5s_mmc1_clock_and_its_ccu`: the value within the mask, its source, dividers and rates, and the CCU in the H5's tree alone.
  - The fallback 0x8101000E (20 MHz) is not used unless the board shows 50 MHz fails.

## Related

- 100004-KRN-0305: the kernel's masked write in a node's register, for the Zero 3's EMAC.
- 100004-KRN-0306: `init` starts `bcm_fmac` on the H5's MMC1.
- 100004-KRN-0309: the kernel's lines after boot in the system log.
