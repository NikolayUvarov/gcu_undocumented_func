# 100005-MOB-0043 — The POCO C40 starts wm with the aquarium, and its touch panel is the pointer

**Type:** porting, tooling · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-15: manual launch, touch and drag confirmed on slot B, automatic aquarium start pending) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-5.1, MC-12.1, MC-12.3

## Problem

The maintainer's goal of 2026-12-13: when the POCO C40 (Xiaomi frost, JLQ JR510, 720 × 1650) boots MIND Core, `wm` comes up by itself with the aquarium behind it, and the touch panel works in it: a tap clicks, a drag drags.

- `wm` ran on the phone on 2026-12-13 (10:05 UTC, `main` 70ca60d0c) from a volume with `data/wm.conf` saying `desktop = on`, put there by hand.
- The touch panel's driver, `nvt_ts` (DRV's [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md)), was written and host-tested, but nothing started it: no node in U-Boot's tree, no grant in init, no boot image, and its firmware nowhere on the phone.

## Plan

1. **The desktop by default.** `ramvol.py` puts `data/wm.conf` (`desktop = on`, `background = aquarium`) into the phone's volume unless the source has its own or `--no-wm` is given. The shell starts `wm` once `autorun.msh` has ended (000-APP-0178), so a run with the test cycle's restart autorun never shows it: `--minutes 0` does.
2. **The touch panel's bus, set up by U-Boot** (`mind_touch.c`), as U-Boot sets up the microSD host for MIND (100005-KRN-0361 point 3): ssi1's clocks (top_crg +0x188; the CM4 sysctrl's pclk bit and Motorola-SPI bit), its five pins, each read back. Only after that held does `ft_board_setup` mark ssi1 and the GPIO block `okay` in the OS's tree, with ssi1's input clock as `clock-frequency`; the panel is ssi1's child (`novatek,NVT-ts-spi`). `mind_touch id` asks the chip for its trim ID over the bus.
3. **init starts `nvt_ts`** (100005-KRN-0361 point 6, made by MOB under KRN's delegation): ssi1's page and the GPIO block's page, each on its exact tuple and lent alone; a reader of `data/firmware/`; the input privilege. A new boot image after `pmic_keys`, handoff 51 above 49 (I²C) and 50 (SPI).
4. **The firmware.** Read through a scope of `data/firmware/novatek/` in `SLOT_FILE`. `scripts/firmware/nt36525b.py` extracts it into the ignored `proprietary/` store from the stock `vendor_boot.img`. `ramvol.py --firmware` adds it to the volume of the maintainer's own phone, checked against its pins; such an image is never published. KRN's preferred path for the card (100005-DRV-0146) and a `/reserved-memory` range lent read-only stay open.
5. **wm takes the touches as a tablet's:** `nvt_ts` sends `pointer_absolute` with the left button held while a finger is down, as `virtio_input`'s and `usb_hid`'s tablets do, and `libmind`'s input already places the pointer by an absolute event (issue 161). No change of `wm` is needed for a tap and a drag.

## Acceptance criteria

- [x] On the phone, `mind_touch` opens ssi1 and `mind_touch id` reads a Novatek trim ID (U-Boot's build ID, the session's console).
- [x] On the phone, init starts `nvt_ts`, identifies the chip and starts the firmware. Release 10 B logged the first contact (see below).
- [ ] On the phone, `wm` comes up with the aquarium at start with no hands after the boot, and a tap opens its menu or clicks (camera shots).
- [x] Host tests: the nodes' tuples and the panel's clock (`jr510_nodes_host`), the boot order (`boot_abi_host`, `services_host`).
- [x] The QEMU suites unchanged on both architectures (no ssi1 there: `nvt_ts NOT STARTED: NO DEVICE`).

## Related

- [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md): the driver and its slot contract.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): the phone's devices in init.
- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md), [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md): the test cycle and the log over USB.
- 000-APP-0178: wm at each boot; [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).

## Progress (2026-12-13)

