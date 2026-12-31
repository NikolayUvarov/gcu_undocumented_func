# 100005-MOB-0093 — Send the POCO microSD stop command while DAT is inhibited

**Type:** driver recovery · **Owner:** MOB, delegated DRV blocker · **Priority:** P1 · **Status:** model checks passed, hardware pending (2026-12-26) · **Blocked by:** board evidence (DRV reviewed and accepted the change, [100005-DRV-0176](100005-DRV-0176-a-card-that-holds-a-write-for-seconds.md#mobs-change-of-the-stop-100005-mob-0093)) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

Both the normal multi-block transfer and the error path issue CMD12.
The SDHCI driver waits for DATA_INHIBIT before that command because
it expects a busy response. A controller that holds DAT until the stop
cannot progress. This was found while investigating the A142 journal
error. There is no evidence yet that it caused the handset failure.

## Plan

1. Exempt only the stop command without data from the DAT precondition.
2. Keep command inhibition and all completion and busy checks.
3. Exercise a multi-block read and write, and recovery after a CRC
   fault, on the controller model before any phone work.

## Acceptance criteria

- [x] On the JLQ model with DAT inhibited until CMD12, multi-block transfers complete,
  a failed read reports the original CRC fault and the next read works.
- [x] On the model a busy command line still blocks CMD12. Other busy responses
  still require a free DAT line. The stop still waits for completion.
- [ ] DRV reviews the shared host change. Check the paired handset
  separately, with the cable available for recovery.

## Related

[Driver](100005-DRV-0146-the-poco-c40s-microsd-host.md),
[card investigation](100005-MOB-0079-poco-card-recovery.md),
[board note](../docs/boards/poco-c40-sdhci-stop.md).
