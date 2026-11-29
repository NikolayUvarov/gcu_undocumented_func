# 100004-KRN-0303 — A register page that one USB block's nodes share, lent whole to the driver `init` names

**Type:** kernel (`PLATFORM_MMIO`), ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0067 · **Constitution:** MC-3.1, MC-3.7, MC-3.12, MC-12.4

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

- [ ] `PLATFORM_MMIO` with `MMIO_WITH_SHARERS` lends a shared page once and refuses the sharers' ranges after; without it nothing changes. ABI 41, the history line and `docs/api` updated.
- [ ] `init` asks with the flag only for an EHCI whose sharers are its own USB block.
- [ ] Host and QEMU tests above pass; every suite that boots passes.
- [ ] On a board, `usb_host` holds the EHCI page (DRV's and MOB's run). Not claimed until seen.

## Related

[100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md), [100004-KRN-0304](100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.md), 100000-KRN-0171 (platform nodes), 100000-KRN-0222 (the shared-page tree).
