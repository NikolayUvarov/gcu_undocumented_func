# 100004-MOB-0019 — The Zero Plus 2's expansion board: its two USB ports, HCI2 and HCI3

**Type:** firmware build (`scripts/board_uboot.sh`, `scripts/boards.toml`), driver (`usb_host`, `libmind/src/usb.rs`, for DRV's 100004-DRV-0067) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-29, both expansion sockets occupied on a branch) · **Blocked by:** receiver criterion and complete CI group · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

This change landed in `687b5a0a1`; KRN-0314 is also in main, as
recorded in the December 7 handoff. MOB-0015's December 2 board run
records EHCI nodes 12/14/16, all three controllers driven, and Logitech
046d:c534 on OHCI1. That is more than host-only evidence, but it does
not complete every requested U-Boot/halt/physical-port observation.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

The Orange Pi Zero Plus 2's only USB socket is the micro-USB that powers it: HCI0 on PHY 0, shared with the MUSB, which
the tree sets to `dr_mode = "peripheral"`. The maintainer plugged the usual Orange Pi Zero expansion board into the
13-pin header: two USB-A ports, audio out, a microphone and IR. A Logitech keyboard and mouse dongle (046D:C534, full
speed) is in one of its USB ports, and nothing sees it (2026-11-30):

- **U-Boot** (`~/.local/share/mind-bench/logs-2026-11-30/m18-uboot-reads-0915-console.txt` on LEG9): `usb start` finds
  `Bus usb@1c1a000` and `Bus usb@1c1a400` only, and `dm tree` has no other USB controller. The CCU's bus clock gates
  (`0x01C20060`) and resets (`0x01C202C0`) both read `11004740`: EHCI0 and OHCI0 (bits 24, 28) on, EHCI2, EHCI3, OHCI2
  and OHCI3 (bits 26, 27, 30, 31) off and held in reset.
- **MIND Core** (`h5-dongle-0958.log`, the same directory): `PLATFORM NODES: 36; … EHCI 12 -1`, and `usb_host`'s one
  EHCI shows its one port empty, `EHCI 0 PORT 1 PORTSC 00001000`.

**Where the expansion board's ports are:**
- **The H5's manual** (Allwinner H5 Datasheet 1.0): `USB-HCI2` at `0x01C1C000`–`0x01C1CFFF` and `USB-HCI3` at
  `0x01C1D000`–`0x01C1DFFF`, with the gates `USBEHCI2_GATING` (26), `USBEHCI3_GATING` (27), `USBOHCI2_GATING` (30),
  `USBOHCI3_GATING` (31) in `BUS_CLK_GATING_REG0` (0x060), the same bits for their resets in `BUS_SOFT_RST_REG0`
  (0x2C0), `SCLK_GATING_USBPHY2`/`3` (10, 11), `SCLK_GATING_OHCI2`/`3` (18, 19) and the PHYs' resets (2, 3) in
  `USBPHY_CFG_REG` (0x0CC); the pins `USB-DM2`/`DP2` and `USB-DM3`/`DP3` are the SoC's own, not muxed GPIOs.
- **U-Boot's tree at the pinned tag** (v2026.10, `arch/arm/dts/sunxi-h3-h5.dtsi`): `ehci2: usb@1c1c000`,
  `ohci2: usb@1c1c400`, `ehci3: usb@1c1d000`, `ohci3: usb@1c1d400`, each `status = "disabled"`, each on
  `phys = <&usbphy 2>` or `<&usbphy 3>`, with the bus clocks and resets of both its EHCI and OHCI. The PHY,
  `usbphy: phy@1c19400`, has `pmu2` at `0x01C1C800` and `pmu3` at `0x01C1D800` and is already `okay` in the board's tree.
  The board's tree (`sun50i-h5-orangepi-zero-plus2.dts`) enables only `ehci0`, `ohci0`, `usb_otg` and `usbphy`, and
  names no `usb2_vbus-supply` or `usb3_vbus-supply`.
- **A cross-check, not a source:** Armbian's board file for this board (`config/boards/orangepizeroplus2-h5.csc`)
  loads the overlays `usbhost2 usbhost3` by default, as it does for the Orange Pi Zero; each overlay sets `ehci2` and
  `ohci2` (or `ehci3` and `ohci3`) and `usbphy` okay, and nothing else: no VBUS regulator.
- **Not read here:** the board's schematic, so which of the two sockets is HCI2 and which HCI3 is to be seen on the
  board, and whether VBUS on the header is switched (Armbian switches nothing).

## Plan

1. **The tree U-Boot hands over, with the four nodes okay.** MIND Core gets U-Boot's control tree as the EFI device
   tree (`[card] device-tree`), so the nodes are enabled in U-Boot's build:
   - `scripts/boards.toml`: an entry's `[firmware]` may name `tree-enable`, the labels of nodes the board's tree leaves
     disabled; the Zero Plus 2's is `["ehci2", "ohci2", "ehci3", "ohci3"]`, the Zero 3 names none;
   - `scripts/board_image.py` refuses a `tree-enable` that is not a list of labels, each once, and `--shell` exports it as
     `TREE_ENABLE`;
   - `scripts/board_uboot.sh` writes `&label { status = "okay"; };` for each into a `.dtsi` of the build's own directory
     and names it in `CONFIG_DEVICE_TREE_INCLUDES`, which U-Boot's build appends to every tree it builds (the sources stay
     as fetched); after the build it reads the tree inside the firmware (the FIT's `fdt-1`) with U-Boot's `pylibfdt` and
     refuses the firmware unless each label's node is `okay`. `SETTINGS` goes to 7.
   - **U-Boot's own `usb start`** (the H5's preboot) then probes them as it does HCI0: `ehci_generic` and `ohci_generic`
     enable both bus clocks, deassert both resets and set up the PHY through `sun4i_usb_phy` (`sun8i_h3_cfg`, four PHYs:
     its clock and reset, SIDDQ cleared in `pmuN + 0x10`, the ULPI bypass in `pmuN`); U-Boot's H3/H5 clock driver
     (`clk_h3.c`) has every gate and reset named. With no `usbN_vbus-supply` no regulator is touched. U-Boot may take the
     dongle as its keyboard (`stdin=serial,usbkbd`), which is fine.
   - **After the handoff,** the clocks and resets stay as U-Boot left them, as HCI0's do (100004-KRN-0307 saw U-Boot's
     EHCI and OHCI still running), and the kernel's `stop_usb` (100004-KRN-0307) halts every enabled `generic-ehci` and
     `generic-ohci` node before the boot-services memory joins the pool: HCI2's and HCI3's too, with no count limit.
