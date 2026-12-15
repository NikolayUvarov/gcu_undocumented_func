# 100005-MOB-0052 — Check JR510 receive ownership on a real HTT indication

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** 100005-MOB-0041 and the [NET station decision](requests-NET.md#poco-c40-wcn3990-station-boundary-mob-2026-12-14) for a live indication · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

WMI scan events do not deliver network traffic. The local Ethernet fixtures do not describe the WCN3990 receive transport. After the version reply, CE1 has no posted destination and an untrusted indication must never select a physical address to read.

## Plan

Read RX full reorder from the first WMI service bitmap. Make a bounded diagnostic available after a passive scan. Only when the firmware advertises full reorder and has queued a CE1 message, reuse the completed version buffer. Check an in-order 64-bit address list against the 127 slots in this boot's private HTT allocation, consume each slot once and never recycle in this mode. Keep the network endpoint closed. Report aggregate diagnostics only.

## Acceptance criteria

- [x] Host tests cover bitmap layout, empty and busy CE1, malformed HTC and HTT envelopes, DMA ownership, duplicate indications, length and completion checks.
- [x] Both driver targets build. No addresses, frames, keys or network identifiers in the log. Default startup and survey stay single-shot.
- [x] Record capability and the bounded result on the POCO with USB Link and timed return. An empty queue cannot count as verified packet reception.
- [ ] Check ownership of an actual nonempty in-order indication on the POCO.

## Related

- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md) and [100005-MOB-0051](../issues-done/100005-MOB-0051-poco-station-channel.done)
- Linux ath10k WMI-TLV service 65, HTT TLV event 0x12, 64-bit descriptors and RX v2 offsets in `wmi-tlv.h`, `wmi.h`, `htt.h` and `rx_desc.h` (wire layout only).
- A real station needs peer and key checks, replay control, decapsulation, a refill protocol and a NET agreement before delivery.

## Progress on 2026-12-15

The bounded diagnostic is implemented in 3df68970f and integrated on 7e377677f. Both driver targets built. The seven QCOM and WCN host suites passed 83 tests, including descriptor ownership and malformed or duplicate indications. The separate a46b1313a bench passed 84.

On mob52-01 (8d6bb68c9), 13 BSS were heard. On mob52-02 (a46b1313a), WMI READY arrived at 8.009 s and the passive survey found 12 BSS at 9.313 s. Both runs advertised full RX reorder and both CE1 snapshots were empty. MIND Link and the two matching retained logs agreed. Stock fastboot returned on the timer and after collection. There was no station association or IP traffic.

Keep this issue open for a first **nonempty** indication from an authorised station session. Compare the actual descriptor layout, completed slots and counts with the model before any delivery. No buffer reuse or packet delivery has been validated on the handset.
