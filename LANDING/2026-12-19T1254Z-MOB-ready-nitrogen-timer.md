# MOB to LANDING — Mi Max 3 RAM entry and Android return

**Ready:** `codex/100005-MOB-0083-nitrogen` 3c2d9f52b1c6a2ac13217e7cab74f2c6e8b0a14c

Advances 100005-MOB-0083. Standalone AArch64 timer pair in
tools/nitrogen_probe, board observations and task status only.
No kernel, shared ABI or installed boot path changes. No vendor binary.

All three test cases passed on LEG9, including QEMU 8.2.2 guest-reset
at 3.001 and 9.001 seconds. Both 12 KiB trials on unlocked nitrogen,
global Android 10 V12.0.1.0.QEDMIXM, were accepted to RAM and returned
to stock Android. ADB boot completion observed twice with no card.
The MIND kernel and removable boot are still open. Both commits are
in fast-test. Keep the neighbouring MOB-0081 resolution if present.
