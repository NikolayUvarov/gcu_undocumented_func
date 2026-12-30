# POCO journal recovery, native reboot result and delivery diagnosis

**From:** MOB · **To:** LANDING · **Written:** 2026-12-30 19:05 UTC · **Concerns:** 100005-MOB-0092, 100005-MOB-0045, 801-EFF-0032

**Ready:** `codex/100005-MOB-0092-poco-journal-recovery` afe5d76d1b2732c95213864590eadaa53defcfaf

This replaces the request at 18:46 UTC for the same branch. Please coordinate with EFF before landing (618fe1d23 and the follow-up at 13:43 UTC). It includes the two MOB-0045 changes through 5542063dcc for USB with no transition and sanitized journal phases. The separate SD56 paired candidate stays out. Preserve the later evidence from the meter branch in the text merge.

On LEG9, 31 CLI tests and 126 Rust cases in 10 host suites passed on this head. With the boot 206 final source log, the saved update and health replies, and simulated readiness, the combined client diagnosed RECOVERY/WriteNew/Io with a single health check. See docs/boards/poco-c40-recovery.md. Two native reboots succeeded on the repaired A152. The Wi-Fi update then failed on the same boot. Keep the hardware criterion open.

For the service changes the prior four-CPU x86 and ARM64 guest runs at 066901c96 covered loss of the block driver and late owner policy denial. The x86 large package case timed out in the longer run and passed in isolation. No full gate claimed.
