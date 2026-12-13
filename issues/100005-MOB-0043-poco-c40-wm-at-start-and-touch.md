# 100005-MOB-0043 — The POCO C40 starts wm with the aquarium, and its touch panel is the pointer

**Type:** porting, tooling · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-13) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-5.1, MC-12.1, MC-12.3

## Problem

The maintainer's goal of 2026-12-13: when the POCO C40 (Xiaomi frost, JLQ JR510, 720 × 1650) boots MIND Core, `wm` comes up by itself with the aquarium behind it, and the touch panel works in it: a tap clicks, a drag drags.

- `wm` ran on the phone on 2026-12-13 (10:05 UTC, `main` 70ca60d0c) from a volume with `data/wm.conf` saying `desktop = on`, put there by hand.
- The touch panel's driver, `nvt_ts` (DRV's [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md)), was written and host-tested, but nothing started it: no node in U-Boot's tree, no grant in init, no boot image, and its firmware nowhere on the phone.

## Plan

1. **The desktop by default.** `ramvol.py` puts `data/wm.conf` (`desktop = on`, `background = aquarium`) into the phone's volume unless the source has its own or `--no-wm` is given. The shell starts `wm` once `autorun.msh` has ended (000-APP-0178), so a run with the test cycle's restart autorun never shows it: `--minutes 0` does.
2. **The touch panel's bus, set up by U-Boot** (`mind_touch.c`), as U-Boot sets up the microSD host for MIND (100005-KRN-0361 point 3): ssi1's clocks (top_crg +0x188; the CM4 sysctrl's pclk bit and Motorola-SPI bit), its five pins, each read back. Only after that held does `ft_board_setup` mark ssi1 and the GPIO block `okay` in the OS's tree, with ssi1's input clock as `clock-frequency`; the panel is ssi1's child (`novatek,NVT-ts-spi`). `mind_touch id` asks the chip for its trim ID over the bus.
3. **init starts `nvt_ts`** (100005-KRN-0361 point 6, made by MOB under KRN's delegation): ssi1's page and the GPIO block's page, each on its exact tuple and lent alone; a reader of `data/firmware/`; the input privilege. A new boot image after `pmic_keys`, handoff 49.
4. **The firmware.** `scripts/firmware/nt36525b.py` extracts it into the ignored `proprietary/` store from the stock `vendor_boot.img`. `ramvol.py --firmware` adds it to the volume of the maintainer's own phone, checked against its pins; such an image is never published. KRN's preferred path for the card (100005-DRV-0146) and a `/reserved-memory` range lent read-only stay open.
5. **wm takes the touches as a tablet's:** `nvt_ts` sends `pointer_absolute` with the left button held while a finger is down, as `virtio_input`'s and `usb_hid`'s tablets do, and `libmind`'s input already places the pointer by an absolute event (issue 161). No change of `wm` is needed for a tap and a drag.

## Acceptance criteria

- [ ] On the phone, `mind_touch` opens ssi1 and `mind_touch id` reads a Novatek trim ID (U-Boot's build ID, the session's console).
- [ ] On the phone, init starts `nvt_ts`: the chip identified, its firmware started, the first touch logged (MIND's build ID, the log or the screen).
- [ ] On the phone, `wm` comes up with the aquarium at start with no hands after the boot, and a tap opens its menu or clicks (camera shots).
- [ ] Host tests: the nodes' tuples and the panel's clock (`jr510_nodes_host`), the boot order (`boot_abi_host`, `services_host`).
- [ ] The QEMU suites unchanged on both architectures (no ssi1 there: `nvt_ts NOT STARTED: NO DEVICE`).

## Related

- [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md): the driver and its slot contract.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): the phone's devices in init.
- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md), [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md): the test cycle and the log over USB.
- 000-APP-0178: wm at each boot; [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
