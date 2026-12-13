# 205-MOB-0028 — A733 Ethernet identity and PHY after removal of power

**Type:** board qualification · **Owner:** MOB / Codex · **Priority:** P1 · **Status:** in progress (2026-12-12, warm address checked) · **Blocked by:** attended power cycle with a recoverable one-shot boot · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The [KRN review](../issues-done/205-KRN-0352-a733s-gmac-in-init.done#krns-review--2026-12-12)
allows the cold check to be split from the controller binding. The GMAC
can inherit a register address or use the board's private device tree.
A warm restart can retain state. Reusing another board's provisioned tree
can duplicate its network identity.

## Plan

1. Keep the board's own provisioned `local-mac-address` and its provenance outside the public image. Check the six octets against this unit's previous Ubuntu eth0 inventory. Reject zero, broadcast and multicast. Never distribute the private tree with a board address.
2. With the Ubuntu fallback available, arm one MIND trial and record firmware, private DT digest, kernel and GMAC IDs. Remove power completely before starting MIND. Record the reset and PHY clock readbacks, negotiated link and DHCP. Do not substitute a software reset.
3. Repeat the cold trial and compare the effective address with the private inventory in network order. Verify LAN traffic and TLS after setting UTC. Report cold and warm observations separately. Record whether an unprovisioned board needs an independent address source before reuse.

## Acceptance criteria

- [x] Document the installed board's address source and verify it against the warm GMAC log without publishing the address.
- [ ] Two cold attempts with a known power-off interval and the same board identity, PHY clock, link, DHCP and a checked round trip on each.
- [ ] Record failures and fallback behaviour, including the limits on provisioning another unit. Retain Ubuntu recovery.

## Progress on 2026-12-12

The native 2 and 3 installation receipts identify the current Linux eth0
as the source for the private DTB with SHA-256
`360316301b5aa7749677b4edac87964a10f3be99841f6b13df749cc34a30de40`.
The Ubuntu postflight recorded the same digest. Its nonzero unicast
address matched all eight GMAC register-order samples after byte-order
conversion in trial 4 (three), trial 5 (four) and trial 6 (one). These
are repeated observations on one board. They establish neither a
factory identifier nor cold PHY operation.

## Related

- [205-KRN-0352](../issues-done/205-KRN-0352-a733s-gmac-in-init.done)
- [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md)
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)
