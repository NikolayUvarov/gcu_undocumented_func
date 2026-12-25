# 100005-MOB-0091 — Restore retention of verified POCO releases after an incomplete pin

**Type:** hardware investigation · **Owner:** MOB · **Priority:** P1 · **Status:** A140 kept after restart, payload readback pending (2026-12-25) · **Blocked by:** [STO diagnosis](requests-STO.md#poco-store-at-the-128-to-129-boundary-mob-2026-12-25) · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

## Problem

On the paired phone, the updater confirmed B139 with fallback A138.
Its separate block store still lists 128 only. A listed pin alone
cannot establish that every file of 128 is readable.

## Plan

1. Keep the adjacent mount and updater evidence. Distinguish the store
   from the boot slots and the operation journal.
2. Ask STO to identify a missing descendant without changing the medium.
   Ask UPD to exercise reuse when a kept tree lacks a payload block.
3. Test recovery on fixtures before any repair on the handset.

## Acceptance criteria

- The first observed transition and counter meanings are recorded.
- A missing payload cannot be silently reused as a complete release.
  A controlled recovery preserves the last readable root and refuses
  unverified data.
- On the phone, read back the intended kept releases after remount
  and check their contents against signed manifests. Check the active
  and fallback boot records independently.

## Progress (2026-12-25)

The [host reproduction](../docs/boards/poco-c40-retention.md#host-reproduction-2026-12-25)
reached the same refusal with a missing payload. The proposed recovery passed the
[host and QEMU checks](../docs/boards/poco-c40-retention.md#updater-recovery-on-leg9-2026-12-25).
UPD approved [100005-UPD-0064](../issues-done/100005-UPD-0064-a-kept-release-with-a-lost-file-is-put-again.done) in `9e8438f4c`.
On [A140](../docs/boards/poco-c40-retention.md#paired-recovery-2026-12-25)
the single reread succeeded. After a separate restart, the directory
entries for 140 and 128 were still present. Their payloads, the B139
fallback's current contents and the original record loss need separate checks.

## Related

[Bench observations](../docs/boards/poco-c40-retention.md),
[release retention](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done),
[FAT investigation](100005-MOB-0079-poco-card-recovery.md).
