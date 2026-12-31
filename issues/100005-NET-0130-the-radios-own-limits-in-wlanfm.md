# 100005-NET-0130 — A FullMAC radio answers the channels and power it will actually use, so a handset's own ceiling leaves `wlan`

**Type:** `wlan`, `idl` · **Owner:** `NET` (the radio's part: its driver's track) · **Priority:** P3 · **Status:** open (2026-12-20) · **Blocked by:** `wlanfm` 1.1 in `main` (205-KRN-0400) · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-12.1, MC-12.4

**Asked by:** MOB, `NET/2026-12-20T1817Z-MOB-poco-remember-after-join-and-country-origin.md` and the section "POCO station follow-up to NET review af91e5ce4" of `requests-NET.md` on `codex/100005-MOB-0069-poco-glink` (d1b2e61f7), after NET's review `af91e5ce41` ("Later, if you want it general") · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- `wlanfm`'s `set-country` takes the country's limits and answers the radio's `info`: the channels it may use. It says nothing of:
  - which of those it will only listen on;
  - the most power it will send with, which a FullMAC firmware keeps per country by itself.
- So a handset whose radio is held below the rules carries its ceiling in `wlan`. On MOB's branch, `fullmac::narrow_uz8` and `paired_channel` narrow the POCO's plan to UZ channel 8 at 5 dBm. That is board knowledge in the station.
- `wifi`'s `country-status.radio` ("the radio confirmed its limits") cannot be true of such a radio.

## Plan

1. **The next minor version of `idl/wlanfm.wit`**, after 1.1 and whichever of [550-NET-0125](550-NET-0125-a-scan-that-probes-for-named-networks.md)'s 1.2 lands first. `set-country` also answers the radio's effective limits, one per channel it may use:
   - whether it will send there or only listen;
   - the most EIRP it will send with, in dBm, or 0 when unknown.

   They are never wider than the limits asked for. The version's header says what changed, with the transition (MC-12.4).
2. **In `wlan`:**
   - it runs under the narrower of the catalogue's limits and the radio's answer;
   - `wifi channels` shows `radio` for a channel the rules allow and the radio will not send on, and the lower EIRP;
   - `country-status.radio` is true when the radio answered them.
3. **On the POCO** (MOB's part, in `wcn_wifi`): the bench ceiling (UZ channel 8, the measured 5 dBm) is the radio's answer. `fullmac::narrow_uz8` and `paired_channel` leave `wlan`.
4. **The other FullMAC radios answer what they know:**
   - the H5's BCM43430;
   - the A733's AIC8800 (MOB's, 205-KRN-0400);
   - `wlansim`.

   A radio that does not know its power answers 0 there.
5. **`send` says what its answer means** (2026-12-24, from [100005-NET-0135](../issues-done/100005-NET-0135-a-frame-a-fullmac-radio-did-not-take-is-said.done)): `Ok` once the radio has taken the frame, without waiting for the air, and `busy` while it takes none. A frame the other side did not acknowledge is the driver's to count. The wire does not change. On the POCO a `send` that waited up to 500 ms for its completion outlasted the stack's turn of 250 ms, and 15 replies of 389 were lost in four minutes (MOB's B127).
6. **A radio says when it has room again** (2026-12-24, from [100005-NET-0136](../issues-done/100005-NET-0136-a-held-frame-offered-to-a-busy-radio-once-a-millisecond.done)): an event after a `send` it answered `busy`. `wlan` then offers its held frames at that event, with its own timer behind it for a radio that never says so.

## Acceptance criteria

- [ ] Host tests: the station's plan is never wider than either the catalogue's or the radio's answer, for every catalogue country. The narrowing-only test of 100005-MOB-0065 moves here.
- [ ] QEMU (`wlansim`, x86-64 and aarch64): a radio that answers listen-only for a channel the rules allow shows `radio` in `wifi channels`, and the station does not probe there.
- [ ] The POCO's run, on the board with its log hash: the same plan as `narrow_uz8` gave, from the radio's answer, with `narrow_uz8` gone from `wlan` (MC-12.1).
- [ ] `python3 scripts/mind_idl.py --check` passes. The generated files are committed.

## Related

[550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done), [550-NET-0125](550-NET-0125-a-scan-that-probes-for-named-networks.md), [100005-NET-0129](100005-NET-0129-a-country-set-by-the-build.md), 100005-MOB-0045 (the JR510's measured power), 100005-MOB-0065, [100005-KRN-0427](100005-KRN-0427-the-pocos-wcn-wifi-in-init.md).
