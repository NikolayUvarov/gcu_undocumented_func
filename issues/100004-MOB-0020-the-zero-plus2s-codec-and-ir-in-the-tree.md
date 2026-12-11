# 100004-MOB-0020 — The Zero Plus 2's tree enables the expansion board's codec and IR receiver

**Type:** firmware build (`scripts/board_uboot.sh`, `scripts/board_image.py`, `scripts/boards.toml`), for DRV's 100004-DRV-0123 and 100004-DRV-0124 · **Owner:** `MOB` · **Priority:** P2 · **Status:** open (2026-12-11: enabled codec/CIR tree in `main` since b069ac8a4; both drivers observed; exact node-count/firmware record remains) · **Blocked by:** complete the named firmware and two-added-node count record · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

The enabled tree landed in `b069ac8a4`; MOB-0019 had already
landed in `687b5a0a1`. Codec and CIR startup are in the board records,
followed by heard audio and physical IR reception. The statement that
neither driver has been seen is obsolete. The exact two-added-node
count/firmware identity criterion is kept open rather than inferred.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

The Orange Pi Zero expansion board on the Zero Plus 2's 13-pin header has, besides its two USB-A ports (100004-MOB-0019),
a line out, a microphone and an IR receiver. Two drivers for them found their nodes disabled in the tree the card's U-Boot
hands over, and the kernel's node table holds enabled nodes only (`fdt::devices`), so `init` cannot lend them:

- **100004-DRV-0123** (`audio_gw`'s back end for the H3/H5 codec): `codec: codec@1c22c00`, `allwinner,sun8i-h3-codec`.
  Its line out, microphone and bias are the SoC's own balls, so no pins are muxed; `codec_analog`
  (`codec-analog@1f015c0`) and the DMA engine (`dma-controller@1c02000`) have no `status` and are enabled already.
- **100004-DRV-0124** (`sunxi_ir`, the CIR receiver): `ir: ir@1f02000`, `allwinner,sun6i-a31-ir`. Its line is PL11 in
  function `s_cir_rx`, the group `r_ir_rx_pin: r-ir-rx-pin` under `r_pio`. DRV-0124 asks for the node as Linux's boards
  with a receiver have it: `&ir { pinctrl-names = "default"; pinctrl-0 = <&r_ir_rx_pin>; status = "okay"; };`.

**Where the labels are:** U-Boot v2026.10's `arch/arm/dts/sunxi-h3-h5.dtsi` (the defconfig has no `CONFIG_OF_UPSTREAM`,
so this copy is the one built): `codec` (line 689), `ir` (line 897) and `r_ir_rx_pin` (line 945), each node
`status = "disabled"`; neither `sun50i-h5.dtsi` nor `sun50i-h5-orangepi-zero-plus2.dts` touches them. Linux's overlay for
this expansion board, `sun8i-orangepi-zero-interface-board.dtso` (U-Boot carries a copy in `arch/arm/dts`), sets `&codec`
okay and `&ir` okay with `r_ir_rx_pin`, besides the four USB nodes and `&de` (already okay in this board's tree, for
HDMI).

**What U-Boot does with them:** nothing. U-Boot at the tag has no driver for `allwinner,sun8i-h3-codec` or
`allwinner,sun6i-a31-ir` (no source file names either; `CONFIG_SOUND` is off), so neither node is bound or probed, and no
pin state is applied. Its R_PIO driver does not even know the function: `sun8i_h3_r_pinctrl_functions` lists `gpio_in`,
`gpio_out`, `s_i2c` and `s_uart`.

## Plan

