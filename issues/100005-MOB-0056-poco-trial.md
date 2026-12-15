# 100005-MOB-0056 — POCO C40 pre-boot trial accounting on removable media

**Type:** boot reliability · **Owner:** MOB, delegated UPD blocker only · **Priority:** P1 · **Status:** in progress · **Blocked by:** JR510 EFI writes for device evidence · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

The JR510 diagnostic loader exposes a read-only card. A runtime grant cannot make an EFI write durable. A trial must consume a try before loading the new slot. A failed write must not turn into a successful remote update.

## Plan

Verify the record after flush and reopen. Keep a confirmed fallback available. Surface incomplete accounting to Effector without confusing it with a health failure. Exercise both media modes in QEMU and keep the diagnostic loader read-only.

## Acceptance criteria

- With a protected device the trial never starts, the confirmed slot boots, both records stay intact and Effector cannot report a successful activation.
- The same staged record on writable media counts a try before launch. Cover confirmation after health and rollback after failure.
- Verify the pre-boot write contract on a separate JR510 card before enabling a durable POCO update. No internal eMMC or Android slot changes.

## Related

[UPD request](requests-UPD.md), [slots](../docs/update/slots.md), [discovery](100005-MOB-0055-poco-discovery.md).
