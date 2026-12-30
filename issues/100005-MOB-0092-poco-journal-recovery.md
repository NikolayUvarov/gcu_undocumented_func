# 100005-MOB-0092 — Resume the POCO agent after a temporary failure opening journal.new

**Type:** recovery · **Owner:** MOB, delegated EFF blocker · **Priority:** P1 · **Status:** in progress · **Blocked by:** EFF review and handset evidence · **Roadmap:** H / 100005, 801 S5 · **Constitution:** MC-6.6, MC-10.6, MC-12.1, MC-12.3

## Problem

A142 reported `REWRITE: Replace(OpenNew, Io)` before removing the old
journal. Both the file gate and the session latched failure. A later
healthy VFS with the same PID could not restore normal service.

## Plan

Retain the evicted record until the replacement is durable. On an `Io` or
`NotFound` error opening the temporary file, wait for the VFS quiet period and
check the same running VFS and the complete prior history. Persist the
in-memory result and its current ACK state without rerunning an action.
Keep the existing degraded path until a verified replacement succeeds.

## Acceptance criteria

- [x] A temporary failed open with 64 records recovers without a restart,
  both before and after the ACK, with no duplicate action or lost result.
- [x] Refuse missing, corrupt or different history, ambiguous promotion,
  unconfirmed trials, unknown VFS identity and non-recoverable errors.
- [x] Check FAT16 remount, session and Effector regressions and both builds.
- [ ] Exercise the paired release on POCO, distinguishing normal service
  from a live fault followed by a recovery on the same boot.

## Progress on 2026-12-26

[Observations, reproduction and limits](../docs/boards/poco-c40-recovery.md).
Both open errors are covered at af9da52a2. Tests at 873303b4a exercise
the real cache and FAT16 together across twelve combinations of failure
and ACK state. The paired 074a188af package (B145) passed host and
emulator checks. A142 still reported the same boot after two accepted
delayed restarts. The subsequent manual reboot exposed damaged FATs.

