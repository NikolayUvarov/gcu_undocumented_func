# 100004-MOB-0019 — The Zero Plus 2's expansion board: its two USB ports, HCI2 and HCI3

**Type:** firmware build (`scripts/board_uboot.sh`, `scripts/boards.toml`), driver (`usb_host`, `libmind/src/usb.rs`, for DRV's 100004-DRV-0067) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open (2026-11-30: built, two builds the same bytes; `usb_host` takes four EHCIs; `init`'s part asked of `KRN`; not seen on the board) · **Blocked by:** for the third controller, `KRN`'s `init` keeping up to four EHCI nodes (the request below); for the run on the board, a card written again (the maintainer's act) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.3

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
- [ ] The Zero Plus 2's firmware, built twice from the pinned sources, gives the same bytes, and differs from the one
      before only in the four nodes' status; the Zero 3's firmware is the bytes pinned before.
- [ ] `usb_host` and `libmind` take four EHCIs; the host tests and the CI groups above pass.
- [ ] On the board (MC-12.1), with a card written from a tree carrying this and `init` keeping three nodes: U-Boot's
      `usb start` names `usb@1c1c000` and `usb@1c1d000`; the kernel halts HCI2's and HCI3's controllers if U-Boot left
      them running; `PLATFORM NODES: 40; … EHCI 12 n m`; `usb_host`'s EHCI 1 and EHCI 2 start with their companions, and
      the dongle is set up on the OHCI of the port it is in. Not claimed until seen.

## Related

- [100004-DRV-0067](100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md): `usb_host` on the Allwinner EHCI and OHCI.
- [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md) (the EHCI nodes `init` grants),
  [100004-KRN-0303](100004-KRN-0303-a-usb-blocks-shared-page-lent-whole.md) (the page lent whole),
  [100004-KRN-0307](100004-KRN-0307-the-firmwares-usb-stopped-before-its-memory-joins-the-pool.md) (the firmware's USB
  stopped).
- [100004-MOB-0017](100004-MOB-0017-h5-wl-reg-on-at-preboot.md): the entry's `preboot-high`, which this key follows.
- [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done): the H5's HDMI shows MIND Core, so a
  keyboard here gives the board a local console.
