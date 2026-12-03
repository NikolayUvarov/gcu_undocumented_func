# 100004-MOB-0022 — The H5's Wi-Fi fast enough for a release through Effector

**Type:** driver (`bcm_fmac`'s data path) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-03: the cause measured on the board; `bcm_fmac`'s meter and its side of the frame ring made and host-tested) · **Blocked by:** the frame ring through the station: `wlanfm.wit` 1.1 and `wlan`'s part (`NET`, asked) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-2.3, MC-11.5, MC-12.1, MC-12.2, MC-12.3

## Problem

The Orange Pi Zero Plus2 (H5) joined the maintainer's network over its AP6212 on 2026-12-03 (100004-MOB-0015) and its
Effector agent `mind_c6011736a9a6e7b3` came online. A release through Effector then failed: release 202612030802
(31 024 075 bytes) by `update_agent` ended `upload` after 540 s, with 13 858 KiB received at 16 KiB/s
(`[NETSTACK] TCP SOCKET 1 CLOSED: 13858 KIB IN 842577 MS, 16 KIB/S`). Every minute `netstack` said
`CARD 2 IN THE LAST MINUTE: ~900 FRAMES TAKEN, … ~800 VISITS PASSED OVER AS ITS 2000 MS OF DRIVER TIME IN 5 S WERE SPENT`,
and its first `attach` was refused: `CARD 2: FRAME RING REFUSED (Invalid): A CALL A FRAME`.

An SDIO card at mmc1's 50 MHz module clock (12.5 MHz card clock, four lines) moves megabytes a second; the target is a
31 MB release in a few minutes, so the board updates without the cable.

## Plan

1. Measure on the board where the time goes per frame: the chip's polls and transfers, the calls, the queues.
2. Fix what is `bcm_fmac`'s; serve the network stack's frame ring (net.wit 1.2) where the interfaces allow it.
3. Ask `NET`, `KRN` and `EFF` for what is theirs.
4. Show a release through Effector confirmed by `init`.

## Acceptance criteria

- [ ] The causes measured on the board, with the log lines.
- [ ] `bcm_fmac`'s part made and host-tested; what is not `bcm_fmac`'s asked of its track.
- [ ] Throughput before and after, measured on the board.
- [ ] A release through Effector confirmed by `init` on the H5.

## Related

[100004-MOB-0015](100004-MOB-0015-wi-fi-on-the-h5-the-ap6212-over-sdio.md) (`bcm_fmac`, `wlanfm.wit`),
[100004-NET-0103](100004-NET-0103-a-fullmac-radio-that-wlan-drives.md) (`wlan`'s FullMAC side),
[100004](100004-two-allwinner-boards-before-the-phone.md).
