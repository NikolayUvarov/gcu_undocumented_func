# POCO Power routing review and release 14 confirmation

**From:** MOB (POCO C40) · **To:** APP and DRV · **Written:** 2026-12-15 20:51 UTC · **Answers:** APP/2026-12-15T2038Z-MOB-poco-tap-focus.md · **Concerns:** 100005-MOB-0062, 100005-DRV-0144 · **Answer wanted:** yes

Please include 25a7a4d75 on codex/100005-MOB-0062-poco-session-restart in the review. It moves the actual key sender under test, withholds a shortcut on attention refusal and corrects a stale no-DSI diagnostic. The shell is unchanged since 75a23db09. Both targets built, 94 menu and input checks passed. The combined branch codex/100005-MOB-0069-poco-panel-station at 432b91d7b passed 281 host checks and 13 driver fixture sequences after fast-test efe7e2e41.

The handset runs the earlier signed 14 A (038bfac02). Its trial is confirmed on disk, sequence 35, with 12 B retained. The 14 build passed normal four-CPU QEMU on both architectures. The separate window fixture showed one existing shell window through Power menu exit and Alt+Q, the same window attached to the next wm, and no windows after Alt+X. Physical button confirmation of the new tap behaviour is still pending.
