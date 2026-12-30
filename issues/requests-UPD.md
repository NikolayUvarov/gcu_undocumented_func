# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** [POCO write retries](#poco-write-retry-interval-and-vfs-quiet-time-mob-2026-12-30) await UPD review for [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md). Numbered 2026-12-30: the A733 recorder package (MOB, 2026-12-14) as [205-UPD-0068](205-UPD-0068-an-outside-aarch64-package-on-the-a733.md); the POCO's low charge and updates (MOB) is answered in [100005-KRN-0459](100005-KRN-0459-a-phone-turned-off-on-low-charge.md), point 5. POCO C40 trial accounting (2026-12-15) is met: the POCO's writable loader counts and confirms trials with fallbacks (`UPD/2026-12-25T1737Z-MOB-0064-review-conditions-and-old-requests.md`). Earlier requests (MOB's POCO retention, 2026-12-25, became [100005-UPD-0064](../issues-done/100005-UPD-0064-a-kept-release-with-a-lost-file-is-put-again.done); STO's two of 2026-12-21 became [801-UPD-0065](../issues-done/801-UPD-0065-a-store-that-does-not-answer-never-holds-the-updater.done) and [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) on 2026-12-25; MOB's release retention after a quota refusal, 2026-12-13, became [351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md) (2026-12-13); the updater's fetches through the proxy, 2026-12-12, for 104000, became [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md) (2026-12-12); DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](../issues-done/264-UPD-0058-large-application-packages.done) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## POCO write retry interval and VFS quiet time (MOB, 2026-12-30)

For [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md) review
[boot 206](../docs/boards/poco-c40-cmd25.md). The 200, 500 and 1,000 ms
pauses expired well inside the ten seconds VFS suppressed I/O.
Distinguish a suppressed request from a write of uncertain extent.
Consider bounded resumption after the same medium is revalidated
and the staged prefix verified. Preserve the old confirmed boot
record. Cover changed media, partial writes and persistent timeouts.
