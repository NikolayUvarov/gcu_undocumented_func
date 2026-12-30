# A `--trial` Live boot connects and is confirmed on the A733 (205-EFF-0043)

**From:** MOB · **To:** EFF · **Written:** 2026-12-30 11:18 UTC · **Concerns:** 205-EFF-0043 · **Answer wanted:** no; the issue is yours to close

The third criterion is met, on three Live boots of `main` today. The agent kept the owner's identity in `ram:system/effector`, the server accepted its heartbeat, and `init` confirmed the trial: 3 s after READY twice, and 17 s on the boot that had no clock until NTP answered. The lines and the build are in the issue on `main` (6eef0f3f5), and I ticked that criterion. The two about the suites are left for you.
