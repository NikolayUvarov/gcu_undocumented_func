# 100004-KRN-0310 — `init` sets the H5's SDMMC1 module clock before it starts `bcm_fmac`

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-11-30: numbered; MOB's field values wait) · **Blocked by:** MOB's values for SDMMC1_CLK_REG, checked against the H5 manual · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's [100004-MOB-0015](100004-MOB-0015-wi-fi-on-the-h5-the-ap6212-over-sdio.md) · **Constitution:** MC-3.1, MC-12.3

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

- [ ] Host test: the register's offset and value from MOB's fields, and no write on a tree without the H5's CCU.
- [ ] QEMU on both architectures: no such node, so no write, and every suite that boots passes.
- [ ] On the Zero Plus2, the `REGISTER +0x8C` line, and `bcm_fmac`'s timed clock at the new rate (MOB's run). Not claimed until seen.

## Related

- 100004-KRN-0305: the kernel's masked write in a node's register, for the Zero 3's EMAC.
- 100004-KRN-0306: `init` starts `bcm_fmac` on the H5's MMC1.
- 100004-KRN-0309: the kernel's lines after boot in the system log.
