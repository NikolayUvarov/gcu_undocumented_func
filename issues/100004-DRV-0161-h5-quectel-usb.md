# 100004-DRV-0161 — Identify the Quectel AT interface on the H5 expansion USB

**Type:** driver · **Owner:** DRV (MOB bench) · **Priority:** P2 · **Status:** in progress (2026-12-29) · **Blocked by:** — · **Roadmap:** H / 100004, 100001 · **Constitution:** MC-2.3, MC-12.1, MC-12.3

## Problem

The EC25 enclosure enumerates as 2c7c:0125 but the EHCI driver retains only
four interfaces. The modem can have more. The link converter driver must
never claim the entire composite modem.

## Plan

Inspect the configuration descriptor already read for enumeration. Report
only numeric interface classes and endpoint shapes, including those beyond
the retained four. Do not grant access or send modem commands.

## Acceptance criteria

- Host tests cover a fifth interface, alternate settings, malformed lengths
  and similar devices. No user identifiers or string descriptors are read.
- On the H5 record the configuration and the candidate AT interface.
- The adapter does not become a CH340/FTDI link. Data, AT exchanges and
  telephony are follow-up work in [100001](100001-telephony-sms-and-calls-through-the-modem.md).

## Related

[100004-MOB-0019](100004-MOB-0019-the-zero-plus2s-expansion-board-usb.md)
