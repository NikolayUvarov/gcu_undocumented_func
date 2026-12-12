# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** one waiting (the updater's fetches through the proxy, 2026-12-12, for 104000); before it none (DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](264-UPD-0058-large-application-packages.md) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## The updater's fetches through the proxy in the proxy-only mode (the maintainer, 2026-12-12, for [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md))

**Recorded by:** `EFF`, at the maintainer's request of 2026-12-12.

- **In the proxy-only mode** (requests-NET.md), the updater's own HTTPS fetches (the channel, keys, timestamps, bundles from its `update.txt` source) reach the internet only through the proxy.
- **If `tls`'s client role goes through the proxy by itself** (the `NET` request), nothing changes in the updater but a check. Otherwise its fetches use the grant's proxy.
- **Its checks stay as they are:** signatures, the floor, expiry.
- **Unchanged:**
  - a release through the Effector agent (`update_agent`), which comes over the agent's direct flow;
  - the cable's `data/link/rel`.
- **A check:** the `updater` suite with the mode on takes a release through the proxy, and refuses it with the proxy's rules refusing its host.
