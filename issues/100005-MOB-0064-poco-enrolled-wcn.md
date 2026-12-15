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

[Enrolled SD](../issues-done/100005-MOB-0063-poco-independent-boot.done) · [Radio](100005-MOB-0041-poco-c40-own-wifi.md) · [WLAN](100005-MOB-0045-jr510-wlan-stack.md) · 100005-KRN-0383

## Progress

- The [owner-bound profile](../tools/jr510_uboot/README.md#owner-bound-wcn-input-on-enrolled-microsd-100005-mob-0064)
  built with synthetic pins only. Its unbound template is pinned in build.sh.
  The earlier default, trial and independent U-Boot builds retained their pins.
- At 986f2e7c9 the 35 host tests passed. Synthetic SDHCI and firmware cases
  covered wrong identity, GPT header and array CRC, duplicate, missing,
  overlapping and out-of-range partitions, stopped clocks, inhibited lines,
  preselected RPMB, a partial second read, pair mismatch and register restoration.
  No modeled pair read used data writes, a clock change or another controller.
- The compiled boot command selected recovery on Volume Down, Power, bad
  loader and returned EFI in a host command simulation. The DTB passed
  check-sd-autoboot.sh and check-wcn-handoff.sh. The seven-window handoff
  also passed an isolated parse with common/jr510_nodes.rs at 5798103f4
  for local and USB cases. This does not establish the runtime grants.
- The physical handset, its private binding, modem authentication and network
  were outside these host checks. The separate installation task is MOB-0067.
- When the private SD profile and the separate Live input work meet,
  a non-SD EFI invocation must not use the Live fallback. The private
  profile now clears the input and seed and rejects that invocation.
  The unbound template pin was regenerated after excluding the Live path.
