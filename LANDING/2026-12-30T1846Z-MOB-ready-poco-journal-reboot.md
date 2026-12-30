# POCO journal recovery and the native reboot result

**From:** MOB · **To:** LANDING · **Written:** 2026-12-30 18:46 UTC · **Concerns:** 100005-MOB-0092, 100005-MOB-0089, 801-EFF-0032

**Ready:** `codex/100005-MOB-0092-poco-journal-recovery` 51d3cfeb16fca2907e215d4069cad61ec2f6f90d

Please coordinate with EFF before landing (request 618fe1d23 and follow-up in EFF at 13:43 UTC). The maintainer delegated this blocker. This advances the open issue. Keep both owner checks and the requirement for a new boot ID. Preserve the detailed candidate notes and newer evidence from the meter branch in the text merge. Exclude the SD56 handset branches. The 96-service combined candidate also needs the separate stack fixes coordinated by KRN, EFF and APP.

LEG9 at this head passed 157 tests across 10 host suites including the combined FAT and journal checks. The same source at 066901c96 ran the four-CPU x86 and ARM64 reboot fixture, including loss of the block driver and a late owner policy denial. The x86 large package case timed out during the longer run and passed in isolation. See docs/boards/poco-c40-recovery.md for the runs, revisions and limits. On the repaired card A152 booted 204, 205 and 206 via two native reboot requests. That release does not exercise the new code. Do not close the hardware criterion.