**On the phone** (each a bench build: this branch with, where named, KRN's lasting log proposal `dcc23d7f1` for the log over USB; evidence for these builds on this phone only, MC-12.1):
- **U-Boot alone** (session mob43-touch1, 13:47 UTC, U-Boot boot image `13cfa068…`): `mind_touch` opened ssi1 (its BAUD register keeps what is written; top_crg +0x188 already read 0x273, divider 9, gate on; CM4 sysctrl +0xC bit 3 on; +0x10 set to 1); `mind_touch id` read trim ID `0b 00 00 25 65 03`. Session mob43-dsi1 (14:44): 100 reads of 14 bytes in 3.5 ms, so the bus runs at its 10 MHz from 80 MHz.
- **The first MIND run** (mob43-touch2, 14:05): init said `nvt_ts NOT STARTED: NO DEVICE`. The autorun then hung after starting `dmesg -s nvt_ts` (a source with no record, then `dmesg | grep` lines whose no-match fails an msh script); the maintainer restarted the phone. Cause of NO DEVICE, found offline by replaying the board's fixups with U-Boot's libfdt on the built tree and init's `jr510_nodes`: `mind_touch_fixup` used the GPIO block's offset after ssi1's properties had grown the tree, so its status stayed `disabled`. Fixed (each node looked up after the write before it).
- **mob43-touch3** (14:52): the TEE session's U-Boot was in `boot_a` (no `mind_touch`), so nothing new; runs now always pass `--uboot`.
- **mob43-touch4** (14:55, U-Boot `71046e66…`): `JR510 NODES: … SSI1 3, GPIO 4`, init started `nvt_ts`, which found no GPIO page: `SLOT_VFS` and `SLOT_DEV1` are both 3. Fixed: the firmware now comes through a read-only scope of `data/firmware/novatek/` in `SLOT_FILE`.
- **mob43-touch5** (15:18, U-Boot `b8af95c6…` boot image `uboot-touch5.img`, MIND `e529e9987+CHANGES`: this branch, `claude/100005-DRV-0144-power-held-menu` and the log proposal, `--firmware`, the log over USB):
  ```
  [INIT] JR510 NODES: SD HOST 6, DWC2 2, SPMI 1, SSI1 3, GPIO 5, DSI 4; 0 REFUSED (-1: NONE)
  [PMIC_KEYS] A SHORT POWER PRESS TURNS THE SCREEN OFF AND ON (DSI DCS 0x51, LEVEL 1024 OF 2047); THE DSI HOST'S COMMAND CONFIG 0x010f7f00, STATUS 0x00050015
  [NVT_TS] SPI AT 10000000 HZ (80000000 HZ IN, FROM ITS ARGUMENT; DIVIDER 8), SELECT GPIO 65; THE PANEL'S INTERRUPT LINE (GPIO 9) READS 0
  [NVT_TS] NOVATEK NT36672A (TRIM ID [0b, 00, 00, 25, 65, 03]; HARDWARE CRC 1), ITS EVENT BUFFER AT 0x21c00
  [NVT_TS] novatek_ts_fw_lv.bin FROM data/firmware/novatek/: VERSION 0x16, 19 PARTITIONS, 110592 BYTES TO WRITE
  [NVT_TS] FIRMWARE 0x16 RUNNING AFTER 149 MS: 18x32 CHANNELS, 720x1650 POINTS, PID 0x5968
  [NVT_TS] POLLED EVERY 10 MS, 720x1650 POINTS ON THE SCREEN
  [NVT_TS] THE FIRMWARE REPORTS AN ESD EVENT (0x77)
  ```
- **The backlight** (sessions mob43-dsi1, dsi2, 14:44-14:47): DCS 0x51 through the DSI host's generic FIFO turned the screen dark and lit it again, by the camera (mean 83 → 13.6 → 112). `pmic_keys` does it on a short Power press (DRV's branch); init lends it the DSI page (this branch).

**Not yet seen on December 13:** a finger on the panel, wm taking it, wm with the aquarium coming up at start on this build, the short Power press in MIND. These need the maintainer's hands: `~/.local/share/mind-bench/asks/poco-touch-2026-12-13T1525Z.md`.

