# 100005-MOB-0088 — Renew the POCO agent connection after the default card changes

**Type:** integration · **Owner:** MOB, delegated EFF blocker for review · **Priority:** P1 · **Status:** in progress · **Blocked by:** EFF review · **Roadmap:** H / 100005 · **Constitution:** MC-7.5, MC-12.1, MC-12.3

## Problem

After a long USB session B135 collected a ring over Wi-Fi. DHCP restored the
USB default, but the next large exchange still coincided with high card 2
counts. Changing the default does not migrate an established TCP connection.
The operator wants the cable first when present.

## Plan

Check the selected card through the existing grant before reusing an idle
HTTPS connection on a paired dual-link build. Include the heartbeat worker.
Leave transfers in progress alone. Use the normal pinned connection path.
Keep measurements of actual card traffic separate from route announcements.

## Acceptance criteria

- Exercise the two directions, no change, missing or conflicting status,
  the first usable sample, passive builds and the final heartbeat.
- Do not send a request twice or increase deadlines, grants or retry budgets.
- With an enrolled handset, collect over Wi-Fi after pausing the relay,
  resume the relay and verify new HTTPS traffic over USB from both ends.
  No passwords, private endpoints or identifiers in these records.

## Related

100005-MOB-0048, 100005-MOB-0065 and 100005-MOB-0087. EFF notified in
c6b4f5cc8. See [the USB observations](../docs/boards/poco-c40-usb-relay.md).

## Progress on 2026-12-25 UTC

[SD56 A136](../docs/boards/poco-c40-usb-relay.md#sd56-a136-return-to-the-cable-2026-12-25-utc)
confirmed with fallback B135. Three rings succeeded over Wi-Fi during
a relay pause. Both subsequent transfers registered on the USB relay
after the agent renewed its idle socket. Physical unplug, long-term
radio performance and EFF review remain separate checks.
