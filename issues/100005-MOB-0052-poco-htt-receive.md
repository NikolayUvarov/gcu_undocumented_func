# 100005-MOB-0052 — Check JR510 receive ownership on a real HTT indication

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none for receiver diagnostics · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

WMI scan events do not deliver network traffic. The local Ethernet fixtures do not describe the WCN3990 receive transport. After the version reply, CE1 has no posted destination and an untrusted indication must never select a physical address to read.

## Plan

Read RX full reorder from the first WMI service bitmap. Make a bounded diagnostic available after a passive scan. Only when the firmware advertises full reorder and has queued a CE1 message, reuse the completed version buffer. Check an in-order 64-bit address list against the 127 slots in this boot's private HTT allocation, consume each slot once and never recycle in this mode. Keep the network endpoint closed. Report aggregate diagnostics only.

## Acceptance criteria

- [ ] Host tests cover bitmap layout, empty and busy CE1, malformed HTC and HTT envelopes, DMA ownership, duplicate indications, length and completion checks.
- [ ] Both driver targets build. No addresses, frames, keys or network identifiers in the log. Default startup and survey stay single-shot.
- [ ] Record capability and the bounded result on the POCO with USB Link and timed return. An empty queue cannot count as verified packet reception.

## Related

- [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md) and [100005-MOB-0051](100005-MOB-0051-poco-station-channel.md)
- Linux ath10k WMI-TLV service 65, HTT TLV event 0x12, 64-bit descriptors and RX v2 offsets in `wmi-tlv.h`, `wmi.h`, `htt.h` and `rx_desc.h` (wire layout only).
- A real station needs peer and key checks, replay control, decapsulation, a refill protocol and a NET agreement before delivery.