2. **`usb_host` and `libmind` take up to four EHCIs** (DRV's 100004-DRV-0067, MOB's own track for `usb_host`):
   - `mind::usb::EHCI` has four pairs of slots, `(3, 8), (7, 9), (15, 16), (17, 18)`; `usb_host` keeps four EHCI buses
     and five OHCI ones (each EHCI's companion, and the PCI OHCI);
   - a handle's device byte: xHCI below 0x40 as before, then 0x40 + 0x10 × the EHCI bus + the device, then 0x80 + 0x10 ×
     the OHCI bus + the device (16 devices a bus), checked at compile time;
   - **the cost:** each EHCI's DMA region is 904 KiB from the kernel's arena (128 KiB of schedules and buffers, 8 KiB of
     iTDs, 768 KiB of isochronous buffers; its OHCI companion's 96 KiB come from the region's tail). The H5 with three
     nodes takes 2712 KiB of the arena's 64 MiB, under the kernel's 16 MiB limit for all DMA regions; four would take
     3616 KiB. The buses themselves are `usb_host`'s static memory.
3. **`init`'s part is `KRN`'s** (the request below): `init` keeps two EHCI nodes (`Nodes::ehci`), so until it changes,
   HCI0 and HCI2 are granted and HCI3 is not.
4. **Tests:** `tests/board_image_test.py` (the key, its refusals, `--shell`), `tests/build_and_write_args_test.py`, the
   USB host tests, all of `scripts/host_tests.sh`, and the CI groups that build and run `usb_host` on both architectures.
5. **Records:** the Zero Plus 2's profile (its USB row and evidence), `docs/boards/allwinner-first-boot.md` and its
   Russian version.

**The request to `KRN`** (on `internal-dev-messages`, `KRN/`), for 100004-KRN-0302's code in `init`:
- `hardware::Nodes::ehci` keeps up to `mind::usb::EHCI.len()` (four) `SUNXI_EHCI` nodes in table order, not two, and the
  `PLATFORM NODES` line names each (`EHCI 12 n m -1`); the grant loop needs no other change, as it takes the next of
  `mind::usb::EHCI`'s slots for each.
- **What changes on its own with libmind's four pairs:** `init`'s loop over PCI EHCIs runs to four, so a PC with a third
  or fourth PCI EHCI gets it granted too, with its 904 KiB region (none of the machines on the bench has more than two).
  No order or memory change is asked otherwise.
- **For the record:** the PHY node has five ranges and a platform node's record keeps four (`NODE_REGS`), so `pmu3`
  (`0x01C1D800`) is not in the table: HCI3's page shows only its OHCI as a sharer, and is still lent whole to `usb_host`,
  which is right. A host test of `init`'s match against a tree with the three EHCI nodes can take the control tree of
  this task's firmware (its FIT's `fdt-1`).

