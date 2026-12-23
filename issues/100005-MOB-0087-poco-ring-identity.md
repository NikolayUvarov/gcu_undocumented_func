# 100005-MOB-0087 — Keep the current boot ID in a POCO ring collection

**Type:** integration · **Owner:** MOB, delegated EFF blocker for review · **Priority:** P1 · **Status:** in progress · **Blocked by:** ring rollover on B123 and EFF review · **Roadmap:** H / 100005 · **Constitution:** MC-7.5, MC-12.1, MC-12.3

## Problem

On POCO A122 the agent stayed up longer than the ring retained its initial
boot ID. The current ring could no longer be matched to the saved trial
receipt by the USB operator. A heartbeat alone cannot certify an artifact.

## Plan

Repeat the existing native identity when the agent receives an exact
ring request. Preserve current log permissions, command handling, the
USB evidence checks and all fallback checks. Coordinate with EFF via
message 93ddfd40f.

## Acceptance criteria

- Exercise valid and invalid identities, ring, boot and ordinary paths.
- Build the agent for both targets. Check a fresh ring on the handset
  after the initial record has fallen out and verify the same-boot match.
- Reject a different boot, stale USB selection or an unconfirmed slot.

## Related

- [POCO signed USB trial](../issues-done/100005-MOB-0081-poco-effector-update.done)
- [Relay evidence](../docs/boards/poco-c40-usb-relay.md)

## Progress (2026-12-23 UTC)

f740b7bca passed 92 host checks. B123 on SD56 repeated one identity
five times through a route change. The [board log](../docs/boards/poco-c40-usb-relay.md#poco-b123-ring-requests-2026-12-23-utc)
still includes the first stamp. A later collection must match the
saved receipt with that stamp gone. Keep the boot, slot and USB checks.
