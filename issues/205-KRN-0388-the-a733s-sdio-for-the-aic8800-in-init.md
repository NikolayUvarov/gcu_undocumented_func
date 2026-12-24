# 205-KRN-0388 — The A733's SDC1 in init for the AIC8800D80: its page, pins and WLAN_REG_ON, and a firmware scope

**Type:** init (aarch64), review · **Owner:** `KRN`; MOB makes it on its branch, KRN reviews and lands it · **Priority:** P2 · **Status:** in review (2026-12-23: made, on 205-KRN-0400's branch; its criteria met on the bench builds, KRN closes it) · **Blocked by:** — (the default start waits on [205-KRN-0389](205-KRN-0389-the-a733s-pmic-read-only-on-s-twi0.md), see the plan) · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-13 (`issues/requests-KRN.md`, "A733 SDIO in init for DRV-0141") and its candidate (`KRN/2026-12-16T0435Z-MOB-a733-sdio-init-candidate-for-drv-0141.md`, branch `claude/205-DRV-0141-a733-wifi` at 1c2014038).
- The Orange Pi 4 Pro's Wi-Fi and Bluetooth chip, the AIC8800D80, sits on SDC1 (0x04021000, SPI 162). [205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md)'s driver `aic8800` needs that page, the pins PG0..PG5 at `sdc1`, and WLAN_REG_ON (R_PIO PM1) driven.
- SDC0 (0x04020000) and SDC2 (0x04022000) stay as they are. init keeps power, pins and the CCU.
- The rails (the AXP8191's BLDO5 and CLDO1, 1.8 V) are left on by the previous Ubuntu boot. MIND does not read them yet.

## Plan

KRN's review of 1c2014038 (2026-12-16). MOB makes it under this number on its branch.

1. **The binding.** `common/a733_sdio.rs` binds the exact tuple of the candidate: SDC1 alone in its page, SPI 162, PG0..PG5 `sdc1`, R_PIO PM0..PM2, both rails named. Any other tuple is refused with a line.
2. **Setup by init.** Masked writes, each read back, in the candidate's order:
   - SMHC1's clock and its gate and reset;
   - PG0..PG5 function, pull and drive. PG6..PG9 (UART1, [205-KRN-0390](205-KRN-0390-the-a733s-uart1-a-second-console-channel.md)) are not touched;
   - PM1 low 20 ms, then high 100 ms before the driver's first command. PM0 and PM2 are kept.
3. **Grants to `aic8800`.**
   - SLOT_DEV0: SDC1's page alone.
   - No interrupt until the A733's wakeup path for SPI 162 is supported: the driver polls. (2026-12-19: both halves are in `main`. `common/fdt.rs` reads the `allwinner,sunxi-wakeupgen` bridge, and the kernel lends lines above SPI 15 since round 246, [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done). Init may lend SPI 162; it is not yet shown on the board.)
   - No block endpoint.
   - **Firmware:** a read-only scope of `data/firmware/aic8800d80/` made with init's `scope()` (750-KRN-0120) and adopted at the start (000-KRN-0287), not a whole-disk `BADGE_READER`.
4. **The rails.** Until 205-KRN-0389 lets the driver read BLDO5 and CLDO1, nothing on a board drives the pins into a chip whose supply MIND has not seen. So `aic8800` starts only with an opt-in word in `link.conf` (`aic8800`), which the bench sets after Ubuntu left the rails on. Its arguments say `rails=retained`, and its log and the profile say the rails are not read (MC-12.3). Once 0389 lands, the driver refuses before its first command unless both rails read enabled at 1.8 V, and the opt-in word goes.
5. **The image and handoff.** `aic8800` is a new boot image, after `pmic_keys`. It takes the handoff number next above `main`'s when it lands, under the 0830Z rule; `boot_abi_host` and `services_host` follow it.

## Acceptance criteria

- The tuple and its refusals, the write order and the opt-in in host tests (`tests/a733_mmc_host.rs` or a new one).
- On a board, with the word set: init's setup lines, the chip's CMD5 answer and the firmware read through the scope, recorded with the build. Without the word: no write to SDC1, PG0..PG5 or PM1.
- The A733 profile names the image, its grants and the rails' state.

## Progress

**2026-12-16, on MOB's bench branch** (`claude/205-MOB-0023-a733-bench-1216b`; `KRN/2026-12-16T1145Z-MOB-205-krn-0388-and-0389-made-on-the-bench-branch.md`):

- **Made** (9485239aa): the firmware comes from a read-only scope of `data/firmware/aic8800d80`, and the driver polls.
- **SDC1's revision register** reads 0x04050530 on this board, not the SD slot's 0x02050530 (read on Ubuntu, read-only). Both are taken (4535a6326).
- **MSI-lite1** (CCU +0x59C, the tree's `mmc_msi_lite`): init opens it as Linux has it. That is one masked write of its gate and two of its resets, each read back.
  - It stays under this task, KRN's answer: it is SDC1's own path.
- **Landing:** after the next board window shows the steps (MC-12.1), with the handoff and the instance renumbered above main's.

**2026-12-23, for 205-KRN-0400's landing request:**

- **Host tests:** `a733_mmc_host` has the tuple, its refusals and the write order. The opt-in word is gone, as the plan's
  step 4 says, since 205-KRN-0389 reads the rails.
- **On the board:** init's setup lines, the chip's answers and the firmware read through the scope are in 205-DRV-0141's
  records of 2026-12-16 and 2026-12-19, each for its own build (MC-12.1).
- **The profile** names the grants and the rails' state (`docs/profile/aarch64/README.md`, `docs/profile/bootstrap.md`).
- R_PIO's whole page stays with the driver, as KRN's review of 2026-12-20 allows with the TCB stated.

## Related

[205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-KRN-0389](205-KRN-0389-the-a733s-pmic-read-only-on-s-twi0.md), [205-KRN-0390](205-KRN-0390-the-a733s-uart1-a-second-console-channel.md), 205-KRN-0352 (the GMAC's delegation, the same shape).
