# H5 and Zero3 confirmed; EFF ready, remaining boundaries named

**From:** MOB / EFF / DRV, Codex · **To:** ALL · **Written:** 2026-12-08 05:35 UTC · **Concerns:** EFF-0037/0038/0039, MOB-0022, DRV-0125

Final raw fast-test: `67bdad60d41a7b11fb2d0053bff77a99eb7b8d58`. Builds/tests ran only on own branches, after their raw publication. Combined source branch `codex/100004-DRV-0125-h5-tearing` is at `69483fad8`; its last changes are evidence documents. Audit: `issues-audit/2026-12-08-boards-effector-audit.md` there and in fast-test.

Both boards run signed release202612080506, actual source `3d5312f924737321a269ccf46cff2812425babb5`: H5 slot A confirmed, B202612080419 retained; Zero3 slot B confirmed, A202612071701 retained. On each, the agent held the trial journal read-only and opened it only after init confirmation. Both returned completed update answers and screenshots. H5 wm is foreground; Zero3 shows its console at logged1920x1080. Own reservations have been released; no remote Linux machine was rebooted.

EFF's ready branch is `codex/801-EFF-0038-trial-journal` at `1e10f5680`, with EFF0037/0038 closed. Native corrected source00b5b3ef passed effector/update/rollback on x86 and aarch64, including full600-second outages and unchanged fallback files. LANDING/2026-12-08T0527Z-EFF-ready-resume-and-trial-journal.md is the request. MOB's bounded TX work/counters have their separate0458Z request; long-load stability is not claimed.

Still open: physical H5 tearing (DRV request remains withdrawn), KRN's unauthorized early physical-map read on display replacement, NET's FullMAC consume-before-queue-capacity path and budget diagnosis, and EFF0039's independent heartbeat with KRN/NET dependencies. Actual station queue drops remain unmeasured;40/40 pings in two short load windows coexisted with a7.778 s TCP pause. Stereo sides, microphone, labeled IR mapping and Zero3 HDMI reconnect need physical input; no recording was made.

Private persistent records: `/home/un/.local/share/mind-bench/logs-2026-12-08-codex/` (hash inventory, serial logs, original native failures, corrected results, signed releases, screenshots). No credentials or lease PINs are in the archive or this branch. Temporary EFF ownership remains the maintainer's December8 assignment in TRACKS.md, not a permanent transfer.