## Acceptance criteria

- [x] The H5 manual's HCI2 and HCI3 and the nodes, PHY and clocks in U-Boot's tree at the tag confirmed (above).
- [x] The Zero Plus 2's firmware, built twice from the pinned sources, gives the same bytes, and differs from the one
      before only in the four nodes' status; the Zero 3's firmware is the bytes pinned before. (`d9f7287f…`, 761253
      bytes; Progress.)
- [ ] `usb_host` and `libmind` take four EHCIs; the host tests and the CI groups above pass. (Made; the host tests and
      five groups passed, "x86: keys, shell, tools" only suite by suite: Progress.)
- [ ] On the board (MC-12.1), with a card written from a tree carrying this and `init` keeping three nodes: U-Boot's
      `usb start` names `usb@1c1c000` and `usb@1c1d000`; the kernel halts HCI2's and HCI3's controllers if U-Boot left
      them running; `PLATFORM NODES: 40; … EHCI 12 n m`; `usb_host`'s EHCI 1 and EHCI 2 start with their companions, and
      the dongle is set up on the OHCI of the port it is in. Not claimed until seen.

## Progress

2026-11-30, on `claude/100004-MOB-0019-h5-expansion-usb`:

- **The firmware** (`tree-enable`, plan step 1): built twice from the pinned sources with Ubuntu 24.04's
  gcc-aarch64-linux-gnu 13.3.0, the second time in another cache directory (another path to the `.dtsi`): 761253 bytes,
  SHA-256 `d9f7287f0cdce207205653b8c8019622edf9f24040d35748dd3afa23a8fdaf25`, both times (before:
  `9d526141…`, 761269 bytes). Against the firmware before it:
  - the SPL, U-Boot proper, BL31 and the environment are the same bytes, and the `.config` differs only in
    `CONFIG_DEVICE_TREE_INCLUDES`;
  - the tree in its FIT (`fdt-1`) has the same 152 nodes and the same properties but four: the `status` of
    `/soc/usb@1c1c000`, `@1c1c400`, `@1c1d000` and `@1c1d400`, `disabled` before, `okay` now (16 bytes shorter);
  - the Zero 3's firmware, built with settings 7, is the bytes pinned before, `4f31024e…`, 820057 bytes.
