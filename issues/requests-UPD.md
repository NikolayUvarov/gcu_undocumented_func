# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** none waiting (DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](264-UPD-0058-large-application-packages.md) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.
