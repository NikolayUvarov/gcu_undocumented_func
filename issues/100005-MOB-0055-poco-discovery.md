# 100005-MOB-0055 — POCO C40 discovery of an owner-signed update through Effector

**Type:** integration · **Owner:** MOB, delegated EFF and UPD blockers only · **Priority:** P1 · **Status:** in progress · **Blocked by:** [UPD catalog request](requests-UPD.md#paired-poco-discovery-after-a-signed-bundle-2026-12-20) and remaining restart cases · **Roadmap:** H / 100005 · **Constitution:** MC-7.5, MC-9.4, MC-10.6, MC-12.1, MC-12.3, MC-12.4

## Problem

The gateway refused even a permitted check. The updater's existing `older` result covers both a verified current release and stale trust metadata. A stale timestamp must never produce a successful check.

## Plan

Append discovery to the update interface. Route an exact read-only command to it under the owner's policy and existing gateway badge. Leave release bundles, slots and activation out of this path. The maintainer delegated only the POCO blockers through 2026-12-16, with owner review.

## Acceptance criteria

- A missing source, inaccessible source, rejected metadata, verified current version and verified newer version give distinct answers.
- Denial, expiry, restart and a check on Live neither transfer a release payload nor stage, apply or reboot.
- Test the gateway, generated calls and session against a signed channel. Show the result locally. End-to-end handset evidence and local consent for a specific release remain required before remote rollout.

## Progress

The 2.2 updater and gateway use the same trust checks as a local check. Discovery skips recovery orders and changes to the slot floor. The normal update client keeps its recovery path. The signed-channel test uses a metadata-only source, an invalid recovery file and conflicting peer fields. The offer is visible through the local updater log and metadata call.

On b5ff4b6f7 and a3d53bbb7, four-CPU x86-64 QEMU returned verified offer 6 to release 5 with no payload or recovery action. The separate developer bundle operation was refused before download while remote-update was off. In its authorized fixture a resumed bundle led to a confirmed slot B. No POCO rollout follows from these tests.

In the physical mob61-01 run with 2ba7e8d68, the authenticated wired POCO returned `running 0: verified offer 2, not staged` through the server. The verified 19,409-byte ring shows key version 1, stable timestamp 2, minimum 1 and the read-only result. The source contained only signed metadata. This tests the development trust root, not an owner's production key. The separate four-CPU AArch64 QEMU suite passed signed discovery, pre-transfer refusal with the mode off and an authorized update resuming at the gateway offset.

On the [writable handset](../issues-done/100005-MOB-0061-poco-sd-trial.done) the same metadata-only catalog yielded a verified offer at version 1, no newer release at version 2, then a refusal after release 4. The ring named timestamp 2 below accepted version 4. No recovery order, downgrade or second installation was attempted. A new catalog must be signed and current.

## Related

[100005-MOB-0048](100005-MOB-0048-poco-effector.md), [750-EFF-0009](750-EFF-0009-system-update.md), [750-UPD-0020](750-UPD-0020-the-gateways-client-of-the-updater.md), [EFF request](requests-EFF.md), [protocol](../docs/effector/protocol.md).

## Wired handset evidence (2026-12-15)

The [USB run](../issues-done/100005-MOB-0060-poco-usb-net.done) reached the live Effector server. The physical POCO received the exact update check and replied no-source as required on the Live profile. The agent also returned the ring log with a matching digest. The signed offer, persistent update and wireless tests remain separate.

## Wireless refusal on B115, 2026-12-20 UTC

[The second handover](../docs/boards/poco-c40-wifi.md#b115-second-handover-and-discovery-refusal-2026-12-20-utc)
carried a check to the gateway. It admitted the request. Timestamp
2 in the local fixture is below the retained 100. The updater returned
`older`, with no stage or restart. The separate stale cable timestamp
is 29. The host verified the current B115 catalog. The enrolled policy
does not permit replacing those files by a generic transfer. See the
[request for UPD](requests-UPD.md#paired-poco-discovery-after-a-signed-bundle-2026-12-20).
Keep the stored high-water mark and the existing owner policy.
