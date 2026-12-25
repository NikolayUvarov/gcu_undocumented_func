# 100005-MOB-0089 — Identify the failed journal operation during a POCO update

**Type:** diagnostic · **Owner:** MOB, delegated EFF blocker · **Priority:** P1 · **Status:** in progress · **Blocked by:** EFF review · **Roadmap:** H / 100005 · **Constitution:** MC-6.6, MC-12.1, MC-12.3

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
