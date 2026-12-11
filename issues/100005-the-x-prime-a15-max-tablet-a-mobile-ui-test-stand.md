# 100005 — The X-Prime A15 Max tablet (MT6737M): a mobile-UI test stand

**Type:** porting (main task) · **Owner:** `MOB` (Claude session) · **Priority:** P2 · **Status:** in progress (2026-12-12: our first code runs on the tablet and draws on its screen, [100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md)) · **Blocked by:** — · **Roadmap:** track H (phones and other mobile devices) · **Constitution:** MC-7.1, MC-12.1, MC-12.2, MC-12.3

**Recorded by:** the MOB session, 2026-12-12, at the maintainer's word about this tablet: «На нем я могу проводить любые эксперименты». The scope was agreed with him the same day.

## Problem

MOB needs a device with a touchscreen and a battery to test the phone's UI on. The PinePhone is not on the bench ([100000](100000-a-phone-the-pinephone-first.md)). The maintainer's X-Prime A15 Max tablet is free for any experiment.

What it is, read over adb and fastboot on 2026-12-12 (the seller's listing is not accurate):

| | |
|---|---|
| SoC | MediaTek MT6737M (the mt6735 family), 4× Cortex-A53 (MIDR part 0xD03) at 1.25 GHz |
| Memory | 2 GiB from 0x40000000 |
| Storage | eMMC on MSDC0 (0x11230000), a microSD slot (MSDC1, 0x11240000) |
| Screen | 800×1280 |
| Software | Android 8.1 with a 32-bit kernel 3.18 |
| Bootloader | MediaTek LK, product `K37MV1_BSP`, version 0.5; **unlocked** on 2026-12-12 |
| Devices seen in Android | I2C 1-005d (likely a Goodix GT9xx touchscreen), 3-006b (likely the charger), the keypad `mtk-kpd` at 0x10003000, the PMIC MT6328 (the mt6735 reference design's) |

## Scope

- **In:** MIND Core booted from the microSD card; the screen, first through the framebuffer the bootloader leaves on; touch; the battery and the charger; the keys.
- **Out:** Wi-Fi and Bluetooth (CONSYS), the modem, the cameras, and full SoC support.
- **Safety:** until a full BROM backup exists and the maintainer has said yes, nothing is written to the tablet: `fastboot boot` runs images from RAM only. The preloader, lk, tee*, seccfg, nvram, nvdata, proinfo and protect* partitions are never written.

## Plan

1. **First light** ([100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md)):
   - how LK boots an image;
   - our code on the screen in AArch32 and AArch64;
   - the framebuffer's facts;
   - the BROM backup prepared.
2. **A UEFI for MIND's loader.** MIND's `BOOTAA64.EFI` needs UEFI with a GOP. The recommendation in 100005-MOB-0026 is U-Boot's mt6735 port with `EFI_LOADER`, entered from LK in AArch64, with the LK framebuffer as a `simple-framebuffer` and so a GOP. MIND then starts from the microSD card.
3. **The kernel's part for this board,** through `PRT` and `KRN`: the device tree LK passes (or U-Boot's), the UART, the timer, the GIC and PSCI, through the stock ATF.
4. **Drivers, in MOB's directories:**
   - the display, at first the framebuffer left on;
   - the touchscreen over I2C;
   - the keypad;
   - the PMIC through the PMIC wrapper, then the battery and the charger;
   - the MSDC controller, for the microSD card and later the eMMC.

## Acceptance criteria

- [ ] MIND Core boots from the microSD card with the stock eMMC unchanged except for the boot path agreed with the maintainer after the backup.
- [ ] The shell or `wm` is shown on the tablet's screen.
- [ ] Touch, the keys, and the battery's state and charging work under MIND Core, each recorded on this tablet with the build named (MC-12.1).
- [ ] The tablet's platform profile lists what was tested on it, and what was not.

## Related

- [100005-MOB-0026](100005-MOB-0026-xprime-a15max-first-light.md): the first task.
- [100000](100000-a-phone-the-pinephone-first.md): the phone this stand prepares for.
- [100004](100004-two-allwinner-boards-before-the-phone.md): the boards with U-Boot's UEFI. MIND's aarch64 path on them is the model for this tablet.