At 858975595 the FAT fixture resolves the parent on every file operation.
[The missing directory and changed first record](../docs/boards/poco-c40-recovery.md#reproducing-a-missing-parent-with-the-real-fat-lookup)
both leave storage untouched. Restoring the original directory recovers
the same session before or after acknowledgement. The 23 host suites
passed 244 tests. This does not establish why the physical lookup failed.

## B145 on the handset

[USB trial and journal checks](../docs/boards/poco-c40-journal.md#restored-sd56-trial)
passed after local card recovery. This was ordinary service. A temporary
failure and recovery on one live handset boot remain unobserved.

[Local replay of the restored layout](../docs/boards/poco-c40-recovery.md#replay-on-the-restored-volume-2026-12-26)
passed 12 recoverable cases and two changed-medium controls. USB health
passed three times on the same B145 boot through 1,530 s.

[Replacement card, 2026-12-28](../docs/boards/poco-c40-journal.md#b145-on-the-replacement):
the existing agent completed ring and health operations before and
after an ordinary reboot on the new medium. No live failure occurred.

## A148 on the replacement, 2026-12-29

[The signed trial and journal](../docs/boards/poco-c40-journal.md#a148-verifies-both-previous-pins-2026-12-29)
survived confirmation, compaction and USB retrieval. A Wi-Fi failure
occurred before the station started. It did not reproduce a journal
open failure. Same-boot recovery after such a failure remains unverified
on hardware.

## Related

[0089](100005-MOB-0089-poco-journal.md), [0079](100005-MOB-0079-poco-card-recovery.md),
[801-EFF-0032](801-EFF-0032-a-failed-journal-or-audit-write-never-stops-the-command-path.md),
[EFF review](requests-EFF.md#poco-rewrite-recovery-2026-12-26).

## A152, 2026-12-30

The failed B153 operation exposed an ambiguous recovery diagnostic.
[Reproduction and boundaries](../docs/boards/poco-c40-recovery.md#a152-recovery-failures-on-2026-12-30).
Separate the source read from the temporary and final reads and
comparisons. Keep ambiguous replacement failures closed. The preflight
in 5542063dc recognizes the new stages. A152 could only use the
delayed exec trigger after journal loss. The recovered LOG partition
explains [why no restart followed](../docs/boards/poco-c40-recovery.md#boot-203-in-the-reader).

## Delegated recovery restart, 2026-12-30

- Keep health and the restricted delayed exec trigger. Label its
  successful ACK as scheduling. It cannot establish a reboot.
- Admit a fresh native reboot on an idle registered session with a failed
  journal. Require the exact boot ACK and return the lifecycle refusal.
  Keep both owner checks and all trial holds. Never replay an action
  from a journal whose replacement failed.
- Confirm a new running boot on hardware separately. Check an explicit
  denial, a missing ACK and an expired command without restarting.

### Reader and emulator results, 2026-12-30

The [reader verification](../docs/boards/poco-c40-recovery.md#boot-203-after-the-reader-repair)
retained confirmed A152, B151 and the settings. The failed B153 delivery
did not switch slots. Both volumes passed a read-only check after remount.
The [host and VM checks](../docs/boards/poco-c40-recovery.md#recovery-reboot-checks-on-leg9)
covered 187 host cases, two new boot IDs including one after loss of
the disk driver, and a lifecycle denial with the same boot continuing.
Review requested in 618fe1d23. A152 has the temporary-open retry
but lacks the later readback diagnostics and native recovery reboot.
Keep the hardware criterion open.

### Failure paths, 2026-12-30

[Focused tests](../docs/boards/poco-c40-recovery.md#failure-paths-2026-12-30)
at 066901c96 covered loss of the journal, expiry, an HTTP 500 on ACK,
a fresh accepted reboot, and a late policy refusal. A local server
fixture preserved the refusal across queue reload and later manual boot.
The [four-CPU AArch64 run](../docs/boards/poco-c40-recovery.md#aarch64-guest-2026-12-30)
confirmed boot IDs 1, 2, 3 and the same-boot refusal after removing
the guest policy. The [handset pairing](../docs/boards/poco-c40-recovery.md#handset-branch-and-production-2026-12-30)
uses DRV-0162 and a narrower, bench-only FAT check. KRN-0465 owns
production validation. The initial guest result preceded the paired release checks below.

### B154 candidate, 2026-12-30

The [paired offline trial](../docs/boards/poco-c40-recovery.md#b154-offline-trial-2026-12-30)
passed two fallbacks to A152 but cf72d039f failed the first command.
The replacement at 2cf355a25f passed the three-boot ARM64 fixture.
On the [actual handset](../docs/boards/poco-c40-recovery.md#a152-handset-reboot-2026-12-30)
a native Wi-Fi reboot advanced 204 to 205 on A152 after the card repair.
The new journal recovery path still needs a separate live check.

### Boot 206, 2026-12-30

[Delivery failed on A152](../docs/boards/poco-c40-recovery.md#boot-206-delivery-2026-12-30)
before a verified B154 trial. Distinguish a second failure while writing
the temporary file from a transient open failure. Check the matching
update receipt and request one health result on the same idle boot.
Keep the old history if the replacement failed. The card and the pairing
still need independent inspection.

### Second fault on the recovery path, 2026-12-30 UTC

The [reader inspection](../docs/boards/poco-c40-cmd25.md) found the
original 64 acknowledged records and a zero-length journal.new. The
separate retry206 experiment starts from the submitted open-only change.
Require an empty live handle on the failed recovery write, a fresh quiet
interval, the same VFS and exact prior history. Reopen without creating
or truncating. Check emptiness, flush the volume, stat the handle again,
then spend at most one replacement. No retry for a partial write, a
missing file, an uncertain flush, a promotion or a startup rewrite.
Keep the hardware criterion open. The reader image B154 predates this
experiment. [EFF review requested](requests-EFF.md#poco-boot-206-second-failure-2026-12-30).