1. **`tree-enable`** (100004-MOB-0019's key) for the Zero Plus 2 becomes
   `["ehci2", "ohci2", "ehci3", "ohci3", "codec", "ir"]`.
2. **The receiver's pins: a new optional table, `tree-pins`,** a node's label to its pin group's label,
   `{ ir = "r_ir_rx_pin" }`:
   - `scripts/board_image.py` refuses a `tree-pins` that is not a table of `tree-enable`'s labels to labels, and
     `--shell` exports it as `TREE_PINS` (`ir=r_ir_rx_pin`);
   - `scripts/board_uboot.sh` writes such a node as
     `&ir { pinctrl-names = "default"; pinctrl-0 = <&r_ir_rx_pin>; status = "okay"; };` and, after the build, refuses
     the firmware unless the node's `pinctrl-names` is `default` and its `pinctrl-0` the group's phandle, besides its
     `status`.

   **Why the pins too, though MIND Core does not need them** (`init` muxes PL11 itself, with a pull-up the group does
   not name, 100004-DRV-0124):
   - the tree handed over is the board's description for whatever boots from the card. An `okay` receiver without its
     group says the device is usable and leaves out how its line reaches it: an OS that follows the binding (Linux's
     `sunxi-cir` leaves the mux to the pin controller's default state) would get a receiver that never sees a pulse;
   - it is what DRV-0124 asked for and what Linux's overlay for this very expansion board says, so the node can be
     checked against a source;
   - nothing that runs today reads it: U-Boot binds no device to the node, and MIND Core reads no `pinctrl-*` property;
   - the cost is one optional table that stays data: a node whose pins are the SoC's own (the codec, the USB
     controllers) names none, and the script takes no other property.

   **What the reference moves:** dtc numbers phandles in the order of references, then every other labelled node (U-Boot
   builds with `-@`). The new reference gives `r-ir-rx-pin` phandle 0x24 instead of 0x67, so the nodes numbered
   0x24–0x66 before move up by one; every reference moves with its node. The comparison below maps phandles by node path.
3. **`SETTINGS` goes to 8:** the cache's directory is keyed by it and not by the entry, so a cached firmware of settings
   7 (`d9f7287f…`) would otherwise be taken for the new entry.
4. **The firmware:** built twice, the second time in another cache directory, pinned in `boards.toml`; its tree compared
   with `d9f7287f…`'s; the Zero 3's firmware the bytes pinned before (`4f31024e…`).
5. **Tests:** `tests/board_image_test.py` (the list, the table, its refusals, `--shell`) and
   `tests/build_and_write_args_test.py`.
6. **Records:** the Zero Plus 2's profile (the Device tree row, evidence), `docs/boards/allwinner-first-boot.md` and its
   Russian version.

## Acceptance criteria

- [x] `codec`, `ir` and `r_ir_rx_pin` confirmed in U-Boot's tree at the tag, and no U-Boot driver acting on the nodes
      (Problem).
- [x] The Zero Plus 2's firmware, built twice from the pinned sources, gives the same bytes, and its tree differs from
      `d9f7287f…`'s only in the codec's and the receiver's `status` and the receiver's two pin properties, phandles
      mapped by node path; the SPL, U-Boot proper, BL31 and the environment are the same bytes; the Zero 3's firmware is
      the bytes pinned before. (`a31bb52b…`, 761285 bytes; Progress.)
- [x] `tests/board_image_test.py` and `tests/build_and_write_args_test.py` pass.
- [ ] On the board (MC-12.1), with a card written from a tree carrying this: U-Boot boots as before, and the kernel's
      `PLATFORM NODES` line counts the two nodes more. Not claimed until seen; the drivers' own runs are DRV-0123's and
      DRV-0124's.

## Progress

2026-11-30, on `claude/100004-MOB-0020-h5-codec-and-ir-in-the-tree` (built on 100004-MOB-0019's branch at `940ed470f`):

- **The firmware** (plan steps 1 to 4): built twice from the pinned sources with Ubuntu 24.04's gcc-aarch64-linux-gnu
  13.3.0, the second time in another cache directory (other paths to the sources and the `.dtsi`), and once more there
  with the script as committed: 761285 bytes, SHA-256
  `a31bb52b95da8e02f9f6fc7a4adace326227db58d9a843ec95a0973d94b2803d`, each time (before: `d9f7287f…`, 761253 bytes).
  The build's own check printed the six nodes `okay` and `ir's pins: default, r-ir-rx-pin`. Against `d9f7287f…`:
  - the SPL, the FIT's `uboot`, `atf` and `scp` images and the environment are the same bytes, and the `.config` differs
    only in `CONFIG_DEVICE_TREE_INCLUDES`'s path;
  - the tree in its FIT (`fdt-1`, 33528 bytes before, 33560 now), decompiled with the build's `dtc` and compared node by
    node with phandles mapped by path (a scratch script, not committed): the same 152 nodes and 111 phandles; 68
    phandles renumbered (0x24–0x66 up by one, `r-ir-rx-pin` from 0x67 to 0x24) and the 12 properties that reference
    them changed with them, each cell to its own node's new number; besides those, four properties:
    `/soc/codec@1c22c00` `status` and `/soc/ir@1f02000` `status`, `disabled` before, `okay` now, and the receiver's
    new `pinctrl-names = "default"` and `pinctrl-0`, pointing at `/soc/pinctrl@1f02c00/r-ir-rx-pin`;
  - the Zero 3's firmware, built with settings 8, is the bytes pinned before, `4f31024e…`.
- **The build's check refuses a wrong tree:** its Python, run alone on the built FIT, failed for `ir=r_i2c_pins` (the
  node's `pinctrl-0` is not that group) and for `codec=r_ir_rx_pin` (the codec has no `pinctrl-0`), and passed for the
  entry as it is.
- **Tested on LEG9:** `tests/board_image_test.py` (9 tests) and `tests/build_and_write_args_test.py` (26): passed.
- **The board:** not run; the card is the maintainer's to write.

## Related

- 100004-DRV-0123 (`issues/100004-DRV-0123-the-h5s-audio-codec.md` on `claude/100004-DRV-0123-h5-audio-codec`, not in
  `main` yet): the H5's audio codec, whose "What MOB must give" this answers.
- 100004-DRV-0124 (`issues/100004-DRV-0124-the-h5s-ir-receiver.md` on `claude/100004-DRV-0124-h5-ir`, not in `main`
  yet): the IR receiver; its request's first item is this node.
- [100004-MOB-0019](100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md): `tree-enable` and the expansion board's USB
  ports, which this extends.
