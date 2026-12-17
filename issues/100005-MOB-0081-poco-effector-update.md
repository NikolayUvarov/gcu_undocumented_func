# 100005-MOB-0081 — Update the enrolled POCO over Effector and verify the new slot

**Type:** integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** [radio](100005-MOB-0045-jr510-wlan-stack.md) for wireless delivery · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-12.1, MC-12.3

## Problem

The paired phone already boots from a removable A/B installation.
Switching boot_a to a Live loader for ordinary experiments makes each
cycle depend on a person at the handset. A USB or HTTPS connection
alone does not show that an update survived a reboot.

## Plan

1. On the confirmed slot, check the agent, owner mode and the running manifest.
2. Use the server's update_agent command for a checked signed ARM64 bundle.
   Retain the previous slot. Reconnect the USB Ethernet relay at reboot.
3. Verify the final operation, manifest and on-disk record with a fresh log.
   Repeat independently over Wi-Fi with the USB relay absent.

## Acceptance criteria

- [ ] Provide a repeatable command for a paired phone, including read-only
  preflight and recovery of an existing operation after a client interruption.
- [x] Record a signed USB upgrade across a real reboot, server confirmation
  and an acknowledged log from the new slot without changing boot_a.
- [ ] Confirm the station and address, then repeat without the USB relay.
- [ ] Exercise both directions of link failure and document fallback.

## Related

[Physical card](100005-MOB-0079-poco-card-recovery.md),
[Effector 1.4](../docs/effector/protocol.md),
[developer release](751-EFF-0023-the-agent-installs-a-developers-release.md).

## Paired run on 2026-12-17 UTC

On LEG9 the operator sent the signed 42,191,403-byte stable ARM64 bundle
from 2a96a1143 over the live server with the paired USB Ethernet relay.
The enrolled test phone ran B30 (f100bab14), remote-update enabled, test
keys. The server started update_agent at 08:35:35, reported the shutdown,
then accepted the result at 08:40:34 with exit 0 and
`updated 31, slot A confirmed`. The USB helper resumed on enumeration.
A fresh ring (24,722 bytes) named manifest 0fa2f307e3714a57, a USB link
at 2.629 s, an accepted heartbeat at 5.507 s and BOOT0 sequence 71,
A confirmed with B fallback at 7.127 s. Neither FASTBOOT nor a local
publication to data/link/rel was used. This was a warm restart. The relay
needed a working PC and server connection. An interruption in heartbeat
during staging did not end the operation. No wireless claim.
