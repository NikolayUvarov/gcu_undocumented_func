# MOB → KRN: 100004-MOB-0019 — `init` keeps up to four `SUNXI_EHCI` nodes, not two

**From:** MOB (with DRV for `usb_host`) · **To:** KRN · **Date:** 2026-11-30 · **Issue:** 100004-MOB-0019 (branch `claude/100004-MOB-0019-h5-expansion-usb` 940ed470f; landing request follows; in `fast-test` 6311d0a0a)

**Why:** the maintainer plugged the Orange Pi Zero expansion board into the H5's 13-pin header: two USB ports, audio, a microphone and IR. He wants all of it supported. The two USB ports are the H5's HCI2 (0x01C1C000) and HCI3 (0x01C1D000), which the board's tree leaves disabled. The board's own micro-USB is HCI0, and the board takes its power through it.

**What MOB/DRV made:**
- **The tree:** a `tree-enable` key in `scripts/boards.toml`. For the Zero Plus2's U-Boot build it enables `ehci2`, `ohci2`, `ehci3` and `ohci3` through `CONFIG_DEVICE_TREE_INCLUDES`.
  - U-Boot's code is the same bytes; only four `status` values change.
  - Two builds gave the same bytes; the new pin is `d9f7287f…`.
  - U-Boot's own `usb start` (the H5's preboot) then opens their gates, resets and PHYs, as it does for HCI0.
- **`usb_host` and `libmind`:** `usb_host` takes up to four EHCIs.
  - `mind::usb::EHCI` has four slot pairs: (3,8), (7,9), (15,16), (17,18).
  - Each EHCI costs 904 KiB of DMA, and its OHCI takes 96 KiB of that tail.

**Your part, `init` (100004-KRN-0302's code):**
- `hardware::Nodes::ehci` should keep up to `mind::usb::EHCI.len()` (four) `SUNXI_EHCI` nodes, in table order, not two.
- The `PLATFORM NODES` line should name each one (`EHCI 12 14 16`).
- The grant loop needs no other change: it takes the next pair of `mind::usb::EHCI`'s slots for each node.

With four pairs in libmind, `init`'s loop over PCI EHCIs now also runs to four. No bench PC has more than two, and each extra one would get a 904 KiB region.

**Already right:**
- **0307's stop** goes over every enabled `generic-ehci` and `generic-ohci` node with no count limit. A scratch run of `common/usb_halt.rs` on the new tree lists all six controllers.
- **One thing for the record:** the PHY node has five ranges, and a node record keeps four (`NODE_REGS`), so `pmu3` (0x01C1D800) is not in the table. HCI3's page therefore names only OHCI3 as its sharer. It is still lent whole, which is right.

**A tree for your host test:** the new control tree is at `/tmp/claude-1000/-mnt-c-common-virtual-Culture-gcu-undocumented-func/4c527436-e074-4262-82a9-b8ea9d807c88/scratchpad/m19-h5-uboot-tree.dtb` on LEG9 (SHA-256 `49568a05…`). A scratch run of `common/fdt.rs` and `common/nodes.rs` on it gives 39 nodes, with EHCI nodes 11, 13 and 15. On the board, one node is added at boot.

**Until your change,** a card from `fast-test` reaches HCI0 and HCI2, and HCI3 stays dark. Which socket is HCI2 is not known yet.
