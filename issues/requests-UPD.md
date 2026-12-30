# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** one waiting: the A733 recorder package (2026-12-14), still needed (MOB, 2026-12-25). POCO C40 trial accounting (2026-12-15) is met: the POCO's writable loader counts and confirms trials with fallbacks (`UPD/2026-12-25T1737Z-MOB-0064-review-conditions-and-old-requests.md`). Earlier requests (MOB's POCO retention, 2026-12-25, became [100005-UPD-0064](../issues-done/100005-UPD-0064-a-kept-release-with-a-lost-file-is-put-again.done); STO's two of 2026-12-21 became [801-UPD-0065](../issues-done/801-UPD-0065-a-store-that-does-not-answer-never-holds-the-updater.done) and [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) on 2026-12-25; MOB's release retention after a quota refusal, 2026-12-13, became [351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md) (2026-12-13); the updater's fetches through the proxy, 2026-12-12, for 104000, became [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md) (2026-12-12); DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](264-UPD-0058-large-application-packages.md) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## Native A733 recorder package and rollback (2026-12-14)

Roadmap H / 205 and the application delivery work, MC-12.1 and MC-12.3. Please provide a small, reproducible acceptance test for an independently built AArch64 app on the Live image. The external recorder 0.1.12 ships a signed directory containing a GNU/Linux executable with PT_INTERP `/lib/ld-linux-aarch64.so.1`. Its signature and ABI label do not demonstrate execution on the target. The external application team will replace that binary with a native libmind entry point.

- Document the matching toolchain, package and grant validation for the chosen image, key enrollment for a developer test and a supported way to run, stop, relaunch and recover the package. Verify that an unsuitable binary fails with a clear reason before activation. Test tampered files, missing grants, restart and rollback without overwriting a working installation.
- Establish how a supervised service and distinct camera workers obtain separate grants after explicit approval, how denial is reported and which startup choices persist on Live versus installed media. Separate application signing from optional device-bound licensing. Identify an available stable identity and protected per-app secret mechanism or mark each unavailable. No real credentials or production keys in fixtures.
- Deliver a minimal native start log, a denied-start log and an offline reboot or documented persistence blocker. Coordinate with MOB and STO. The Linux demo is reserved. Use models and a disposable environment first.

## POCO C40 low charge

For [100005-MOB-0099](100005-MOB-0099-poco-low-charge.md) please agree
with KRN on an interlock between normal shutdown and update writes.
Reject new staging when charge is critical. Confirm a safe point before
shutdown and prevent a new write until shutdown starts or is cancelled.
A sampled idle flag alone leaves a race.
