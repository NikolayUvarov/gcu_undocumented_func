# 100005-MOB-0075 — POCO C40 built-in Bluetooth keyboard and mouse readiness

**Type:** board integration · **Owner:** MOB · **Priority:** P1 · **Status:** UART1 identity adapter staged (2026-12-26) · **Blocked by:** board handoff, WCN owner, BLT and [100005-KRN-0407](100005-KRN-0407-the-pocos-bluetooth-uart-in-init.md) · **Roadmap:** H / 100005, 700 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The maintainer needs both Bluetooth input devices on the phone. A28 said
`bt_hci NOT STARTED: NO DEVICE`. Its init requires usb_host for bt_hci.
A USB receiver that emits ordinary HID events cannot verify the built-in radio.

## Plan

1. Identify the board transport and its power dependencies.
2. Work with BLT and KRN on controller bring-up. Check patch identity before any download. Keep ROM files, addresses and keys private.
3. Test the user's keyboard and mouse together, pairing from a touch-only desktop and reconnecting after sleep, restart and out-of-range loss.

## Acceptance criteria

- [x] Separate the board path from generic Classic HID and LE HOGP.
- [ ] Obtain the controller identity over its native link and discover both devices.
- [ ] Pair, type, move and click concurrently, recover from disconnect and forget the bonds. Check Wi-Fi coexistence.

## Related

[BLT request](requests-BLT.md#poco-c40-onboard-bluetooth-input), [100005-KRN-0407](100005-KRN-0407-the-pocos-bluetooth-uart-in-init.md), [700](700-bluetooth.md), [OTG](100005-MOB-0074-poco-otg.md).

## Board evidence, 2026-12-16

In MIUI V13.0.17.0.RGFRUXM vendor_boot's device tree, /soc@0/uart@30704000
(jlq,jlq-uart, UART1, alias serial2) has support_qcom_bt, support_mctrl,
RTS, RX/TX DMA and a wake register at 34510510. /soc@0/bt_wcn3990
(qcom,wcn3990) describes SW_CTRL and IO/core/PA/XTAL supplies.
The nearby wcn3950 node is a Slimbus audio function. Neither node identifies
the HCI revision. The installed OS has no evidenced transport to that UART.

## Bench checkpoint, 2026-12-16

At `b14eff579` the eight bt_hci and 58 bt_host tests passed on the
development host. These cover generic software paths. The onboard UART
controller has yet to return its first HCI identity on this handset.
The separate USB role change in MOB-0074 does not bring up that link.
Keep the touch keyboard available during pairing and after a disconnect.

## UART integration check, 2026-12-20

The [board resource inventory and H4 capability check](../docs/boards/poco-c40-bluetooth.md)
identify the remaining dependency. BLT already has H4 over a byte channel.
The phone still needs a provider for this channel, a shared radio power
request and the board controller start sequence. No HCI identity yet.

## Progress, 2026-12-26

[The adapter and its activation conditions](../docs/boards/poco-c40-bluetooth.md)
connect PIO to BLT's H4 framing for a single identity request. The host
fixture covers fragmented traffic, bad line conditions, CTS, stale and
unrelated answers, and outright silence. The native identity, patch
selection, pairing and input criteria remain open.

[Overlay replay](../docs/boards/poco-c40-bluetooth.md#board-0x0d-after-the-stock-overlays-2026-12-26)
resolves UART1 and four PM6125 providers on the selected 0x0d tree.
The power owner must preserve the audio codec's L9 votes as well as
the ICNSS votes on L16, L17 and L23. No hardware grant is implied.

[The B145 power acknowledgements](../docs/boards/poco-c40-bluetooth.md#observed-votes-during-the-b145-usb-boot)
cover three of the four shared Bluetooth rails. L9 remains unverified.
Model checks now cover late readiness, a late version and a failed DATA
read during the version reply. The physical handoff remains disabled.
