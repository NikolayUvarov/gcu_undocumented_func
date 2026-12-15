# 100005-MOB-0058 — POCO C40 local firmware peer mapping and teardown

**Type:** driver · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-12.1, MC-12.3

## Problem

The station needs a peer recognized by the firmware. Posting a WMI command or getting a credit does not establish that HTT mapped the intended address.

## Plan

After one survey, explicitly opt into `passive24-peer`. Ask firmware to add and remove one local peer on idle vdev zero. Require the first HTT mapping for the selected candidate, then an unmap for exactly its ID. Stop after this exchange or require reset on failure. Do not issue a channel start, authentication, association, data transmission or key command.

## Acceptance criteria

- Check command framing, credit order, identity, stale traffic, timeout, DMA ownership and no link on the host.
- Build both targets. Leave ordinary scans and other single-shot modes unchanged.
- Obtain a matching log and timed return from a separate RAM-only POCO run. No addresses, identifiers, credentials or payloads in the log. Distinguish a local mapping from data delivery and association.

## Related

[Station](100005-MOB-0057-poco-station.md), [receive diagnostics](100005-MOB-0052-poco-htt-receive.md), [ath10k WMI-TLV and HTT wire layouts](../THIRD_PARTY.md).
