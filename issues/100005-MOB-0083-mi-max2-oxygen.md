# 100005-MOB-0083 — Preserve the Xiaomi Mi Max 2 installation and assess removable boot

**Type:** hardware research · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** handset visibility on the host and access to unlocked Android storage · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

## Problem

The owner needs the existing Android installation, photographs and files.
Determine whether the handset can also act as a MIND development target.
Keep the owner's data and the ability to boot Android throughout the investigation.

## Plan

1. Bind read-only host probes to the handset, verify oxygen and record its boot state.
2. Copy accessible shared storage and removable media to the owner's private backup disk.
   Reconcile source and destination, recording any inaccessible data privately.
3. Evaluate an in-memory first stage, microSD boot and USB storage separately.
   Test a temporary boot only after verified backup and confirmation of a safe boot path.
   Keep all internal partitions and the original card intact.

## Acceptance criteria

- The model, boot state, accessible storage and recovery path are established for this unit.
- The operator receives a verified backup report with scope and exclusions. No personal files,
  names, serials, manifests or keys enter version control.
- The board note separates source support from tested results for RAM, SD and USB boot.
  A claim of dual boot requires both a MIND start and a subsequent stock Android start.

## Related

- [Mobile test stand](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md)
- [Mi Max 2 board note](../docs/boards/xiaomi-mi-max2.md)
