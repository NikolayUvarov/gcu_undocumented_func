# 100005-MOB-0056 — POCO C40 pre-boot trial accounting on removable media

**Type:** boot reliability · **Owner:** MOB, delegated UPD blocker only · **Priority:** P1 · **Status:** in progress · **Blocked by:** independent card restart (100005-MOB-0063) · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

The JR510 diagnostic loader exposes a read-only card. A runtime grant cannot make an EFI write durable. A trial must consume a try before loading the new slot. A failed write must not turn into a successful remote update.

## Plan

Verify the record after flush and reopen. Keep a confirmed fallback available. Surface incomplete accounting to Effector without confusing it with a health failure. Exercise both media modes in QEMU and keep the diagnostic loader read-only.

## Acceptance criteria

- With a protected device the trial never starts, the confirmed slot boots, both records stay intact and Effector cannot report a successful activation.
- The same staged record on writable media counts a try before launch. Cover confirmation after health and rollback after failure.
- Verify the pre-boot write contract on a separate JR510 card before enabling a durable POCO update. No internal eMMC or Android slot changes.

## Progress

The loader now closes the flushed record and checks the exact bytes on reopening. A fallback with remaining tries reports incomplete accounting. Its cause needs the loader log. At a3d53bbb7 on LEG9 both architectures built for the changed components. The 202 host tests and three image layout tests passed. Four-CPU x86-64 QEMU booted A from a protected USB disk without changing the records, counted B on the same writable image and rolled back to A after the unconfirmed trial. The independent signed Effector suite confirmed B on a writable AHCI image. Neither case establishes an EFI writer on JR510.

The [staged SD run](../issues-done/100005-MOB-0059-poco-staged-sd.done) verified a native sector-zero read after U-Boot initialized the removable host. Live had no update zone. This leaves the EFI writer, signed slot layout and reboot evidence open.

The four-CPU AArch64 QEMU effector-update group on the USB-enabled build at 2ba7e8d68 used a different device and backend. It covered refusal with remote-update off, a 38,523,334-byte interrupted and resumed download, staging and application in 75 s, then confirmation of release 6 in B and the final reply.

The [physical SD trial](../issues-done/100005-MOB-0061-poco-sd-trial.done) reached the newer confirmed records with sequences 4, 7 and 10 for releases 2, 3 and 4 respectively. On each run the boot was initially unconfirmed. Only after an accepted server heartbeat did init confirm and the updater report the on-disk record. The deliberate network failure on 5 A triggered a physical fallback to 4 B on this same handset. The updater retained the refusal and the server received the failed operation with reason `fell-back`. The USB host supplied the next boot handoff. A host-free repeat remains in 100005-MOB-0063.

## Related

[UPD request](requests-UPD.md), [slots](../docs/update/slots.md), [discovery](100005-MOB-0055-poco-discovery.md).