**Tests of this branch** (LEG9, `scripts/ci_local.sh` by group at `061946d11`, 2026-12-13): `build (x86)`, `build (x86 test programs)`, `x86: boot, display, shell, memory, clock`, `x86: services, storage, audio`, `x86: the window manager`, `build (aarch64)`, `aarch64: boot and fault containment`, `aarch64: programs, shell and four CPUs`, `aarch64: the board from a device tree, under U-Boot`: all PASS. Every `tests/*_host.rs` file passes (`jr510_nodes_host` 11, `boot_abi_host`, `services_host`, `nvt_ts_host`); `tests/runtime.rs` needs an x86 `usb_root/` and was run by the x86 groups' build. QEMU results say nothing of the phone (MC-12.1).

- **Stacked merge & handoff-51 phone check** (2026-12-13 18:36 UTC, commit `ca78c05dd` stacking I2C `d29de7f80`, SPI `a5359bd66`, DRV-0151 `a20b802cc`, MOB-0040/0044 `e16dbd93f`, and `main` `884e28bb6`; `nvt_ts` handoff 51, 66 images, `BootInfo` 1608 bytes; merged U-Boot `u-boot.bin` 600,264 B, SHA-256 `2b038fa3…ede8fb3`, verified twice):
  - **Phone run `mob43-h51-check`** (`20261213T183629Z-mob43-h51-check`, `autorun-touch5.msh`, `--firmware`, `--log`, no hands): U-Boot `mind_touch` opened ssi1 (`80000000 Hz in; nvt_ts may start`), volume SHA-256 `812b95c0…` verified, MIND booted to `[INIT] READY`, camera shots confirmed `spmi_pmic` (`pmic.wit 1.1`), `pmic_keys`, and `nvt_ts` (`10000000 Hz`, select GPIO 65, IRQ GPIO 9, Novatek NT36672A trim ID `[0b, 00, 00, 25, 65, 03]`, hardware CRC 1), and the phone returned cleanly to stock fastboot after 121 s. Evidence for this phone and build only (MC-12.1).
  - **Tests on `ca78c05dd` (LEG9):** 11 targeted host suites (`jr510_nodes_host` 13, `boot_abi_host` 9, `services_host` 24, `usb_dwc2_host` 13, `nvt_ts_host` 19, `sunxi_spi_host` 6, `sunxi_spi_nodes_host` 3, `sunxi_twi_nodes_host` 6, `sunxi_i2c_host` 13, `axp_pmic_host` 4, `idl_fuzz_host` 3), `mind_idl.py --check`, `idl_test.py` (13), `board_image_test.py` (9), `build (aarch64)`, `aarch64: boot and fault containment`, `aarch64: programs, shell and four CPUs`, `aarch64: the board from a device tree, under U-Boot`: all PASS.

**The key menu and the screen's Power key** (the maintainer's additions, 2026-12-13): KRN made `KEY_MENU` (100005-KRN-0382, ABI 47); `pmic_keys` sends it at 2 s of Power held and toggles the backlight on a short press (`claude/100005-DRV-0144-power-held-menu`, 100005-DRV-0144); the menu itself is asked of APP (`APP/2026-12-13T1425Z-…` and `…T1455Z-…` on `internal-dev-messages`).

## SD slot bench (2026-12-15)

The maintainer delegated this blocker to MOB for the POCO trial. The SD bench
combines the existing 100005-KRN-0361 touch binding and 100005-DRV-0145
driver with the microSD boot marker, PMIC time and the Power menu of
100005-MOB-0062. Its signed slot must include its own BOOTAA64.EFI, kernel
and services together (handoff 51, 66 images, BootInfo 1608 bytes, syscall
ABI 47 unchanged from this bench). The pinned root loader and the previous
slot stay intact. The root verifies the selected slot and chains to its
loader. Restoring the previous slot also selects that slot's loader.

