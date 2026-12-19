# MOB to LANDING — Android confirmation for the nitrogen bench

**Ready:** `codex/100005-MOB-0083-nitrogen` 8144595af7d22298a6a38e2fb0ff5de95950e74a

Replaces a15f9414f. Advances 100005-MOB-0083. Keep it open.
Added a PC-assisted, single-use Android confirmation for preview
and the existing read-only pad trial. APK built on LEG9 with SDK 34.
Four host tests passed. The API 34 emulator confirmed preview and
rejected stale, concurrent and reused approvals. On nitrogen, API 29,
the installed APK matched and preview cancellation worked over ADB.
Physical touch confirmation is pending. No MIND boot claimed. The
prior five RAM trials were direct PC launches. Retain the adjacent
MOB-0081 closure in issues/README.md.
