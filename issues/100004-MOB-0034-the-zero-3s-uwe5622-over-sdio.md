# 100004-MOB-0034 — The Orange Pi Zero 3's UWE5622 Wi-Fi and Bluetooth over SDIO: the card identified, and the plan

**Type:** porting (a board), plan · **Owner:** `MOB` · **Priority:** P3 · **Status:** open (2026-12-13: the plan written; nothing made) · **Blocked by:** KRN's mmc1 grants (to be asked with the exact pins once the board's wiring is checked); the firmware's fetch script (proprietary, AGENTS.md section 3) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H, D · **Constitution:** MC-1.5, MC-3.1, MC-11.4, MC-12.1, MC-12.3

## What the board has

- **The module** is Unisoc's UWE5622 (Wi-Fi 802.11 b/g/n 2.4 GHz and Bluetooth 5 in one chip) on the H618's SMHC1 (`mmc@4021000`, 4-bit SDIO, pins PG0–PG5), with its Bluetooth on a UART.
- **Mainline Linux's tree** for the board (v6.12) leaves `mmc1` disabled and has no node for the module: no `mmc-pwrseq`, no reset GPIO. The vendor's and Armbian's trees give a power sequence: the reset/enable line on **PG18** (active low as a reset), the module's 32.768 kHz LPO from the RTC's **X32KFOUT on PG10**, and the IO rail at 1.8 V or 3.3 V from the AXP313a. These must be checked against the board's schematic before any write (MC-12.3): they are not in the tree MIND Core reads.
- **No driver in mainline Linux** for the chip: Unisoc's out-of-tree `sprdwl_ng`/`uwe5622` drivers, under GPL, with a firmware blob loaded over SDIO (`wcnmodem.bin` and calibration files). The firmware's terms do not allow it in the repository or an image: it goes through `proprietary/` and a fetch script on the maintainer's machine, checked by SHA-256 (AGENTS.md section 3), and is read from `data/firmware/` on the boot volume.
- **The 32 kHz** that X32KFOUT puts out comes from the RTC's selected source; `rtc` (100004-MOB-0021) selects the RC calibrated against the crystal, and the LPO's accuracy then is that RC's (about 2 ppm measured, 100004-MOB-0021). The RTC's page is `rtc`'s: its fanout gate (LOSC_OUT_GATING) is a change to agree with whoever holds the RTC.

## Plan

1. **Identify the card** (the first step, small): `sunxi_mmc` (100004-MOB-0005) on SMHC1 at 400 kHz with CMD5 (IO_SEND_OP_COND) instead of the memory card's CMD8/ACMD41, then CMD3, CMD7 and CMD52 reads of the CCCR (its revision, the functions present) and of the CIS (CISTPL_MANFID: the vendor and device IDs, CISTPL_FUNCE). This needs init (KRN) to open SMHC1's clock and reset (CCU SMHC_BGR_REG and SMHC1_CLK_REG), mux PG0–PG5 to function 2, take PG18 out of reset, and start the X32KFOUT on PG10; the request goes to KRN with the registers once the schematic confirms the pins.
2. **Then the driver's own task** (DRV): the SDIO function's block transfers (CMD53), the firmware download, and the Unisoc host interface; a FullMAC radio as `wlan` drives (100004-NET-0103's interface, as `bcm_fmac` on the H5). Its size is that of 100004-MOB-0015's AP6212 work or more: a long task of its own.
3. **Bluetooth** after Wi-Fi, through `bt_hci` on the module's UART.

## Acceptance criteria

- [x] The plan, with what is known and what is to be checked (this issue, 2026-12-13).
- [ ] The pins and rails checked against the board's schematic, and KRN's request for the identification sent.
- [ ] On the Zero 3: CMD5's OCR, the CCCR's revision and functions, and the CIS's manufacturer and device IDs in the log, with the build (MC-12.1). Not claimed until seen.
- [ ] The driver's task opened with its firmware fetch script named in THIRD_PARTY.md.

## Related

- [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md), [100004-MOB-0021](../issues-done/100004-MOB-0021-the-boards-rtc-keeps-time.done), [100004-NET-0103](../issues-done/100004-NET-0103-a-fullmac-radio-that-wlan-drives.done).
