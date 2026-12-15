# 100005-MOB-0060 — POCO C40 wired Effector bench over USB

**Type:** integration · **Owner:** MOB, delegated init and driver blockers · **Priority:** P1 · **Status:** in progress · **Blocked by:** handset and server evidence · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-12.1, MC-12.3, MC-12.4

## Problem

The handset can survey Wi-Fi. The station data path is still under development. A wired bring-up path lets the actual agent on the handset reach its server while preserving the separate wireless acceptance criteria.

## Plan

Select the JR510 gadget exclusively as a net.wit card in an explicit bench build. Keep TCP, TLS, the pinned server identity, the agent and the update policy on MIND. The PC provides DHCP and restricted outbound transport. Never install a bench credential in the source tree.

## Acceptance criteria

- With the option unset, the serial link is unchanged. With it set, the device role belongs exclusively to the card. Read-only clients cannot send or receive.
- Exercise frame split, corruption, size, version and reset cases. Refuse other remote destinations at the host.
- Observe the physical device acquiring a lease and the Effector server accepting a session. Record update discovery and actual installation separately. A Live check alone cannot close the update task.

## Related

[Station](100005-MOB-0057-poco-station.md) · [Bench](../tools/jr510_uboot/README.md)
