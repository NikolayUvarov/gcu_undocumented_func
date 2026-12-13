# 100004-KRN-0303 — A register page that one USB block's nodes share, lent whole to the driver `init` names

**Type:** kernel (`PLATFORM_MMIO`), ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-11-29: in `main` since round 191 (ABI 41); the QEMU lending case and the boards' run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0067 · **Constitution:** MC-3.1, MC-3.7, MC-3.12, MC-12.4

## Problem

DRV asked on 2026-11-29 (point 2 of the message named in [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md)).

On the Allwinner SoCs one 4 KiB page holds three nodes' registers:
- EHCI at offset 0;
- OHCI at 0x400;
- the USB PHY's `pmuN` range at 0x800.

The pages:
- H5: 0x01C1A000, holding `ehci0`, `ohci0` and the PHY's `pmu0`; the PHY's `phy_ctrl` (0x01C19400) also shares the MUSB's page, 0x01C19000;
- H618: 0x05200000;
- A64: 0x01C1A000 and 0x01C1B000.

Under 100000-KRN-0171's rule a page that another node's registers share is lent to no one (`Nodes::sharer`). That rule is right for the A64's four UARTs, the Bluetooth chip's among them. Here it leaves the EHCI unreachable, though one driver, `usb_host`, drives all three.

## Plan

1. **An explicit ask, not a wider rule.** `PLATFORM_MMIO` takes a flag, `MMIO_WITH_SHARERS`, in its third argument (ABI 41; the explicit transition is the version):
   - the page is lent whole, with the sharers' registers in it;
   - the kernel marks each sharer's range in that page as lent, so no later `PLATFORM_MMIO` lends it again, to anyone;
   - without the flag, a shared page is refused as now.

   `init` alone holds the platform privilege, so the choice of who gets such a page stays `init`'s policy (MC-3.7). `init` sets the flag only for its EHCI windows, and only when every sharer is in the same USB block (`-ehci`, `-ohci` or `-usb-phy` of the same SoC). Any other sharer, such as a UART, is refused.
2. **A boot or grant line** names the sharers lent with the page: `PLATFORM NODE n (…) LENT WITH ITS PAGE'S OTHER NODES: m (…), k (…)`.
3. **The PHY's `phy_ctrl`** (the H5's route of PHY 0 from the MUSB to HCI0) shares the MUSB's page. Its lending waits for DRV's answer on whether `usb_host` drives the MUSB's page as well. It is not in this task.
4. **Tests:**
   - `nodes_host`, on the three trees: the sharers named, the page lent once, and a UART page still refused;
   - QEMU aarch64 `devicetree`: a test tree with two nodes in one page (100000-KRN-0222's shared-page tree) shows the flag lend it and a second ask refused.

## Acceptance criteria

- [x] `PLATFORM_MMIO` with `MMIO_WITH_SHARERS` lends a shared page once and refuses the sharers' ranges after; without it nothing changes. ABI 41, the history line and `docs/api` updated. (As `PLATFORM_MMIO_WITH_SHARERS`, a kind of its own.)
- [x] `init` asks with the flag only for an EHCI whose sharers are its own USB block (100004-KRN-0302).
- [ ] Host and QEMU tests above pass; every suite that boots passes.
- [x] On a board, `usb_host` holds the EHCI page (DRV's and MOB's run). Not claimed until seen.

## Progress

2026-11-29, on `claude/100004-KRN-0302-the-boards-ehci`:

- **ABI 41:** `PLATFORM_MMIO_WITH_SHARERS` (19), with `PLATFORM_MMIO`'s arguments.
  - Where another node shares the pages, they are lent whole and the base is kept in `lent_whole`; a second ask is `ERR_BUSY`.
  - With no sharer it is `PLATFORM_MMIO` itself.
  - RAM, the kernel's own registers and the console's checks are as before.
  - Each sharer is named on the kernel's log: `PLATFORM NODE a (…) LENT WITH ITS PAGES AT …, NODE n'S REGISTERS (…) IN THEM`.
- **`Nodes::sharers`** lists every sharer, and `sharer` is its first. `nodes::usb_block` is the rule `init` applies: `allwinner,` and `-ehci`, `-ohci` or `-usb-phy`.
- **`nodes_host::each_boards_ehci_page_holds_its_usb_block_alone`:**
  - the H5's and the H618's one enabled EHCI page and the PinePhone's two each hold exactly an OHCI and the PHY besides;
  - the PinePhone's console page is shared by no USB block's node (passes).
- **Not exercised in QEMU:** `virt` can take no sysbus EHCI, and a test node on an empty page would fault `usb_host`'s first read. So the lending line and `ERR_BUSY` wait for a board.
- Kernel budget 8529 of 8580 on this branch, 8575 with 0301 and 0304.
- The a64 stand-in's copy of the ABI (`a64/node/src/layout.rs`) is 41 too.
- **Tested:** as 0302's Progress lists; host tests on 32fadc529f (x32-2).
- **Landed** in round 191: `main` 9abcbf7fac, gate 64 of 64 groups, every suite that boots among them. Criterion 3 stays open for the QEMU lending case, which is not made, as above.
- **`phy_ctrl`:** DRV is asked whether `usb_host` needs the MUSB's page on the H5 (`DRV/2026-11-29T2222Z-KRN-re-ehci-phase-2-…`).
- **`phy_ctrl`, answered (`KRN/2026-11-29T2250Z-DRV-…`, point 3):** not needed now. On the Zero Plus2, `init` grants one EHCI node (11), and `usb_host` sees its one port empty (`EHCI 0 PORT 1 PORTSC 00001000`). The board's only USB socket is the micro-USB that powers it. Whether U-Boot leaves PHY 0 routed to HCI0 is not known; DRV asks again if a run needs it. Plan step 3 is dropped from this task.


### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`): each EHCI holds its page whole (`EHCI n: CAPLENGTH 10, HCIVERSION 0100, … A WINDOW OF 4096 BYTES`), and its OHCI is driven at 0x400 of that page (`OHCI n: AT 0x400 OF EHCI n'S PAGE`), for the three controllers. Criterion 4 seen; criterion 3 is KRN's.

## Related

[100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md), [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done), 100000-KRN-0171 (platform nodes), 100000-KRN-0222 (the shared-page tree).
