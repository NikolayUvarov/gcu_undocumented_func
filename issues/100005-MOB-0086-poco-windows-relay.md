# 100005-MOB-0086 — Keep the POCO Windows serial relay across a temporary USB inventory failure

**Type:** host tooling · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** none · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-12.1, MC-12.3

## Problem

On LEG9 the paired Windows COM bridge exited on a single ten-second
`usbipd.exe state` timeout. The enrolled handset was still on the
same port when inspected. Starting the bridge restored Effector.
The existing Linux tty supervisor does not own this Windows path.

## Plan

Keep the same USB and port identity checks. Distinguish a missing
device, a conflicting identity and an unavailable inventory. Limit
retries. Reuse the existing Ethernet filter over a local socket pair.

## Acceptance criteria

- A failed inventory never opens a port. An isolated timeout on an
  established connection followed by a match does not drop DTR.
- A mismatched identity, WSL attachment or ambiguous state cannot
  start a relay. Prolonged query failure closes the active bridge.
- Exercise the probe, failure bounds, filter and Linux supervisor.
  On LEG9 confirm a fresh POCO log over the Windows bridge.

## Related

[Previous Linux supervisor](../issues-done/100005-MOB-0084-poco-relay-reboots.done)
and [board record](../docs/boards/poco-c40-usb-relay.md).
