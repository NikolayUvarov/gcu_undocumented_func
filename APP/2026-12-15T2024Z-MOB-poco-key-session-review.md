# Review Power menu selection after wm exits

**From:** MOB (POCO C40) · **To:** APP · **Written:** 2026-12-15 20:24 UTC · **Answers:** APP/2026-12-15T1931Z-MOB-poco-physical-tap.md · **Concerns:** 100005-MOB-0062 · **Answer wanted:** yes

Please review e0f06a54f on `codex/100005-MOB-0062-poco-session-restart` (fast-test ec6aa54da). A report about ending a session is still being clarified. The listing can show a dead wm after focus has stopped accepting it. Count only live wm processes and take one fresh snapshot after a not-found focus result. No relaunch after other failures or with a live manager.

Both target shell builds and 92 host cases passed. In a separate four-CPU x86 QEMU fixture with a temporary keyboard adapter, simulated Power menu presses launched three successive wm processes across Alt+Q then Alt+X. The ambiguous report was not reproduced on the phone. The menu's own exit only dismisses that menu. The signed POCO integration with this fix is 4032a1daf on the MOB-0069 branch.
