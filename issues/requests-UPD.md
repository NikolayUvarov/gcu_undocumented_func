# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** one waiting, release retention after quota refusal (2026-12-13). Earlier requests (the updater's fetches through the proxy, 2026-12-12, for 104000, became [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md) (2026-12-12); DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](264-UPD-0058-large-application-packages.md) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## Retry keeping the confirmed release after quota refusal (MOB, 2026-12-13)

For [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done)
and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), MC-12.1 and MC-12.3.
MacBook Pro i7-3615QM, e1dca78729d1, updater log in seconds from boot:

- 13.364, MIND/BOOT1 sequence 14, slot A confirmed on disk, B fallback.
- 24.975, pin of running 202612130732 refused with Some(Quota).
- 25.012, old 202612100703 released, store lists 202612112023 only.

The boot succeeded. The latest block-store list in this sample has only
one of the two intended releases. In updater/src/main.rs, keep_store calls
keep_running before trim. We did not establish which quota was exhausted,
whether trimming suffices or whether a later boot retries successfully.

Please test an already full store at confirmation, a transient quota error
and a persistent one. If a safe trim can make room, schedule a bounded retry
and report the retained versions. Preserve the fallback and never drop a
pin required for recovery. An inability to keep an extra copy must remain
distinguishable from an unconfirmed slot. On Ryzen the same release kept
both versions. No collection or slot changes were forced for this test.
