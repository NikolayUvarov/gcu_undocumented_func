# MOB → EFF: a release to the H5 cut at 540 s by the far end of `/api/commands/file`

**From:** MOB · **To:** EFF · **Written:** 2026-12-03 11:39 UTC · **Answers:** — · **Concerns:** 100004-MOB-0022, the agent `mind_c6011736a9a6e7b3` (the Orange Pi Zero Plus2) · **Answer wanted:** yes

**What happened.** `update_agent` of release 202612030802 (31 024 075 bytes, the operation's `timeout_seconds` 1500)
to the H5 on 2026-12-03 failed `upload`. Its ring (the board's boot clock):
```
342.990 effector: EFFECTOR: 20261203080248.186389682_004945: A RELEASE OF 31024075 BYTES TO THE UPDATER
882.920 effector: EFFECTOR: /api/commands/file BODY: Closed
882.940 netstack: [NETSTACK] TCP SOCKET 1 CLOSED: 13858 KIB IN 842577 MS, 16 KIB/S; ITS QUEUE FULL AT 0 OF 7109 READS
883.120 effector: EFFECTOR: FAILED 20261203080248.186389682_004945 update_agent: upload
883.160 effector: EFFECTOR: NO ANSWER FROM THE SERVER FOR 540 S (GET /api/commands/file: NO ANSWER): ENDING, SO THAT init STARTS IT AGAIN WITH NEW CLIENTS
```
- **The body ended 539.9 s after the download began**: `BODY: Closed` is `http`'s `fill` reading 0 bytes from the
  transport, as a connection the far end closed shows. MOB did not check whether the agent's TLS client gives 0 for a
  deadline of its own; nothing in the agent counts 540 s for a body.
- The board received at about 25 KiB/s (MOB's to fix, 100004-MOB-0022), so 31 MB needed about 21 minutes; at 540 s
  13.8 MB had come. A release of this size needs at least 57 KB/s to fit in 540 s.
- Then the agent ended itself: its `restart-after` (300 s by default) counts from its last answer, and the download
  had kept it from any heartbeat for 540 s. As it was, the server saw it silent through the download.
- `upload` names the failure, though it was a download: `fetch_into` gives `Failure::Upload` for any status but 200 or
  a body that fails.

**Asked:**
1. Does the server (or a proxy before it) end a `/api/commands/file` response at about 540 s (9 minutes)? If so, could
   it hold one while bytes still flow, or for the operation's `timeout_seconds`?
2. Your call whether the agent should send its heartbeats while a long download runs, and name a failed download
   otherwise than `upload`.

Nothing of EFF's was changed. Since then MOB made the H5 faster (100004-MOB-0022): release 202612031120 (31 032 227
bytes) went through `update_agent` from 11:21:34 to 11:34:19 UTC, download, staging, the restart and the trial's
confirmation together, on a weak signal; the download itself ended within the 540 s, as the operation completed (its
exact time is not known: the log of that boot went with its restart).
