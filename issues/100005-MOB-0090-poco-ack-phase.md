# 100005-MOB-0090 — Distinguish stalled POCO artifact sends from response waits

**Type:** diagnosis · **Owner:** MOB, temporary EFF blocker · **Priority:** P1 · **Status:** A138 measured (2026-12-25) · **Blocked by:** EFF review · **Roadmap:** H / 100005 · **Constitution:** MC-7.5, MC-12.1, MC-12.3

## Problem

During B137's third relay pause a 63,649-byte ring took 109.188 s.
Three ACK POST attempts ended with Transport. Neither counter values
nor socket numbers identify which side of the Link failed. The private
ring is identified in 22c577480. TCP silence reached 8,007 ms while
the longest overlapping no-ACK run spent 865,498 us pending.

## Plan

Record the failing I/O phase on paired POCO builds. Distinguish
the stop signal, deadline, TLS service error and lost IPC without
recording contents. Leave deadlines, command admission and replay
rules alone. Review the measurement with EFF and NET before tuning.

## Acceptance criteria

- A transport failure names the direction and cause without recording
  a token, peer, operation ID, key, buffer or command payload.
- Successful transfers, ordinary agents and the last shutdown heartbeat
  gain no diagnostic messages. Test send, receive, stop and expiry.
- Exercise the existing signed update and relay procedure, and check
  that the same saved ring is accepted once after retries.
- If a failure does not recur, do not infer its cause from B137 alone.

## Related

[100005-MOB-0057](100005-MOB-0057-poco-station.md),
[100005-MOB-0088](100005-MOB-0088-poco-link-return.md),
[EFF request](requests-EFF.md#poco-ack-transport-phase-2026-12-25).

## Progress, 2026-12-25 UTC

422977b25 built for paired and ordinary AArch64 and x86-64. Only
the paired binary contained the labels. 185 host cases passed.
The SD56 equivalent passed 182 agent host cases. Signed A138 was
confirmed with B137 retained. The [handset record](../docs/boards/poco-c40-usb-relay.md#paired-ack-diagnostics-on-a138-2026-12-25-utc)
distinguishes one failed TLS send from five expired receives. Nine
wireless logs each had one acceptance, including the saved result
after the failed send. EFF notified in cb0267826. No timeout change.
