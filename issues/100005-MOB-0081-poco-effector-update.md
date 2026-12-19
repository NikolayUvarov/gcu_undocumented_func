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

- [x] Provide a repeatable command for a paired phone, including read-only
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

## USB update and recovery on 2026-12-17 UTC

On the same phone the server started release 32 from A31 at 08:46:20
and returned exit 0 at 08:57:24. A fresh ring identified the signed
9b47c7e72f137265 manifest on B, an accepted heartbeat at 9.725 s and
BOOT1 sequence 74 at 11.881 s, B confirmed with A fallback.
The station's first survey is recorded in [MOB-0045](100005-MOB-0045-jr510-wlan-stack.md).
The display went dark but the USB channel remained usable for another update.

The [operator command](../tools/jr510_uboot/README.md#keep-the-cable-connected-across-a-poco-update)
sent 33 from B32 at 09:04:11. The API's last heartbeat stood at
09:06:59, then the endpoint reported shutdown at 09:09:47. No second
install was issued. The supervised relay saw the phone again at 09:11:01.
The result at 09:11:34 was exit 0 and `updated 33, slot A confirmed`.
Resuming the existing operation with --resume returned the same result
and fetched a new ring. It names 45d2a44dbc3bcd8f, an accepted heartbeat
at 5.527 s and BOOT0 sequence 77 at 7.104 s, A confirmed with B fallback.
The desktop was visible again. The two bundles came from the 3bdc2670a
hardware branch. Apart from signing metadata only init.elf changed.
The workstation reattached the shared port automatically on both boots.
The new helper also checks the Windows instance identity before attachment.
Its new Windows selection logic was tested with simulated state and a
read-only check on the attached port. The actual reboots above used
the local supervisor and the same Linux serial and MIND product checks.

On LEG9 the six updater and five relay tests passed. Checked all three
signed bundles against their handset rings. AAVMF booted each trial,
selected its predecessor after missing confirmation and after image
modification, and passed fsck on the emulated disks. The tests used
bench keys. Neither an offline update nor a Wi-Fi route was exercised.

## Wired diagnostic round trip on 2026-12-17 UTC

Both runs used the same SD loader, signed source 3bdc2670a, the bench
server and the supervisor on LEG9. The operator client submitted one
update per release. No interaction with the phone was needed.

| Trial | Server start to completion | Accepted heartbeat | Confirmed record | Manifest |
| --- | --- | --- | --- | --- |
| A33 to B34, passive SD query | 09:17:01 to 09:21:55 | 5.790 s | BOOT1 sequence 80 at 7.256 s, fallback A | 595c77877349ae33 |
| B34 to A35, panel control | 09:22:40 to 09:27:20 | 5.172 s | BOOT0 sequence 83 at 6.716 s, fallback B | 15601d0611c2215a |

Both server results had exit 0. Fresh rings matched the requested
versions, slot manifests and confirmed records with zero tries left.
The helper reacquired the phone after 32 seconds in each case. AAVMF
also exercised each trial, unconfirmed fallback, modified init fallback
and fsck. The physical phone did not fall back. B34 is a diagnostic
fallback that can lose the display. A35 restores the same payloads as
A33. Its desktop and the USB connection were observed after reboot.
For further radio trials use the cable path and retain a known good
panel slot. The test installation needs a PC relay and a reachable server.

## Reconnecting the released host helper on 2026-12-17 UTC

On confirmed A35 the operator replaced the local supervisor with the
repository helper and relay, then detached only the WSL mapping of the
paired phone. The helper reattached that shared Windows instance and
reopened the MIND port unattended. The new 33,079-byte ring showed the
default route lost at 336.994 s and restored on card 0 at 340.999 s
within the same boot. The agent returned a command result. The physical
cable stayed plugged in. This was a USB interruption without Wi-Fi.

The optional --via check separates current route and trial evidence from
installation status. The wireless mode requires an enrolled station
package that also preserves the USB recovery path. A wireless outcome
still requires an actual unplugged run.
