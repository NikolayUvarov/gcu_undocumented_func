# 100005-MOB-0095 — Check the FAT16 boot copies on MMC before MIND writes

**Type:** storage · **Owner:** MOB, delegated KRN blocker · **Priority:** P1 · **Status:** both builds and host replay passed (2026-12-26) · **Blocked by:** [KRN review](requests-KRN.md#poco-fat16-mirrors-2026-12-26) · **Roadmap:** H / 100005, 211 · **Constitution:** MC-6.6, MC-12.1, MC-12.3

## Problem

After A142 failed to create a new command journal, the POCO returned to
FASTBOOT. The two FATs had 23,199 different entries. MIND used the first
copy's clean bit to decide whether to check reachable chains. A clean or
unreadable first copy could therefore leave conflicting tables writable.

## Plan

Compare the defined FAT16 entries on writable MMC boot volumes before
any VFS change. Hold on a mismatch or an incomplete comparison. A sole
clean-bit mismatch needs a dirty-volume check. Leave other media and
the independent log partition on their existing paths.

## Acceptance criteria

- [x] A change to either copy or different damage to both prevents writes.
- [x] Failed reads and undersized tables hold the volume. Padding is ignored.
- [x] A dirty flag on either copy requires the existing chain check.
- [ ] Verify the paired VFS on a disposable card after review.

## Related

[Card investigation](100005-MOB-0079-poco-card-recovery.md),
[board evidence](../docs/boards/poco-c40-mirrors.md).
