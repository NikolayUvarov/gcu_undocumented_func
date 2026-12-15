# 100005-MOB-0067 — POCO C40 release firmware on the enrolled touch SD

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** physical transfer and restart · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The personalized microSD needs three fixed release artifacts before independent WCN work. Imaging the card or exposing its private state over USB would undermine the existing enrollment.

## Plan

- Keep the original boot, USB link and Novatek checks of MOB-0066. Offer a separate restricted build that accepts only the three release artifacts. Keep credentials, eMMC, calibration and modem startup outside the transfer.
- Require the enrolled card, matching firmware sizes and hashes, matching FAT copies and enough free clusters before writing. Never replace an existing file. Verify every installed file by reading it back.
- Keep the same manual recovery and local start if the optional transfer does not happen.

## Acceptance criteria

- Test partial transfers, unauthorized input, a full card, damaged FAT, a changed card, USB identity and both prior pins.
- Verify real free space, installation and an independent restart on the enrolled card. Recheck touch and USB. A file transfer supplies no evidence of radio operation.

## Related

[Touch boot](100005-MOB-0066-poco-enrolled-touch.md) · 100005-MOB-0064 · 100005-MOB-0057
