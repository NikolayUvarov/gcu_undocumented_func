# 100004-KRN-0314 — `init` keeps up to four Allwinner EHCI nodes

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board run is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0019 · **Constitution:** MC-3.1, MC-12.3

## Problem

MOB, `KRN/2026-11-30T1147Z-MOB-…`. The Orange Pi Zero's expansion board puts two USB ports on the H5's HCI2 and HCI3. The card's U-Boot tree enables them (100004-MOB-0019), and `usb_host` takes four EHCIs (`mind::usb::EHCI` has four slot pairs). `init` kept two `SUNXI_EHCI` nodes, so HCI3 stayed dark.

## Plan

- **The nodes:** `hardware::Nodes::ehci` keeps up to `mind::usb::EHCI.len()` nodes, in table order.
- **The grants:** the loop over them is unchanged. Each node takes the next pair of slots, and each page is asked for whole when only its USB block shares it (100004-KRN-0302).
- **The log:** the `PLATFORM NODES` line names each EHCI (`EHCI 12 14 16`), or `EHCI -1` with none.

## Acceptance criteria

- [x] Host test: the H5's tree's EHCIs are at most four.
- [x] QEMU on both architectures: every suite that boots passes. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2 with the expansion board, `usb_host` takes four EHCIs, and a device in either socket answers (MOB's run). Not claimed until seen.

## Related

- 100004-MOB-0019: the expansion board's USB.
- 100004-KRN-0302: the EHCI's page lent whole.
