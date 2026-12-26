# 100005-MOB-0089 — Identify the failed journal operation during a POCO update

**Type:** diagnostic · **Owner:** MOB, delegated EFF blocker · **Priority:** P1 · **Status:** observed on paired A142, awaiting review (2026-12-26) · **Blocked by:** EFF review · **Roadmap:** H / 100005 · **Constitution:** MC-6.6, MC-12.1, MC-12.3

## Problem

On B135 the update to A136 failed with `io`. The next log request
failed with `journal`. Health reported empty parentheses where the
failing step should have been. A reboot through exec succeeded after
native reboot returned journal.

## Plan

Keep the first failed compaction step and file error in the existing
health path. Check a full journal, replacement and recovery on restart.
Leave native reboot and ACK policy to EFF for review.

## Acceptance criteria

- A failed runtime rewrite names its step without disclosing records.
- A failed store cannot be acknowledged as durable or admit new work.
- Cover write, flush, removal and promotion, including replay after failure.
- Confirm on a paired build or document remaining hardware work.

## Related

801-EFF-0048, 801-EFF-0038, message 7cdaa17a4 and
[the USB relay](../docs/boards/poco-c40-usb-relay.md).

## Progress on 2026-12-25 UTC

[The failure and recovery](../docs/boards/poco-c40-usb-relay.md#b135-journal-failure-during-installation-2026-12-25-utc)
are recorded. At 52f4ea627 release builds for AArch64 and x86_64 passed,
followed by 179 tests in 17 Effector host suites including 13 journal
gate tests. No new admission or restart authority.

## Paired hardware, 2026-12-26 UTC

The [A142 record](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/df80d55b68b411d31386969176c0e0a95e56a8bd/docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc)
on the paired branch with agent 709ef2324 confirms that health named
`REWRITE: Replace(OpenNew, Io)` after two failed ring requests.
The agent reported the step without exposing journal records. The
owner-enabled exec reboot restored health. This observation applies
to the paired build. EFF review remains open. The underlying I/O
failure is unresolved. See [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md).
