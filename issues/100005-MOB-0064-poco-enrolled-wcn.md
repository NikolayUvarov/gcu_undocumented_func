# 100005-MOB-0064 — POCO C40 optional WCN handoff on an enrolled card

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** reviewed init grants and physical tests · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.12, MC-12.1, MC-12.3

## Problem

The wired bench sends the radio inputs again before every Live session. The enrolled SD start cannot supply the paired modem volumes or verified firmware independently. The phone's private calibration must stay off the card and out of builds and logs.

## Plan

- Add a separate build for an already enrolled SD. Keep the checked binaries of the three existing profiles. Bind an owner-only local output to the verified backup via derived pins. No user credentials, firmware, handset identifiers or private volume contents in the image.
- Require the pinned EFI loader, the enrolled state and all three firmware sizes and digests before reading the primary internal GPT. Check the layout and the handset binding before reading only modemst1 and modemst2 into reserved volatile memory. Keep the eMMC out of the device tree.
- Reuse the verified Soter start and KRN-0383's input layout. Offer wired or local boot without radio when the optional input is unavailable. Refuse handoff on a failure once modem startup has begun. Keep physical recovery reachable.

## Acceptance criteria

- Test template integrity, private outputs, wrong identity and layout, input refusals and partial failure. Exercise the register boundary and the generated DTB on the host. No general eMMC command, USB upload path for the pair, or eMMC storage writes.
- Verify both attended recovery and unattended A/B boot with the reviewed init on the real phone. Measure the clock, radio, private memory grants and fallback separately. Verify the eMMC remains unchanged. Keep station, network and remote update evidence separate.

## Related

[Enrolled SD](100005-MOB-0063-poco-independent-boot.md) · [Radio](100005-MOB-0041-poco-c40-own-wifi.md) · [WLAN](100005-MOB-0045-jr510-wlan-stack.md) · 100005-KRN-0383
