# 100005-MOB-0066 — POCO C40 touch on an enrolled microSD

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** matching init and physical tests · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The autonomous SD image lacks SSI1 and GPIO setup for the BOE Novatek panel. Reimaging the personalized card would replace its private state.

## Plan

- Bring only the SPI, panel and GPIO handoff from 100005-MOB-0043 to a dedicated build based on MOB-0063. Preserve the existing pins, USB link and independent restart.
- On the already enrolled card install only the two verified Novatek files through an explicit one-time USB operation. Never transfer the card, its seed or an image. Verify both files before enabling touch.
- Keep physical fastboot recovery and local or wired boot without touch.

## Acceptance criteria

- Exercise the exact sizes, digests, permitted paths, readback, rejection of wrong inputs and the compiled DTB with both the original and the updated device parser.
- Verify the LV firmware and touch input on the real handset with the reviewed init. Check subsequent independent start, software restart and return to stock fastboot.

## Related

[Enrolled SD](100005-MOB-0063-poco-independent-boot.md) · 100005-MOB-0043 · 100005-DRV-0145