The opt-in U-Boot profile of 100005-MOB-0066 supplies SSI1 and GPIO. No DSI
node is required. The driver needs its matching, locally provisioned file
under `data/firmware/novatek/` outside the release. Verify PMIC time, the
Power menu, a tap and a drag in wm, as well as fallback with this exact
pair of boot loaders. The December 13 runs above used different images.

Before staging the SD touch trial, run
`python3 tools/jr510_uboot/verify_touch_slot.py VOLUME FULL_COMMIT`
on its clean aarch64 release tree. Add `--require-usb` for the USB network
build. It checks the signed source revision, KEYS directly against the
configured roots, the signed file list and digests, the 60 required arm64
services, the ordered image table in the EFI built by this toolchain and
the init build marker. This is a local check for this particular trial.
A thermal trial also used 51 and 66 with a different image order. The
kernel checks the handoff number alone at entry. The check refuses that
other layout, a missing slot loader, and any build for the combined
fast-test profile. It reads no card and makes no change to runtime policy.

## Touch bench evidence (2026-12-15)

- User observation on the handset, release 9, handoff 48: a 2 s Power
  hold opens the menu and a short press starts wm (100005-MOB-0062).
  Touch on the SD trial still needs a finger on the phone.
- Native builds and four-CPU `qemu_smoke.py --suites normal` on the local
  host passed on aarch64 (58eded294) and x86_64 (a5f5b2ace). Neither
  emulator supplies a phone panel. Both reported no device for `nvt_ts`.
  146 focused Rust host checks, the boot slot size checks, eight manifest
  tests and four offline profile checks passed.
- Local AAVMF trial, one CPU, 512 MiB, signed test images. Keep the
  enrolled root EFI (`1b6b801ad3287f7e…`), put a minimal signed handoff
  48 loader (`fd9dd5eea37e0e96…`), kernel and init from 6e5d7d2b6 in A,
  and a full handoff 51 build from 58eded294 with its loader
  (`d4b81f06f29555bd…`) in B. Using `scripts/boot_slots.py`, write a B
  trial with A as fallback and one try. Stop at `INIT STARTED` before
  confirmation. The next boot chose A and reached init. Change the last
  byte of B's `nvt_ts.elf` in that test copy and give B three tries.
  B's loader refused the file, returned to the root, and A reached init
  with zero B tries left. FAT passed fsck. A fresh intact B trial reached
  the shell prompt and confirmed. This exercised the loader transition
  only. No physical SD update, USB network or touch input was tested there.
- `tests/poco_touch_wm_host.rs` feeds synthetic 65-byte reports to the
  driver parser and tracker, packs the tablet ABI and models the syscall
  as one word. It uses libmind's input decoder and wm's own scaling and
  pointer handling to check a tap on the top row and a title drag.

### Handset, 2026-12-15 UTC

The MOB-0066 loader was installed on boot_a after checking the stock handset and the existing root EFI pin. The matching Novatek files were provisioned separately. The second attempt to stage the identical development bundle from release 9 A succeeded. The handset restarted without an EFI handoff. Effector received the result for 10 B at 19:23:10. The ring from `58eded294` records BOOT1 sequence 26 confirmed on disk with A as fallback. USB provides the network.

The panel run shows SSI1 and GPIO present, no DSI grant, no refused nodes, PMIC clock imported, the Novatek trim ID read over 10 MHz SPI and the BOE LV image 0x16 running after 280 ms. The input service polls 720 by 1650 points every 10 ms. A single 0x77 handshake was logged at 3.226 s. That message alone cannot establish a fault or a successful tap. At 455.188 s PMIC_KEYS logged a two-second hold, the shell opened the menu and at 456.578 s selected wm on a short press. The manager attached at 457.001 s. The 36,344-byte ring retrieved through Effector recorded the first touch at 458.175 s at (166, 19) of 720 by 1650, mapped to (945, 47) on the 4096-point scale. The maintainer confirmed that the top menu opened and that dragging a window worked. These are distinct observations. The driver intentionally logs only the first coordinate. No hands-free aquarium startup was tested on this slot.
