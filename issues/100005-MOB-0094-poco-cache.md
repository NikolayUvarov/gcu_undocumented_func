# 100005-MOB-0094 — Flush retained sectors after a failed eviction on POCO

**Type:** storage · **Owner:** MOB, delegated KRN blocker · **Priority:** P1 · **Status:** in progress · **Blocked by:** KRN review · **Roadmap:** H / 100005, 211 · **Constitution:** MC-6.6, MC-12.1, MC-12.3

## Problem

The POCO agent must be able to commit a verified journal after a temporary
I/O error. The VFS cache reports an earlier eviction failure even when
every sector was retained and later written successfully. The drive flush
can be skipped. Check this path separately from SD controller recovery.

## Plan

Exercise the production sector cache with a controlled block device.
Distinguish refused admissions from actual discarded data. Keep errors
for a clipped write, a still failing device and a changed medium.

## Acceptance criteria

- [ ] Reproduce the skipped device flush after a failed eviction.
- [ ] Write back exactly the retained data on recovery. Retry the failed
  incoming write separately.
- [ ] Cover a read miss, a slow device and a subsequent device flush error.
- [ ] Preserve changed-medium rejection and report clipped writes.
- [ ] Request KRN review and document what the test can and cannot establish.

## Related

[Earlier write-back fix](../issues-done/211-KRN-0068-a-flush-after-a-failed-one.done),
[KRN review](requests-KRN.md#poco-cache-eviction-and-flush-2026-12-26).