- **What the kernel and `init` make of that tree** (a scratch host program over `common/fdt.rs`, `common/nodes.rs` and
  `common/usb_halt.rs`, the code `tests/nodes_host.rs` takes; not committed): 39 nodes before U-Boot's own additions at
  boot (35 in the tree before; the board's log counts one more), three `allwinner,sun8i-h3-ehci` nodes, each page's
  sharers its own USB block's (HCI0: the PHY and OHCI0; HCI2: the PHY and OHCI2; HCI3: OHCI3 only, as the PHY's `pmu3`
  is its fifth range), so each is lent whole; and `usb_halt::controllers` names all six controllers to stop if running.
  The tree is kept on LEG9 (MOB's scratchpad, `m19-h5-uboot-tree.dtb`, SHA-256 `49568a05…`) for `KRN`'s host test.
- **`usb_host` and `libmind`** (plan step 2): four pairs of EHCI slots, four EHCI and five OHCI buses, the handle's
  device byte as planned.
- **Tested on LEG9** (QEMU 8.2.2), on this branch's tree at `d2f57154f`:
  - `./02_build.sh` (x86) and all of `scripts/host_tests.sh` with the OpenSSH server: passed (the USB host tests
    `usb_ehci`, `usb_ohci`, `usb_close`, `usb_hub`, `usb_pending`, `usb_spill`, `usb_storage` among them; no IDL changed);
  - `tests/board_image_test.py` and `tests/build_and_write_args_test.py`: passed;
  - `scripts/ci_local.sh`: "build (x86)", "build (x86 test programs)", "x86: USB image", "build (aarch64)" and "aarch64:
    programs, shell and four CPUs" (its `usb`, `ehci` and `ohci` suites on `virt`) passed;
  - "x86: keys, shell, tools" failed three times, each at a different wait that ran out while other tracks' runs held
    the machine (load average 15 to 49): the shell suite's third `svc boot` (its output complete, the prompt late), then
    `tools`' `[LOAD] READY`, then `bench`'s `kbench ipc --quick`. Every one of its suites passed in one of the runs:
    `keys` and `shell` in the second and third, `tools` in the third, and `usb`, `ehci` (with KRN's EHCI-alone check),
    `ohci`, `bench`, `windows`, `tablet`, `nnd`, `iso` and `cameras` run by name with the group's arguments. The group as
    one run is not claimed green.
- **The board:** not run; the card is the maintainer's to write. Today's state is the logs named in the Problem.


### Board run on the H5, 2026-12-13 (MC-12.1)

In the console's capture on COM16 of the same morning's restarts (U-Boot SPL and U-Boot 2026.10 of Oct 05 2026, `NOTICE: BL31: v2.15.0(release):v2.15.0`, `Built : 16:29:49, May 28 2026`, `Detected Allwinner H5 SoC (1718)`, `model: OrangePi Zero Plus2`): U-Boot's `usb start` names `Bus usb@1c1c000`, `usb@1c1c400`, `usb@1c1d000` and `usb@1c1d400` (and HCI0's `usb@1c1a000`/`1c1a400`), `1 USB Device(s) found` each (the root hub). On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`): the kernel halts HCI2's and HCI3's EHCIs and resets their OHCIs (`THE FIRMWARE LEFT THE EHCI AT 0x1c1c000 RUNNING: HALTED`, the same for 0x1c1d000), `PLATFORM NODES: 42; … EHCI 12 14 16`, and `usb_host`'s EHCI 1 and EHCI 2 start with their companions (`1 COMPANION CONTROLLERS OF 1 PORTS EACH`). No device was in either socket on this run, so the last part (a device set up on the OHCI of its port) waits for the maintainer's keyboard and stick (asked).

### H5 with both expansion ports in use, 2026-12-29

[Boot 117](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#boot-117-on-2026-12-29)
on `77b510159` records U-Boot, the kernel handover, EHCI nodes 11/13/15
and all three companion controllers. Both sockets are occupied and working
through EHCI, including a full-speed touchscreen via a hub translator.
That path does not exercise a directly attached OHCI peripheral.

[Direct input after hub removal](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#direct-input-and-a-one-boot-twi0-on-2026-12-29)
then used OHCI 1. Boot 118 reproduced the handover with the USB digitizer
directly attached and the modem on EHCI 2. The device is a touch adapter,
so the specific receiver check and the complete CI group remain open.

## Related

- [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done): `usb_host` on the Allwinner EHCI and OHCI.
- [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md) (the EHCI nodes `init` grants),
  [100004-KRN-0303](100004-KRN-0303-a-usb-blocks-shared-page-lent-whole.md) (the page lent whole),
  [100004-KRN-0307](../issues-done/100004-KRN-0307-the-firmwares-usb-stopped-before-its-memory-joins-the-pool.done) (the firmware's USB
  stopped).
- [100004-MOB-0017](../issues-done/100004-MOB-0017-h5-wl-reg-on-at-preboot.done): the entry's `preboot-high`, which this key follows.
- [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done): the H5's HDMI shows MIND Core, so a
  keyboard here gives the board a local console.
