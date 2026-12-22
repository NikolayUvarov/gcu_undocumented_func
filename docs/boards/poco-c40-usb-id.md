# POCO C40 USB adapter detection

2026-12-20 · frost, JR510, BOE bench · [100005-MOB-0074](../../issues/100005-MOB-0074-poco-otg.md) · MC-3.1, MC-12.1, MC-12.3

**GPIO61 has yet to distinguish a passive adapter from an empty port on this handset.** On 17 December, loader `28484865a` selected the PC role with a mouse attached before power-up in either USB-C orientation. The operator saw no mouse light or input. The same adapter and mouse worked both ways on another Android handset. [MOB-0074](../../issues/100005-MOB-0074-poco-otg.md) also records a zero *before configuring the pad* in both PC and OTG runs. Neither observation identifies a reliable host signal. Keep source power off on ambiguous input.

The A100 PC-cable control log (SHA-256 `dae421d33e7efc4022428729cf55db0478f98c6ddb1c1aeeedaee0bc14d748d2`) records U-Boot handing off DWC2 in device mode at 0.037 s. `usb_host` and `usb_hid` reported no device at 0.073 and 0.198 s. USB networking reported link up at 32.598 s. This checks cable recovery on that boot. It contains no adapter measurement.

## Why the GPIO declaration is insufficient

In the owner's local Xiaomi MIUI V13.0.17.0.RGFRUXM fastboot images, six board overlays declare a default GPIO61 input for USB ID. All six select GPIO function, pull-up and GPIO flags zero. Only two reference that provider from the USB PHY and charger manager.

| First cell of `jlq,board-id` | Zero-based DTBO entry | PHY and charger manager in that entry |
|---|---|---|
| 0x0a, 0x0b | 16, 5 | Both have `extcon` with the charger first and `usb_id` second. |
| 0x0c, 0x0d, 0x0e, 0x0f | 4, 6, 8, 7 | Each has `usb-dev-extcons` naming I²C4 0x6b and 0x3b. No local phandle references to `usb_id`. |

The base PHY has none of `extcon`, `usb-id-extcons` or `usb-dev-extcons`. None of the 19 overlays sets `usb-id-extcons`. Entry 14 for the [BOE touch panel](../../issues/100005-DRV-0145-poco-c40-touch-panel.md) has `jlq,panel-id` 2,0 and no board ID. Its charger list belongs to the touch controller. The panel name cannot select a row of the table.

Xiaomi's [frost-r-oss kernel](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/tree/47cd8bd80c2c910ed35feadf16e41785fd114603) (GPL v2) gives the following independent checks.

- [C3QP common tree](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/arch/arm64/boot/dts/jlq/jr510_c3qp_common.dtsi#L179-L242) declares the GPIO provider and uses the second arrangement. [JLQ extcon](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/usb/misc/extcon-jlq-gpio.c#L42-L58) interprets a low input as host. In `phy-jlq-dwc2.c` lines 983–1040, when the providers have not already been assigned, device notification uses the device list and host notification uses the ID list. The local GPL source has SHA-256 `b27a891e07af5bf1665f01197c2711a050f3564d64b634d2735f18b874633921`.
- In `drivers/soc/jlq/gpio/`, `pinctrl-data-jr510.c` lines 318–322 and 554 map GPIO61 to pad 53 with mux 0. `pinctrl-jlq.h` lines 86–91 and `jlq-ap-gpio.c` lines 426–449 use 16 GPIOs per direction word and 32 per input word. The base tree's ranges give pad `0x345010d4`, direction `0x3450d04c` bit 13 (clear for input), external input `0x3450d084` bit 29. These agree with `sd_otg.h` in loader source `7906796e8`.

This accounts for a declared GPIO without a corresponding stock host consumer in some configurations. **It does not explain the electrical high level.** MIND samples the pad directly. A floating input with pull-up and an externally held high can produce the same result. The wiring and presence of a connector detector remain unverified.

## Reproduce the table offline

Use the owner's local ROM for inspection only. Keep images, device trees and extracted data outside the repository. Verify with `sha256sum vendor_boot.img dtbo.img`.

| Image | SHA-256 |
|---|---|
| `vendor_boot.img` | `4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8` |
| `dtbo.img` | `4619816f1e6a0d73ffa6c2f596aa7adc9314700bb3b77cf9c0f98cc9c912ba15` |

1. Read the base FDT at byte 42844160, length 255480. Resolve `gpio` and `usb_phy` through `/__symbols__`. Check the GPIO ranges and the three PHY properties above.
2. Read all 19 big-endian table entries, 32 bytes each from offset 32. The first two words are length and byte offset. Parse each FDT relative to its own start, including unaligned offsets. Use the root board ID, independently of the panel ID.
3. Resolve `usb_id` and `jcm` via overlay symbols and the PHY target via `/__fixups__/usb_phy`. Check that `gpio` fixes the first cell of `id-gpio` and the next cells are 61,0. Follow `pinctrl-0` to the ID pad. For each local fixup, compare the cell at the given byte offset to the ID phandle. Expect two references at byte offset 4 for each of entries 16 and 5, zero for entries 4, 6, 8 and 7. This excludes numeric coincidences and commented-out links.

## Next physical checks

1. Identify the active board using the stock bootloader's DTBO selection or an existing merged Android tree from **this** handset. Keep the panel index separate. Record the loader revision. The signed application slot alone cannot attest to which monitor the loader contains.
2. After the Wi-Fi run, start on battery with the port empty. Attach nothing until a reviewed monitor that inhibits source power is positively identified. The diagnostic design in `7906796e8`, `tools/jr510_uboot/files/board/jlq/jr510/sd_otg.h`, temporarily changes input bias. Its presence on the phone has not been verified. Do not substitute the earlier Volume Up host request. Abort on a missing monitor banner, invalid sample, external power or boost indication. Remove the adapter before the countdown ends.
3. Film one continuous 60-s countdown. Record an empty port, the passive adapter alone in each orientation, then adapter with mouse in each orientation. Return to empty between attachments. Keep each settled condition for at least five complete samples. Retain the timestamps, ID with pull-up, bias removed and pull-up restored, PON and charger registers 08 and 0A. No charger, powered hub or PC cable during this comparison.
4. Flag a candidate signal only if both biased readings stay high when empty, both stay low with the adapter in either orientation, and removal restores high. A change confined to the unbiased sample, a constant high, or a transient is inconclusive. Repeat a positive result in an independent run. If no stable transition exists, verify the board's CC-to-ID circuit or another hardware role indication before considering host power.
5. Physical host validation remains separate. Check direct keyboard and mouse, both through a hub, detach and recovery to USB networking. [MOB-0044](../../issues/100005-MOB-0044-poco-c40-usb-host-variants.md) recorded a high-speed hub with failed child transfers. [KRN-0406](../../issues/100005-KRN-0406-init-changes-the-pocos-usb-role-live.md) covers controller ownership and live role changes. No host or hot-plug test was performed in this review.
