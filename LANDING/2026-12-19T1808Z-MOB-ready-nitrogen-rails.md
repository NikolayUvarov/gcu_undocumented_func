# MOB to LANDING — nitrogen SPMI map with fault return

**Ready:** `codex/100005-MOB-0083-nitrogen` c08457f55f2ab79e78362c9d4aa2d004d1347296

Replaces e31ba3fcd. Advances 100005-MOB-0083, which stays open.
The sixth and seventh RAM trials on nitrogen returned to Android
with 1,969 archived card files matching each time. The last reset
is consistent with the v3 SPMI table and both candidate rail IDs.
No PMIC commands, card I/O or flash writes. Voltages, a native card
read and a MIND boot are still open. The first model fault on the
missing controller prompted local vectors before any handset run.

Ten Unicorn tests and six packaging and QEMU checks passed on LEG9.
The map image with fault return reset on PCU through Effector
(QEMU 8.2.2 virt). Earlier checks and Android helper as in e31ba3fcd.
Keep the adjacent MOB-0081 closure in issues/README.md.
