# 550-NET-0148 — The station takes neither a fragment nor an aggregate for a packet

**Type:** defect (`dot11`, `wlan`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T2021Z-NET-550-NET-0148-fragments.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-12.1, MC-12.3

## Problem

`Station::data` in `dot11` took every data frame for a whole packet:

- It looked neither at the More Fragments flag nor at the fragment's number. A fragment whose body begins as a packet does (LLC/SNAP) was decrypted and passed to the system. The station puts no fragments together, so what it passed on was a piece.
- A QoS frame marked as an aggregate (A-MSDU) was refused only because its body does not begin with LLC/SNAP. The refusal rested on what the body happens to hold.

This holds for the radios whose driver leaves the 802.11 frame to `dot11`: `bcm_wifi`, `rtw88_wifi`, `rtw89_wifi` and the stand-in `wlansim`. A FullMAC radio's driver makes the packets itself.

It was read in the code, while `DRV` mended the same in the A733's driver (205-DRV-0197). No access point here was seen to send fragments.

## Plan

1. `frame::header` says whether the body is one whole packet: no More Fragments, fragment number 0, and no A-MSDU mark in the QoS control.
2. `Station::data` refuses any other with `Error::Unexpected`, before it looks for a key, for unicast and group frames alike. A null frame is passed over as before.
3. Fragments are not put together. An access point fragments only below a threshold that is seldom set.
4. The station counts what it refused, and `wlan` logs the count when it grows, once a minute at most. An access point that does fragment is seen by that line.

## Acceptance criteria

- [x] Host tests: the first fragment, a middle one and the last, an aggregate whose body begins as a packet does, whole frames with the largest sequence number; each as unicast and group frame, protected and in an open network, with and without a QoS control (`a_fragment_or_an_aggregate_is_refused_and_a_whole_frame_is_not` in `dot11/tests/station.rs`). With the old rule the test fails at its first fragment.
- [ ] The gate's group "x86: network, TLS and Effector", which joins through `wlansim`.
- [ ] A radio through `dot11` on hardware joins and carries traffic as before.

## Related

[550-NET-0017](../issues-done/550-NET-0017-the-stations-logic.done) (the station); [205-DRV-0197](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/205-DRV-0197-a-read-of-many-frames-finds-room) (the A733's radio driver); [100004-NET-0103](../issues-done/100004-NET-0103-a-fullmac-radio-that-wlan-drives.done) (FullMAC radios).
